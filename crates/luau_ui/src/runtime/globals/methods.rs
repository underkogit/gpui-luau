//! Widget methods (metatable.__index): SetSize/SetPos/Center/SetParent/
//! SetText/SetTitle/colors/SetChecked/SetScroll/tabs/Dock/Show/Remove/On.
//!
//! Callbacks capture the runtime's Arc state (window registry, monitors,
//! screen size) — see the [`globals`](super) header.

use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, Table, Value};

use crate::runtime::{MonitorRect, WindowRegistry};

use super::tree::detach;

/// Build the widget's methods table (for the __index metatable).
pub(super) fn install_methods(
    lua: &Lua,
    registry: Arc<Mutex<WindowRegistry>>,
    screen_size: Arc<Mutex<(f32, f32)>>,
    monitors: Arc<Vec<MonitorRect>>,
) -> mlua::Result<Table> {
    // --- methods table (metatable.__index) -----------------------------------
    let methods = lua.create_table()?;

    let r_size = registry.clone();
    methods.set(
        "SetSize",
        lua.create_function(move |_, (widget, nw, nh): (Table, f64, f64)| {
            widget.set("w", nw)?;
            widget.set("h", nh)?;
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                if let Some(s) = r_size
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(uid)
                {
                    s.w = nw as f32;
                    s.h = nh as f32;
                    if s.launched && !s.is_main {
                        s.pending_size = Some((nw as f32, nh as f32));
                    }
                }
            }
            Ok(())
        })?,
    )?;
    let r_getsize = registry.clone();
    methods.set(
        "GetSize",
        lua.create_function(move |_, widget: Table| {
            // For a running WinFrame — the REAL OS window size (egui points).
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                let g = r_getsize.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(s) = g.get(uid) {
                    if s.launched {
                        if let Some(b) = g.bounds.get(&uid) {
                            return Ok((b.2 as f64, b.3 as f64));
                        }
                    }
                }
            }
            // Docked widgets get their rect at layout time and keep stale
            // w/h fields; fall back to the last layout rect (rect_w/rect_h).
            let w = widget.get::<f64>("w").unwrap_or(0.0);
            let h = widget.get::<f64>("h").unwrap_or(0.0);
            let rw = widget.get::<f64>("rect_w").unwrap_or(0.0);
            let rh = widget.get::<f64>("rect_h").unwrap_or(0.0);
            Ok((if w > 0.0 { w } else { rw }, if h > 0.0 { h } else { rh }))
        })?,
    )?;
    let r_setpos = registry.clone();
    methods.set(
        "SetPos",
        lua.create_function(move |_, (widget, nx, ny): (Table, f64, f64)| {
            widget.set("x", nx)?;
            widget.set("y", ny)?;
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                if let Some(s) = r_setpos
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(uid)
                {
                    if s.launched && !s.is_main {
                        s.pending_pos = Some((nx as f32, ny as f32));
                    }
                }
            }
            Ok(())
        })?,
    )?;
    let r_getpos = registry.clone();
    methods.set(
        "GetPos",
        lua.create_function(move |_, widget: Table| {
            // For a running WinFrame — the REAL OS window position (egui points).
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                let g = r_getpos.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(s) = g.get(uid) {
                    if s.launched {
                        if let Some(b) = g.bounds.get(&uid) {
                            return Ok((b.0 as f64, b.1 as f64));
                        }
                    }
                }
            }
            // Same fallback as GetSize: last layout rect for docked widgets.
            let x = widget.get::<f64>("x").unwrap_or(0.0);
            let y = widget.get::<f64>("y").unwrap_or(0.0);
            let rx = widget.get::<f64>("rect_x").unwrap_or(0.0);
            let ry = widget.get::<f64>("rect_y").unwrap_or(0.0);
            let moved = x != 0.0 || y != 0.0;
            Ok((if moved { x } else { rx }, if moved { y } else { ry }))
        })?,
    )?;

    // Center([monitor]): WinFrame — center on monitor #n (physical px,
    // pp=1; the position applies at launch or via a pending command after).
    let r_center = registry.clone();
    let m_center = monitors.clone();
    let ss_center = screen_size.clone();
    methods.set(
        "Center",
        lua.create_function(move |_, (widget, monitor): (Table, Option<f64>)| {
            let kind = widget.get::<String>("kind").unwrap_or_default();
            if kind == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                let mon = monitor.unwrap_or(0.0) as usize;
                let m = m_center.get(mon).ok_or_else(|| {
                    mlua::Error::RuntimeError(format!("No monitor with number {mon}"))
                })?;
                let (mw, mh) = (widget.get::<f64>("w")?, widget.get::<f64>("h")?);
                let (cx, cy) = m.center();
                let pos = ((cx - mw as f32 / 2.0), (cy - mh as f32 / 2.0));
                let mut g = r_center.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(s) = g.get_mut(uid) {
                    s.centered = true;
                    s.monitor = mon;
                    if s.launched && !s.is_main {
                        s.pending_pos = Some(pos);
                    }
                }
                return Ok(());
            }
            let parent = widget.get::<Option<Table>>("parent")?;
            let (pw, ph) = match parent {
                Some(p) => (p.get::<f64>("w")?, p.get::<f64>("h")?),
                None => {
                    let (w_, h_) = *ss_center.lock().unwrap_or_else(|e| e.into_inner());
                    (w_ as f64, h_ as f64)
                }
            };
            let (mw, mh) = (widget.get::<f64>("w")?, widget.get::<f64>("h")?);
            widget.set("x", (pw - mw) / 2.0)?;
            widget.set("y", (ph - mh) / 2.0)?;
            Ok(())
        })?,
    )?;

    methods.set(
        "SetParent",
        lua.create_function(|lua, (widget, new_parent): (Table, Option<Table>)| {
            // Cycle protection (a widget cannot be its own parent).
            if let Some(p) = &new_parent {
                if p.get::<u64>("_uid")? == widget.get::<u64>("_uid")? {
                    return Err(mlua::Error::RuntimeError(
                        "SetParent: cycle forbidden (a widget cannot be its own parent)"
                            .to_string(),
                    ));
                }
            }
            detach(lua, &widget)?;
            match new_parent {
                Some(p) => {
                    widget.set("parent", p.clone())?;
                    let children = p.get::<Table>("children")?;
                    let n = children.len().unwrap_or(0);
                    children.set(n + 1, widget.clone())?;
                }
                None => {
                    widget.set("parent", Value::Nil)?;
                    let roots = lua.globals().get::<Table>("_roots")?;
                    let n = roots.len().unwrap_or(0);
                    roots.set(n + 1, widget.clone())?;
                }
            }
            Ok(())
        })?,
    )?;
    methods.set(
        "GetParent",
        lua.create_function(|_, widget: Table| widget.get::<Option<Table>>("parent"))?,
    )?;

    methods.set(
        "SetText",
        lua.create_function(|_, (widget, t): (Table, String)| {
            widget.set("text", t)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "GetText",
        lua.create_function(|_, widget: Table| widget.get::<String>("text"))?,
    )?;
    let r_title = registry.clone();
    methods.set(
        "SetTitle",
        lua.create_function(move |_, (widget, t): (Table, String)| {
            widget.set("title", t.clone())?;
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                if let Some(s) = r_title
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(uid)
                {
                    s.title = t.clone();
                    if s.launched && !s.is_main {
                        s.pending_title = Some(t);
                    }
                }
            }
            Ok(())
        })?,
    )?;
    methods.set(
        "SetTextColor",
        lua.create_function(|_, (widget, c): (Table, Table)| {
            widget.set("text_color", c)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "SetBackgroundColor",
        lua.create_function(|_, (widget, c): (Table, Table)| {
            widget.set("bg", c)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "SetPaintBackground",
        lua.create_function(|_, (widget, on): (Table, bool)| {
            widget.set("paint_bg", on)?;
            Ok(())
        })?,
    )?;
    // CheckBox: checked state.
    methods.set(
        "SetChecked",
        lua.create_function(|_, (widget, on): (Table, bool)| {
            widget.set("checked", on)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "GetChecked",
        lua.create_function(|_, widget: Table| widget.get::<bool>("checked"))?,
    )?;
    // ScrollPanel: scroll offset (egui points).
    methods.set(
        "SetScroll",
        lua.create_function(|_, (widget, y): (Table, f64)| {
            widget.set("scroll_y", y)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "GetScroll",
        lua.create_function(|_, widget: Table| widget.get::<f64>("scroll_y"))?,
    )?;
    // Sheet: active tab (1-based; 0 = none).
    methods.set(
        "GetActiveSheet",
        lua.create_function(|_, widget: Table| widget.get::<u64>("active_sheet"))?,
    )?;
    methods.set(
        "SetActiveSheet",
        lua.create_function(|_, (widget, n): (Table, u64)| {
            widget.set("active_sheet", n)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "SizeToContents",
        lua.create_function(|_, widget: Table| {
            widget.set("size_to_contents", true)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "Dock",
        lua.create_function(|_, (widget, side): (Table, String)| {
            match side.as_str() {
                "FILL" | "TOP" | "BOTTOM" | "LEFT" | "RIGHT" => widget.set("dock", side)?,
                other => {
                    return Err(mlua::Error::RuntimeError(format!(
                        "Unknown Dock side: {other}"
                    )))
                }
            }
            Ok(())
        })?,
    )?;
    // MakePopup() = launch + topmost (confirmed by the user).
    let r_popup = registry.clone();
    methods.set(
        "MakePopup",
        lua.create_function(move |_, widget: Table| {
            widget.set("popup", true)?;
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                if let Some(s) = r_popup
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(uid)
                {
                    s.launched = true;
                    s.topmost = true;
                    if s.launched && !s.is_main {
                        s.pending_topmost = Some(true);
                    }
                }
            }
            Ok(())
        })?,
    )?;

    // Show() = launch the window without topmost (idempotent).
    let r_show = registry.clone();
    methods.set(
        "Show",
        lua.create_function(move |_, widget: Table| {
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                if let Some(s) = r_show
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(uid)
                {
                    s.launched = true;
                }
            }
            Ok(())
        })?,
    )?;

    // widget:On(eventName, handler) — pub/sub listeners.
    methods.set(
        "On",
        lua.create_function(|lua, (widget, name, handler): (Table, String, Function)| {
            let listeners = widget.get::<Table>("_listeners")?;
            let list = match listeners.get::<Table>(name.as_str()) {
                Ok(t) => t,
                Err(_) => {
                    let t = lua.create_table()?;
                    listeners.set(name.as_str(), t.clone())?;
                    t
                }
            };
            let n = list.len().unwrap_or(0);
            list.set(n + 1, handler)?;
            Ok(())
        })?,
    )?;

    // widget:Remove() — detach from parent (or from _roots);
    // for a WinFrame — also remove the spec from the registry (the engine
    // closes the viewport).
    let r_remove = registry.clone();
    methods.set(
        "Remove",
        lua.create_function(move |lua, widget: Table| {
            detach(lua, &widget)?;
            if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
                let uid = widget.get::<u64>("_uid")?;
                r_remove
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(uid);
            }
            Ok(())
        })?,
    )?;

    // sheet:AddSheet(title, panel) — DPropertySheet tabs.
    methods.set(
        "AddSheet",
        lua.create_function(|lua, (widget, title, panel): (Table, String, Table)| {
            if widget.get::<String>("kind")? != "Sheet" {
                return Err(mlua::Error::RuntimeError(
                    "AddSheet is available only for DPropertySheet".to_string(),
                ));
            }
            let entry = lua.create_table()?;
            entry.set("title", title)?;
            entry.set("panel", panel)?;
            let sheets = widget.get::<Table>("sheets")?;
            let n = sheets.len().unwrap_or(0);
            sheets.set(n + 1, entry)?;
            if widget.get::<u64>("active_sheet").unwrap_or(0) == 0 {
                widget.set("active_sheet", 1u64)?;
            }
            Ok(())
        })?,
    )?;

    // image:SetImage(path): resolve relative paths against _script_dir
    // (same rule as include()), store the absolute path in `src`.
    methods.set(
        "SetImage",
        lua.create_function(|lua, (widget, src): (Table, String)| {
            let mut full = src.clone();
            // Absolute: leading '/' or a Windows drive letter ("D:/...").
            let absolute =
                full.starts_with('/') || (full.len() > 1 && full.as_bytes().get(1) == Some(&b':'));
            if !full.is_empty() && !absolute {
                let dir = lua
                    .globals()
                    .get::<String>("_script_dir")
                    .unwrap_or_default();
                if !dir.is_empty() {
                    full = format!("{dir}/{full}");
                }
            }
            widget.set("src", full)?;
            Ok(())
        })?,
    )?;

    // slider:SetValue(v) / GetValue() — normalized 0..1.
    methods.set(
        "SetValue",
        lua.create_function(|_, (widget, v): (Table, f64)| {
            widget.set("value", v.clamp(0.0, 1.0))?;
            Ok(())
        })?,
    )?;
    methods.set(
        "GetValue",
        lua.create_function(|_, widget: Table| Ok(widget.get::<f64>("value").unwrap_or(0.0)))?,
    )?;

    // GetColor() — ColorPalette (selected swatch) / ColorCube (hue gradient).
    methods.set(
        "GetColor",
        lua.create_function(|lua, widget: Table| {
            let kind = widget.get::<String>("kind").unwrap_or_default();
            let (r, g, b) = match kind.as_str() {
                "ColorPalette" => {
                    let i = widget.get::<i64>("selected").unwrap_or(0);
                    crate::runtime::convert::palette_color(i)
                }
                "ColorCube" => {
                    let h = widget.get::<f64>("hue").unwrap_or(0.0) as f32;
                    crate::runtime::convert::hsv(h, 1.0, 1.0)
                }
                other => {
                    return Err(mlua::Error::RuntimeError(format!(
                        "GetColor is available only for ColorPalette/ColorCube (got {other})"
                    )))
                }
            };
            crate::runtime::convert::make_color_table(lua, r as f64, g as f64, b as f64, 255.0)
        })?,
    )?;

    // tree:Add(label [, parent]) -> node index (parent = 0 for roots).
    methods.set(
        "Add",
        lua.create_function(
            |lua, (widget, label, parent): (Table, String, Option<i64>)| {
                if widget.get::<String>("kind")? != "Tree" {
                    return Err(mlua::Error::RuntimeError(
                        "Add is available only for DTree".to_string(),
                    ));
                }
                let nodes = match widget.get::<Table>("nodes") {
                    Ok(t) => t,
                    Err(_) => {
                        let t = lua.create_table()?;
                        widget.set("nodes", t.clone())?;
                        t
                    }
                };
                let n = nodes.len().unwrap_or(0) + 1;
                let node = lua.create_table()?;
                node.set("label", label)?;
                node.set("parent", parent.unwrap_or(0))?;
                node.set("expanded", true)?;
                nodes.set(n, node)?;
                Ok(n as f64)
            },
        )?,
    )?;

    // tree:GetSelected() -> index of the selected leaf (0 when none).
    methods.set(
        "GetSelected",
        lua.create_function(|_, widget: Table| {
            Ok(widget.get::<i64>("selected").unwrap_or(0) as f64)
        })?,
    )?;

    // Margin(l, t, r, b): inset of the content area (children and Dock live
    // inside it). GetMargin() -> l, t, r, b.
    methods.set(
        "Margin",
        lua.create_function(|_, (widget, l, t, r, b): (Table, f64, f64, f64, f64)| {
            widget.set("margin_l", l)?;
            widget.set("margin_t", t)?;
            widget.set("margin_r", r)?;
            widget.set("margin_b", b)?;
            Ok(())
        })?,
    )?;
    methods.set(
        "GetMargin",
        lua.create_function(|_, widget: Table| {
            let l = widget.get::<f64>("margin_l").unwrap_or(0.0);
            let t = widget.get::<f64>("margin_t").unwrap_or(0.0);
            let r = widget.get::<f64>("margin_r").unwrap_or(0.0);
            let b = widget.get::<f64>("margin_b").unwrap_or(0.0);
            Ok((l, t, r, b))
        })?,
    )?;

    Ok(methods)
}
