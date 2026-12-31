//! Widget painting: background → Paint callbacks from Lua → text; plus the
//! frame pre-compute for secondary windows (`WindowBuf` for egui viewport closures).

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};
use mlua::{Function, Table};

use crate::engine::{DrawCmd, EngineCtx, WindowBuf};
use crate::runtime::convert::{read_color, to_color32};

use super::events::emit_click;
use super::layout::{layout_widget, CHAR_W, LABEL_H, LABEL_PAD, TAB_H, TITLE_BAR_H};
use super::EguiEngine;

/// Side of the DCheckBox checkbox square (px).
const CB_BOX: f32 = 16.0;

impl EguiEngine {
    pub(super) fn draw_widget(
        &mut self,
        ctx: &mut EngineCtx,
        widget: &Table,
        rect: &Rect,
        clip: Option<Rect>,
    ) {
        let kind = widget
            .get::<String>("kind")
            .unwrap_or_else(|_| "Panel".to_string());
        let paint_bg = widget.get::<bool>("paint_bg").unwrap_or(true);
        let bg = widget
            .get::<Table>("bg")
            .and_then(|t| read_color(&t))
            .unwrap_or_else(|_| crate::Color::new(43, 43, 43, 255));
        // Painter with optional clip: DScrollPanel paints children inside the panel.
        let p = match clip {
            Some(c) => ctx.ui.painter_at(c),
            None => ctx.ui.painter().clone(),
        };

        let mut hovered = false;
        let mut clicked = false;

        // Hit-test: buttons and checkboxes are interactive (egui tracks the mouse itself).
        if kind == "Button" || kind == "CheckBox" {
            let id = Id::unique(("luau_button", self.draw_index));
            self.draw_index += 1;
            let resp = ctx.ui.interact(*rect, id, Sense::click());
            hovered = resp.hovered();
            clicked = resp.clicked();
        }

        // Background. The Paint callback REPLACES the widget background (GMod
        // semantics): if Paint is set, do not paint the default background —
        // otherwise its rounding (radius 2) would show through as gray notches
        // in the corners of the Paint background (radius 4).
        let has_paint = widget
            .get::<Option<Function>>("Paint")
            .map(|o| o.is_some())
            .unwrap_or(false);
        if paint_bg && !has_paint && kind != "Sheet" && kind != "ScrollPanel" {
            let fill = if hovered { lighten(bg, 1.25) } else { bg };
            p.rect_filled(*rect, CornerRadius::same(2), to_color32(&fill));
        }

        // DPropertySheet: the row of tab titles. The active panel is laid out
        // separately (layout_widget) and painted as a widget.
        if kind == "Sheet" {
            let sheets = match widget.get::<Table>("sheets") {
                Ok(t) => t,
                Err(_) => return,
            };
            let n = sheets.len().unwrap_or(0);
            let active = widget.get::<u64>("active_sheet").unwrap_or(0);
            if n > 0 {
                let tw = rect.width() / n as f32;
                for i in 1..=n {
                    if let Ok(entry) = sheets.get::<Table>(i as i64) {
                        let title = entry.get::<String>("title").unwrap_or_default();
                        let tr = Rect::from_min_size(
                            Pos2::new(rect.left() + (i as f32 - 1.0) * tw, rect.top()),
                            Vec2::new(tw, TAB_H),
                        );
                        let fill = if i as u64 == active {
                            bg
                        } else {
                            lighten(bg, 0.6)
                        };
                        let id = Id::unique(("luau_tab", self.draw_index, i as u64));
                        self.draw_index += 1;
                        if ctx.ui.interact(tr, id, Sense::click()).clicked() {
                            let _ = widget.set("active_sheet", i as u64);
                        }
                        p.rect_filled(tr, CornerRadius::same(2), to_color32(&fill));
                        p.text(
                            tr.center(),
                            Align2::CENTER_CENTER,
                            title,
                            self.font.clone(),
                            Color32::WHITE,
                        );
                    }
                }
            }
            return;
        }

        // DScrollPanel: children are painted inside the panel with clip and a
        // scroll offset; the mouse wheel over the panel changes scroll_y (stored in the widget).
        if kind == "ScrollPanel" {
            if paint_bg {
                p.rect_filled(*rect, CornerRadius::same(2), to_color32(&bg));
            }
            let id = Id::unique(("luau_scroll", self.draw_index));
            self.draw_index += 1;
            let hovered = ctx.ui.interact(*rect, id, Sense::click()).hovered();
            let mut sy = widget.get::<f64>("scroll_y").unwrap_or(0.0) as f32;
            if hovered {
                // Wheel over the panel: smooth_scroll_delta.y > 0 — scroll down.
                let d = ctx.ui.input(|i| i.smooth_scroll_delta.y);
                sy += d;
            }
            let mut items: Vec<(Table, Rect)> = Vec::new();
            if let Ok(children) = widget.get::<Table>("children") {
                let n = children.len().unwrap_or(0);
                for i in 1..=n {
                    if let Ok(child) = children.get::<Table>(i) {
                        layout_widget(ctx.lua, &child, *rect, &mut items);
                    }
                }
            }
            let content_h = items
                .iter()
                .map(|(_, r)| r.bottom() - rect.top())
                .fold(0.0f32, f32::max);
            sy = sy.clamp(0.0, (content_h - rect.height()).max(0.0));
            let _ = widget.set("scroll_y", sy as f64);
            let clipr = *rect;
            for (child, cr) in &items {
                let shifted = Rect::from_min_size(Pos2::new(cr.left(), cr.top() - sy), cr.size());
                self.draw_widget(ctx, child, &shifted, Some(clipr));
            }
            return;
        }

        // DFrame title.
        if kind == "Frame" {
            if let Ok(title) = widget.get::<String>("title") {
                if !title.is_empty() {
                    let bar = Rect::from_min_max(
                        rect.left_top(),
                        Pos2::new(rect.right(), rect.top() + TITLE_BAR_H),
                    );
                    p.rect_filled(bar, CornerRadius::same(2), to_color32(&lighten(bg, 0.7)));
                    p.text(
                        bar.center(),
                        Align2::CENTER_CENTER,
                        title,
                        self.font.clone(),
                        Color32::WHITE,
                    );
                }
            }
        }

        // DCheckBox: checkbox square + text to its right.
        if kind == "CheckBox" {
            let checked = widget.get::<bool>("checked").unwrap_or(false);
            let bh = rect.height().min(CB_BOX);
            let boxr = Rect::from_min_size(
                Pos2::new(rect.left(), rect.center().y - bh / 2.0),
                Vec2::new(CB_BOX, bh),
            );
            p.rect_stroke(
                boxr,
                CornerRadius::same(2),
                Stroke::new(1.0, Color32::from_gray(120)),
                StrokeKind::Inside,
            );
            if checked {
                p.rect_filled(boxr, CornerRadius::same(2), Color32::WHITE);
                // Checkmark: two lines.
                p.line(
                    vec![
                        Pos2::new(boxr.left() + 3.0, boxr.center().y + 2.0),
                        Pos2::new(boxr.left() + 7.0, boxr.bottom() - 3.0),
                    ],
                    Stroke::new(2.0, Color32::BLACK),
                );
                p.line(
                    vec![
                        Pos2::new(boxr.left() + 7.0, boxr.bottom() - 3.0),
                        Pos2::new(boxr.right() - 3.0, boxr.top() + 3.0),
                    ],
                    Stroke::new(2.0, Color32::BLACK),
                );
            }
        }

        // Paint callback from Lua (GMod semantics: Paint draws the widget's
        // background/frame, its own content — text — is painted ON TOP). Order
        // as in the module header: background → Paint → text.
        //
        // IMPORTANT about coordinates: `draw.*` from Lua are widget-local
        // (0,0 = the rect's top-left). `painter_at` only CLIPS, it does not
        // shift coordinates, so offset = rect.left_top() (it used to be
        // Pos2::ZERO — commands flew to the screen's top-left and were clipped
        // by someone else's clip).
        if let Ok(Some(paint)) = widget.get::<Option<Function>>("Paint") {
            // The lock is only for take; the guard drops BEFORE the Lua call,
            // so draw.* inside Paint takes the mutex freely (no deadlock).
            let mut pending =
                std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()));
            let res = paint.call::<()>((widget.clone(), rect.width() as f64, rect.height() as f64));
            if let Err(e) = res {
                eprintln!("[luau_ui] Paint() error: {e}");
            }
            pending.extend(std::mem::take(
                &mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()),
            ));
            let font = self.font.clone();
            for cmd in &pending {
                draw_cmd(&p, rect.left_top(), cmd, &font);
            }
        }

        // Widget text (painted on top of the Paint background).
        let text = widget.get::<String>("text").unwrap_or_default();
        if !text.is_empty() && (kind == "Button" || kind == "Label" || kind == "CheckBox") {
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
            } else if kind == "CheckBox" {
                Pos2::new(rect.left() + CB_BOX + 6.0, rect.center().y)
            } else {
                Pos2::new(rect.left() + 8.0, rect.center().y)
            };
            p.text(pos, align, text, self.font.clone(), to_color32(&tc));
        }

        // Click: the checkbox toggles its state; DoClick + "click" listeners.
        if clicked {
            if kind == "CheckBox" {
                let c = widget.get::<bool>("checked").unwrap_or(false);
                let _ = widget.set("checked", !c);
            }
            if let Ok(Some(f)) = widget.get::<Option<Function>>("DoClick") {
                if let Err(e) = f.call::<()>(widget.clone()) {
                    eprintln!("[luau_ui] DoClick() error: {e}");
                }
            }
            emit_click(ctx.lua, widget);
        }
    }

    /// Pre-compute of a window frame for the viewport closure (task 07):
    /// draw commands + hit zones of interactive widgets.
    ///
    /// Lua callbacks (`Paint`) are called HERE (main thread); the queue lock —
    /// only for take/push (deadlock rule, see engine/mod.rs).
    pub(super) fn compute_window(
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

        // Background. The Paint callback replaces the widget background (as in
        // draw_widget): otherwise the default background (radius 2) shows
        // through as gray notches in the corners of the rounded Paint background
        // (radius 4).
        let has_paint = widget
            .get::<Option<Function>>("Paint")
            .map(|o| o.is_some())
            .unwrap_or(false);
        if paint_bg && !has_paint && kind != "Sheet" && kind != "ScrollPanel" {
            out.cmds.push(DrawCmd::Rect {
                radius: 2.0,
                x: rect.left(),
                y: rect.top(),
                w: rect.width(),
                h: rect.height(),
                color: bg,
            });
        }

        // Frame widget title.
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
                        align: 1,
                    });
                }
            }
        }

        // Paint callback: draw.* commands are local inside the rect. Before
        // text — the widget text must lie on top of the Paint background
        // (see draw_widget).
        if let Ok(Some(paint)) = widget.get::<Option<Function>>("Paint") {
            let mut pending =
                std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()));
            let res = paint.call::<()>((widget.clone(), rect.width() as f64, rect.height() as f64));
            if let Err(e) = res {
                eprintln!("[luau_ui] Paint() error: {e}");
            }
            pending.extend(std::mem::take(
                &mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()),
            ));
            for cmd in &pending {
                out.cmds.push(offset_cmd(cmd, rect.left(), rect.top()));
            }
        }

        // Button/Label text (on top of the Paint background).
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
                align: if center { 1 } else { 0 },
            });
        }

        // Button hit zone (clicks in the viewport are folded into events).
        if kind == "Button" {
            let uid = widget.get::<u64>("_uid").unwrap_or(0);
            out.hits.push((rect, uid));
        }

        // Children: for a Frame with a title the content area is below the title.
        let is_frame_with_title = kind == "Frame"
            && widget
                .get::<String>("title")
                .unwrap_or_default()
                .chars()
                .count()
                > 0;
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
// draw.* commands
// ---------------------------------------------------------------------------

pub(super) fn draw_cmd(painter: &Painter, offset: Pos2, cmd: &DrawCmd, font: &FontId) {
    match cmd {
        DrawCmd::Rect {
            radius,
            x,
            y,
            w,
            h,
            color,
        } => {
            let r = Rect::from_min_size(Pos2::new(offset.x + x, offset.y + y), Vec2::new(*w, *h));
            if *radius <= 0.0 {
                painter.rect_filled(r, CornerRadius::ZERO, to_color32(color));
            } else {
                // rect_filled with CornerRadius > 0 paints a rounded rectangle.
                painter.rect_filled(r, CornerRadius::same(*radius as u8), to_color32(color));
            }
        }
        DrawCmd::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
        } => {
            painter.line(
                vec![
                    Pos2::new(offset.x + x1, offset.y + y1),
                    Pos2::new(offset.x + x2, offset.y + y2),
                ],
                Stroke::new(width.max(1.0), to_color32(color)),
            );
        }
        DrawCmd::Text {
            x,
            y,
            text,
            color,
            align,
        } => {
            let anchor = match *align {
                1 => Align2::CENTER_CENTER,
                2 => Align2::RIGHT_CENTER,
                _ => Align2::LEFT_CENTER,
            };
            painter.text(
                Pos2::new(offset.x + x, offset.y + y),
                anchor,
                text.clone(),
                font.clone(),
                to_color32(color),
            );
        }
    }
}

/// Shift a draw command by (dx, dy) — for Paint() local coordinates.
fn offset_cmd(cmd: &DrawCmd, dx: f32, dy: f32) -> DrawCmd {
    match cmd {
        DrawCmd::Rect {
            radius,
            x,
            y,
            w,
            h,
            color,
        } => DrawCmd::Rect {
            radius: *radius,
            x: x + dx,
            y: y + dy,
            w: *w,
            h: *h,
            color: color.clone(),
        },
        DrawCmd::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
        } => DrawCmd::Line {
            x1: x1 + dx,
            y1: y1 + dy,
            x2: x2 + dx,
            y2: y2 + dy,
            color: color.clone(),
            width: *width,
        },
        DrawCmd::Text {
            x,
            y,
            text,
            color,
            align,
        } => DrawCmd::Text {
            x: x + dx,
            y: y + dy,
            text: text.clone(),
            color: color.clone(),
            align: *align,
        },
    }
}

fn lighten(c: crate::Color, k: f32) -> crate::Color {
    let scale = |v: u8| ((v as f32 * k).min(255.0)) as u8;
    crate::Color::new(scale(c.r), scale(c.g), scale(c.b), c.a)
}
