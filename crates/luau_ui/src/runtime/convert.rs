//! Конвертация цветов Luau ↔ Rust ↔ egui (см. `Temp/06_file_structure.md` → `convert.rs`).

use eframe::egui::Color32;
use mlua::Table;

use crate::Color;

/// Lua-таблица цвета `{ r, g, b, a }` → [`Color`] (значения клампятся в 0..=255).
pub fn read_color(t: &Table) -> mlua::Result<Color> {
    let cl = |v: f64| v.clamp(0.0, 255.0) as u8;
    let r = t.get::<f64>("r")?;
    let g = t.get::<f64>("g")?;
    let b = t.get::<f64>("b")?;
    // `a` необязателен (GMod-стиль: Color(r,g,b) => a=255).
    let a = t.get::<Option<f64>>("a")?.unwrap_or(255.0);
    Ok(Color::new(cl(r), cl(g), cl(b), cl(a)))
}

/// Rust [`Color`] → egui `Color32` (непреразмноженный RGBA).
pub fn to_color32(c: &Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Собрать Lua-таблицу цвета `{ r, g, b, a }` (для глобальной `Color()` и пресетов).
pub fn make_color_table(lua: &mlua::Lua, r: f64, g: f64, b: f64, a: f64) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("r", r)?;
    t.set("g", g)?;
    t.set("b", b)?;
    t.set("a", a)?;
    Ok(t)
}
