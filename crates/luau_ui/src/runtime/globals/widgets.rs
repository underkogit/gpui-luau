//! Widget factory: `vgui.Create(classname [, parent])`.
//!
//! Class/alias map -> `kind`, start fields of the widget table,
//! `WinFrame` registration in the window registry and the methods metatable.
//! Built-in classes take the shared methods from `_builtin_methods`;
//! user classes (see `vgui.Register`) — via an `__index` walk over their
//! PANEL tables with the same fallback.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, Table, Value};

use crate::runtime::convert::make_color_table;
use crate::runtime::WindowRegistry;

/// Built-in class name -> widget kind (factory map).
pub(super) fn kind_of(class: &str) -> Option<&'static str> {
    match class {
        "DPanel" | "Panel" => Some("Panel"),
        // WinFrame = a REAL OS window (egui viewport); DFrame/Window are aliases.
        "WinFrame" | "DFrame" | "Window" => Some("WinFrame"),
        // Frame = "window inside a window": frame widget in the parent's client area.
        "Frame" => Some("Frame"),
        "DButton" | "Button" => Some("Button"),
        "DLabel" | "Label" => Some("Label"),
        // DCheckBox = toggle (checkbox + text).
        "DCheckBox" | "CheckBox" => Some("CheckBox"),
        "DImage" | "Image" => Some("Image"),
        // DScrollPanel = scrollable area (mouse wheel -> scroll_y).
        "DScrollPanel" | "ScrollPanel" | "ScrollView" => Some("ScrollPanel"),
        "DPropertySheet" | "PropertySheet" => Some("Sheet"),
        "DSlider" | "Slider" => Some("Slider"),
        "DColorPalette" | "ColorPalette" => Some("ColorPalette"),
        "DColorCube" | "ColorCube" => Some("ColorCube"),
        "DTooltip" | "Tooltip" => Some("Tooltip"),
        "DTree" | "Tree" => Some("Tree"),
        _ => None,
    }
}

pub(super) fn create_widget(
    lua: &Lua,
    classname: &str,
    parent: Option<&Table>,
    uid: Arc<AtomicU64>,
    registry: Arc<Mutex<WindowRegistry>>,
) -> mlua::Result<Table> {
    let builtin = kind_of(classname);
    let kind: String = match builtin {
        Some(k) => k.to_string(),
        None => {
            // User class (vgui.Register): kind is inherited from the base
            // (computed at registration); the class itself lives in `_classes`.
            let classes = lua.globals().get::<Table>("_classes")?;
            let entry = classes
                .get::<Table>(classname.to_string())
                .map_err(|_| mlua::Error::RuntimeError(format!("Unknown widget: {classname}")))?;
            entry.get::<String>("kind")?
        }
    };

    let w = lua.create_table()?;
    w.set("kind", kind.as_str())?;
    w.set("_uid", uid.fetch_add(1, Ordering::Relaxed))?;
    w.set("x", 0.0f64)?;
    w.set("y", 0.0f64)?;
    w.set("w", 0.0f64)?;
    w.set("h", 0.0f64)?;
    w.set("text", "")?;
    w.set("title", "")?;
    w.set("paint_bg", true)?;
    w.set("bg", make_color_table(lua, 43.0, 43.0, 43.0, 255.0)?)?;
    w.set(
        "text_color",
        make_color_table(lua, 255.0, 255.0, 255.0, 255.0)?,
    )?;
    w.set("children", lua.create_table()?)?;
    w.set("_listeners", lua.create_table()?)?;
    w.set("sheets", lua.create_table()?)?;
    w.set("active_sheet", 0u64)?;
    // Widget-specific fields.
    if kind == "CheckBox" {
        w.set("checked", false)?;
    }
    if kind == "ScrollPanel" {
        w.set("scroll_y", 0.0f64)?;
    }

    // WinFrame is registered in the window registry; the first created = main window.
    let widget_uid = w.get::<u64>("_uid")?;
    if kind == "WinFrame" {
        let mut g = registry.lock().unwrap_or_else(|e| e.into_inner());
        let is_main = g.specs.is_empty();
        g.register(widget_uid, String::new(), 400.0, 300.0, is_main);
    }

    // Service field for the __index walk of user classes.
    if builtin.is_none() {
        w.set("_class", classname.to_string())?;
    }

    // Metatable: __index = shared methods (built-ins) or a walk function
    // over the PANEL chain (user classes).
    let mt = lua.create_table()?;
    if builtin.is_some() {
        let methods = lua.globals().get::<Table>("_builtin_methods")?;
        mt.set("__index", methods)?;
    } else {
        let index = lua.create_function(|lua, (tbl, key): (Table, String)| {
            let cls_name = tbl.get::<String>("_class")?;
            let classes = lua.globals().get::<Table>("_classes")?;
            let mut entry = classes.get::<Table>(cls_name)?;
            loop {
                let panel = entry.get::<Table>("t")?;
                if let Ok(v) = panel.raw_get::<Value>(key.clone()) {
                    if !v.is_nil() {
                        return Ok(v);
                    }
                }
                match entry.get::<Option<Table>>("base")? {
                    None => break,
                    Some(b) => entry = b,
                }
            }
            // Fallback: engine's shared methods (SetSize/SetPos/... as for built-ins).
            let builtin = lua.globals().get::<Table>("_builtin_methods")?;
            builtin.raw_get::<Value>(key)
        })?;
        mt.set("__index", index)?;
    }
    w.set_metatable(Some(mt))?;

    // Attach to parent / to roots.
    match parent {
        Some(p) => {
            w.set("parent", p.clone())?;
            let children = p.get::<Table>("children")?;
            let n = children.len().unwrap_or(0);
            children.set(n + 1, w.clone())?;
        }
        None => {
            let roots = lua.globals().get::<Table>("_roots")?;
            let n = roots.len().unwrap_or(0);
            roots.set(n + 1, w.clone())?;
        }
    }

    // GMod semantics: Init() is called on creation of a user class.
    if builtin.is_none() {
        if let Some(f) = w.get::<Option<Function>>("Init")? {
            f.call::<()>(w.clone())?;
        }
    }

    Ok(w)
}
