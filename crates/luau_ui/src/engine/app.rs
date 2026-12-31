//! Ready-made eframe application on top of [`Runtime`](crate::runtime::Runtime).
//!
//! All eframe/winit workarounds are encapsulated here so demo projects do not
//! have to write hacks themselves (user task):
//!
//! 1. **Hidden window.** eframe 0.38 creates the window hidden (`.with_visible(false)`,
//!    white-flash fix, emilk/egui#3631) and shows it only after the first
//!    *rendered* frame (`post_rendering` → `set_visible(true)`). But winit sets
//!    the internal `VISIBLE` flag already in `WM_CREATE`, where `ShowWindow`
//!    on some machines (NVIDIA drivers etc.) effectively does not show the
//!    window; a repeated `set_visible(true)` yields an empty state diff →
//!    `ShowWindow` is not called → the window stays hidden ("blank", "Not
//!    responding" in the title bar).
//!    Workaround: force a `hide → show` transition via `winit_window()` (which
//!    guarantees `ShowWindow` in a normal context) + `ViewportCommand::Visible(true)`.
//!
//! 2. **Deadlock of the `draw.*` queue.** The queue lock is taken only for
//!    short take/push and is never held across Lua callback calls
//!    (see `engine/mod.rs` and `Runtime::render`).

use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;

use eframe::{
    egui::{CentralPanel, Context, Pos2, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId},
    run_native, App, CreationContext, Frame, NativeOptions,
};

use crate::runtime::{LuauExt, Runtime};

/// Ready-made application: executes a .luau script and renders its widget tree.
pub struct LuauApp {
    pub runtime: Runtime,
    /// `ViewportCommand::Visible(true)` has already been sent.
    shown: bool,
    /// Attempts to force-show the window (see the module header).
    show_attempts: u32,
    /// Hot reload (Debug): "script file saved" flag + the new source.
    /// Written by the watcher thread, read by the render thread in `App::ui`.
    hot_changed: Arc<AtomicBool>,
    hot_pending: Arc<Mutex<Option<String>>>,
    /// Hot reload is enabled: then `logic` requests a repaint every frame —
    /// otherwise the eframe winit loop sleeps without external events (window
    /// not focused) and the saved file goes unnoticed.
    hot_active: bool,
    /// Rust extensions (custom Luau functions): re-applied on every runtime
    /// creation, including hot reload.
    extensions: Vec<LuauExt>,
    /// Directory of the main script (for `include(path)` in multi-file projects):
    /// set as the `_script_dir` global on every runtime, including reloads.
    script_dir: String,
    /// The RawLoader for the Image widget is registered once per context.
    loader_added: bool,
}

impl LuauApp {
    pub fn new(
        runtime: Runtime,
        hot_changed: Arc<AtomicBool>,
        hot_pending: Arc<Mutex<Option<String>>>,
        hot_active: bool,
        extensions: Vec<LuauExt>,
        script_dir: String,
    ) -> Self {
        Self {
            runtime,
            shown: false,
            show_attempts: 0,
            hot_changed,
            hot_pending,
            hot_active,
            extensions,
            script_dir,
            loader_added: false,
        }
    }
}

impl App for LuauApp {
    /// Logic ticks every pass, including while the window is hidden — so the
    /// `Visible(true)` command reliably reaches the viewport.
    fn logic(&mut self, ctx: &Context, _frame: &mut Frame) {
        if !self.shown {
            self.shown = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
        // Hot reload: self-driven repaint every frame (see hot_active field).
        if self.hot_active {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        // eframe/winit hidden-window workaround (details in the module header):
        // force a hide→show state transition — it guarantees ShowWindow outside
        // WM_CREATE. 3 attempts — in case of a window initialization race.
        if self.show_attempts < 3 {
            self.show_attempts += 1;
            if let Some(w) = frame.winit_window() {
                w.set_visible(false);
                w.set_visible(true);
            }
        }

        // Register the Image widget loader once per context (decodes
        // png/jpg/bmp/svg from disk; egui caches textures per uri).
        if !self.loader_added {
            ui.ctx()
                .add_image_loader(std::sync::Arc::new(crate::engine::egui::images::RawLoader));
            self.loader_added = true;
        }

        // Real bounds of the main window -> registry (WinFrame GetSize/GetPos).
        if let Some(w) = frame.winit_window() {
            let main_uid = self
                .runtime
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .main()
                .map(|s| s.uid);
            if let Some(uid) = main_uid {
                let pp = ui.ctx().pixels_per_point().max(0.01);
                let pos = w.outer_position().unwrap_or_default();
                let size = w.outer_size();
                self.runtime
                    .registry
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .bounds
                    .insert(
                        uid,
                        (
                            pos.x as f32 / pp,
                            pos.y as f32 / pp,
                            size.width as f32 / pp,
                            size.height as f32 / pp,
                        ),
                    );
            }
        }

        // Hot reload (Debug): the script file was saved — re-execute it in a
        // fresh runtime and render the new tree in this same frame.
        if self.hot_changed.swap(false, Ordering::Relaxed) {
            eprintln!("[luau_ui] hot reload: flag seen in frame, reloading");
            // The mutex guard drops at the end of the let — inside the block
            // we may take &mut self (reload).
            let pending_src = self
                .hot_pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(src) = pending_src {
                self.reload(ui, src);
            }
        }

        // CentralPanel without padding — widget coordinates = screen coordinates.
        CentralPanel::default().show(ui, |ui| {
            self.runtime.render(ui);
        });
    }
}

impl LuauApp {
    /// Hot reload: a new runtime from the fresh source; old secondary windows
    /// are closed. On error (runtime/script) the current runtime is kept and
    /// the error is printed to stderr — the window keeps working on the old tree.
    fn reload(&mut self, ui: &mut Ui, src: String) {
        // Close the viewports of the old runtime's secondary windows.
        let uids: Vec<u64> = {
            let g = self
                .runtime
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            g.specs
                .iter()
                .filter(|s| s.launched && !s.is_main)
                .map(|s| s.uid)
                .collect()
        };
        if !uids.is_empty() {
            let ctx = ui.ctx();
            for uid in uids {
                ctx.send_viewport_cmd_to(ViewportId::from_hash_of(uid), ViewportCommand::Close);
            }
        }
        let fresh = match Runtime::new_with_extensions(self.extensions.clone()) {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("[luau_ui] hot reload: runtime error: {e}");
                return;
            }
        };
        // `_script_dir` for `include(path)` must exist in the fresh VM too.
        if let Err(e) = fresh
            .lua()
            .globals()
            .set("_script_dir", self.script_dir.clone())
        {
            eprintln!("[luau_ui] hot reload: failed to set script dir: {e}");
            return;
        }
        if let Err(e) = fresh.eval(&src) {
            eprintln!("[luau_ui] hot reload: script error: {e}");
            return;
        }
        // The main WinFrame of the new runtime = the already-running OS window.
        let main_uid = {
            let g = fresh.registry.lock().unwrap_or_else(|e| e.into_inner());
            g.main().map(|s| s.uid)
        };
        if let Some(uid) = main_uid {
            fresh
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(uid)
                .map(|s| s.launched = true);
        }
        self.runtime = fresh;
        println!("[luau_ui] hot reload: script re-executed");
    }
}

/// Script file watcher (Debug): checks the mtime every 300 ms; on change puts
/// the fresh source into `pending` and raises the `changed` flag. Re-reads
/// 150 ms after detection — to catch the end of the file write.
fn spawn_hot_reload(
    watch: std::path::PathBuf,
    changed: Arc<AtomicBool>,
    pending: Arc<Mutex<Option<String>>>,
) {
    thread::spawn(move || {
        let mut last = std::fs::metadata(&watch).and_then(|m| m.modified()).ok();
        loop {
            thread::sleep(Duration::from_millis(300));
            let Ok(modified) = std::fs::metadata(&watch).and_then(|m| m.modified()) else {
                continue;
            };
            if last != Some(modified) {
                last = Some(modified);
                thread::sleep(Duration::from_millis(150)); // settle after the write
                if let Ok(src) = std::fs::read_to_string(&watch) {
                    *pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(src);
                    changed.store(true, Ordering::Relaxed);
                }
            }
        }
    });
}

/// Create the runtime, execute the .luau script and start the window
/// (blocking call).
///
/// `watch` — path to the .luau file for hot reload (Debug): on save the script
/// is re-executed in a fresh runtime without restarting the window. `None` —
/// no watching (Release behavior).
///
/// `extensions` — custom Rust functions for the VM (see `runtime::LuauExt`);
/// re-applied on every runtime creation, including hot reload.
///
/// Script/window errors are returned to the caller (the demo does not swallow them).
///
/// Main window geometry comes from the registry: the first created `WinFrame`
/// (task 07) sets title/size/position (centered → monitor center).
pub fn run(script: &str, watch: Option<&Path>, extensions: Vec<LuauExt>) -> Result<(), String> {
    // Extensions are applied at runtime creation — BEFORE the script eval,
    // so the script may call the custom functions at the top level.
    let runtime = Runtime::new_with_extensions(extensions.clone()).map_err(|e| e.to_string())?;
    // Directory of the main script: `include(path)` resolves relative to it.
    let script_dir = watch
        .and_then(|p| p.parent())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| ".".to_string());
    runtime
        .lua()
        .globals()
        .set("_script_dir", script_dir.clone())
        .map_err(|e| e.to_string())?;
    runtime.eval(script).map_err(|e| e.to_string())?;

    let hot_changed = Arc::new(AtomicBool::new(false));
    let hot_pending = Arc::new(Mutex::new(None));
    if let Some(path) = watch {
        spawn_hot_reload(path.to_path_buf(), hot_changed.clone(), hot_pending.clone());
    }

    let mut native_options = NativeOptions::default();
    let main = runtime
        .registry
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .main()
        .cloned();
    if let Some(main) = main {
        runtime
            .registry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_mut(main.uid)
            .map(|s| s.launched = true);
        let mut vp = ViewportBuilder::default();
        vp.title = Some(main.title);
        vp.inner_size = Some(Vec2::new(main.w, main.h));
        if main.centered {
            if let Some(m) = runtime.monitors.get(main.monitor) {
                let (cx, cy) = m.center();
                vp.position = Some(Pos2::new(cx - main.w / 2.0, cy - main.h / 2.0));
            }
        }
        native_options.viewport = vp;
    }

    run_native(
        "luau_ui",
        native_options,
        Box::new(move |_cc: &CreationContext| {
            Ok(Box::new(LuauApp::new(
                runtime,
                hot_changed,
                hot_pending,
                watch.is_some(),
                extensions,
                script_dir,
            )))
        }),
    )
    .map_err(|e| e.to_string())
}
