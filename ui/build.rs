use std::fmt::Write as _;
use std::path::PathBuf;

const HEIGHTS: [f32; 18] = [9.0, 14.7, 20.5, 26.2, 31.9, 37.6, 43.4, 49.1, 54.8, 60.5, 66.3, 72.0, 84.0, 96.0, 108.0, 120.0, 132.0, 144.0];
const EYE_WIDTH: f32 = 60.0;
const PADDING: f32 = 96.0;
const SIGMA_WIDE: f32 = 18.0;
const SIGMA_NARROW: f32 = 7.0;
const NARROW_SHARE: f32 = 0.8;
const REFERENCE_ALPHA: f32 = 0.7;
const TAPER: f32 = 8.0;
const TILTED_HEIGHT: f32 = 38.9;
const TILT_DEGREES: f32 = 15.0;
const TILTED_SIZE: usize = 160;
const CORE_RADIUS: f32 = 90.0;
const CORE_MIDDLE: f32 = 0.08 / 0.18;
const OUTER_START: f32 = 40.0;
const OUTER_RADIUS: f32 = 142.0;

fn coverage(x: f32, y: f32, width: f32, height: f32) -> f32 {
    let radius = width.min(height) / 2.0;
    let outside_x = x.abs() - (width / 2.0 - radius);
    let outside_y = y.abs() - (height / 2.0 - radius);
    let distance = outside_x.max(0.0).hypot(outside_y.max(0.0)) + outside_x.max(outside_y).min(0.0) - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

fn kernel(sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as i32;
    let weights: Vec<f32> = (-radius..=radius).map(|offset| (-(offset * offset) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = weights.iter().sum();
    weights.into_iter().map(|weight| weight / total).collect()
}

fn pass(values: &[f32], columns: usize, rows: usize, weights: &[f32], across: bool) -> Vec<f32> {
    let radius = (weights.len() / 2) as isize;
    let (length, lines) = if across { (columns, rows) } else { (rows, columns) };
    let at = |line: usize, step: usize| if across { line * columns + step } else { step * columns + line };
    let mut result = vec![0.0; values.len()];
    for line in 0..lines {
        for step in 0..length {
            let first = (radius - step as isize).max(0) as usize;
            let end = weights.len().min((length as isize - step as isize + radius) as usize);
            let mut sum = 0.0;
            for (index, weight) in weights.iter().enumerate().take(end).skip(first) {
                sum += values[at(line, (step as isize + index as isize - radius) as usize)] * weight;
            }
            result[at(line, step)] = sum;
        }
    }
    result
}

fn blurred(values: &[f32], columns: usize, rows: usize, sigma: f32) -> Vec<f32> {
    let weights = kernel(sigma);
    let across = pass(values, columns, rows, &weights, true);
    pass(&across, columns, rows, &weights, false)
}

fn glow(columns: usize, rows: usize, height: f32, degrees: f32) -> Vec<u8> {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let mut shape = vec![0.0; columns * rows];
    for row in 0..rows {
        for column in 0..columns {
            let x = column as f32 + 0.5 - columns as f32 / 2.0;
            let y = row as f32 + 0.5 - rows as f32 / 2.0;
            shape[row * columns + column] = coverage(x * cosine + y * sine, y * cosine - x * sine, EYE_WIDTH, height);
        }
    }
    let wide = blurred(&shape, columns, rows, SIGMA_WIDE);
    let narrow = blurred(&shape, columns, rows, SIGMA_NARROW);
    let mut mask = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let near = narrow[row * columns + column] * NARROW_SHARE;
            let far = wide[row * columns + column];
            let light = near + far * (1.0 - near * REFERENCE_ALPHA);
            let edge = column.min(columns - 1 - column).min(row.min(rows - 1 - row)) as f32;
            mask.push((light.min(1.0) * (edge / TAPER).min(1.0) * 255.0).round() as u8);
        }
    }
    mask
}

fn radial(radius: f32, profile: impl Fn(f32) -> f32) -> Vec<u8> {
    let size = (radius * 2.0) as usize;
    let mut mask = Vec::with_capacity(size * size);
    for row in 0..size {
        for column in 0..size {
            let distance = (column as f32 + 0.5 - radius).hypot(row as f32 + 0.5 - radius);
            let light = if distance < radius { profile(distance) } else { 0.0 };
            mask.push((light.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    mask
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let write = |name: &str, bytes: &[u8]| std::fs::write(out.join(name), bytes).expect("a mask file");
    let mask = |name: &str, columns: usize, pixels: &[u8]| {
        write(name, pixels);
        let rows = pixels.len() / columns;
        let mut spans = Vec::with_capacity(rows);
        let mut bounds = [columns, rows, 0, 0];
        for (y, row) in pixels.chunks_exact(columns).enumerate() {
            if let Some(left) = row.iter().position(|v| *v != 0) {
                let right = row.iter().rposition(|v| *v != 0).unwrap() + 1;
                spans.push((left as u16, right as u16));
                bounds = [bounds[0].min(left), bounds[1].min(y), bounds[2].max(right), y + 1];
            } else {
                spans.push((0, 0));
            }
        }
        format!(
            r#"Mask {{ columns: {columns}, pixels: include_bytes!(concat!(env!("OUT_DIR"), "/{name}")), spans: &{spans:?}, bounds: {bounds:?} }}"#
        )
    };
    let mut code = format!("pub const GLOWS: [(f32, Mask); {}] = [", HEIGHTS.len());
    let columns = (EYE_WIDTH + PADDING) as usize;
    for (index, height) in HEIGHTS.into_iter().enumerate() {
        let rows = (height + PADDING).ceil() as usize;
        let data = mask(&format!("glow{index}.a8"), columns, &glow(columns, rows, height, 0.0));
        let _ = writeln!(code, "({height:?}, {data}),");
    }
    code.push_str("];\n");
    let tilted = mask("tilted.a8", TILTED_SIZE, &glow(TILTED_SIZE, TILTED_SIZE, TILTED_HEIGHT, TILT_DEGREES));
    let _ = writeln!(code, "pub const TILTED: Mask = {tilted};");
    let core = radial(CORE_RADIUS, |distance| {
        let at = distance / CORE_RADIUS;
        if at < 0.5 {
            1.0 - (1.0 - CORE_MIDDLE) * at * 2.0
        } else {
            CORE_MIDDLE * (1.0 - at) * 2.0
        }
    });
    let outer = radial(OUTER_RADIUS, |distance| ((OUTER_RADIUS - distance) / (OUTER_RADIUS - OUTER_START)).min(1.0));
    for (name, radius, pixels) in [("CORE", CORE_RADIUS, core), ("OUTER", OUTER_RADIUS, outer)] {
        let data = mask(&format!("{name}.a8"), (radius * 2.0) as usize, &pixels);
        let _ = writeln!(code, "pub const {name}: Mask = {data};");
    }
    write("masks.rs", code.as_bytes());
}
