//! Регистрация глобальных примитивов Luau-VM (см. `Temp/03_api_design.md`).
//!
//! Регистрируются: `print`, `ScreenSize`, `Color` (+ `color_white`/`color_black`),
//! Dock-константы (`FILL`/`TOP`/`BOTTOM`/`LEFT`/`RIGHT`), `draw.RoundedBox`,
//! `draw.Line`, таблица `_roots` (корни дерева) и `vgui.Create(classname [, parent])`.
//!
//! Дерево виджетов живёт в Luau: каждый виджет — таблица с метатаблицей методов
//! (`SetSize`, `SetPos`, `Center`, `SetParent`, `On`, `Remove`, `Dock`, ...).
//! Идентичность виджетов — счётчик `_uid` (сравнение таблиц в Luau ненадёжно).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, MultiValue, Table, Value};

use crate::engine::DrawCmd;
use crate::runtime::convert::{make_color_table, read_color};
use crate::runtime::{MonitorRect, WindowRegistry};

/// Зарегистрировать все глобальные примитивы в VM.
pub fn register(
    lua: &Lua,
    queue: Arc<Mutex<Vec<DrawCmd>>>,
    screen_size: Arc<Mutex<(f32, f32)>>,
    registry: Arc<Mutex<WindowRegistry>>,
    monitors: Arc<Vec<MonitorRect>>,
) -> mlua::Result<()> {
    let g = lua.globals();

    // --- print(...) ----------------------------------------------------------
    g.set(
        "print",
        lua.create_function(|_, args: MultiValue| {
            let parts: Vec<String> = args
                .iter()
                .map(|v| v.to_string().unwrap_or_else(|_| "<err>".to_string()))
                .collect();
            println!("{}", parts.join("  "));
            Ok(())
        })?,
    )?;

    // --- ScreenSize() -> w, h ------------------------------------------------
    let ss = screen_size.clone();
    g.set(
        "ScreenSize",
        lua.create_function(move |_, ()| {
            let (w, h) = *ss.lock().unwrap_or_else(|e| e.into_inner());
            Ok((w as f64, h as f64))
        })?,
    )?;

    // --- Color(r, g, b [, a]) + пресеты ---------------------------------------
    g.set(
        "Color",
        lua.create_function(|lua, (r, gg, b, a): (f64, f64, f64, Option<f64>)| {
            make_color_table(lua, r, gg, b, a.unwrap_or(255.0))
        })?,
    )?;
    g.set(
        "color_white",
        make_color_table(lua, 255.0, 255.0, 255.0, 255.0)?,
    )?;
    g.set("color_black", make_color_table(lua, 0.0, 0.0, 0.0, 255.0)?)?;

    // --- Dock-константы --------------------------------------------------------
    for (name, value) in [
        ("FILL", "FILL"),
        ("TOP", "TOP"),
        ("BOTTOM", "BOTTOM"),
        ("LEFT", "LEFT"),
        ("RIGHT", "RIGHT"),
    ] {
        g.set(name, value)?;
    }

    // --- draw.RoundedBox / draw.Line -------------------------------------------
    let draw = lua.create_table()?;
    {
        let q = queue.clone();
        draw.set(
            "RoundedBox",
            lua.create_function(
                move |_, (radius, x, y, w, h, color): (f64, f64, f64, f64, f64, Table)| {
                    let c = read_color(&color)?;
                    q.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DrawCmd::Rect {
                            radius: radius as f32,
                            x: x as f32,
                            y: y as f32,
                            w: w as f32,
                            h: h as f32,
                            color: c,
                        });
                    Ok(())
                },
            )?,
        )?;
        let q = queue.clone();
        draw.set(
            "Line",
            lua.create_function(
                move |_, (x1, y1, x2, y2, color): (f64, f64, f64, f64, Table)| {
                    let c = read_color(&color)?;
                    q.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DrawCmd::Line {
                            x1: x1 as f32,
                            y1: y1 as f32,
                            x2: x2 as f32,
                            y2: y2 as f32,
                            color: c,
                            width: 1.0,
                        });
                    Ok(())
                },
            )?,
        )?;
    }
    g.set("draw", draw)?;

    // --- _roots (корни дерева виджетов) -----------------------------------------
    let roots = lua.create_table()?;
    g.set("_roots", roots)?;

    // --- ScreenCenter(n) -> cx, cy (physical px центра монитора №n) --------------
    let mons = monitors.clone();
    g.set(
        "ScreenCenter",
        lua.create_function(move |_, n: f64| {
            let i = n as usize;
            let m = mons
                .get(i)
                .ok_or_else(|| mlua::Error::RuntimeError(format!("Нет монитора с номером {n}")))?;
            let (cx, cy) = m.center();
            Ok((cx as f64, cy as f64))
        })?,
    )?;

    // --- vgui.Create(classname [, parent]) ---------------------------------------
    let uid = Arc::new(AtomicU64::new(1));
    let ss_c = screen_size.clone();
    let reg_c = registry.clone();
    let mon_c = monitors.clone();
    let vgui = lua.create_table()?;
    vgui.set(
        "Create",
        lua.create_function(move |lua, (classname, parent): (String, Option<Table>)| {
            create_widget(
                lua,
                &classname,
                parent.as_ref(),
                uid.clone(),
                ss_c.clone(),
                reg_c.clone(),
                mon_c.clone(),
            )
        })?,
    )?;

    // --- vgui.GetWindows() -> массив запущенных WinFrame --------------------------
    let reg = registry.clone();
    vgui.set(
        "GetWindows",
        lua.create_function(move |lua, ()| {
            let launched: Vec<u64> = {
                let g = reg.lock().unwrap_or_else(|e| e.into_inner());
                g.specs
                    .iter()
                    .filter(|s| s.launched)
                    .map(|s| s.uid)
                    .collect()
            };
            let out = lua.create_table()?;
            let roots = lua.globals().get::<Table>("_roots")?;
            collect_windows(&roots, &launched, &out, &mut 0)?;
            Ok(out)
        })?,
    )?;
    g.set("vgui", vgui)?;

    Ok(())
}

/// Рекурсивный сбор запущенных WinFrame в таблицу `out` (1-based).
fn collect_windows(
    list: &Table,
    launched: &[u64],
    out: &Table,
    idx: &mut usize,
) -> mlua::Result<()> {
    let n = list.len().unwrap_or(0);
    for i in 1..=n {
        if let Ok(w) = list.get::<Table>(i) {
            if launched.contains(&w.get::<u64>("_uid").unwrap_or(0)) {
                *idx += 1;
                out.set(*idx, w.clone())?;
            }
            if let Ok(children) = w.get::<Table>("children") {
                collect_windows(&children, launched, out, idx)?;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Фабрика виджетов (vgui.Create)
// ---------------------------------------------------------------------------

fn create_widget(
    lua: &Lua,
    classname: &str,
    parent: Option<&Table>,
    uid: Arc<AtomicU64>,
    screen_size: Arc<Mutex<(f32, f32)>>,
    registry: Arc<Mutex<WindowRegistry>>,
    monitors: Arc<Vec<MonitorRect>>,
) -> mlua::Result<Table> {
    let kind = match classname {
        "DPanel" | "Panel" => "Panel",
        // WinFrame = НАСТОЯЩЕЕ OS-окно (egui-вьюпорт); DFrame/Window — алиасы.
        "WinFrame" | "DFrame" | "Window" => "WinFrame",
        // Frame = «окно внутри окна»: фрейм-виджет в клиентской области родителя.
        "Frame" => "Frame",
        "DButton" | "Button" => "Button",
        "DLabel" | "Label" => "Label",
        // DCheckBox = переключатель (галочка + текст).
        "DCheckBox" | "CheckBox" => "CheckBox",
        // DScrollPanel = прокручиваемая область (колесо мыши -> scroll_y).
        "DScrollPanel" | "ScrollPanel" | "ScrollView" => "ScrollPanel",
        "DPropertySheet" | "PropertySheet" => "Sheet",
        other => {
            return Err(mlua::Error::RuntimeError(format!(
                "Неизвестный виджет: {other}"
            )))
        }
    };

    let w = lua.create_table()?;
    w.set("kind", kind)?;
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
    // Специфичные поля виджетов.
    if kind == "CheckBox" {
        w.set("checked", false)?;
    }
    if kind == "ScrollPanel" {
        w.set("scroll_y", 0.0f64)?;
    }

    // WinFrame регистрируется в реестре окон; первый созданный = главное окно.
    let widget_uid = w.get::<u64>("_uid")?;
    if kind == "WinFrame" {
        let mut g = registry.lock().unwrap_or_else(|e| e.into_inner());
        let is_main = g.specs.is_empty();
        g.register(widget_uid, String::new(), 400.0, 300.0, is_main);
    }

    // --- таблица методов (metatable.__index) -----------------------------------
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
            // Для запущенного WinFrame — РЕАЛЬНЫЙ размер OS-окна (egui-точки).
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
            Ok((widget.get::<f64>("w")?, widget.get::<f64>("h")?))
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
            // Для запущенного WinFrame — РЕАЛЬНАЯ позиция OS-окна (egui-точки).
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
            Ok((widget.get::<f64>("x")?, widget.get::<f64>("y")?))
        })?,
    )?;

    // Center([monitor]): WinFrame — центрирование на мониторе №n (physical px,
    // pp=1; позиция применяется при запуске или pending-командой после).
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
                    mlua::Error::RuntimeError(format!("Нет монитора с номером {mon}"))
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
            // Защита от цикла (виджет не может быть родителем сам себе).
            if let Some(p) = &new_parent {
                if p.get::<u64>("_uid")? == widget.get::<u64>("_uid")? {
                    return Err(mlua::Error::RuntimeError(
                        "SetParent: запрещён цикл (виджет — себе родитель)".to_string(),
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
    // CheckBox: состояние галочки.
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
    // ScrollPanel: прокрутка (egui-точки).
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
    // Sheet: активная вкладка (1-based; 0 = нет).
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
                        "Неизвестная сторона Dock: {other}"
                    )))
                }
            }
            Ok(())
        })?,
    )?;
    // MakePopup() = запуск + topmost (подтверждено пользователем).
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

    // Show() = запуск окна без topmost (idempotent).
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

    // widget:On(eventName, handler) — pub/sub слушатели.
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

    // widget:Remove() — отцепиться от родителя (или из _roots);
    // для WinFrame — ещё и убрать спеку из реестра (движок закроет вьюпорт).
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

    // sheet:AddSheet(title, panel) — вкладки DPropertySheet.
    methods.set(
        "AddSheet",
        lua.create_function(|lua, (widget, title, panel): (Table, String, Table)| {
            if widget.get::<String>("kind")? != "Sheet" {
                return Err(mlua::Error::RuntimeError(
                    "AddSheet доступен только для DPropertySheet".to_string(),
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

    // Метатаблица: __index = methods.
    let mt = lua.create_table()?;
    mt.set("__index", methods)?;
    w.set_metatable(Some(mt))?;

    // Привязка к родителю / в корни.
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

    Ok(w)
}

// ---------------------------------------------------------------------------
// Отцепление от дерева (Remove / SetParent)
// ---------------------------------------------------------------------------

fn detach(lua: &Lua, widget: &Table) -> mlua::Result<()> {
    let uid = widget.get::<u64>("_uid")?;
    if let Some(parent) = widget.get::<Option<Table>>("parent")? {
        if let Ok(children) = parent.get::<Table>("children") {
            if let Some(i) = find_index(&children, uid)? {
                remove_at(&children, i)?;
            }
        }
        widget.set("parent", Value::Nil)?;
    } else if let Ok(roots) = lua.globals().get::<Table>("_roots") {
        if let Some(i) = find_index(&roots, uid)? {
            remove_at(&roots, i)?;
        }
    }
    Ok(())
}

/// Найти 1-based индекс виджета с данным `_uid` в массиве-таблице.
fn find_index(list: &Table, uid: u64) -> mlua::Result<Option<i64>> {
    let n = list.len().unwrap_or(0);
    for i in 1..=n {
        if let Ok(item) = list.get::<Table>(i) {
            if item.get::<u64>("_uid").unwrap_or(u64::MAX) == uid {
                return Ok(Some(i));
            }
        }
    }
    Ok(None)
}

/// Удалить элемент с 1-based индекса `i` (сдвиг хвоста, как table.remove).
fn remove_at(list: &Table, i: i64) -> mlua::Result<()> {
    let n = list.len().unwrap_or(0);
    for j in i..n {
        let nxt = list.get::<Value>(j + 1)?;
        list.set(j, nxt)?;
    }
    list.set(n, Value::Nil)?;
    Ok(())
}
