//! События: pub/sub в Lua-таблицах `_listeners` ("click", "resize").

use mlua::{Function, Lua, Table};

// ---------------------------------------------------------------------------
// События (pub/sub в Lua-таблицах `_listeners`)
// ---------------------------------------------------------------------------

/// Вызывает слушателя события `"click"` у виджета (DoClick вызывается отдельно).
pub(super) fn emit_click(lua: &Lua, widget: &Table) {
    emit_each(lua, widget, "click", |f, w| f.call((w.clone(),)));
}

/// Событие `"resize"` у корня: аргументы (self, w, h).
pub(super) fn emit_resize(lua: &Lua, widget: &Table, w: f64, h: f64) {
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
