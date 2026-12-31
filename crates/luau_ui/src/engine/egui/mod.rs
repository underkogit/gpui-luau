//! **egui/eframe** backend (immediate-mode).
//!
//! Every frame (`Engine::render`):
//! 1. snapshots the widget tree from Luau (the global `_roots` table);
//! 2. computes absolute rects (parent + `SetPos`/`Dock`/`SizeToContents`);
//! 3. paints: background → `Paint(self,w,h)` callbacks from Lua (`draw.*`
//!    commands from the queue) → text → click hit-test (`DoClick` / `"click"`
//!    listeners);
//! 4. updates the window size (a `"resize"` event for roots).
//!
//! The model lives in Luau (see `Temp/03_api_design.md` §7): Rust only reads
//! the tables and paints. Lua callback errors are printed to stderr; render
//! does not crash.

mod draw;
mod events;
pub mod images;
mod layout;
mod viewports;

use std::collections::{HashMap, HashSet};

use eframe::egui::{CornerRadius, FontId, Pos2, Rect};
use mlua::{Function, Table};

use crate::engine::{DrawCmd, Engine, EngineCtx};
use crate::runtime::convert::{read_color, to_color32};

use self::draw::draw_cmd;
use self::events::emit_resize;
use self::layout::{has_scrolled_parent, layout_children, layout_widget, snapshot_roots};

#[derive(Default)]
pub struct EguiEngine {
    font: FontId,
    last_screen: Option<(f32, f32)>,
    /// Unique per-frame widget counter (stable while the tree does not change).
    draw_index: usize,
    /// uids of launched secondary windows (viewports) that we already created.
    known_viewports: HashSet<u64>,
    /// Last known inner size of each secondary window (for "resize").
    last_sizes: HashMap<u64, (f32, f32)>,
    /// Persistent draw.* commands outside Paint callbacks: taken from the
    /// queue once and repainted every frame (viewport-absolute coordinates).
    static_cmds: Vec<DrawCmd>,
}

impl EguiEngine {
    pub fn new() -> Self {
        Self {
            font: FontId::default(),
            last_screen: None,
            draw_index: 0,
            known_viewports: HashSet::new(),
            last_sizes: HashMap::new(),
            static_cmds: Vec::new(),
        }
    }
}

impl Engine for EguiEngine {
    fn render(&mut self, ctx: &mut EngineCtx) {
        self.draw_index = 0;

        // --- window size -> ScreenSize() + "resize" event -------------------
        // clip_rect is the full painted area (the frame background uses it);
        // min_rect can be smaller (panel frame margins) and would leave an
        // unpainted strip at the edges. Layout and background must agree.
        let clip = ctx.ui.clip_rect();
        let screen = clip.size();
        let (sw, sh) = (screen.x.max(1.0), screen.y.max(1.0));
        if let Ok(mut g) = ctx.screen_size.lock() {
            *g = (sw, sh);
        }

        // --- cursor position -> gui.MousePos() / input.GetCursorPos() -------
        // Client-area coordinates; 0,0 when the pointer is not visible.
        let pos = ctx.ui.ctx().input(|i| i.pointer.latest_pos());
        if let Ok(mut m) = ctx.mouse_pos.lock() {
            match pos {
                Some(p) => *m = (p.x, p.y),
                None => *m = (0.0, 0.0),
            }
        }
        let resized = self
            .last_screen
            .map(|s| (s.0 - sw).abs() > 0.5 || (s.1 - sh).abs() > 0.5)
            .unwrap_or(true);
        self.last_screen = Some((sw, sh));

        // --- 1. roots snapshot --------------------------------------------------
        let roots = snapshot_roots(ctx.lua);

        // --- 2. layout: flat list (widget, absolute rect) ---------------
        // A WinFrame in the main tree is NOT painted as a widget: the main
        // window = its children in the full window rect; secondary WinFrames
        // live in their own viewports.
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
                    // Main window background = the WinFrame's own bg (GMod frame look).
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
                        Rect::from_min_size(clip.min, screen),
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

        // --- 3. painting ------------------------------------------------------
        if resized {
            for root in &roots {
                emit_resize(ctx.lua, root, sw as f64, sh as f64);
            }
        }

        // Think hook (GMod semantics): called every frame for every widget
        // that is laid out this frame, i.e. visible on screen. Errors are
        // reported like Paint errors, the frame keeps running.
        for (widget, _rect) in &flat {
            if let Ok(Some(think)) = widget.get::<Option<Function>>("Think") {
                if let Err(e) = think.call::<()>((widget.clone(),)) {
                    eprintln!("[luau_ui] Think() error: {e}");
                }
            }
        }

        for (widget, rect) in &flat {
            if rect.width() <= 0.0 || rect.height() <= 0.0 {
                continue;
            }
            // DScrollPanel children are painted inside the parent (with the
            // panel's clip), so they are skipped in the general loop.
            if has_scrolled_parent(widget) {
                continue;
            }
            self.draw_widget(ctx, widget, rect, None);
        }

        // Queue tail (draw.* outside Paint callbacks) — painted AFTER the
        // widgets, so it is not covered by their backgrounds; coordinates are
        // viewport-absolute (0,0 = client top-left). The commands are kept in
        // `static_cmds` and repainted every frame (persistent, GMod-like);
        // the lock is only for take, the guard drops at the end of the
        // expression.
        let taken = std::mem::take(&mut *ctx.queue.lock().unwrap_or_else(|e| e.into_inner()));
        self.static_cmds.extend(taken);
        let font = self.font.clone();
        let painter = ctx.ui.painter();
        for cmd in &self.static_cmds {
            draw_cmd(&painter, Pos2::ZERO, cmd, &font);
        }

        // --- 4. secondary windows: viewports + buffers + commands + closes ---------
        self.manage_viewports(ctx);
    }
}
