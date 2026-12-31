//! Demo `calculator_demo`: a small calculator UI in Luau.
//!
//! The button grid is a registered user class (`CalcGridPanel`, see
//! `ui/buttons.luau`); the buttons adapt to the window size — the grid
//! recomputes its cells in `Paint` from its own rect.
//!
//! Script: `ui/main.luau` (window + display + state machine); it loads
//! `ui/buttons.luau` (the registered panel) via `include("buttons.luau")`.
//!
//! Run:
//!   * `cargo run -p calculator_demo`              — demo script from file;
//!   * `cargo run -p calculator_demo -- path.luau` — your own .luau script.
//!
//! **Hot reload (Debug only):** the script is read from a file and watched —
//! on save it is re-executed in a fresh runtime without restarting the window
//! (watcher thread + flag read by the render thread in `App::ui`).
//! Release builds have no watching: embedded script / argument, as before.

use std::path::PathBuf;
// Extension imports are needed only in Release (the embedded `include`).
#[cfg(not(debug_assertions))]
use luau_ui::mlua;
#[cfg(not(debug_assertions))]
use luau_ui::mlua::Lua;
use luau_ui::LuauExt;
#[cfg(not(debug_assertions))]
use std::collections::HashMap;
#[cfg(not(debug_assertions))]
use std::sync::Arc;

fn main() {
    // Script source: command-line argument (path to .luau) or the built-in demo.
    let arg = std::env::args().nth(1);

    // Debug: read from file and watch it (hot reload on save).
    #[cfg(debug_assertions)]
    let (src, watch): (String, Option<PathBuf>) = {
        let default = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/main.luau"));
        let path = arg.as_deref().map(PathBuf::from).unwrap_or(default);
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Failed to read script {path:?}: {e}"));
        (src, Some(path))
    };
    // Release: embedded script / argument, no watching.
    #[cfg(not(debug_assertions))]
    let (src, watch): (String, Option<PathBuf>) = match arg {
        Some(path) => (
            std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("Failed to read script {path}: {e}")),
            None,
        ),
        None => (include_str!("../ui/main.luau").to_string(), None),
    };

    // The library itself: creates the Luau runtime, executes the script, raises
    // the window and renders the widget tree every frame (errors are not swallowed).
    //
    // Debug: `include(path)` reads the .luau files from the script directory.
    // Release: there is no script directory on disk, so an extension replaces
    // `include` with a version serving the demo's files from embedded sources.
    #[cfg(debug_assertions)]
    let exts: Vec<LuauExt> = vec![];
    #[cfg(not(debug_assertions))]
    let exts: Vec<LuauExt> = {
        let files: HashMap<String, &'static str> = [(
            "buttons.luau".to_string(),
            include_str!("../ui/buttons.luau"),
        )]
        .into();
        vec![Arc::new(move |lua: &Lua| {
            // Clone per registration: the closure is `Fn`, not `FnOnce`.
            let files = files.clone();
            lua.globals().set(
                "include",
                lua.create_function(move |lua, path: String| -> mlua::Result<mlua::Value> {
                    match files.get(path.as_str()) {
                        Some(src) => lua.load(*src).eval(),
                        None => Err(mlua::Error::RuntimeError(format!(
                            "include: no embedded source for {path}"
                        ))),
                    }
                })?,
            )?;
            Ok(())
        })]
    };

    if let Err(e) = luau_ui::run(&src, watch.as_deref(), exts) {
        eprintln!("[luau_ui] Startup error: {e}");
        std::process::exit(1);
    }
}
