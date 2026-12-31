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

use std::collections::{HashMap, HashSet};

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
};
use mlua::{Function, Lua, Table};

use crate::engine::{DrawCmd, Engine, EngineCtx, WindowBuf};
use crate::runtime::convert::{read_color, to_color32};
use crate::runtime::find_widget;

/// Высота заголовка у `DFrame` (px).
const TITLE_BAR_H: f32 = 24.0;
/// Приблизительная ширина символа (proportional шрифт 14px) для SizeToContents.
const CHAR_W: f32 = 7.5;
const LABEL_PAD: f32 = 16.0;
const LABEL_H: f32 = 24.0;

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
        let resized = self.last_screen.map(|s| (s.0 - sw).abs() > 0.5 || (s.1 - sh).abs() > 0.5)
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
                            Rect::from_min_size(Pos2::ZERO, screen),
                            CornerRadius::ZERO,
                            to_color32(&bg),
                        );
                    }
                    layout_children(ctx.lua, root, Rect::from_min_size(Pos2::ZERO, screen), &mut flat);
                }
                continue;
            }
            layout_widget(ctx.lua, root, Rect::from_min_size(Pos2::ZERO, screen), &mut flat);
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
            self.draw_widget(ctx, widget, rect);
        }

        // --- 4. secondary-окна: вьюпорты + буферы + команды + закрытия ---------
        self.manage_viewports(ctx);
    }
}

impl EguiEngine {
    /// Запуск/обновление/закрытие вьюпортов secondary-окон (задача 07).
    ///
    /// Контент окна PRE-COMPUTED в Haupt-проходе (тут есть Lua): `compute_window`
    /// собирает `WindowBuf { cmds, hits }` в `buffers`. Closure egui-вьюпорта
    /// (`show_viewport_deferred`) обязана быть `Send + Sync + 'static`, а
    /// `mlua::Lua` — нет, поэтому closure только проигрывает буфер и складывает
    /// клики в `events` (диспетчеризуется `Runtime::drain_events`).
    fn manage_viewports(&mut self, ctx: &mut EngineCtx) {
        let secondary: Vec<u64> = {
            let g = ctx.registry.lock().unwrap_or_else(|e| e.into_inner());
            g.secondary_launched()
        };

        // --- close: окно удалено из реестра -> закрыть вьюпорт ------------------
        let known: Vec<u64> = self.known_viewports.iter().copied().collect();
        for uid in known {
            let launched = ctx
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(uid)
                .map(|s| s.launched)
                .unwrap_or(false);
            if !launched {
                ctx.ui
                    .ctx()
                    .send_viewport_cmd_to(ViewportId::from_hash_of(uid), ViewportCommand::Close);
                self.known_viewports.remove(&uid);
                ctx.buffers.lock().unwrap_or_else(|e| e.into_inner()).remove(&uid);
                self.last_sizes.remove(&uid);
            }
        }

        for uid in secondary {
            self.known_viewports.insert(uid);
            let spec = ctx
                .registry
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(uid)
                .cloned();
            let Some(spec) = spec else { continue };

            // Pre-compute буфера окна (Lua-колбэки внутри — в Haupt-проходе).
            if let Some(widget) = find_widget(ctx.lua, uid) {
                let mut buf = WindowBuf::default();
                self.compute_window(
                    ctx,
                    &widget,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(spec.w, spec.h)),
                    &mut buf,
                );
                ctx.buffers.lock().unwrap_or_else(|e| e.into_inner()).insert(uid, buf);
            }

            let vid = ViewportId::from_hash_of(uid);
            let mut builder = ViewportBuilder::default();
            builder.title = Some(spec.title.clone());
            builder.inner_size = Some(Vec2::new(spec.w, spec.h));
            builder.window_level = Some(if spec.topmost {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            });
            if spec.centered {
                if let Some(m) = ctx.monitors.get(spec.monitor) {
                    let (cx, cy) = m.center();
                    builder.position = Some(Pos2::new(cx - spec.w / 2.0, cy - spec.h / 2.0));
                }
            }

            let buffers = ctx.buffers.clone();
            let events = ctx.events.clone();
            ctx.ui.ctx().show_viewport_deferred(
                vid,
                builder,
                move |ui, _class| {
                    let buf = buffers
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(&uid)
                        .cloned();
                    if let Some(buf) = buf {
                        let font = FontId::default();
                        for cmd in &buf.cmds {
                            draw_cmd(&ui.painter(), Pos2::ZERO, cmd, &font);
                        }
                        for (rect, hit_uid) in &buf.hits {
                            let resp =
                                ui.interact(*rect, Id::unique((hit_uid, "luau_hit")), Sense::click());
                            if resp.clicked() {
                                events
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push((*hit_uid, "click".to_string()));
                            }
                        }
                    }
                },
            );

            // Отложенные команды (SetPos/Center/MakePopup/SetSize/SetTitle
            // после запуска): применить и очистить.
            let pendings = {
                let mut g = ctx.registry.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(s) = g.get_mut(uid) {
                    (
                        s.pending_pos.take(),
                        s.pending_topmost.take(),
                        s.pending_size.take(),
                        s.pending_title.take(),
                    )
                } else {
                    (None, None, None, None)
                }
            };
            if let Some((x, y)) = pendings.0 {
                ctx.ui.ctx().send_viewport_cmd_to(
                    vid,
                    ViewportCommand::OuterPosition(Pos2::new(x, y)),
                );
            }
            if let Some(top) = pendings.1 {
                ctx.ui.ctx().send_viewport_cmd_to(
                    vid,
                    ViewportCommand::WindowLevel(if top {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::Normal
                    }),
                );
            }
            if let Some((w, h)) = pendings.2 {
                ctx.ui
                    .ctx()
                    .send_viewport_cmd_to(vid, ViewportCommand::InnerSize(Vec2::new(w, h)));
            }
            if let Some(title) = pendings.3 {
                ctx.ui.ctx().send_viewport_cmd_to(vid, ViewportCommand::Title(title));
            }

            // Реальные границы + событие "resize" для окна.
            let info = ctx.ui.input(|i| i.raw.viewports.get(&vid).cloned());
            if let Some(info) = info {
                let pp = info.native_pixels_per_point.unwrap_or(1.0);
                if let Some(outer) = info.outer_rect {
                    ctx.registry
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .bounds
                        .insert(
                            uid,
                            (
                                outer.left() / pp,
                                outer.top() / pp,
                                outer.width() / pp,
                                outer.height() / pp,
                            ),
                        );
                }
                if let Some(inner) = info.inner_rect {
                    let (w, h) = (inner.width() / pp, inner.height() / pp);
                    if self.last_sizes.get(&uid) != Some(&(w, h)) {
                        self.last_sizes.insert(uid, (w, h));
                        if let Some(widget) = find_widget(ctx.lua, uid) {
                            emit_resize(ctx.lua, &widget, w as f64, h as f64);
                        }
                    }
                }
            }
        }
    }
}

impl EguiEngine {
    fn draw_widget(&mut self, ctx: &mut EngineCtx, widget: &Table, rect: &Rect) {
        let kind = widget
            .get::<String>("kind")
            .unwrap_or_else(|_| "Panel".to_string());
        let paint_bg = widget.get::<bool>("paint_bg").unwrap_or(true);
        let bg = widget
            .get::<Table>("bg")
            .and_then(|t| read_color(&t))
            .unwrap_or_else(|_| crate::Color::new(43, 43, 43, 255));

        let mut hovered = false;
        let mut clicked = false;

        // Hit-test: кнопки интерактивны (egui сам следит за состоянием мыши).
        if kind == "Button" {
            let id = Id::unique(("luau_button", self.draw_index));
            self.draw_index += 1;
            let resp = ctx.ui.interact(*rect, id, Sense::click());
            hovered = resp.hovered();
            clicked = resp.clicked();
        }

        // Фон (или подсветка при наведении).
        if paint_bg {
            let fill = if hovered {
                lighten(bg, 1.25)
            } else {
                bg
            };
            ctx.ui
                .painter()
                .rect_filled(*rect, CornerRadius::same(2), to_color32(&fill));
        }

        // Заголовок DFrame.
        if kind == "Frame" {
            if let Ok(title) = widget.get::<String>("title") {
                if !title.is_empty() {
                    let bar = Rect::from_min_max(
                        rect.left_top(),
                        Pos2::new(rect.right(), rect.top() + TITLE_BAR_H),
                    );
                    ctx.ui.painter().rect_filled(
                        bar,
                        CornerRadius::same(2),
                        to_color32(&lighten(bg, 0.7)),
                    );
                    ctx.ui.painter().text(
                        bar.center(),
                        Align2::CENTER_CENTER,
                        title,
                        self.font.clone(),
                        Color32::WHITE,
                    );
                }
            }
        }

        // Текст виджета.
        let text = widget.get::<String>("text").unwrap_or_default();
        if !text.is_empty() && (kind == "Button" || kind == "Label") {
            let tc = widget
                .get::<Table>("text_color")
                .and_then(|t| read_color(&t))
                .unwrap_or(crate::Color::WHITE);
            let align = if kind == "Button" {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            let pos = if kind == "Button" {
                rect.center()
            } else {
                Pos2::new(rect.left() + 8.0, rect.center().y)
            };
            ctx.ui
                .painter()
                .text(pos, align, text, self.font.clone(), to_color32(&tc));
        }

        // Paint-колбэк из Lua: draw.* команды рисуются локально внутри rect.
        if let Ok(Some(paint)) = widget.get::<Option<Function>>("Paint") {
            // Лок — только на take; гвард дропается ДО вызова Lua, поэтому
            // draw.* внутри Paint берёт мьютекс свободно (без дедлока).
            let mut pending =
                std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()));
            let res = paint.call::<()>(
                (widget.clone(), rect.width() as f64, rect.height() as f64),
            );
            if let Err(e) = res {
                eprintln!("[luau_ui] Paint() ошибка: {e}");
            }
            pending.extend(
                std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner())),
            );
            let p_at = ctx.ui.painter_at(*rect);
            let font = self.font.clone();
            for cmd in &pending {
                draw_cmd(&p_at, Pos2::ZERO, cmd, &font);
            }
        }

        // Клик: DoClick + слушатели "click".
        if clicked {
            if let Ok(Some(f)) = widget.get::<Option<Function>>("DoClick") {
                if let Err(e) = f.call::<()>(widget.clone()) {
                    eprintln!("[luau_ui] DoClick() ошибка: {e}");
                }
            }
            emit_click(ctx.lua, widget);
        }
    }

    /// Pre-compute кадра окна для closure вьюпорта (задача 07):
    /// команды отрисовки + hit-зоны интерактивных виджетов.
    ///
    /// Lua-колбэки (`Paint`) вызываются ЗДЕСЬ (Haupt-поток); лок очереди —
    /// только на take/push (правило дедлока, см. engine/mod.rs).
    fn compute_window(
        &mut self,
        ctx: &mut EngineCtx,
        widget: &Table,
        parent_rect: Rect,
        out: &mut WindowBuf,
    ) {
        let kind = widget.get::<String>("kind").unwrap_or_default();
        let paint_bg = widget.get::<bool>("paint_bg").unwrap_or(true);
        let bg = widget
            .get::<Table>("bg")
            .and_then(|t| read_color(&t))
            .unwrap_or_else(|_| crate::Color::new(43, 43, 43, 255));

        let mut w = widget.get::<f64>("w").unwrap_or(0.0) as f32;
        let mut h = widget.get::<f64>("h").unwrap_or(0.0) as f32;
        if widget.get::<bool>("size_to_contents").unwrap_or(false) {
            let text = widget.get::<String>("text").unwrap_or_default();
            w = w.max(text.chars().count() as f32 * CHAR_W + LABEL_PAD);
            h = h.max(LABEL_H);
        }

        let dock = widget.get::<Option<String>>("dock").ok().flatten();
        let rect = match dock.as_deref() {
            Some("FILL") => parent_rect,
            Some("TOP") => Rect::from_min_size(
                Pos2::new(parent_rect.left(), parent_rect.top()),
                Vec2::new(parent_rect.width(), h),
            ),
            Some("BOTTOM") => Rect::from_min_size(
                Pos2::new(parent_rect.left(), parent_rect.bottom() - h),
                Vec2::new(parent_rect.width(), h),
            ),
            Some("LEFT") => Rect::from_min_size(
                Pos2::new(parent_rect.left(), parent_rect.top()),
                Vec2::new(w, parent_rect.height()),
            ),
            Some("RIGHT") => Rect::from_min_size(
                Pos2::new(parent_rect.right() - w, parent_rect.top()),
                Vec2::new(w, parent_rect.height()),
            ),
            _ => {
                let x = widget.get::<f64>("x").unwrap_or(0.0) as f32;
                let y = widget.get::<f64>("y").unwrap_or(0.0) as f32;
                Rect::from_min_size(
                    Pos2::new(parent_rect.left() + x, parent_rect.top() + y),
                    Vec2::new(w, h),
                )
            }
        };
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }

        if paint_bg {
            out.cmds.push(DrawCmd::Rect {
                radius: 2.0,
                x: rect.left(),
                y: rect.top(),
                w: rect.width(),
                h: rect.height(),
                color: bg,
            });
        }

        // Заголовок Frame-виджета.
        if kind == "Frame" {
            if let Ok(title) = widget.get::<String>("title") {
                if !title.is_empty() {
                    let bar = Rect::from_min_max(
                        rect.left_top(),
                        Pos2::new(rect.right(), rect.top() + TITLE_BAR_H),
                    );
                    out.cmds.push(DrawCmd::Rect {
                        radius: 2.0,
                        x: bar.left(),
                        y: bar.top(),
                        w: bar.width(),
                        h: bar.height(),
                        color: lighten(bg, 0.7),
                    });
                    out.cmds.push(DrawCmd::Text {
                        x: bar.center().x,
                        y: bar.center().y,
                        text: title,
                        color: crate::Color::new(255, 255, 255, 255),
                        center: true,
                    });
                }
            }
        }

        // Текст Button/Label.
        let text = widget.get::<String>("text").unwrap_or_default();
        if !text.is_empty() && (kind == "Button" || kind == "Label") {
            let tc = widget
                .get::<Table>("text_color")
                .and_then(|t| read_color(&t))
                .unwrap_or(crate::Color::WHITE);
            let center = kind == "Button";
            let pos = if center {
                rect.center()
            } else {
                Pos2::new(rect.left() + 8.0, rect.center().y)
            };
            out.cmds.push(DrawCmd::Text {
                x: pos.x,
                y: pos.y,
                text,
                color: tc,
                center,
            });
        }

        // Paint-колбэк: команды draw.* локально внутри rect.
        if let Ok(Some(paint)) = widget.get::<Option<Function>>("Paint") {
            let mut pending =
                std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()));
            let res = paint.call::<()>(
                (widget.clone(), rect.width() as f64, rect.height() as f64),
            );
            if let Err(e) = res {
                eprintln!("[luau_ui] Paint() ошибка: {e}");
            }
            pending.extend(
                std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner())),
            );
            for cmd in &pending {
                out.cmds.push(offset_cmd(cmd, rect.left(), rect.top()));
            }
        }

        // Hit-зона кнопки (клики в вьюпорте складываются в events).
        if kind == "Button" {
            let uid = widget.get::<u64>("_uid").unwrap_or(0);
            out.hits.push((rect, uid));
        }

        // Дети: у Frame с заголовком контент-область ниже заголовка.
        let is_frame_with_title = kind == "Frame"
            && widget.get::<String>("title").unwrap_or_default().chars().count() > 0;
        let children_area = if is_frame_with_title {
            Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + TITLE_BAR_H),
                Vec2::new(rect.width(), (rect.height() - TITLE_BAR_H).max(0.0)),
            )
        } else {
            rect
        };
        if let Ok(children) = widget.get::<Table>("children") {
            let n = children.len().unwrap_or(0);
            for i in 1..=n {
                if let Ok(child) = children.get::<Table>(i) {
                    self.compute_window(ctx, &child, children_area, out);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Дерево: корни, layout, обход
// ---------------------------------------------------------------------------

/// Снимок глобальной таблицы `_roots` (виджеты без родителя).
fn snapshot_roots(lua: &Lua) -> Vec<Table> {
    let g = lua.globals();
    match g.get::<Table>("_roots") {
        Ok(t) => {
            let n = t.len().unwrap_or(0);
            (1..=n).filter_map(|i| t.get::<Table>(i).ok()).collect()
        }
        Err(_) => Vec::new(),
    }
}

/// Абсолютный rect виджета с учётом родителя, `Dock` и `SizeToContents`.
///
/// Порядок обхода = порядок children (родитель раньше детей — дети рисуются поверх).
/// `WinFrame` в родительском окне НЕ рисуется (у него собственное OS-окно).
fn layout_widget(lua: &Lua, widget: &Table, parent_rect: Rect, out: &mut Vec<(Table, Rect)>) {
    if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
        return;
    }
    // SizeToContents: примерный размер под текст.
    let mut w = widget.get::<f64>("w").unwrap_or(0.0) as f32;
    let mut h = widget.get::<f64>("h").unwrap_or(0.0) as f32;
    if widget.get::<bool>("size_to_contents").unwrap_or(false) {
        let text = widget.get::<String>("text").unwrap_or_default();
        w = w.max(text.chars().count() as f32 * CHAR_W + LABEL_PAD);
        h = h.max(LABEL_H);
    }

    // Позиция: либо absolute x/y относительно родителя, либо Dock.
    let dock = widget.get::<Option<String>>("dock").ok().flatten();
    let rect = match dock.as_deref() {
        Some("FILL") => parent_rect,
        Some("TOP") => Rect::from_min_size(
            Pos2::new(parent_rect.left(), parent_rect.top()),
            Vec2::new(parent_rect.width(), h),
        ),
        Some("BOTTOM") => Rect::from_min_size(
            Pos2::new(parent_rect.left(), parent_rect.bottom() - h),
            Vec2::new(parent_rect.width(), h),
        ),
        Some("LEFT") => Rect::from_min_size(
            Pos2::new(parent_rect.left(), parent_rect.top()),
            Vec2::new(w, parent_rect.height()),
        ),
        Some("RIGHT") => Rect::from_min_size(
            Pos2::new(parent_rect.right() - w, parent_rect.top()),
            Vec2::new(w, parent_rect.height()),
        ),
        _ => {
            let x = widget.get::<f64>("x").unwrap_or(0.0) as f32;
            let y = widget.get::<f64>("y").unwrap_or(0.0) as f32;
            Rect::from_min_size(Pos2::new(parent_rect.left() + x, parent_rect.top() + y), Vec2::new(w, h))
        }
    };
    out.push((widget.clone(), rect));

    // Дети: у Frame с заголовком контент-область ниже заголовка.
    let is_frame_with_title = widget.get::<String>("kind").unwrap_or_default() == "Frame"
        && widget.get::<String>("title").unwrap_or_default().chars().count() > 0;
    let children_area = if is_frame_with_title {
        Rect::from_min_size(
            Pos2::new(rect.left(), rect.top() + TITLE_BAR_H),
            Vec2::new(rect.width(), (rect.height() - TITLE_BAR_H).max(0.0)),
        )
    } else {
        rect
    };

    layout_children(lua, widget, children_area, out);
}

/// Обход children виджета (для главного окна: контент WinFrame = его children).
fn layout_children(lua: &Lua, widget: &Table, parent_rect: Rect, out: &mut Vec<(Table, Rect)>) {
    if let Ok(children) = widget.get::<Table>("children") {
        let n = children.len().unwrap_or(0);
        for i in 1..=n {
            if let Ok(child) = children.get::<Table>(i) {
                layout_widget(lua, &child, parent_rect, out);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// События (pub/sub в Lua-таблицах `_listeners`)
// ---------------------------------------------------------------------------

/// Вызывает слушателя события `"click"` у виджета (DoClick вызывается отдельно).
fn emit_click(lua: &Lua, widget: &Table) {
    emit_each(lua, widget, "click", |f, w| f.call((w.clone(),)));
}

/// Событие `"resize"` у корня: аргументы (self, w, h).
fn emit_resize(lua: &Lua, widget: &Table, w: f64, h: f64) {
    emit_each(lua, widget, "resize", |f, wt| f.call((wt.clone(), w, h)));
}

fn emit_each<F>(lua: &Lua, widget: &Table, event: &str, call: F)
where
    F: Fn(&Function, &Table) -> mlua::Result<()>,
{
    let _ = lua; // lua нужен только для типизации; таблицы уже готовы
    if let Ok(listeners) = widget.get::<Table>("_listeners") {
        if let Ok(list) = listeners.get::<Table>(event) {
            let n = list.len().unwrap_or(0);
            for i in 1..=n {
                if let Ok(f) = list.get::<Function>(i) {
                    if let Err(e) = call(&f, widget) {
                        eprintln!("[luau_ui] слушатель '{event}' ошибка: {e}");
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Команды draw.*
// ---------------------------------------------------------------------------

fn draw_cmd(painter: &Painter, offset: Pos2, cmd: &DrawCmd, font: &FontId) {
    match cmd {
        DrawCmd::Rect { radius, x, y, w, h, color } => {
            let r = Rect::from_min_size(Pos2::new(offset.x + x, offset.y + y), Vec2::new(*w, *h));
            if *radius <= 0.0 {
                painter.rect_filled(r, CornerRadius::ZERO, to_color32(color));
            } else {
                // rect_filled с CornerRadius > 0 рисует скруглённый прямоугольник.
                painter.rect_filled(
                    r,
                    CornerRadius::same(*radius as u8),
                    to_color32(color),
                );
            }
        }
        DrawCmd::Line { x1, y1, x2, y2, color, width } => {
            painter.line(
                vec![Pos2::new(offset.x + x1, offset.y + y1), Pos2::new(offset.x + x2, offset.y + y2)],
                Stroke::new(width.max(1.0), to_color32(color)),
            );
        }
        DrawCmd::Text { x, y, text, color, center } => {
            let align = if *center {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            painter.text(
                Pos2::new(offset.x + x, offset.y + y),
                align,
                text.clone(),
                font.clone(),
                to_color32(color),
            );
        }
    }
}

/// Сдвинуть команду отрисовки на (dx, dy) — для локальных координат Paint().
fn offset_cmd(cmd: &DrawCmd, dx: f32, dy: f32) -> DrawCmd {
    match cmd {
        DrawCmd::Rect { radius, x, y, w, h, color } => DrawCmd::Rect {
            radius: *radius,
            x: x + dx,
            y: y + dy,
            w: *w,
            h: *h,
            color: color.clone(),
        },
        DrawCmd::Line { x1, y1, x2, y2, color, width } => DrawCmd::Line {
            x1: x1 + dx,
            y1: y1 + dy,
            x2: x2 + dx,
            y2: y2 + dy,
            color: color.clone(),
            width: *width,
        },
        DrawCmd::Text { x, y, text, color, center } => DrawCmd::Text {
            x: x + dx,
            y: y + dy,
            text: text.clone(),
            color: color.clone(),
            center: *center,
        },
    }
}

fn lighten(c: crate::Color, k: f32) -> crate::Color {
    let scale = |v: u8| ((v as f32 * k).min(255.0)) as u8;
    crate::Color::new(scale(c.r), scale(c.g), scale(c.b), c.a)
}