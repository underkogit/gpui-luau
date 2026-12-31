//! Secondary windows: launch/update/close egui viewports (task 07).
//!
//! Window content is PRE-COMPUTED in the main pass (Lua lives there):
//! `compute_window` collects `WindowBuf { cmds, hits }` into `buffers`. The
//! egui viewport closure (`show_viewport_deferred`) must be
//! `Send + Sync + 'static`, while `mlua::Lua` is not — so the closure only
//! plays back the buffer and folds clicks into `events`
//! (dispatched by `Runtime::drain_events`).

use eframe::egui::{
    FontId, Id, Pos2, Rect, Sense, Vec2, ViewportBuilder, ViewportCommand, ViewportId, WindowLevel,
};

use crate::engine::{EngineCtx, WindowBuf};
use crate::runtime::find_widget;

use super::draw::draw_cmd;
use super::events::emit_resize;
use super::EguiEngine;

impl EguiEngine {
    /// Launch/update/close viewports of secondary windows (task 07).
    ///
    /// Window content is PRE-COMPUTED in the main pass (Lua lives there):
    /// `compute_window` collects `WindowBuf { cmds, hits }` into `buffers`.
    /// The egui viewport closure (`show_viewport_deferred`) must be
    /// `Send + Sync + 'static`, while `mlua::Lua` is not — so the closure
    /// only plays back the buffer and folds clicks into `events`
    /// (dispatched by `Runtime::drain_events`).
    pub(super) fn manage_viewports(&mut self, ctx: &mut EngineCtx) {
        let secondary: Vec<u64> = {
            let g = ctx.registry.lock().unwrap_or_else(|e| e.into_inner());
            g.secondary_launched()
        };

        // --- close: window removed from registry -> close viewport ------------------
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
                ctx.buffers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&uid);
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

            // Pre-compute the window buffer (Lua callbacks inside — in the main pass).
            if let Some(widget) = find_widget(ctx.lua, uid) {
                let mut buf = WindowBuf::default();
                self.compute_window(
                    ctx,
                    &widget,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(spec.w, spec.h)),
                    &mut buf,
                );
                ctx.buffers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(uid, buf);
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
            ctx.ui
                .ctx()
                .show_viewport_deferred(vid, builder, move |ui, _class| {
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
                            let resp = ui.interact(
                                *rect,
                                Id::unique((hit_uid, "luau_hit")),
                                Sense::click(),
                            );
                            if resp.clicked() {
                                events
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .push((*hit_uid, "click".to_string()));
                            }
                        }
                    }
                });

            // Deferred commands (SetPos/Center/MakePopup/SetSize/SetTitle
            // after launch): apply and clear.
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
                ctx.ui
                    .ctx()
                    .send_viewport_cmd_to(vid, ViewportCommand::OuterPosition(Pos2::new(x, y)));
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
                ctx.ui
                    .ctx()
                    .send_viewport_cmd_to(vid, ViewportCommand::Title(title));
            }

            // Real bounds + "resize" event for the window.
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
