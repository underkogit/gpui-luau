//! Render backend abstraction (see `Temp/06_file_structure.md` → `engine/`).
//!
//! The [`Engine`] trait lets the backend be swapped (egui ↔ gpui) without
//! rewriting the library: `Runtime` stores the model (Lua widget tree) and the
//! draw-command queue, while the backend walks the tree and paints every frame.

pub mod app;
pub mod egui;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mlua::Lua;

use crate::runtime::WindowRegistry;

/// Draw command from Lua (`draw.RoundedBox` / `draw.Line` etc.).
///
/// Coordinates are **local** relative to the widget whose `Paint` is called:
/// the backend paints them through `painter_at(widget_rect)`.
#[derive(Debug, Clone)]
pub enum DrawCmd {
    /// Rectangle / rounded rectangle (GMod `draw.RoundedBox`).
    Rect {
        radius: f32,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: crate::Color,
    },
    /// Line segment (GMod `draw.Line`).
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: crate::Color,
        width: f32,
    },
    /// Text (for the window pre-compute buffer: titles/button labels and labels).
    Text {
        x: f32,
        y: f32,
        text: String,
        color: crate::Color,
        /// Horizontal alignment: 0 = left, 1 = center, 2 = right
        /// (TEXT_ALIGN_LEFT/CENTER/RIGHT); y is the vertical center.
        align: u8,
    },
}

/// One window's frame: pre-computed draw commands + hit zones of interactive
/// widgets. Computed in the main pass (with Lua callbacks), while the egui
/// viewport closure only "plays back" the buffer and folds clicks into `events`
/// (the viewport closure must be `Send + Sync + 'static`, while `mlua::Lua` is
/// not; see task 07 header).
#[derive(Debug, Clone, Default)]
pub struct WindowBuf {
    pub cmds: Vec<DrawCmd>,
    /// Hit zones of interactive widgets (rect in window coordinates + widget uid).
    pub hits: Vec<(eframe::egui::Rect, u64)>,
}

/// Context of a single render frame.
///
/// IMPORTANT about locks: `queue`/`screen_size` are `Mutex`es and the lock must
/// be taken only for short operations (take/push/write), **never held across
/// Lua callback calls**. Otherwise `draw.*` from inside `Paint(self,w,h)` would
/// try to take the same mutex on the same thread → deadlock (std::sync::Mutex
/// is not reentrant).
pub struct EngineCtx<'a> {
    pub lua: &'a Lua,
    pub ui: &'a mut eframe::egui::Ui,
    pub queue: &'a std::sync::Mutex<Vec<DrawCmd>>,
    /// Window size (updated by the render; read by the global `ScreenSize()`).
    pub screen_size: &'a std::sync::Mutex<(f32, f32)>,
    /// Cursor position in client coords (updated by the render; read by
    /// `gui.MousePos()` / `input.GetCursorPos()`).
    pub mouse_pos: &'a std::sync::Mutex<(f32, f32)>,
    /// Window registry (WinFrame): specs + real bounds (task 07).
    pub registry: &'a Arc<Mutex<WindowRegistry>>,
    /// Event queue from secondary-window viewports: (widget uid, event name).
    pub events: &'a Arc<Mutex<Vec<(u64, String)>>>,
    /// Pre-computed frames of secondary windows (window uid -> buffer).
    pub buffers: &'a Arc<Mutex<HashMap<u64, WindowBuf>>>,
    /// Monitor rectangles (physical px), for ScreenCenter(n)/Center(n).
    pub monitors: &'a [crate::runtime::MonitorRect],
}

/// Render backend: walks the widget tree and paints it.
pub trait Engine {
    fn render(&mut self, ctx: &mut EngineCtx);
}
