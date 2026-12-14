use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LinearGradient, Paint, Pixmap, PixmapPaint, Point, PremultipliedColorU8,
    RadialGradient, Rect, SpreadMode, Transform,
};

use crate::paint::{rgb, rgba, rounded_rect_path, Background, Canvas, Frame, Glow, Icon};
use crate::screens::{Kind, LocalTime};
use crate::screens::{View, ACCENT, ALERT, BACKGROUND, ELEVATED, SURFACE, TEXT, TEXT_2, WARNING, WIDTH};
use crate::strings::Strings;
use crate::text::{plain, spans, Align, Fonts, Style, Weight};
use crate::voice::{Badge, Chip, Look, Overlay, Pose};

const NIGHT_CONTROL: u32 = 0x0B1220;
const NIGHT_BADGE_ICON: [u8; 3] = [20, 127, 143];

const CENTRE: (f32, f32) = (240.0, 210.0);
const EYE_WIDTH: f32 = 60.0;
const EYE_HEIGHT: f32 = 108.0;
const EYE_SPACING: f32 = 60.0;
const LINE_HEIGHT_PX: f32 = 9.0;
const GLOW_PADDING: f32 = 96.0;
const GLOW_VISIBLE: f32 = 0.001;
#[cfg(any(target_os = "linux", test))]
const POSES: [Pose; 11] = [
    Pose::Wake,
    Pose::Listening,
    Pose::Thinking,
    Pose::Speaking,
    Pose::Announcement,
    Pose::Timer,
    Pose::Error,
    Pose::Unreachable,
    Pose::MicrophoneOff,
    Pose::VoiceOff,
    Pose::Busy,
];
const GLOW_WIDE_SIGMA: f32 = 18.0;
const GLOW_NARROW_SIGMA: f32 = 7.0;
const GLOW_NARROW_SHARE: f32 = 0.8;
const BAND_REST: f32 = 0.45;
const BAND_LISTENING: f32 = 0.6;
const BAND_SPEAKING: f32 = 0.3;

const HALO_CORE_RADIUS: f32 = 90.0;
const HALO_CORE_ALPHA: f32 = 0.18;
const HALO_CORE_MIDDLE_ALPHA: f32 = 0.08;
const HALO_OUTER_START: f32 = 40.0;
const HALO_OUTER_RADIUS: f32 = 142.0;
const HALO_OUTER_ALPHA: f32 = 0.09;

const CYAN: [u8; 3] = [34, 211, 238];
const BLUE: [u8; 3] = [10, 132, 255];
const VIOLET: [u8; 3] = [139, 92, 246];
const GREY: [u8; 3] = [148, 163, 184];

const EYE_COLORS: [[u8; 3]; 3] = [[120, 227, 244], [232, 246, 255], [183, 155, 248]];
const EYE_COLORS_GREY: [[u8; 3]; 3] = [[196, 205, 218], [220, 226, 234], [176, 186, 204]];

const CHIP_TOP: f32 = 236.0;
const CHIP_HEIGHT: f32 = 40.0;
const CHIP_HEIGHT_TWO_LINES: f32 = 50.0;
const CHIP_RADIUS: f32 = 20.0;
const CHIP_PADDING_LEFT: f32 = 13.333;
const CHIP_PADDING_RIGHT: f32 = 17.333;
const CHIP_GAP: f32 = 8.0;
const CHIP_ICON: f32 = 20.0;
const CHIP_MAX_WIDTH: f32 = 301.0;
const CHIP_TEXT: (f32, f32) = (16.0, 18.7);
const CARD_ALPHA: f32 = 0.66;
const CARD_LINE: [u8; 4] = [148, 163, 184, 56];

const WORDS_WIDTH: f32 = 280.0;
const WORDS_TOP_ONE_LINE: f32 = 245.0;
const WORDS_TOP_TWO_LINES: f32 = 236.0;
const WORDS_STYLE: (f32, f32) = (16.0, 22.0);
const WORDS_LINES: usize = 2;
const ELLIPSIS: &str = "\u{2026}";

const BADGE_CENTRE: (f32, f32) = (300.0, 20.0);
const BADGE_RADIUS: f32 = 12.0;
const BADGE_ICON: f32 = 14.0;
const BADGE_ALPHA: f32 = 0.7;

const MICROPHONE: Icon = Icon(&["M9 5a3 3 0 0 1 6 0v6a3 3 0 0 1-6 0z", "M5 11a7 7 0 0 0 14 0M12 18v4"]);
const MICROPHONE_OFF: Icon = Icon(&[
    "M2 2l20 20",
    "M9 4.5A3 3 0 0 1 15 5v5",
    "M15 13.5V14a3 3 0 0 1-5.1 2.1",
    "M5 11a7 7 0 0 0 11.4 5.4",
    "M19 11a7 7 0 0 1-.6 2.8",
    "M12 18v4",
]);
const SPEAKER: Icon = Icon(&["M11 5L6 9H3v6h3l5 4z", "M15.5 8.5a5 5 0 0 1 0 7", "M18.5 5.5a9 9 0 0 1 0 13"]);
const BELL: Icon = Icon(&["M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3c0 0 3-2 3-9", "M10.3 21a1.94 1.94 0 0 0 3.4 0"]);
const CLOUD_OFF: Icon = Icon(&["M2 2l20 20", "M7 7.5A5 5 0 0 0 7 18h10", "M20.5 16A4 4 0 0 0 17 10h-1.3A7 7 0 0 0 10.2 5.2"]);
const DOTS: Icon = Icon(&["dot 5 12 2.6", "dot 12 12 2.6", "dot 19 12 2.6"]);
const CLOCK: Icon = Icon(&["circle 12 12 9", "M12 7v5l3 2"]);
const POWER: Icon = Icon(&["M12 2v10", "M18.4 6.6a9 9 0 1 1-12.8 0"]);

struct Eyes {
    scale: f32,
    band: f32,
    gy: f32,
    squint: f32,
    asymmetry: f32,
    tilt: f32,
    dim: f32,
    grey: bool,
    closed: bool,
    glow: [u8; 3],
    glow_alpha: f32,
    halo: Option<(f32, f32)>,
}

impl Eyes {
    const REST: Eyes = Eyes {
        scale: 1.0,
        band: BAND_REST,
        gy: 0.0,
        squint: 1.0,
        asymmetry: 0.0,
        tilt: 0.0,
        dim: 1.0,
        grey: false,
        closed: false,
        glow: CYAN,
        glow_alpha: 0.7,
        halo: None,
    };

    fn of(pose: Pose) -> Eyes {
        let rest = Eyes::REST;
        match pose {
            Pose::Wake => rest,
            Pose::Listening => Eyes { scale: 1.06, band: BAND_LISTENING, halo: Some((0.25, 0.6)), ..rest },
            Pose::Thinking => Eyes { gy: -21.0, squint: 0.74, asymmetry: 0.06, glow: BLUE, ..rest },
            Pose::Speaking | Pose::Announcement => {
                Eyes { band: BAND_SPEAKING, glow: VIOLET, glow_alpha: 0.75, halo: Some((0.15, 1.0)), ..rest }
            }
            Pose::Timer => Eyes { glow: VIOLET, halo: Some((0.2, 1.0)), ..rest },
            Pose::Error => Eyes { squint: 0.36, tilt: 15.0, gy: 9.0, grey: true, glow: GREY, glow_alpha: 0.5, ..rest },
            Pose::Unreachable => Eyes { squint: 0.5, dim: 0.6, grey: true, glow: GREY, glow_alpha: 0.4, ..rest },
            Pose::MicrophoneOff | Pose::VoiceOff => Eyes { closed: true, grey: true, glow: GREY, glow_alpha: 0.0, ..rest },
            Pose::Busy => Eyes { squint: 0.76, grey: true, glow: GREY, glow_alpha: 0.5, ..rest },
        }
    }

    fn height(&self, side: f32) -> f32 {
        if self.closed {
            return LINE_HEIGHT_PX;
        }
        (EYE_HEIGHT * self.scale * (self.squint - side * self.asymmetry)).max(LINE_HEIGHT_PX)
    }
}

pub fn background() -> &'static Pixmap {
    static PICTURE: OnceLock<Pixmap> = OnceLock::new();
    PICTURE.get_or_init(|| {
        let quiet = |glow: &Glow| Glow { alpha: 0.0, ..*glow };
        Background { base: BACKGROUND.base, glows: BACKGROUND.glows.each_ref().map(quiet) }.render()
    })
}

pub fn draw(canvas: &mut Canvas, view: &View) {
    canvas.cover(background());
    let overlay = view.overlay;
    if let Some(look) = &overlay.look {
        eyes(canvas, &Eyes::of(look.pose));
        label(canvas, look, view.strings);
    }
    if overlay.badge.is_some() {
        badge(canvas, false);
    }
}

pub fn badge_over_clock(canvas: &mut Canvas, overlay: &Overlay, night: bool) {
    if overlay.badge.is_some() {
        badge(canvas, night);
    }
}

fn mix(color: [u8; 3], alpha: f32) -> Color {
    let channel = |value: u8| f32::from(value) / 255.0;
    Color::from_rgba(channel(color[0]), channel(color[1]), channel(color[2]), alpha.clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}

fn eyes(canvas: &mut Canvas, eyes: &Eyes) {
    if let Some((intensity, outer_gain)) = eyes.halo {
        halo(&mut canvas.pixmap, eyes.glow, intensity, outer_gain);
    }
    let colors = if eyes.grey { EYE_COLORS_GREY } else { EYE_COLORS };
    let width = EYE_WIDTH * eyes.scale;
    for side in [-1.0_f32, 1.0] {
        let height = eyes.height(side);
        let centre = (CENTRE.0 + side * EYE_SPACING * eyes.scale, CENTRE.1 + eyes.gy);
        let angle = side * eyes.tilt;
        let glow_alpha = eyes.glow_alpha * eyes.dim;
        if glow_alpha > GLOW_VISIBLE {
            if let Some(sprite) = glow_sprite(height, eyes.glow, glow_alpha) {
                add_sprite(&mut canvas.pixmap, &sprite, centre, angle);
            }
        }
        body(&mut canvas.pixmap, centre, angle, (width, height), colors, eyes.band, eyes.dim);
    }
}

fn placed(centre: (f32, f32), angle: f32) -> Transform {
    Transform::from_translate(centre.0, centre.1).pre_rotate(angle)
}

fn body(pixmap: &mut Pixmap, centre: (f32, f32), angle: f32, size: (f32, f32), colors: [[u8; 3]; 3], band: f32, opacity: f32) {
    let (width, height) = size;
    let Some(path) = rounded_rect_path(-width / 2.0, -height / 2.0, width, height, width.min(height) / 2.0) else {
        return;
    };
    let stops = vec![
        GradientStop::new(0.0, mix(colors[0], opacity)),
        GradientStop::new(band, mix(colors[1], opacity)),
        GradientStop::new(1.0, mix(colors[2], opacity)),
    ];
    let shader = LinearGradient::new(
        Point::from_xy(0.0, -height / 2.0),
        Point::from_xy(0.0, height / 2.0),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    );
    let Some(shader) = shader else {
        return;
    };
    let paint = Paint { shader, anti_alias: true, ..Paint::default() };
    pixmap.fill_path(&path, &paint, FillRule::Winding, placed(centre, angle), None);
}

fn halo(pixmap: &mut Pixmap, color: [u8; 3], intensity: f32, outer_gain: f32) {
    let tint = |alpha: f32| mix(color, alpha);
    let rings = [
        (HALO_CORE_RADIUS, vec![(0.0, HALO_CORE_ALPHA * intensity), (0.5, HALO_CORE_MIDDLE_ALPHA * intensity), (1.0, 0.0)]),
        (
            HALO_OUTER_RADIUS,
            vec![
                (0.0, HALO_OUTER_ALPHA * intensity * outer_gain),
                (HALO_OUTER_START / HALO_OUTER_RADIUS, HALO_OUTER_ALPHA * intensity * outer_gain),
                (1.0, 0.0),
            ],
        ),
    ];
    for (radius, stops) in rings {
        let stops = stops.into_iter().map(|(at, alpha)| GradientStop::new(at, tint(alpha))).collect();
        let centre = Point::from_xy(CENTRE.0, CENTRE.1);
        let Some(shader) = RadialGradient::new(centre, centre, radius, stops, SpreadMode::Pad, Transform::identity()) else {
            continue;
        };
        let paint = Paint { shader, blend_mode: BlendMode::Plus, ..Paint::default() };
        if let Some(area) = Rect::from_xywh(CENTRE.0 - radius, CENTRE.1 - radius, radius * 2.0, radius * 2.0) {
            pixmap.fill_rect(area, &paint, Transform::identity(), None);
        }
    }
}

fn add_sprite(pixmap: &mut Pixmap, sprite: &Pixmap, centre: (f32, f32), angle: f32) {
    let paint = PixmapPaint { opacity: 1.0, blend_mode: BlendMode::Plus, quality: FilterQuality::Bilinear };
    let transform = placed(centre, angle).pre_translate(-(sprite.width() as f32) / 2.0, -(sprite.height() as f32) / 2.0);
    pixmap.draw_pixmap(0, 0, sprite.as_ref(), &paint, transform, None);
}

struct Blurs {
    columns: usize,
    rows: usize,
    wide: Vec<f32>,
    narrow: Vec<f32>,
}

fn blurs(height: f32) -> Option<Arc<Blurs>> {
    static CACHE: OnceLock<Mutex<HashMap<u32, Arc<Blurs>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(found) = cache.lock().ok()?.get(&height.to_bits()) {
        return Some(Arc::clone(found));
    }
    let made = Arc::new(blur_capsule(EYE_WIDTH, height)?);
    Some(Arc::clone(cache.lock().ok()?.entry(height.to_bits()).or_insert(made)))
}

fn blur_capsule(width: f32, height: f32) -> Option<Blurs> {
    let columns = (width + GLOW_PADDING).ceil() as u32;
    let rows = (height + GLOW_PADDING).ceil() as u32;
    let mut shape = Pixmap::new(columns, rows)?;
    let left = (columns as f32 - width) / 2.0;
    let top = (rows as f32 - height) / 2.0;
    let path = rounded_rect_path(left, top, width, height, width.min(height) / 2.0)?;
    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;
    shape.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
    let coverage: Vec<f32> = shape.pixels().iter().map(|pixel| f32::from(pixel.alpha()) / 255.0).collect();
    let (columns, rows) = (columns as usize, rows as usize);
    let wide = blurred(&coverage, columns, rows, GLOW_WIDE_SIGMA);
    let narrow = blurred(&coverage, columns, rows, GLOW_NARROW_SIGMA);
    Some(Blurs { columns, rows, wide, narrow })
}

fn glow_sprite(height: f32, color: [u8; 3], alpha: f32) -> Option<Pixmap> {
    let blurs = blurs(height)?;
    let mut sprite = Pixmap::new(blurs.columns as u32, blurs.rows as u32)?;
    for ((pixel, wide), narrow) in sprite.pixels_mut().iter_mut().zip(&blurs.wide).zip(&blurs.narrow) {
        let near = narrow * alpha * GLOW_NARROW_SHARE;
        let covered = near + wide * alpha * (1.0 - near);
        let scaled = |channel: u8| (f32::from(channel) * covered).round() as u8;
        let level = (covered * 255.0).round() as u8;
        let channel = |value: u8| scaled(value).min(level);
        *pixel = PremultipliedColorU8::from_rgba(channel(color[0]), channel(color[1]), channel(color[2]), level)?;
    }
    Some(sprite)
}

#[cfg(target_os = "linux")]
pub fn prepare() {
    background();
    for pose in POSES {
        let eyes = Eyes::of(pose);
        if eyes.glow_alpha * eyes.dim > GLOW_VISIBLE {
            for side in [-1.0_f32, 1.0] {
                blurs(eyes.height(side));
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    static BLURS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn kernel(sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as i32;
    let weights: Vec<f32> = (-radius..=radius).map(|offset| (-(offset * offset) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / total).collect()
}

fn blurred(values: &[f32], columns: usize, rows: usize, sigma: f32) -> Vec<f32> {
    #[cfg(test)]
    BLURS.with(|count| count.set(count.get() + 1));
    let weights = kernel(sigma);
    let radius = (weights.len() / 2) as isize;
    let mut across = vec![0.0; values.len()];
    for row in 0..rows {
        for column in 0..columns {
            let mut sum = 0.0;
            for (index, weight) in weights.iter().enumerate() {
                let at = column as isize + index as isize - radius;
                if (0..columns as isize).contains(&at) {
                    sum += values[row * columns + at as usize] * weight;
                }
            }
            across[row * columns + column] = sum;
        }
    }
    let mut result = vec![0.0; values.len()];
    for row in 0..rows {
        for column in 0..columns {
            let mut sum = 0.0;
            for (index, weight) in weights.iter().enumerate() {
                let at = row as isize + index as isize - radius;
                if (0..rows as isize).contains(&at) {
                    sum += across[at as usize * columns + column] * weight;
                }
            }
            result[row * columns + column] = sum;
        }
    }
    result
}

fn label(canvas: &mut Canvas, look: &Look, strings: &'static Strings) {
    if let Some(chip) = look.chip {
        draw_chip(canvas, chip, strings);
    } else if let Some(words) = &look.words {
        draw_words(canvas, words, strings);
    }
}

fn chip_content(chip: Chip, strings: &'static Strings) -> (&'static Icon, u32, &'static str) {
    match chip {
        Chip::Listening => (&MICROPHONE, ACCENT, strings.voice_listening),
        Chip::ListeningAgain => (&MICROPHONE, ACCENT, strings.voice_listening_again),
        Chip::Thinking => (&DOTS, TEXT_2, strings.voice_thinking),
        Chip::ThinkingLong => (&DOTS, TEXT_2, strings.voice_thinking_long),
        Chip::Announcement => (&SPEAKER, TEXT_2, strings.voice_announcement),
        Chip::Timer => (&BELL, TEXT_2, strings.voice_timer),
        Chip::NoSpeech => (&ALERT, WARNING, strings.voice_no_speech),
        Chip::NotUnderstood => (&ALERT, WARNING, strings.voice_not_understood),
        Chip::Failed => (&ALERT, WARNING, strings.voice_failed),
        Chip::Unreachable => (&CLOUD_OFF, TEXT_2, strings.voice_unreachable),
        Chip::MicrophoneOff => (&MICROPHONE_OFF, TEXT_2, strings.voice_microphone_off),
        Chip::MicrophoneFailed => (&MICROPHONE_OFF, TEXT_2, strings.voice_microphone_failed),
        Chip::VoiceOff => (&POWER, TEXT_2, strings.voice_off),
        Chip::Busy => (&CLOCK, TEXT_2, strings.voice_busy),
    }
}

fn draw_chip(canvas: &mut Canvas, chip: Chip, strings: &'static Strings) {
    let (icon, icon_color, text) = chip_content(chip, strings);
    let lines: Vec<&str> = text.split('\n').collect();
    let style = Style::new(Weight::Medium, CHIP_TEXT.0, CHIP_TEXT.1).align(Align::Centre);
    let widest = lines.iter().map(|line| canvas.measure(&plain(line), &style)).fold(0.0, f32::max);
    let room = CHIP_MAX_WIDTH - CHIP_PADDING_LEFT - CHIP_ICON - CHIP_GAP - CHIP_PADDING_RIGHT;
    let text_width = widest.ceil().min(room);
    let width = CHIP_PADDING_LEFT + CHIP_ICON + CHIP_GAP + text_width + CHIP_PADDING_RIGHT;
    let height = if lines.len() > 1 { CHIP_HEIGHT_TWO_LINES } else { CHIP_HEIGHT };
    let left = (WIDTH - width) / 2.0;
    let card = rgba(ELEVATED, CARD_ALPHA);
    let line = Color::from_rgba8(CARD_LINE[0], CARD_LINE[1], CARD_LINE[2], CARD_LINE[3]);
    canvas.rounded_rect(left, CHIP_TOP, width, height, CHIP_RADIUS, card, Some(line));
    let icon_left = left + CHIP_PADDING_LEFT;
    canvas.icon(icon, icon_left, CHIP_TOP + (height - CHIP_ICON) / 2.0, CHIP_ICON, rgb(icon_color), 2.0);
    let text_left = icon_left + CHIP_ICON + CHIP_GAP;
    let top = CHIP_TOP + (height - lines.len() as f32 * CHIP_TEXT.1) / 2.0;
    for (index, line) in lines.iter().enumerate() {
        let frame = Frame::new(text_left, top + index as f32 * CHIP_TEXT.1, text_width, 1);
        canvas.text(&plain(line), style, frame, (rgb(TEXT), rgb(TEXT)));
    }
}

fn words_style() -> Style {
    Style::new(Weight::Regular, WORDS_STYLE.0, WORDS_STYLE.1).align(Align::Centre)
}

fn fits(fonts: &Fonts, template: &str, text: &str) -> bool {
    let layout = fonts.layout(&spans(template, &[("words", text)]), &words_style(), WORDS_WIDTH, WORDS_LINES);
    !layout.clipped
}

pub fn fitted_words(fonts: &Fonts, template: &str, text: &str) -> String {
    cut_to_fit(text, |candidate| fits(fonts, template, candidate))
}

fn cut_to_fit(text: &str, fits: impl Fn(&str) -> bool) -> String {
    let text = text.trim();
    if fits(text) {
        return text.to_string();
    }
    let rest = text.strip_prefix(ELLIPSIS).unwrap_or(text).trim_start();
    let candidate = |start: usize| format!("{ELLIPSIS}{}", rest[start..].trim_start());
    let word_starts: Vec<usize> = rest
        .char_indices()
        .filter(|(_, character)| character.is_whitespace())
        .map(|(index, character)| index + character.len_utf8())
        .collect();
    let character_starts: Vec<usize> = rest.char_indices().map(|(index, _)| index).collect();
    for starts in [word_starts, character_starts] {
        let first = starts.partition_point(|start| !fits(&candidate(*start)));
        if let Some(start) = starts.get(first) {
            return candidate(*start);
        }
    }
    ELLIPSIS.to_string()
}

fn draw_words(canvas: &mut Canvas, words: &str, strings: &'static Strings) {
    let shown = fitted_words(canvas.fonts, strings.voice_words, words);
    let content = spans(strings.voice_words, &[("words", &shown)]);
    let style = words_style();
    let lines = canvas.fonts.layout(&content, &style, WORDS_WIDTH, WORDS_LINES).lines.len();
    let top = if lines > 1 { WORDS_TOP_TWO_LINES } else { WORDS_TOP_ONE_LINE };
    let frame = Frame::new((WIDTH - WORDS_WIDTH) / 2.0, top, WORDS_WIDTH, WORDS_LINES);
    canvas.text(&content, style, frame, (rgb(TEXT_2), rgb(TEXT_2)));
}

fn badge(canvas: &mut Canvas, night: bool) {
    let (fill, icon) = if night {
        (rgb(NIGHT_CONTROL), Color::from_rgba8(NIGHT_BADGE_ICON[0], NIGHT_BADGE_ICON[1], NIGHT_BADGE_ICON[2], 255))
    } else {
        (rgba(SURFACE, BADGE_ALPHA), rgb(ACCENT))
    };
    canvas.circle(BADGE_CENTRE.0, BADGE_CENTRE.1, BADGE_RADIUS, Some(fill), None);
    canvas.icon(&MICROPHONE, BADGE_CENTRE.0 - BADGE_ICON / 2.0, BADGE_CENTRE.1 - BADGE_ICON / 2.0, BADGE_ICON, icon, 2.0);
}

const WORDS_ENGLISH: (&str, &str) = (
    "Turn on the living room light",
    "Please turn on the living room light, set it to warm white at forty percent and then remind me to call my sister tomorrow morning",
);
const WORDS_CZECH: (&str, &str) = (
    "Rozsviť světlo v obýváku",
    "Prosím rozsviť světlo v obýváku, nastav ho na teplou bílou na čtyřicet procent a pak mi zítra ráno připomeň, že mám zavolat sestře",
);

fn pose_look(pose: Pose, chip: Option<Chip>, words: Option<&str>) -> Overlay {
    Overlay { look: Some(Look { pose, chip, words: words.map(str::to_string) }), badge: None, listening_run: None }
}

pub fn fixtures(code: &str) -> Vec<(&'static str, Kind, Overlay, Option<LocalTime>)> {
    let (short, long) = if code == "cs" { WORDS_CZECH } else { WORDS_ENGLISH };
    let (weekday, month) = if code == "cs" { (3, 10) } else { (2, 8) };
    let longest_date = |hour, minute| Some(LocalTime { hour, minute, weekday, day: 30, month });
    let badge = Some(Badge { id: None });
    let speaking = || pose_look(Pose::Speaking, None, None);
    let listening_run = |overlay: Overlay| Overlay { listening_run: Some(1), ..overlay };
    let rows = vec![
        ("voice-wake", listening_run(pose_look(Pose::Wake, Some(Chip::Listening), None))),
        ("voice-listening", listening_run(pose_look(Pose::Listening, Some(Chip::Listening), None))),
        ("voice-listening-again", listening_run(pose_look(Pose::Listening, Some(Chip::ListeningAgain), None))),
        ("voice-thinking", pose_look(Pose::Thinking, None, None)),
        ("voice-thinking-chip", pose_look(Pose::Thinking, Some(Chip::Thinking), None)),
        ("voice-thinking-long-chip", pose_look(Pose::Thinking, Some(Chip::ThinkingLong), None)),
        ("voice-thinking-words", pose_look(Pose::Thinking, None, Some(short))),
        ("voice-thinking-words-long", pose_look(Pose::Thinking, None, Some(long))),
        ("voice-speaking", speaking()),
        ("voice-speaking-words", pose_look(Pose::Speaking, None, Some(short))),
        ("voice-announcement", pose_look(Pose::Announcement, Some(Chip::Announcement), None)),
        ("voice-timer", pose_look(Pose::Timer, Some(Chip::Timer), None)),
        ("voice-no-speech", pose_look(Pose::Error, Some(Chip::NoSpeech), None)),
        ("voice-not-understood", pose_look(Pose::Error, Some(Chip::NotUnderstood), None)),
        ("voice-failed", pose_look(Pose::Error, Some(Chip::Failed), None)),
        ("voice-unreachable", pose_look(Pose::Unreachable, Some(Chip::Unreachable), None)),
        ("voice-microphone-off", pose_look(Pose::MicrophoneOff, Some(Chip::MicrophoneOff), None)),
        ("voice-microphone-failed", pose_look(Pose::MicrophoneOff, Some(Chip::MicrophoneFailed), None)),
        ("voice-off", pose_look(Pose::VoiceOff, Some(Chip::VoiceOff), None)),
        ("voice-busy", pose_look(Pose::Busy, Some(Chip::Busy), None)),
        ("voice-speaking-badge", Overlay { badge, ..speaking() }),
    ];
    let voice = rows.into_iter().map(|(name, overlay)| (name, Kind::Voice, overlay, None));
    let clock = Overlay { look: None, badge, listening_run: None };
    let over_clock = [
        ("screensaver-badge", Kind::Clock { night: false }, clock.clone(), longest_date(10, 16)),
        ("screensaver-badge-night", Kind::Clock { night: true }, clock, longest_date(0, 8)),
    ];
    voice.chain(over_clock).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::SIZE;

    fn lit(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 3] {
        let pixel = pixmap.pixel(x, y).expect("inside the pixmap");
        [pixel.red(), pixel.green(), pixel.blue()]
    }

    fn rendered(pose: Pose) -> Pixmap {
        let fonts = Fonts::empty();
        let mut canvas = Canvas::new(&fonts, rgb(SURFACE));
        canvas.cover(background());
        eyes(&mut canvas, &Eyes::of(pose));
        canvas.pixmap
    }

    #[test]
    fn a_second_draw_of_a_pose_blurs_nothing() {
        for pose in POSES {
            let _ = rendered(pose);
            let before = BLURS.with(std::cell::Cell::get);
            let _ = rendered(pose);
            assert_eq!(BLURS.with(std::cell::Cell::get), before, "{pose:?}");
        }
    }

    #[test]
    fn a_cached_glow_is_as_bright_as_a_fresh_one() {
        let first = glow_sprite(108.0, CYAN, 0.7).expect("a sprite");
        let again = glow_sprite(108.0, CYAN, 0.7).expect("a sprite");
        assert_eq!(first.data(), again.data());
        let dimmer = glow_sprite(108.0, CYAN, 0.35).expect("a sprite");
        let level = |sprite: &Pixmap| sprite.pixel(sprite.width() / 2, sprite.height() / 2).expect("inside").alpha();
        assert!(level(&dimmer) < level(&first));
    }

    #[test]
    fn the_background_has_no_glow() {
        let picture = background();
        assert_eq!((picture.width(), picture.height()), (SIZE, SIZE));
        let corner = lit(picture, 0, SIZE - 1);
        let middle = lit(picture, SIZE / 2, SIZE / 2);
        assert!(corner[2] < 60 && middle[2] < 60, "{corner:?} {middle:?}");
    }

    #[test]
    fn a_blur_keeps_the_total_and_spreads_it() {
        let mut values = vec![0.0; 101 * 101];
        values[50 * 101 + 50] = 1.0;
        let result = blurred(&values, 101, 101, 7.0);
        let total: f32 = result.iter().sum();
        assert!((total - 1.0).abs() < 0.01, "{total}");
        assert!(result[50 * 101 + 50] < 0.01 && result[50 * 101 + 50] > result[50 * 101 + 60]);
    }

    #[test]
    fn the_eyes_stand_at_the_prototype_positions() {
        let wake = rendered(Pose::Wake);
        assert_ne!(lit(&wake, 180, 210), lit(background(), 180, 210));
        assert_ne!(lit(&wake, 300, 210), lit(background(), 300, 210));
        assert_eq!(lit(&wake, 240, 60), lit(background(), 240, 60));
        let listening = rendered(Pose::Listening);
        assert_ne!(lit(&listening, 304, 210), lit(background(), 304, 210));
    }

    #[test]
    fn words_are_cut_at_whitespace_of_any_width() {
        for space in [' ', '\u{a0}', '\u{2009}', '\u{202f}', '\u{3000}'] {
            let text = ["žluťoučký", "kůň", "úpěl", "ďábelské", "ódy"].join(&space.to_string());
            let cut = cut_to_fit(&text, |candidate| candidate.chars().count() <= 14);
            assert_eq!(cut, format!("{ELLIPSIS}ďábelské{space}ódy"), "{space:?}");
        }
        assert_eq!(cut_to_fit("žluťoučkýkůň", |candidate| candidate.chars().count() <= 5), format!("{ELLIPSIS}ýkůň"));
    }

    #[test]
    fn a_closed_eye_is_a_nine_pixel_line() {
        let off = rendered(Pose::MicrophoneOff);
        let body = |y: u32| lit(&off, 180, y) != lit(background(), 180, y);
        assert!(body(210) && body(207));
        assert!(!body(190) && !body(230));
    }

    #[test]
    fn the_error_eyes_droop_to_the_outside() {
        let error = rendered(Pose::Error);
        let ink = |x: u32, y: u32| lit(&error, x, y)[0] > 150;
        assert!(ink(160, 232) && !ink(160, 188));
        assert!(ink(320, 232) && !ink(320, 188));
    }
}
