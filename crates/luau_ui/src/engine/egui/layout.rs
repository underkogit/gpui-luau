//! Widget tree layout: absolute rects honoring the parent,
//! `Dock` and `SizeToContents` (the model lives in Luau, Rust only computes rects).

use super::events::emit_resize;
use eframe::egui::{Pos2, Rect, Vec2};
use mlua::{Function, Lua, Table};

/// Title bar height of a `DFrame` (px).
pub(super) const TITLE_BAR_H: f32 = 24.0;
/// Approximate character width (proportional 14px font) for SizeToContents.
pub(super) const CHAR_W: f32 = 7.5;
pub(super) const LABEL_PAD: f32 = 16.0;
pub(super) const LABEL_H: f32 = 24.0;
/// DPropertySheet tab title row height (px).
pub(super) const TAB_H: f32 = 24.0;

// ---------------------------------------------------------------------------
// Tree: roots, layout, walk
// ---------------------------------------------------------------------------

/// Snapshot of the global `_roots` table (widgets without a parent).
pub(super) fn snapshot_roots(lua: &Lua) -> Vec<Table> {
    let g = lua.globals();
    match g.get::<Table>("_roots") {
        Ok(t) => {
            let n = t.len().unwrap_or(0);
            (1..=n).filter_map(|i| t.get::<Table>(i).ok()).collect()
        }
        Err(_) => Vec::new(),
    }
}

/// Absolute rect of a widget honoring parent, `Dock` and `SizeToContents`.
///
/// Walk order = children order (parent before children — children paint on top).
/// A `WinFrame` inside a parent window is NOT painted (it has its own OS window).
pub(super) fn layout_widget(
    lua: &Lua,
    widget: &Table,
    parent_rect: Rect,
    out: &mut Vec<(Table, Rect)>,
) {
    if widget.get::<String>("kind").unwrap_or_default() == "WinFrame" {
        return;
    }
    // SizeToContents: approximate size for text.
    let mut w = widget.get::<f64>("w").unwrap_or(0.0) as f32;
    let mut h = widget.get::<f64>("h").unwrap_or(0.0) as f32;
    if widget.get::<bool>("size_to_contents").unwrap_or(false) {
        let text = widget.get::<String>("text").unwrap_or_default();
        w = w.max(text.chars().count() as f32 * CHAR_W + LABEL_PAD);
        h = h.max(LABEL_H);
    }

    // Position: either absolute x/y relative to the parent, or Dock.
    let dock = widget.get::<Option<String>>("dock").ok().flatten();
    let rect = match dock.as_deref() {
        // FILL = parent rect minus the space reserved by sibling docks
        // (GMod semantics: TOP/BOTTOM/LEFT/RIGHT siblings take their strip,
        // FILL gets the remainder).
        Some("FILL") => {
            let mut top = 0.0f32;
            let mut bot = 0.0f32;
            let mut lft = 0.0f32;
            let mut rgt = 0.0f32;
            let uid = widget.get::<u64>("_uid").unwrap_or(0);
            // Effective sibling size: SizeToContents widgets compute their
            // size during layout, their w/h fields stay 0 — mirror the same
            // computation here so the reserved strip is not empty.
            let eff = |ch: &Table| -> (f32, f32) {
                let w = ch.get::<f64>("w").unwrap_or(0.0) as f32;
                let h = ch.get::<f64>("h").unwrap_or(0.0) as f32;
                if ch.get::<bool>("size_to_contents").unwrap_or(false) {
                    let text = ch.get::<String>("text").unwrap_or_default();
                    (
                        w.max(text.chars().count() as f32 * CHAR_W + LABEL_PAD),
                        h.max(LABEL_H),
                    )
                } else {
                    (w, h)
                }
            };
            if let Ok(Some(parent)) = widget.get::<Option<Table>>("parent") {
                if let Ok(children) = parent.get::<Table>("children") {
                    let n = children.len().unwrap_or(0);
                    for i in 1..=n {
                        if let Ok(ch) = children.get::<Table>(i) {
                            if ch.get::<u64>("_uid").unwrap_or(0) == uid {
                                continue;
                            }
                            match ch.get::<Option<String>>("dock").ok().flatten().as_deref() {
                                Some("TOP") => {
                                    let (_, h) = eff(&ch);
                                    top += h;
                                }
                                Some("BOTTOM") => {
                                    let (_, h) = eff(&ch);
                                    bot += h;
                                }
                                Some("LEFT") => {
                                    let (w, _) = eff(&ch);
                                    lft += w;
                                }
                                Some("RIGHT") => {
                                    let (w, _) = eff(&ch);
                                    rgt += w;
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            Rect::from_min_size(
                Pos2::new(parent_rect.left() + lft, parent_rect.top() + top),
                Vec2::new(
                    (parent_rect.width() - lft - rgt).max(0.0),
                    (parent_rect.height() - top - bot).max(0.0),
                ),
            )
        }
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
    out.push((widget.clone(), rect));

    // Resize event: when the widget rect changes (window resize, dock change),
    // record the new size and notify: the `OnSizeChanged` hook (user classes,
    // analogous to `Paint`) and the "resize" pub/sub listeners.
    let (rw, rh) = (rect.width() as f64, rect.height() as f64);
    let prev = widget
        .get::<f64>("rect_w")
        .ok()
        .zip(widget.get::<f64>("rect_h").ok());
    let _ = widget.set("rect_w", rw);
    let _ = widget.set("rect_h", rh);
    let _ = widget.set("rect_x", rect.left() as f64);
    let _ = widget.set("rect_y", rect.top() as f64);
    if let Some((pw, ph)) = prev {
        if pw != rw || ph != rh {
            if let Ok(Some(f)) = widget.get::<Option<Function>>("OnSizeChanged") {
                let _ = f.call::<()>((widget.clone(), rw, rh));
            }
            emit_resize(lua, widget, rw, rh);
        }
    }

    let kind = widget.get::<String>("kind").unwrap_or_default();

    // Sheet (tabs): only the active tab's panel goes into the tree,
    // below the title row; the other tabs are not laid out.
    if kind == "Sheet" {
        let active = widget.get::<u64>("active_sheet").unwrap_or(0);
        let sheets = match widget.get::<Table>("sheets") {
            Ok(t) => t,
            Err(_) => return,
        };
        let n = sheets.len().unwrap_or(0);
        if active >= 1 && active <= n as u64 {
            if let Ok(entry) = sheets.get::<Table>(active as i64) {
                if let Ok(panel) = entry.get::<Table>("panel") {
                    let area = Rect::from_min_size(
                        Pos2::new(rect.left(), rect.top() + TAB_H),
                        Vec2::new(rect.width(), (rect.height() - TAB_H).max(0.0)),
                    );
                    layout_widget(lua, &panel, area, out);
                }
            }
        }
        return;
    }

    // Children: for a Frame with a title the content area is below the title.
    let is_frame_with_title = (kind == "Frame" || kind == "WinFrame")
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

    // Margin: inset of the content area (children and Dock live inside it,
    // GMod Panel margin semantics). Paint still receives the full rect.
    let (ml, mt, mr, mb) = (
        widget.get::<f64>("margin_l").unwrap_or(0.0) as f32,
        widget.get::<f64>("margin_t").unwrap_or(0.0) as f32,
        widget.get::<f64>("margin_r").unwrap_or(0.0) as f32,
        widget.get::<f64>("margin_b").unwrap_or(0.0) as f32,
    );
    let children_area = Rect::from_min_size(
        Pos2::new(children_area.left() + ml, children_area.top() + mt),
        Vec2::new(
            (children_area.width() - ml - mr).max(0.0),
            (children_area.height() - mt - mb).max(0.0),
        ),
    );

    layout_children(lua, widget, children_area, out);
}

/// A widget is a descendant of a DScrollPanel at any level (the parent paints it with clip).
pub(super) fn has_scrolled_parent(widget: &Table) -> bool {
    let mut cur = widget.clone();
    for _ in 0..32 {
        let parent = match cur.get::<Option<Table>>("parent") {
            Ok(Some(p)) => p,
            _ => return false,
        };
        if parent.get::<String>("kind").unwrap_or_default() == "ScrollPanel" {
            return true;
        }
        cur = parent;
    }
    false
}

/// Walk a widget's children (for the main window: WinFrame content = its children).
pub(super) fn layout_children(
    lua: &Lua,
    widget: &Table,
    parent_rect: Rect,
    out: &mut Vec<(Table, Rect)>,
) {
    if let Ok(children) = widget.get::<Table>("children") {
        let n = children.len().unwrap_or(0);
        for i in 1..=n {
            if let Ok(child) = children.get::<Table>(i) {
                layout_widget(lua, &child, parent_rect, out);
            }
        }
    }
}
