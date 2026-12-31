//! Registration of the Luau-VM global primitives (see `Temp/03_api_design.md`).
//!
//! Registered: `print`, `ScreenSize`, `Color` (+ `color_white`/`color_black`),
//! the Dock constants (`FILL`/`TOP`/`BOTTOM`/`LEFT`/`RIGHT`), `draw.RoundedBox`,
//! `draw.Line`, `draw.DrawText` (+ `TEXT_ALIGN_*`), `gui.MousePos()` /
//! `input.GetCursorPos()`, the `_roots` table (tree roots), `include(path)`
//! (multi-file projects) and `vgui.Create(classname [, parent])`.
//!
//! The widget tree lives in Luau: every widget is a table with a methods metatable.
//! Widget identity is the `_uid` counter (table comparison in Luau is unreliable).

use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use mlua::{Lua, MultiValue, Table, Value};

use crate::engine::DrawCmd;
use crate::runtime::convert::{make_color_table, read_color};
use crate::runtime::{MonitorRect, WindowRegistry};

mod methods;
mod tree;
mod widgets;

use methods::install_methods;
use widgets::{create_widget, kind_of};

/// Register all global primitives in the VM.
pub fn register(
    lua: &Lua,
    queue: Arc<Mutex<Vec<DrawCmd>>>,
    screen_size: Arc<Mutex<(f32, f32)>>,
    mouse_pos: Arc<Mutex<(f32, f32)>>,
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

    // --- CurTime() -> uptime in seconds (since process start) ---------------
    // The epoch is set once, at the first runtime creation (hot reload keeps
    // the same epoch: new VMs share the static state).
    init_uptime();
    g.set("CurTime", lua.create_function(|_, ()| Ok(cur_time()))?)?;

    // --- Color(r, g, b [, a]) + presets ---------------------------------------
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

    // --- Dock constants --------------------------------------------------------
    for (name, value) in [
        ("FILL", "FILL"),
        ("TOP", "TOP"),
        ("BOTTOM", "BOTTOM"),
        ("LEFT", "LEFT"),
        ("RIGHT", "RIGHT"),
    ] {
        g.set(name, value)?;
    }
    // --- TEXT_ALIGN_* constants (for draw.DrawText xAlign) ---------------------
    g.set("TEXT_ALIGN_LEFT", 0.0f64)?;
    g.set("TEXT_ALIGN_CENTER", 1.0f64)?;
    g.set("TEXT_ALIGN_RIGHT", 2.0f64)?;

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
        // --- draw.DrawText(text, font, x, y, color, xAlign) ---------------------
        // The font argument is accepted for API compatibility (a single font is
        // rendered for now); xAlign: TEXT_ALIGN_LEFT/CENTER/RIGHT.
        let q = queue.clone();
        draw.set(
            "DrawText",
            lua.create_function(
                move |_, (text, font, x, y, color, align): (String, String, f64, f64, Table, i64)| {
                    let _ = font;
                    let c = read_color(&color)?;
                    q.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(DrawCmd::Text {
                            x: x as f32,
                            y: y as f32,
                            text,
                            color: c,
                            align: align.clamp(0, 2) as u8,
                        });
                    Ok(())
                },
            )?,
        )?;
    }
    g.set("draw", draw)?;

    // --- _roots (widget tree roots) -----------------------------------------
    let roots = lua.create_table()?;
    g.set("_roots", roots)?;

    // --- ScreenCenter(n) -> cx, cy (physical px of monitor #n center) --------------
    let mons = monitors.clone();
    g.set(
        "ScreenCenter",
        lua.create_function(move |_, n: f64| {
            let i = n as usize;
            let m = mons
                .get(i)
                .ok_or_else(|| mlua::Error::RuntimeError(format!("No monitor with number {n}")))?;
            let (cx, cy) = m.center();
            Ok((cx as f64, cy as f64))
        })?,
    )?;

    // --- gui.MousePos() / input.GetCursorPos() -> x, y -----------------------
    // Cursor position in client-area coordinates; 0,0 when not visible.
    let mouse = mouse_pos.clone();
    let get_pos = lua.create_function(move |_, ()| {
        let (x, y) = *mouse.lock().unwrap_or_else(|e| e.into_inner());
        Ok((x as f64, y as f64))
    })?;
    let gui = lua.create_table()?;
    gui.set("MousePos", get_pos.clone())?;
    g.set("gui", gui)?;
    let input = lua.create_table()?;
    input.set("GetCursorPos", get_pos)?;
    g.set("input", input)?;

    // --- include(path): read a .luau file relative to the main script's directory
    // (the `_script_dir` global is set by `run()`) and evaluate it in the same VM.
    // For multi-file projects: e.g. a panel-registration file + a main UI file.
    let include = lua.create_function(|lua, path: String| -> mlua::Result<mlua::Value> {
        let dir = lua
            .globals()
            .get::<String>("_script_dir")
            .unwrap_or_else(|_| ".".to_string());
        let full = std::path::Path::new(&dir).join(&path);
        let src = std::fs::read_to_string(&full).map_err(|e| {
            mlua::Error::RuntimeError(format!("include: cannot read {full:?}: {e}"))
        })?;
        let chunk = lua.load(&src).set_name(full.display().to_string());
        let v: mlua::Value = chunk.eval()?;
        Ok(v)
    })?;
    g.set("include", include)?;

    // --- Shared widget methods: one table for the whole VM (callbacks capture
    // Arcs, and the widget itself arrives as an argument — nothing to split per widget).
    let builtin_methods =
        install_methods(lua, registry.clone(), screen_size.clone(), monitors.clone())?;
    g.set("_builtin_methods", builtin_methods)?;

    // --- Registry of user classes (vgui.Register) -------------------------
    let classes = lua.create_table()?;
    g.set("_classes", classes)?;

    // --- vgui.Create(classname [, parent]) ---------------------------------------
    let uid = Arc::new(AtomicU64::new(1));
    let reg_c = registry.clone();
    let vgui = lua.create_table()?;
    vgui.set(
        "Create",
        lua.create_function(move |lua, (classname, parent): (String, Option<Table>)| {
            create_widget(lua, &classname, parent.as_ref(), uid.clone(), reg_c.clone())
        })?,
    )?;

    // --- vgui.Register(classname, PANEL [, base]) --------------------------------
    vgui.set(
        "Register",
        lua.create_function(
            |lua, (name, panel, base): (String, Table, Option<String>)| {
                let classes = lua.globals().get::<Table>("_classes")?;
                let kind = match &base {
                    None => "Panel".to_string(),
                    Some(b) => match classes.get::<Table>(b.clone()) {
                        // Base is another registered class: inherit its kind.
                        Ok(be) => be.get::<String>("kind")?,
                        // Base is a built-in class.
                        Err(_) => kind_of(&b).map(|k| k.to_string()).ok_or_else(|| {
                            mlua::Error::RuntimeError(format!("Unknown base class: {b}"))
                        })?,
                    },
                };
                let e = lua.create_table()?;
                e.set("name", name.clone())?;
                e.set("t", panel.clone())?;
                e.set("kind", kind)?;
                e.set(
                    "base",
                    match &base {
                        // Registered base — a reference to its entry in _classes;
                        // built-in (Panel/Button/...) — nil: the methods come from
                        // the _builtin_methods fallback in __index.
                        Some(b) => match classes.get::<Table>(b.clone()) {
                            Ok(be) => Value::Table(be),
                            Err(_) => Value::Nil,
                        },
                        None => Value::Nil,
                    },
                )?;
                classes.set(name, e)?;
                Ok(())
            },
        )?,
    )?;

    // --- vgui.GetWindows() -> array of running WinFrames --------------------------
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

/// Recursively collect running WinFrames into the `out` table (1-based).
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

/// Monotonic process epoch for `CurTime()`; set once, read many times.
static UPTIME_EPOCH: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Record the uptime epoch (called on every runtime creation; only the first
/// call has an effect).
pub fn init_uptime() {
    let mut g = UPTIME_EPOCH.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(std::time::Instant::now());
    }
}

/// Seconds since the process epoch (0.0 before initialization).
pub fn cur_time() -> f64 {
    match UPTIME_EPOCH
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        Some(i) => i.elapsed().as_secs_f64(),
        None => 0.0,
    }
}
