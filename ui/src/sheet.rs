use std::collections::VecDeque;
use std::io::Write;
use std::os::fd::{AsFd, AsRawFd};
use std::time::Duration;

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_subcompositor, wl_subsurface,
    wl_surface, wl_touch,
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::presentation_time::client::{wp_presentation, wp_presentation_feedback};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

use crate::sheetmath::{self, Frame, Note, Recognizer, Rect, SLIDERS, STRIP, WIDTH};
use crate::touch::Contact;
use crate::wayland::{now_ns, shared_memory, Memory};

const HEIGHT: i32 = WIDTH;
const BUFFER_ROWS: i32 = HEIGHT + 1;
const STRIDE: i32 = WIDTH * 4;
const BUFFER_BYTES: usize = (STRIDE * BUFFER_ROWS) as usize;
const BUFFERS: usize = 2;
const SOLID_BYTES: usize = 4;
const FRAME_TIMEOUT_NS: u64 = 100_000_000;
const POLL_BUSY: Duration = Duration::from_millis(2);
const POLL_HELD: Duration = Duration::from_millis(20);
const POLL_IDLE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq)]
pub enum Placement {
    Strip,
    Full,
}

pub enum Drive {
    Touch { seconds: u64 },
    Script { cycles: u32 },
}

enum Ev {
    Frame(u64),
    Presented { serial: u64, at: u64, sequence: u64 },
    Discarded(u64),
    Released(usize),
    Configured(i32, i32),
    Touch(Contact),
    Closed,
}

#[derive(Default)]
struct State {
    events: Vec<Ev>,
    busy: [bool; BUFFERS],
    touch: Option<wl_touch::WlTouch>,
}

struct Plain;

struct Layer {
    surface: wl_surface::WlSurface,
    viewport: wp_viewport::WpViewport,
    subsurface: wl_subsurface::WlSubsurface,
}

struct Client {
    queue: EventQueue<State>,
    handle: QueueHandle<State>,
    state: State,
    compositor: wl_compositor::WlCompositor,
    presentation: Option<wp_presentation::WpPresentation>,
    parent: wl_surface::WlSurface,
    parent_viewport: wp_viewport::WpViewport,
    scrim: Layer,
    sheet: Layer,
    sheet_buffers: Vec<wl_buffer::WlBuffer>,
    sheet_memory: Memory,
    drawn: [[i32; 2]; BUFFERS],
    current: Option<usize>,
    committed_sliders: [i32; 2],
    scrim_buffers: Vec<wl_buffer::WlBuffer>,
    _scrim_memory: Memory,
    scrim_level: Option<usize>,
    clear: wl_buffer::WlBuffer,
    _clear_memory: Memory,
    placement: Placement,
    serial: u64,
    frame_pending: bool,
    pending_since: u64,
    committed: Option<Frame>,
    cage_pid: Option<u32>,
}

fn log(line: std::fmt::Arguments) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{} {line}", now_ns());
}

fn drop_to(uid: u32) -> Result<(), String> {
    let failed = unsafe { libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(uid) != 0 || libc::setuid(uid) != 0 };
    if failed {
        return Err(format!("drop to {uid}: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

fn cage_cpu_ns(pid: u32) -> u64 {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return 0;
    };
    tasks
        .flatten()
        .filter_map(|task| std::fs::read_to_string(task.path().join("schedstat")).ok())
        .filter_map(|text| text.split_whitespace().next().and_then(|run| run.parse::<u64>().ok()))
        .sum()
}

fn pixel(buffer: &mut [u8], x: i32, y: i32, color: [u8; 3]) {
    let at = (y * STRIDE + x * 4) as usize;
    buffer[at..at + 4].copy_from_slice(&[color[2], color[1], color[0], 0xff]);
}

fn paint_slider(buffer: &mut [u8], slider: usize, value: i32, clip: Rect) {
    let track = SLIDERS[slider];
    let knob = sheetmath::knob(slider, value);
    let top = clip.y.max(track.y);
    let bottom = (clip.y + clip.height).min(track.y + track.height);
    let left = clip.x.max(track.x);
    let right = (clip.x + clip.width).min(track.x + track.width);
    for y in top..bottom {
        for x in left..right {
            let inside_knob = x >= knob.x && x < knob.x + knob.width;
            let color = if inside_knob {
                [0xf2, 0xf2, 0xf2]
            } else if x < knob.x {
                [0x3d, 0x8b, 0xfd]
            } else {
                [0x3a, 0x46, 0x55]
            };
            pixel(buffer, x, y, color);
        }
    }
}

fn paint_sheet(buffer: &mut [u8], sliders: [i32; 2]) {
    for y in 0..HEIGHT {
        let shade = 0x18 + (y * 24 / HEIGHT) as u8;
        for x in 0..WIDTH {
            let stripe = if (x / 20 + y / 20) % 2 == 0 { 0 } else { 4 };
            pixel(buffer, x, y, [shade + stripe, shade + 8 + stripe, shade + 16 + stripe]);
        }
    }
    for y in HEIGHT - 70..HEIGHT - 20 {
        for x in 120..360 {
            pixel(buffer, x, y, [0x55, 0x2b, 0x2b]);
        }
    }
    for slider in 0..2 {
        paint_slider(buffer, slider, sliders[slider], SLIDERS[slider]);
    }
    buffer[(HEIGHT * STRIDE) as usize..].fill(0);
}

fn slider_clip(committed: [i32; 2], drawn: [i32; 2], next: [i32; 2], with_drawn: bool) -> Vec<(usize, Rect)> {
    (0..2)
        .filter(|&slider| next[slider] != committed[slider] || (with_drawn && next[slider] != drawn[slider]))
        .map(|slider| {
            let mut rect = sheetmath::knob(slider, committed[slider]).union(sheetmath::knob(slider, next[slider]));
            if with_drawn {
                rect = rect.union(sheetmath::knob(slider, drawn[slider]));
            }
            (slider, rect)
        })
        .collect()
}

impl Client {
    fn connect(placement: Placement) -> Result<Client, String> {
        let connection = Connection::connect_to_env().map_err(|error| format!("wayland: {error}"))?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(|error| format!("wayland registry: {error}"))?;
        let handle = queue.handle();
        let names: Vec<String> = globals.contents().clone_list().into_iter().map(|global| global.interface).collect();
        log(format_args!("globals {}", names.join(",")));
        let compositor: wl_compositor::WlCompositor =
            globals.bind(&handle, 4..=6, ()).map_err(|error| format!("wl_compositor: {error}"))?;
        let subcompositor: wl_subcompositor::WlSubcompositor =
            globals.bind(&handle, 1..=1, ()).map_err(|error| format!("wl_subcompositor: {error}"))?;
        let shm: wl_shm::WlShm = globals.bind(&handle, 1..=1, ()).map_err(|error| format!("wl_shm: {error}"))?;
        let wm_base: xdg_wm_base::XdgWmBase = globals.bind(&handle, 1..=5, ()).map_err(|error| format!("xdg_wm_base: {error}"))?;
        let viewporter: wp_viewporter::WpViewporter =
            globals.bind(&handle, 1..=1, ()).map_err(|error| format!("wp_viewporter: {error}"))?;
        let presentation: Option<wp_presentation::WpPresentation> = globals.bind(&handle, 1..=1, ()).ok();
        let _seat: Option<wl_seat::WlSeat> = globals.bind(&handle, 1..=7, ()).ok();

        let (fd, sheet_memory) = shared_memory(BUFFER_BYTES * BUFFERS)?;
        let pool = shm.create_pool(fd.as_fd(), (BUFFER_BYTES * BUFFERS) as i32, &handle, ());
        let sheet_buffers = (0..BUFFERS)
            .map(|index| {
                pool.create_buffer((index * BUFFER_BYTES) as i32, WIDTH, BUFFER_ROWS, STRIDE, wl_shm::Format::Argb8888, &handle, index)
            })
            .collect();
        pool.destroy();

        let (fd, mut scrim_memory) = shared_memory(SOLID_BYTES * sheetmath::SCRIM_LEVELS)?;
        for (level, bytes) in scrim_memory.bytes().as_chunks_mut::<SOLID_BYTES>().0.iter_mut().enumerate() {
            bytes.copy_from_slice(&[0, 0, 0, sheetmath::scrim_alpha(level)]);
        }
        let pool = shm.create_pool(fd.as_fd(), (SOLID_BYTES * sheetmath::SCRIM_LEVELS) as i32, &handle, ());
        let scrim_buffers = (0..sheetmath::SCRIM_LEVELS)
            .map(|level| {
                pool.create_buffer((level * SOLID_BYTES) as i32, 1, 1, SOLID_BYTES as i32, wl_shm::Format::Argb8888, &handle, Plain)
            })
            .collect();
        pool.destroy();

        let (fd, mut clear_memory) = shared_memory(SOLID_BYTES)?;
        clear_memory.bytes().fill(0);
        let pool = shm.create_pool(fd.as_fd(), SOLID_BYTES as i32, &handle, ());
        let clear = pool.create_buffer(0, 1, 1, SOLID_BYTES as i32, wl_shm::Format::Argb8888, &handle, Plain);
        pool.destroy();

        let parent = compositor.create_surface(&handle, ());
        let xdg = wm_base.get_xdg_surface(&parent, &handle, ());
        let toplevel = xdg.get_toplevel(&handle, ());
        toplevel.set_app_id("wallview-ui".into());
        parent.commit();
        let mut state = State::default();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !state.events.iter().any(|event| matches!(event, Ev::Configured(..))) {
            if std::time::Instant::now() > deadline {
                return Err("no configure within 2 s".into());
            }
            queue.roundtrip(&mut state).map_err(|error| format!("wayland: {error}"))?;
        }
        let parent_viewport = viewporter.get_viewport(&parent, &handle, ());

        let layer = || {
            let surface = compositor.create_surface(&handle, ());
            let viewport = viewporter.get_viewport(&surface, &handle, ());
            let subsurface = subcompositor.get_subsurface(&surface, &parent, &handle, ());
            let none = compositor.create_region(&handle, ());
            surface.set_input_region(Some(&none));
            none.destroy();
            Layer { surface, viewport, subsurface }
        };
        let scrim = layer();
        let sheet = layer();
        sheet.subsurface.place_above(&scrim.surface);

        let mut client = Client {
            queue,
            handle,
            state,
            compositor,
            presentation,
            parent,
            parent_viewport,
            scrim,
            sheet,
            sheet_buffers,
            sheet_memory,
            drawn: [[0; 2]; BUFFERS],
            current: None,
            committed_sliders: [0; 2],
            scrim_buffers,
            _scrim_memory: scrim_memory,
            scrim_level: None,
            clear,
            _clear_memory: clear_memory,
            placement,
            serial: 0,
            frame_pending: false,
            pending_since: 0,
            committed: None,
            cage_pid: std::env::var("SHEET_CAGE_PID").ok().and_then(|pid| pid.parse().ok()),
        };
        client.state.events.clear();
        let frame = Recognizer::default().frame();
        client.committed_sliders = frame.sliders;
        for index in 0..BUFFERS {
            paint_sheet(&mut client.sheet_memory.bytes()[index * BUFFER_BYTES..(index + 1) * BUFFER_BYTES], frame.sliders);
            client.drawn[index] = frame.sliders;
        }
        client.state.busy[0] = true;
        client.current = Some(0);
        client.parent.attach(Some(&client.clear), 0, 0);
        client.parent.damage_buffer(0, 0, 1, 1);
        client.sheet.surface.attach(Some(&client.sheet_buffers[0].clone()), 0, 0);
        client.sheet.surface.damage_buffer(0, 0, WIDTH, BUFFER_ROWS);
        client.commit_state(frame);
        Ok(client)
    }

    fn input_region(&self, frame: Frame) -> Rect {
        if self.placement == Placement::Full && !frame.full {
            Rect { x: 0, y: 0, width: WIDTH, height: STRIP }
        } else {
            Rect { x: 0, y: 0, width: WIDTH, height: HEIGHT }
        }
    }

    fn draw_sliders(&mut self, frame: Frame) -> Option<()> {
        let index = (0..BUFFERS).find(|&index| !self.state.busy[index] && Some(index) != self.current)?;
        let repaint = slider_clip(self.committed_sliders, self.drawn[index], frame.sliders, true);
        let damage = slider_clip(self.committed_sliders, self.drawn[index], frame.sliders, false);
        let bytes = self.sheet_memory.bytes();
        let buffer = &mut bytes[index * BUFFER_BYTES..(index + 1) * BUFFER_BYTES];
        for (slider, rect) in repaint {
            paint_slider(buffer, slider, frame.sliders[slider], rect);
        }
        self.drawn[index] = frame.sliders;
        self.state.busy[index] = true;
        self.current = Some(index);
        self.sheet.surface.attach(Some(&self.sheet_buffers[index]), 0, 0);
        for (_, rect) in damage {
            self.sheet.surface.damage_buffer(rect.x, rect.y, rect.width, rect.height);
        }
        self.committed_sliders = frame.sliders;
        Some(())
    }

    fn commit_state(&mut self, frame: Frame) {
        let crop = sheetmath::crop(frame.edge);
        self.sheet.viewport.set_source(0.0, crop.source_y as f64, WIDTH as f64, crop.height as f64);
        self.sheet.viewport.set_destination(WIDTH, crop.height);
        let opaque = self.compositor.create_region(&self.handle, ());
        if frame.edge >= 1 {
            opaque.add(0, 0, WIDTH, frame.edge);
        }
        self.sheet.surface.set_opaque_region(Some(&opaque));
        opaque.destroy();
        self.sheet.subsurface.set_position(0, 0);

        let level = sheetmath::scrim_level(frame.edge);
        match level {
            Some(level) => {
                if self.scrim_level != Some(level) {
                    self.scrim.surface.attach(Some(&self.scrim_buffers[level]), 0, 0);
                    self.scrim.surface.damage_buffer(0, 0, 1, 1);
                }
                self.scrim.viewport.set_destination(WIDTH, HEIGHT - frame.edge);
                self.scrim.subsurface.set_position(0, frame.edge);
            }
            None => {
                if self.scrim_level.is_some() {
                    self.scrim.surface.attach(None, 0, 0);
                }
            }
        }
        self.scrim_level = level;

        let (width, height) = if self.placement == Placement::Full || frame.full { (WIDTH, HEIGHT) } else { (WIDTH, STRIP) };
        self.parent_viewport.set_destination(width, height);
        let input = self.input_region(frame);
        let region = self.compositor.create_region(&self.handle, ());
        region.add(input.x, input.y, input.width, input.height);
        self.parent.set_input_region(Some(&region));
        region.destroy();

        self.serial += 1;
        self.sheet.surface.frame(&self.handle, self.serial);
        if let Some(presentation) = &self.presentation {
            presentation.feedback(&self.sheet.surface, &self.handle, self.serial);
        }
        self.scrim.surface.commit();
        self.sheet.surface.commit();
        self.parent.commit();
        self.frame_pending = true;
        self.pending_since = now_ns();
        self.committed = Some(frame);
        let attached = self.current.map_or(-1, |index| index as i32);
        log(format_args!(
            "commit {} {} {} {} {} {}",
            self.serial,
            frame.edge,
            frame.full as u8,
            attached,
            level.map_or(-1, |level| level as i32),
            self.cage_pid.map_or(0, cage_cpu_ns)
        ));
        let _ = self.queue.flush();
    }

    fn present(&mut self, frame: Frame) {
        if self.committed_sliders != frame.sliders && self.draw_sliders(frame).is_none() {
            return;
        }
        self.commit_state(frame);
    }

    fn wait(&mut self, timeout: Duration) -> Result<Vec<Ev>, String> {
        self.queue.flush().map_err(|error| format!("wayland: {error}"))?;
        let held = std::mem::take(&mut self.state.events);
        let timeout = if held.is_empty() { timeout } else { Duration::ZERO };
        if let Some(guard) = self.queue.prepare_read() {
            let mut fd = libc::pollfd { fd: guard.connection_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
            let milliseconds = timeout.as_micros().div_ceil(1000).min(i32::MAX as u128) as i32;
            if unsafe { libc::poll(&mut fd, 1, milliseconds) } > 0 {
                if fd.revents & (libc::POLLHUP | libc::POLLERR) != 0 && fd.revents & libc::POLLIN == 0 {
                    return Err("wayland: the compositor closed the connection".into());
                }
                guard.read().map_err(|error| format!("wayland: {error}"))?;
            }
        }
        self.queue.dispatch_pending(&mut self.state).map_err(|error| format!("wayland: {error}"))?;
        let mut events = held;
        events.append(&mut self.state.events);
        Ok(events)
    }
}

fn script(cycles: u32, start: u64) -> VecDeque<(u64, Contact)> {
    const STEP: u64 = 8_000_000;
    let mut events = VecDeque::new();
    let mut at = start;
    let mut id = 0;
    let mut push = |at: u64, contact: Contact| events.push_back((at, contact));
    for _ in 0..cycles {
        id += 1;
        push(at, Contact::Down { id, x: 240.0, y: 3.0 });
        let mut y: f64 = 3.0;
        while y < 479.0 {
            y = (y + 13.0).min(479.0);
            at += STEP;
            push(at, Contact::Motion { id, x: 240.0, y });
        }
        at += STEP;
        push(at, Contact::Up { id });
        at += 600_000_000;

        id += 1;
        push(at, Contact::Down { id, x: 100.0, y: 120.0 });
        let mut x: f64 = 100.0;
        while x < 400.0 {
            x += 6.0;
            at += STEP;
            push(at, Contact::Motion { id, x, y: 121.0 });
        }
        while x > 120.0 {
            x -= 6.0;
            at += STEP;
            push(at, Contact::Motion { id, x, y: 121.0 });
        }
        at += STEP;
        push(at, Contact::Up { id });
        at += 200_000_000;

        id += 1;
        push(at, Contact::Down { id, x: 240.0, y: 440.0 });
        let mut y: f64 = 440.0;
        while y > 300.0 {
            y -= 14.0;
            at += STEP;
            push(at, Contact::Motion { id, x: 240.0, y });
        }
        at += STEP;
        push(at, Contact::Up { id });
        at += 500_000_000;

        id += 1;
        push(at, Contact::Down { id, x: 240.0, y: 3.0 });
        let mut y: f64 = 3.0;
        while y < 110.0 {
            y += 5.0;
            at += 3 * STEP;
            push(at, Contact::Motion { id, x: 240.0, y });
        }
        at += 200_000_000;
        push(at, Contact::Up { id });
        at += 400_000_000;
    }
    events
}

pub fn run(uid: Option<u32>, placement: Placement, drive: Drive) -> Result<(), String> {
    if let Some(uid) = uid {
        drop_to(uid)?;
    }
    let mut client = Client::connect(placement)?;
    let mut recognizer = Recognizer::default();
    let begin = now_ns();
    let mut scripted = match &drive {
        Drive::Script { cycles } => script(*cycles, begin + 1_000_000_000),
        Drive::Touch { .. } => VecDeque::new(),
    };
    let end = match &drive {
        Drive::Touch { seconds } => begin + seconds * 1_000_000_000,
        Drive::Script { .. } => scripted.back().map_or(begin, |(at, _)| *at) + 1_500_000_000,
    };
    log(format_args!("ready {}", if matches!(drive, Drive::Script { .. }) { "script" } else { "touch" }));
    loop {
        let now = now_ns();
        if now >= end {
            break;
        }
        let mut next_due = POLL_IDLE;
        if let Some((at, _)) = scripted.front() {
            next_due = Duration::from_nanos(at.saturating_sub(now));
        }
        let timeout = if recognizer.animating() && !client.frame_pending {
            POLL_BUSY
        } else if recognizer.holding() || client.frame_pending {
            POLL_HELD
        } else {
            POLL_IDLE
        };
        let events = client.wait(timeout.min(next_due).min(Duration::from_nanos(end - now)))?;
        let mut contacts = Vec::new();
        for event in events {
            match event {
                Ev::Frame(serial) => {
                    log(format_args!("frame {serial} {}", client.cage_pid.map_or(0, cage_cpu_ns)));
                    client.frame_pending = false;
                }
                Ev::Presented { serial, at, sequence } => log(format_args!("presented {serial} {at} {sequence}")),
                Ev::Discarded(serial) => log(format_args!("discarded {serial}")),
                Ev::Released(index) => client.state.busy[index] = false,
                Ev::Configured(width, height) => log(format_args!("configured {width} {height}")),
                Ev::Touch(contact) => contacts.push(contact),
                Ev::Closed => return Ok(()),
            }
        }
        let now = now_ns();
        while scripted.front().is_some_and(|(at, _)| *at <= now) {
            contacts.extend(scripted.pop_front().map(|(_, contact)| contact));
        }
        let clock = now as f64 / 1e6;
        for contact in contacts {
            match contact {
                Contact::Down { id, x, y } => log(format_args!("touch-down {id} {x:.1} {y:.1}")),
                Contact::Up { id } => log(format_args!("touch-up {id}")),
                Contact::Cancel => log(format_args!("touch-cancel")),
                Contact::Motion { .. } => {}
            }
            recognizer.touch(contact, clock);
        }
        recognizer.advance(clock);
        for note in recognizer.drain() {
            let line = match note {
                Note::PullStarted { after_ms } => format!("pull-started {after_ms:.1}"),
                other => format!("{other:?}").to_lowercase(),
            };
            log(format_args!("note {line}"));
        }
        if client.frame_pending && now_ns() - client.pending_since > FRAME_TIMEOUT_NS {
            log(format_args!("frame-timeout {}", client.serial));
            client.frame_pending = false;
        }
        let frame = recognizer.frame();
        if !client.frame_pending && client.committed != Some(frame) {
            client.present(frame);
        }
    }
    log(format_args!("done"));
    Ok(())
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(_: &mut Self, base: &xdg_wm_base::XdgWmBase, event: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(_: &mut Self, surface: &xdg_surface::XdgSurface, event: xdg_surface::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_surface::Event::Configure { serial } = event {
            surface.ack_configure(serial);
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(state: &mut Self, _: &xdg_toplevel::XdgToplevel, event: xdg_toplevel::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => state.events.push(Ev::Configured(width, height)),
            xdg_toplevel::Event::Close => state.events.push(Ev::Closed),
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, usize> for State {
    fn event(state: &mut Self, _: &wl_buffer::WlBuffer, event: wl_buffer::Event, index: &usize, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_buffer::Event::Release = event {
            state.busy[*index] = false;
            state.events.push(Ev::Released(*index));
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, Plain> for State {
    fn event(_: &mut Self, _: &wl_buffer::WlBuffer, _: wl_buffer::Event, _: &Plain, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<wl_callback::WlCallback, u64> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: wl_callback::Event,
        serial: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.events.push(Ev::Frame(*serial));
        }
    }
}

impl Dispatch<wp_presentation_feedback::WpPresentationFeedback, u64> for State {
    fn event(
        state: &mut Self,
        _: &wp_presentation_feedback::WpPresentationFeedback,
        event: wp_presentation_feedback::Event,
        serial: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wp_presentation_feedback::Event::Presented { tv_sec_hi, tv_sec_lo, tv_nsec, seq_hi, seq_lo, .. } => {
                let seconds = ((tv_sec_hi as u64) << 32) | tv_sec_lo as u64;
                state.events.push(Ev::Presented {
                    serial: *serial,
                    at: seconds * 1_000_000_000 + tv_nsec as u64,
                    sequence: ((seq_hi as u64) << 32) | seq_lo as u64,
                });
            }
            wp_presentation_feedback::Event::Discarded => state.events.push(Ev::Discarded(*serial)),
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &wl_seat::WlSeat, event: wl_seat::Event, _: &(), _: &Connection, handle: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(capabilities) } = event {
            match (capabilities.contains(wl_seat::Capability::Touch), state.touch.take()) {
                (true, None) => state.touch = Some(seat.get_touch(handle, ())),
                (true, touch) => state.touch = touch,
                (false, Some(touch)) => {
                    if touch.version() >= 3 {
                        touch.release();
                    }
                    state.events.push(Ev::Touch(Contact::Cancel));
                }
                (false, None) => {}
            }
        }
    }
}

impl Dispatch<wl_touch::WlTouch, ()> for State {
    fn event(state: &mut Self, _: &wl_touch::WlTouch, event: wl_touch::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let contact = match event {
            wl_touch::Event::Down { id, x, y, .. } => Contact::Down { id, x, y },
            wl_touch::Event::Motion { id, x, y, .. } => Contact::Motion { id, x, y },
            wl_touch::Event::Up { id, .. } => Contact::Up { id },
            wl_touch::Event::Cancel => Contact::Cancel,
            _ => return,
        };
        state.events.push(Ev::Touch(contact));
    }
}

impl Dispatch<wp_presentation::WpPresentation, ()> for State {
    fn event(_: &mut Self, _: &wp_presentation::WpPresentation, _: wp_presentation::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_subcompositor::WlSubcompositor);
delegate_noop!(State: ignore wl_subsurface::WlSubsurface);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore wp_viewporter::WpViewporter);
delegate_noop!(State: ignore wp_viewport::WpViewport);
