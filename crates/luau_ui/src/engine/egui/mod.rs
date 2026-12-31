//! Бэкенд **egui/eframe** (immediate-mode).
//!
//! Каждый кадр (`Engine::render`):
//! 1. снимает дерево виджетов из Luau (глобальная таблица `_roots`);
//! 2. считает абсолютные rect'ы (родитель + `SetPos`/`Dock`/`SizeToContents`);
//! 3. рисует: фон → `Paint(self,w,h)`-колбэки из Lua (команды `draw.*` из очереди)
//!    → текст → hit-test кликов (`DoClick` / слушатели `"click"`);
//! 4. обновляет размер окна (событие `"resize"` для корней).
//!
//! Модель живёт в Luau (см. `Temp/03_api_design.md` §7): Rust только читает
//! таблицы и рисует. Ошибки Lua-колбэков печатаются в stderr, рендер не падает.

mod draw;
mod events;
mod layout;
mod viewports;

use std::collections::{HashMap, HashSet};

use eframe::egui::{CornerRadius, FontId, Pos2, Rect};
use mlua::Table;

use crate::engine::{Engine, EngineCtx};
use crate::runtime::convert::{read_color, to_color32};

use self::draw::draw_cmd;
use self::events::emit_resize;
use self::layout::{has_scrolled_parent, layout_children, layout_widget, snapshot_roots};

#[derive(Default)]
pub struct EguiEngine {
    font: FontId,
    last_screen: Option<(f32, f32)>,
    /// Уникальный счётчик виджетов за кадр (стабиден, пока дерево не меняется).
    draw_index: usize,
    /// uid запущенных secondary-окон (вьюпортов), которые мы уже создали.
    known_viewports: HashSet<u64>,
    /// Последний известный inner-size каждого secondary-окна (для "resize").
    last_sizes: HashMap<u64, (f32, f32)>,
}

impl EguiEngine {
    pub fn new() -> Self {
        Self {
            font: FontId::default(),
            last_screen: None,
            draw_index: 0,
            known_viewports: HashSet::new(),
            last_sizes: HashMap::new(),
        }
    }
}

impl Engine for EguiEngine {
    fn render(&mut self, ctx: &mut EngineCtx) {
        self.draw_index = 0;

        // --- размер окна -> ScreenSize() + событие "resize" -------------------
        let screen = ctx.ui.min_rect().size();
        let (sw, sh) = (screen.x.max(1.0), screen.y.max(1.0));
        if let Ok(mut g) = ctx.screen_size.lock() {
            *g = (sw, sh);
        }
        let resized = self
            .last_screen
            .map(|s| (s.0 - sw).abs() > 0.5 || (s.1 - sh).abs() > 0.5)
            .unwrap_or(true);
        self.last_screen = Some((sw, sh));

        // --- 1. снимок корней --------------------------------------------------
        let roots = snapshot_roots(ctx.lua);

        // --- 2. layout: плоский список (виджет, абсолютный rect) ---------------
        // WinFrame в главномдереве НЕ рисуется как виджет: главное окно = его
        // children в полном rect окна; secondary WinFrame живут в своих вьюпортах.
        let mut flat: Vec<(Table, Rect)> = Vec::with_capacity(roots.len());
        for root in &roots {
            let kind = root.get::<String>("kind").unwrap_or_default();
            if kind == "WinFrame" {
                let uid = root.get::<u64>("_uid").unwrap_or(0);
                let is_main = ctx
                    .registry
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(uid)
                    .map(|s| s.is_main)
                    .unwrap_or(false);
                if is_main {
                    // Фон главного окна = bg самого WinFrame (визуал GMod-фрейма).
                    let paint_bg = root.get::<bool>("paint_bg").unwrap_or(true);
                    if paint_bg {
                        let bg = root
                            .get::<Table>("bg")
                            .and_then(|t| read_color(&t))
                            .unwrap_or_else(|_| crate::Color::new(43, 43, 43, 255));
                        ctx.ui.painter().rect_filled(
                            ctx.ui.clip_rect(),
                            CornerRadius::ZERO,
                            to_color32(&bg),
                        );
                    }
                    layout_children(
                        ctx.lua,
                        root,
                        Rect::from_min_size(Pos2::ZERO, screen),
                        &mut flat,
                    );
                }
                continue;
            }
            layout_widget(
                ctx.lua,
                root,
                Rect::from_min_size(Pos2::ZERO, screen),
                &mut flat,
            );
        }

        // --- 3. отрисовка ------------------------------------------------------
        // Хвост очереди (draw.* вне Paint-колбэка) — рисуем в абсолютных координатах.
        // Лок — только на take, гвард дропается в конце выражения.
        let tail = std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()));
        let font = self.font.clone();
        let painter = ctx.ui.painter();
        for cmd in &tail {
            draw_cmd(&painter, Pos2::ZERO, cmd, &font);
        }

        if resized {
            for root in &roots {
                emit_resize(ctx.lua, root, sw as f64, sh as f64);
            }
        }

        for (widget, rect) in &flat {
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                continue;
            }
            // Дети DScrollPanel рисуются внутри родителя (с clip'ом панели),
            // поэтому в общем цикле они пропускаются.
            if has_scrolled_parent(widget) {
                continue;
            }
            self.draw_widget(ctx, widget, rect, None);
        }

        // --- 4. secondary-окна: вьюпорты + буферы + команды + закрытия ---------
        self.manage_viewports(ctx);
    }
}
