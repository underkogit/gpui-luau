//! Color conversion Luau ↔ Rust ↔ egui (see `Temp/06_file_structure.md` → `convert.rs`).

use eframe::egui::Color32;
use mlua::Table;

use crate::Color;

/// Lua color table `{ r, g, b, a }` → [`Color`] (values clamped to 0..=255).
pub fn read_color(t: &Table) -> mlua::Result<Color> {
    let cl = |v: f64| v.clamp(0.0, 255.0) as u8;
    let r = t.get::<f64>("r")?;
    let g = t.get::<f64>("g")?;
    let b = t.get::<f64>("b")?;
    // `a` is optional (GMod style: Color(r,g,b) => a=255).
    let a = t.get::<Option<f64>>("a")?.unwrap_or(255.0);
    Ok(Color::new(cl(r), cl(g), cl(b), cl(a)))
}

/// Rust [`Color`] → egui `Color32` (unmultiplied RGBA).
pub fn to_color32(c: &Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Build a Lua color table `{ r, g, b, a }` (for the global `Color()` and presets).
/// HSV (h in degrees, s/v in 0..1) -> (r, g, b) in 0..255.
pub fn hsv(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let i = (h / 60.0).floor() as i32 % 6;
    let f = h / 60.0 - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// ColorPalette swatch color: index -> hue grid (8 per row, darker rows below).
pub fn palette_color(i: i64) -> (u8, u8, u8) {
    let row = (i / 8).max(0);
    let hue = (i * 15) as f32 % 360.0;
    let v = (1.0 - 0.12 * row as f32).clamp(0.3, 1.0);
    hsv(hue, 1.0, v)
}

pub fn make_color_table(lua: &mlua::Lua, r: f64, g: f64, b: f64, a: f64) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("r", r)?;
    t.set("g", g)?;
    t.set("b", b)?;
    t.set("a", a)?;
    Ok(t)
}
