//! Demo `rust_ext_demo`: custom Rust functions callable from Luau.
//!
//! The extension API (`luau_ui::LuauExt`) registers closures that receive the
//! VM and add global functions / module tables; they are applied on every
//! runtime creation — including hot reload — so the script keeps working
//! after a save.
//!
//! Script: `ui/ext.luau` (calls rust_add / extmod.mul / extmod.fib).
//!
//! Run:
//!   * `cargo run -p rust_ext_demo`              — demo script from file;
//!   * `cargo run -p rust_ext_demo -- path.luau` — your own .luau script.
//!
//! **Hot reload (Debug only):** the script is read from a file and watched —
//! on save it is re-executed in a fresh runtime without restarting the window
//! (watcher thread + flag read by the render thread in `App::ui`).
//! Release builds have no watching: embedded script / argument, as before.

use std::path::PathBuf;
use std::sync::Arc;

use luau_ui::{mlua::Lua, LuauExt};

fn main() {
    // Script source: command-line argument (path to .luau) or the built-in demo.
    let arg = std::env::args().nth(1);

    // Debug: read from file and watch it (hot reload on save).
    #[cfg(debug_assertions)]
    let (src, watch): (String, Option<PathBuf>) = {
        let default = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/ext.luau"));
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
        None => (include_str!("../ui/ext.luau").to_string(), None),
    };

    // Custom Rust functions for the VM: a global function + a module table.
    let exts: Vec<LuauExt> = vec![Arc::new(|lua: &Lua| {
        // Global function: rust_add(a, b) -> a + b
        lua.globals().set(
            "rust_add",
            lua.create_function(|_, (a, b): (f64, f64)| Ok(a + b))?,
        )?;
        // Module table: extmod.mul(a, b), extmod.fib(n)
        let m = lua.create_table()?;
        m.set(
            "mul",
            lua.create_function(|_, (a, b): (f64, f64)| Ok(a * b))?,
        )?;
        m.set(
            "fib",
            lua.create_function(|_, n: u32| {
                let (mut a, mut b) = (0u64, 1u64);
                for _ in 0..n {
                    let next = a.wrapping_add(b);
                    a = b;
                    b = next;
                }
                Ok(a as f64)
            })?,
        )?;
        lua.globals().set("extmod", m)?;
        Ok(())
    })];

    // The library itself: creates the Luau runtime (with the extensions),
    // executes the script, raises the window and renders the widget tree
    // every frame (errors are not swallowed).
    if let Err(e) = luau_ui::run(&src, watch.as_deref(), exts) {
        eprintln!("[luau_ui] Startup error: {e}");
        std::process::exit(1);
    }
}
