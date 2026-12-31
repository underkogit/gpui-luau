//! # luau_ui
//!
//! UI-библиотека: **Luau** описывает интерфейс (императивный API в духе GMod VGUI:
//! `vgui.Create`, `PANEL:Init()`, `Paint(self,w,h)`, `SetSize`, `Dock`, `DoClick`),
//! а под капотом его рендерит Rust GPU-движок (egui/eframe).
//!
//! Архитектурный принцип (см. `Temp/01_project.md`):
//!   * Luau-сторона  = модель + логика + события;
//!   * Rust-движок   = отрисовка.
//!
//! ## Слои
//! - [`runtime`] — мост Luau: [`Runtime`](runtime::Runtime) владеет VM (mlua+Luau),
//!   регистрирует примитивы (`vgui.Create`, `Color`, `draw.*`, `print`, `ScreenSize`)
//!   и исполняет .luau-скрипты. Дерево виджетов живёт **в Luau** (таблицы),
//!   Rust-движок его только читает и рисует (см. `Temp/03_api_design.md` §7).
//! - [`engine`] — абстракция рендер-бэкенда: trait [`Engine`](engine::Engine) +
//!   бэкенд [`egui`](engine::egui) (immediate-mode: каждый кадр проходит по дереву
//!   и рисует; `Paint(self,w,h)` из Lua = per-frame draw-колбэк).
//!
//! Ниже — standalone-типы **модели** (цвет/прямоугольник/дерево виджетов). Они
//! не зависят ни от Luau, ни от движка: полезны как геометрия-ядро для бэкендов
//! и для headless-тестов. Runtime-путь использует Lua-дерево напрямую.

/// Цвет в формате RGBA (аналог Luau `Color(r, g, b, a)`).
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

/// Прямоугольник виджета (позиция относительно родителя + размер).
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

/// Тип виджета (аналог classname из `vgui.Create`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WidgetKind {
    Frame { title: String },
    Panel,
    Button { text: String },
    Label { text: String },
}

/// Виджет в дереве UI.
///
/// Родитель/дети хранятся **индексами** в арене `UiModel.widgets` (а не ссылками) —
/// это исключает циклические ссылки (см. `Temp/03_api_design.md` §7).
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

/// Модель UI: арена виджетов + список корней.
///
/// standalone-геометрическое ядро (без Luau/движка); используется тестами и
/// может служить базой для других бэкендов. Runtime-путь хранит дерево в Lua.
#[derive(Debug, Default)]
pub struct UiModel {
    pub widgets: Vec<Widget>,
    pub roots: Vec<usize>,
}

impl UiModel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Добавить виджет; вернуть его индекс в арене.
    pub fn add(&mut self, w: Widget) -> usize {
        let idx = self.widgets.len();
        // привязка к родителю, если он уже задан
        if let Some(p) = w.parent {
            if let Some(parent_widget) = self.widgets.get_mut(p) {
                parent_widget.children.push(idx);
            }
        }
        self.widgets.push(w);
        idx
    }

    /// Установить родителя виджету (`Panel:SetParent(parent)`).
    /// С индексами + защитой от цикла.
    pub fn set_parent(&mut self, child: usize, parent: usize) {
        if child == parent {
            return; // защита от цикла (сам себе родитель)
        }
        // отцепить от старого родителя
        if let Some(old) = self.widgets.get(child).and_then(|w| w.parent) {
            if let Some(o) = self.widgets.get_mut(old) {
                o.children.retain(|&c| c != child);
            }
        }
        // привязать к новому
        if let Some(c) = self.widgets.get_mut(child) {
            c.parent = Some(parent);
        }
        if let Some(p) = self.widgets.get_mut(parent) {
            if !p.children.contains(&child) {
                p.children.push(child);
            }
        }
    }

    /// Получить родителя виджета (`Panel:GetParent()`).
    pub fn get_parent(&self, child: usize) -> Option<usize> {
        self.widgets.get(child).and_then(|w| w.parent)
    }
}

pub mod engine;
pub mod runtime;

pub use engine::app::{run, LuauApp};
pub use engine::{DrawCmd, Engine};
pub use runtime::Runtime;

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

        // смена родителя + отцепление от старого
        let other = m.add(Widget::new(WidgetKind::Panel));
        m.set_parent(btn, other);
        assert_eq!(m.get_parent(btn), Some(other));
        assert!(!m.widgets[frame].children.contains(&btn));

        // защита от цикла
        m.set_parent(frame, frame);
        assert_eq!(m.get_parent(frame), None);
    }
}
