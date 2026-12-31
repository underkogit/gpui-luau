//! Luau ↔ Rust bridge (see `Temp/03_api_design.md`, `Temp/06_file_structure.md`).
//!
//! [`Runtime`] owns the Luau VM (mlua, feature `luau`) and registers the
//! global primitives: `vgui.Create`, `Color`, `color_white/black`, `draw.*`,
//! `print`, `ScreenSize`, the Dock constants and the `_roots` table (tree roots).
//!
//! The widget tree lives **in Luau** (tables with a methods metatable) — the
//! Rust engine only reads and paints it. Execution model: **single thread**
//! (eframe event loop = Lua calls from render, no channels and no locks).

pub mod convert;
pub mod globals;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, Table, Value};

use crate::engine::{egui::EguiEngine, DrawCmd, Engine, EngineCtx, WindowBuf};

/// Monitor rectangle (physical pixels).
#[derive(Debug, Clone, Copy)]
pub struct MonitorRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl MonitorRect {
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// `WinFrame` window spec (task 07): a real OS window (egui viewport).
#[derive(Debug, Clone)]
pub struct WindowSpec {
    pub uid: u64,
    pub title: String,
    pub w: f32,
    pub h: f32,
    pub centered: bool,
    /// Monitor number for `Center(n)` (0 = primary).
    pub monitor: usize,
    pub topmost: bool,
    pub launched: bool,
    /// The first created WinFrame = the main eframe window (its subtree = content).
    pub is_main: bool,
    /// Deferred commands after launch: position (egui points) / topmost /
    /// inner size / title.
    pub pending_pos: Option<(f32, f32)>,
    pub pending_topmost: Option<bool>,
    pub pending_size: Option<(f32, f32)>,
    pub pending_title: Option<String>,
}

/// Window registry: specs + real outer bounds (egui points, x,y,w,h).
#[derive(Default)]
pub struct WindowRegistry {
    pub specs: Vec<WindowSpec>,
    pub bounds: HashMap<u64, (f32, f32, f32, f32)>,
}

impl WindowRegistry {
    pub fn register(&mut self, uid: u64, title: String, w: f32, h: f32, is_main: bool) {
        self.specs.push(WindowSpec {
            uid,
            title,
            w,
            h,
            centered: false,
            monitor: 0,
            topmost: false,
            launched: false,
            is_main,
            pending_pos: None,
            pending_topmost: None,
            pending_size: None,
            pending_title: None,
        });
    }

    pub fn get(&self, uid: u64) -> Option<&WindowSpec> {
        self.specs.iter().find(|s| s.uid == uid)
    }

    pub fn get_mut(&mut self, uid: u64) -> Option<&mut WindowSpec> {
        self.specs.iter_mut().find(|s| s.uid == uid)
    }

    pub fn remove(&mut self, uid: u64) {
        self.specs.retain(|s| s.uid != uid);
        self.bounds.remove(&uid);
    }

    /// uids of launched NON-main windows (for viewports).
    pub fn secondary_launched(&self) -> Vec<u64> {
        self.specs
            .iter()
            .filter(|s| s.launched && !s.is_main)
            .map(|s| s.uid)
            .collect()
    }

    pub fn main(&self) -> Option<&WindowSpec> {
        self.specs.iter().find(|s| s.is_main)
    }
}

/// Monitor list (physical px). Windows: `EnumDisplayMonitors`.
#[cfg(windows)]
pub fn collect_monitors() -> Vec<MonitorRect> {
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT, TRUE};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

    unsafe extern "system" fn cb(
        _monitor: HMONITOR,
        _hdc: HDC,
        rc: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data as *mut Vec<MonitorRect>);
        let r = *rc;
        list.push(MonitorRect {
            x: r.left as f32,
            y: r.top as f32,
            w: (r.right - r.left) as f32,
            h: (r.bottom - r.top) as f32,
        });
        TRUE
    }

    let mut list: Vec<MonitorRect> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(cb),
            &mut list as *mut Vec<MonitorRect> as LPARAM,
        );
    }
    list
}

#[cfg(not(windows))]
pub fn collect_monitors() -> Vec<MonitorRect> {
    vec![MonitorRect {
        x: 0.0,
        y: 0.0,
        w: 1280.0,
        h: 720.0,
    }]
}

/// Find a widget by `_uid` in the tree (walk `_roots` + children recursively).
pub fn find_widget(lua: &Lua, uid: u64) -> Option<Table> {
    fn walk(list: &Table, uid: u64) -> Option<Table> {
        let n = list.len().unwrap_or(0);
        for i in 1..=n {
            let w = list.get::<Table>(i).ok()?;
            if w.get::<u64>("_uid").unwrap_or(u64::MAX) == uid {
                return Some(w);
            }
            if let Ok(children) = w.get::<Table>("children") {
                if let Some(found) = walk(&children, uid) {
                    return Some(found);
                }
            }
        }
        None
    }
    let roots = lua.globals().get::<Table>("_roots").ok()?;
    walk(&roots, uid)
}

/// Luau extension: a closure that registers custom Rust functions in the VM.
/// Applied on every `Runtime` creation (including hot reload), after the
/// built-in globals — so extensions may use them.
pub type LuauExt = Arc<dyn Fn(&Lua) -> mlua::Result<()> + Send + Sync>;

/// Luau runtime + render engine.
pub struct Runtime {
    lua: Lua,
    engine: EguiEngine,
    /// `draw.*` command queue (shared with Lua closures via Arc).
    queue: Arc<Mutex<Vec<DrawCmd>>>,
    /// Window size (shared with the global `ScreenSize()`).
    screen_size: Arc<Mutex<(f32, f32)>>,
    /// Cursor position in client coords (shared with `gui.MousePos()` /
    /// `input.GetCursorPos()`); 0,0 when the cursor is not visible.
    mouse_pos: Arc<Mutex<(f32, f32)>>,
    /// WinFrame window registry (task 07).
    pub registry: Arc<Mutex<WindowRegistry>>,
    /// Events from secondary-window viewports: (widget uid, event name).
    pub events: Arc<Mutex<Vec<(u64, String)>>>,
    /// Pre-computed frames of secondary windows (window uid -> command/hit buffer).
    pub buffers: Arc<Mutex<HashMap<u64, WindowBuf>>>,
    /// Monitor rectangles (physical px), immutable after startup.
    pub monitors: Arc<Vec<MonitorRect>>,
}

impl Runtime {
    /// Create the VM and register all primitives.
    pub fn new() -> mlua::Result<Self> {
        Self::new_with_extensions(Vec::new())
    }

    /// Create the runtime with the given extensions (applied after the globals).
    pub fn new_with_extensions(exts: Vec<LuauExt>) -> mlua::Result<Self> {
        let lua = Lua::new();
        let queue = Arc::new(Mutex::new(Vec::new()));
        let screen_size = Arc::new(Mutex::new((1280.0, 720.0)));
        let mouse_pos = Arc::new(Mutex::new((0.0, 0.0)));
        let registry = Arc::new(Mutex::new(WindowRegistry::default()));
        let monitors = Arc::new(collect_monitors());
        globals::register(
            &lua,
            queue.clone(),
            screen_size.clone(),
            mouse_pos.clone(),
            registry.clone(),
            monitors.clone(),
        )?;
        // Extensions after the globals: they may use the built-in primitives.
        let rt = Self {
            lua,
            engine: EguiEngine::new(),
            queue,
            screen_size,
            mouse_pos,
            registry,
            events: Arc::new(Mutex::new(Vec::new())),
            buffers: Arc::new(Mutex::new(HashMap::new())),
            monitors,
        };
        for ext in exts {
            ext(rt.lua())?;
        }
        Ok(rt)
    }

    pub fn lua(&self) -> &Lua {
        &self.lua
    }

    /// Execute a string of .luau code (returns the `return` value, if any).
    pub fn eval(&self, src: &str) -> mlua::Result<Value> {
        self.lua.load(src).eval()
    }

    /// Read and execute a .luau file.
    pub fn load_file(&self, path: impl AsRef<Path>) -> mlua::Result<Value> {
        let src = std::fs::read_to_string(path.as_ref())
            .map_err(|e| mlua::Error::ExternalError(Arc::new(e)))?;
        self.eval(&src)
    }

    /// Render the current widget tree (called every frame from `App::ui`).
    ///
    /// The queue/size locks are NOT held across Lua callback calls —
    /// otherwise `draw.*` inside `Paint` would hang the thread (deadlock,
    /// see engine/mod.rs).
    pub fn render(&mut self, ui: &mut eframe::egui::Ui) {
        // Events from secondary-window viewports (clicks) — dispatch into Lua
        // BEFORE rendering the frame (single thread; no locks across Lua calls).
        self.drain_events();

        let mut ctx = EngineCtx {
            lua: &self.lua,
            ui,
            queue: &self.queue,
            screen_size: &self.screen_size,
            mouse_pos: &self.mouse_pos,
            registry: &self.registry,
            events: &self.events,
            buffers: &self.buffers,
            monitors: &self.monitors,
        };
        self.engine.render(&mut ctx);
    }

    /// Dispatch deferred viewport events: `click` -> DoClick + listeners.
    fn drain_events(&self) {
        let events: Vec<(u64, String)> = {
            let mut g = self.events.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *g)
        };
        for (uid, ev) in events {
            let Some(widget) = find_widget(&self.lua, uid) else {
                continue;
            };
            if ev == "click" {
                if let Ok(Some(f)) = widget.get::<Option<Function>>("DoClick") {
                    if let Err(e) = f.call::<()>(widget.clone()) {
                        eprintln!("[luau_ui] DoClick() error: {e}");
                    }
                }
                if let Ok(listeners) = widget.get::<Table>("_listeners") {
                    if let Ok(list) = listeners.get::<Table>("click") {
                        let n = list.len().unwrap_or(0);
                        for i in 1..=n {
                            if let Ok(f) = list.get::<Function>(i) {
                                if let Err(e) = f.call::<()>(widget.clone()) {
                                    eprintln!("[luau_ui] 'click' listener error: {e}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new().expect("failed to create the Luau runtime")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlua::{Table, Value};

    #[test]
    fn widget_tree_and_geometry() {
        let rt = Runtime::new().unwrap();
        rt.eval(
            r#"
            local frame = vgui.Create("Frame")
            frame:SetTitle("Test")
            frame:SetSize(300, 300)
            frame:Center()
            local btn = vgui.Create("DButton", frame)
            btn:SetText("OK")
            btn:SetSize(100, 30)
            btn:SetPos(10, 10)
            local lbl = vgui.Create("DLabel", frame)
            lbl:SetText("hi")
            lbl:SizeToContents()
            -- GetSize/SetPos
            local bw, bh = btn:GetSize()
            assert(bw == 100 and bh == 30, "GetSize")
            local bx, by = btn:GetPos()
            assert(bx == 10 and by == 10, "GetPos")
            -- Parent system
            assert(btn:GetParent() == frame, "GetParent")
            -- Center relative to the screen (ScreenSize defaults to 1280x720)
            local fx, fy = frame:GetPos()
            assert(fx == 490 and fy == 210, "Center: " .. fx .. "," .. fy)
            -- Color
            local c = Color(1, 2, 3)
            assert(c.r == 1 and c.g == 2 and c.b == 3 and c.a == 255, "Color")
            -- draw.RoundedBox -> command queue (checked in Rust below)
            draw.RoundedBox(4, 0, 0, 10, 10, color_white)
            --Dock + AddSheet
            local sheet = vgui.Create("DPropertySheet", frame)
            sheet:Dock(FILL)
            local p2 = vgui.Create("DPanel")
            p2:SetParent(sheet)
            sheet:AddSheet("Tab1", p2)
            assert(#sheet.sheets == 1, "AddSheet")
            assert(p2:GetParent() == sheet, "SetParent")
            return frame
        "#,
        )
        .unwrap();

        // _roots: a single root — frame.
        let g = rt.lua().globals();
        let roots: Table = g.get("_roots").unwrap();
        assert_eq!(roots.len().unwrap(), 1);

        // The command queue has an entry from draw.RoundedBox.
        let q = rt.queue.lock().unwrap();
        assert_eq!(q.len(), 1);
        assert!(
            matches!(q[0], crate::engine::DrawCmd::Rect { w, h, .. } if w == 10.0 && h == 10.0)
        );
    }

    #[test]
    fn cycle_guard_and_remove() {
        let rt = Runtime::new().unwrap();
        // Cycle: a widget as its own parent — an error (pcall catches it).
        let v = rt
            .eval(
                r#"
            local a = vgui.Create("DPanel")
            local ok = pcall(function() a:SetParent(a) end)
            assert(not ok, "cycle must be forbidden")
            -- Remove detaches from parents
            local frame = vgui.Create("Frame")
            local child = vgui.Create("DPanel", frame)
            child:Remove()
            return frame
        "#,
            )
            .unwrap();

        // frame's children are empty after Remove.
        let frame = match v {
            Value::Table(t) => t,
            other => panic!("expected a table: {other:?}"),
        };
        let children: Table = frame.get("children").unwrap();
        assert_eq!(children.len().unwrap(), 0);
    }

    #[test]
    fn events_pubsub() {
        let rt = Runtime::new().unwrap();
        let v = rt
            .eval(
                r#"
            local btn = vgui.Create("DButton")
            btn:On("click", function() end)
            btn:On("click", function() end)
            btn:On("resize", function() end)
            return btn
        "#,
            )
            .unwrap();
        let btn = match v {
            Value::Table(t) => t,
            other => panic!("expected a table: {other:?}"),
        };
        let listeners: Table = btn.get("_listeners").unwrap();
        let click_list: Table = listeners.get("click").unwrap();
        assert_eq!(click_list.len().unwrap(), 2);
        let resize_list: Table = listeners.get("resize").unwrap();
        assert_eq!(resize_list.len().unwrap(), 1);
    }

    #[test]
    fn unknown_widget_errors() {
        let rt = Runtime::new().unwrap();
        let r = rt.eval("vgui.Create(\"DNonexistent\")");
        assert!(r.is_err());
    }

    #[test]
    fn script_error_propagates() {
        let rt = Runtime::new().unwrap();
        let r = rt.eval("error('boom')");
        assert!(r.is_err());
    }

    // --- Task 07: WinFrame / window registry / introspection -----------------------

    #[test]
    fn winframe_registry_and_show() {
        let rt = Runtime::new().unwrap();
        rt.eval(
            r#"
            local main = vgui.Create("WinFrame")
            main:SetTitle("Main")
            main:SetSize(420, 300)
            main:Center()
            main:MakePopup()
            local sec = vgui.Create("WinFrame")
            sec:SetTitle("Sec")
            sec:SetSize(200, 100)
            sec:Show()
            return main
        "#,
        )
        .unwrap();
        let g = rt.registry.lock().unwrap();
        assert_eq!(g.specs.len(), 2);
        assert!(g.specs[0].is_main, "the first WinFrame is the main window");
        assert!(g.specs[0].launched && g.specs[0].topmost && g.specs[0].centered);
        assert_eq!(g.specs[0].title, "Main");
        assert!(g.specs[1].launched && !g.specs[1].topmost);
        assert_eq!(g.secondary_launched(), vec![g.specs[1].uid]);
    }

    #[test]
    fn frame_widget_is_not_window() {
        let rt = Runtime::new().unwrap();
        rt.eval(
            r#"
            local f = vgui.Create("Frame")
            f:SetTitle("inner")
            return f
        "#,
        )
        .unwrap();
        let g = rt.registry.lock().unwrap();
        assert!(g.specs.is_empty(), "Frame is a widget, not a window");
    }

    #[test]
    fn getwindows_returns_launched() {
        let rt = Runtime::new().unwrap();
        let v = rt
            .eval(
                r#"
            local a = vgui.Create("WinFrame")
            a:Show()
            local b = vgui.Create("WinFrame")
            local c = vgui.Create("WinFrame")
            c:Show()
            local wins = vgui.GetWindows()
            return #wins
        "#,
            )
            .unwrap();
        match v {
            Value::Integer(n) => assert_eq!(n, 2),
            other => panic!("expected Integer: {other:?}"),
        }
    }

    #[test]
    fn screencenter_primary_and_bounds() {
        let rt = Runtime::new().unwrap();
        let v = rt.eval("return ScreenCenter(0)").unwrap();
        // mlua returns integers as Integer — accept both variants.
        match v {
            Value::Integer(n) => assert!(n > 0, "primary screen center > 0"),
            Value::Number(n) => assert!(n > 0.0, "primary screen center > 0"),
            other => panic!("expected a number: {other:?}"),
        }
        // Out-of-range number — an error.
        assert!(rt.eval("ScreenCenter(99)").is_err());
    }

    #[test]
    fn winframe_remove_closes() {
        let rt = Runtime::new().unwrap();
        rt.eval(
            r#"
            local w = vgui.Create("WinFrame")
            w:Show()
            w:Remove()
            return 1
        "#,
        )
        .unwrap();
        let g = rt.registry.lock().unwrap();
        assert!(g.specs.is_empty(), "Remove on a WinFrame removes the spec");
    }
}
