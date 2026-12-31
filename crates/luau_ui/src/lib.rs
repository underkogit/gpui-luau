//! # luau_ui
//!
//! UI library: **Luau** describes the interface (an imperative API in the
//! spirit of GMod VGUI: `vgui.Create`, `PANEL:Init()`, `Paint(self,w,h)`,
//! `SetSize`, `Dock`, `DoClick`), while a Rust GPU engine (egui/eframe)
//! renders it under the hood.
//!
//! Architectural principle (see `Temp/01_project.md`):
//!   * Luau side  = model + logic + events;
//!   * Rust engine = rendering.
//!
//! ## Layers
//! - [`runtime`] — the Luau bridge: [`Runtime`](runtime::Runtime) owns the VM
//!   (mlua + Luau), registers the primitives (`vgui.Create`, `Color`, `draw.*`,
//!   `print`, `ScreenSize`) and executes .luau scripts. The widget tree lives
//!   **in Luau** (tables); the Rust engine only reads and paints it
//!   (see `Temp/03_api_design.md` §7).
//! - [`engine`] — render backend abstraction: the [`Engine`](engine::Engine)
//!   trait + the [`egui`](engine::egui) backend (immediate-mode: every frame
//!   walks the tree and paints; `Paint(self,w,h)` from Lua = per-frame draw
//!   callback).
//!
//! Below are the standalone **model** types (color/rectangle/widget tree). They
//! depend on neither Luau nor the engine: useful as a geometry core for
//! backends and for headless tests. The runtime path uses the Lua tree directly.

/// RGBA color (analogue of Luau `Color(r, g, b, a)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const WHITE: Color = Color::new(255, 255, 255, 255);
    pub const BLACK: Color = Color::new(0, 0, 0, 255);
}

/// Widget rectangle (position relative to parent + size).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

/// Widget type (analogue of the classname from `vgui.Create`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetKind {
    Frame { title: String },
    Panel,
    Button { text: String },
    Label { text: String },
}

/// A widget in the UI tree.
///
/// Parent/children are stored as **indices** into the `UiModel.widgets` arena
/// (not references) — this rules out cyclic references
/// (see `Temp/03_api_design.md` §7).
#[derive(Debug, Clone)]
pub struct Widget {
    pub kind: WidgetKind,
    pub rect: Rect,
    pub color: Color,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

impl Widget {
    pub fn new(kind: WidgetKind) -> Self {
        Self {
            kind,
            rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            color: Color::WHITE,
            parent: None,
            children: Vec::new(),
        }
    }
}

/// UI model: widget arena + root list.
///
/// Standalone geometric core (without Luau/engine); used by tests and can
/// serve as a base for other backends. The runtime path stores the tree in Lua.
#[derive(Debug, Default)]
pub struct UiModel {
    pub widgets: Vec<Widget>,
    pub roots: Vec<usize>,
}

impl UiModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a widget; return its index in the arena.
    pub fn add(&mut self, w: Widget) -> usize {
        let idx = self.widgets.len();
        // attach to parent, if already set
        if let Some(p) = w.parent {
            if let Some(parent_widget) = self.widgets.get_mut(p) {
                parent_widget.children.push(idx);
            }
        }
        self.widgets.push(w);
        idx
    }

    /// Set the widget's parent (`Panel:SetParent(parent)`).
    /// Indices + cycle protection.
    pub fn set_parent(&mut self, child: usize, parent: usize) {
        if child == parent {
            return; // cycle protection (self as parent)
        }
        // detach from the old parent
        if let Some(old) = self.widgets.get(child).and_then(|w| w.parent) {
            if let Some(o) = self.widgets.get_mut(old) {
                o.children.retain(|&c| c != child);
            }
        }
        // attach to the new one
        if let Some(c) = self.widgets.get_mut(child) {
            c.parent = Some(parent);
        }
        if let Some(p) = self.widgets.get_mut(parent) {
            if !p.children.contains(&child) {
                p.children.push(child);
            }
        }
    }

    /// Get the widget's parent (`Panel:GetParent()`).
    pub fn get_parent(&self, child: usize) -> Option<usize> {
        self.widgets.get(child).and_then(|w| w.parent)
    }
}

pub mod engine;
pub mod runtime;

pub use engine::app::{run, LuauApp};
pub use engine::{DrawCmd, Engine};
pub use runtime::Runtime;
// Re-exports for extension authors: mlua types + the extension type.
pub use mlua;
pub use runtime::LuauExt;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_system_works() {
        let mut m = UiModel::new();
        let frame = m.add(Widget::new(WidgetKind::Frame {
            title: "Win".into(),
        }));
        let btn = m.add(Widget::new(WidgetKind::Button { text: "OK".into() }));

        // SetParent
        m.set_parent(btn, frame);
        assert_eq!(m.get_parent(btn), Some(frame));
        assert_eq!(m.widgets[frame].children, vec![btn]);

        // parent change + detach from the old one
        let other = m.add(Widget::new(WidgetKind::Panel));
        m.set_parent(btn, other);
        assert_eq!(m.get_parent(btn), Some(other));
        assert!(!m.widgets[frame].children.contains(&btn));

        // cycle protection
        m.set_parent(frame, frame);
        assert_eq!(m.get_parent(frame), None);
    }
}
