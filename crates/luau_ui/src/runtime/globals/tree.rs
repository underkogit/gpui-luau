//! Operations on the widget tree: detaching from parent/roots
//! (`detach` for `Remove`/`SetParent`) and search/removal by `_uid`.

use mlua::{Lua, Table, Value};

// ---------------------------------------------------------------------------
// Detaching from the tree (Remove / SetParent)
// ---------------------------------------------------------------------------

pub(super) fn detach(lua: &Lua, widget: &Table) -> mlua::Result<()> {
    let uid = widget.get::<u64>("_uid")?;
    if let Some(parent) = widget.get::<Option<Table>>("parent")? {
        if let Ok(children) = parent.get::<Table>("children") {
            if let Some(i) = find_index(&children, uid)? {
                remove_at(&children, i)?;
            }
        }
        widget.set("parent", Value::Nil)?;
    } else if let Ok(roots) = lua.globals().get::<Table>("_roots") {
        if let Some(i) = find_index(&roots, uid)? {
            remove_at(&roots, i)?;
        }
    }
    Ok(())
}

/// Find the 1-based index of the widget with the given `_uid` in an array-table.
fn find_index(list: &Table, uid: u64) -> mlua::Result<Option<i64>> {
    let n = list.len().unwrap_or(0);
    for i in 1..=n {
        if let Ok(item) = list.get::<Table>(i) {
            if item.get::<u64>("_uid").unwrap_or(u64::MAX) == uid {
                return Ok(Some(i));
            }
        }
    }
    Ok(None)
}

/// Remove the element at 1-based index `i` (shift the tail, like table.remove).
fn remove_at(list: &Table, i: i64) -> mlua::Result<()> {
    let n = list.len().unwrap_or(0);
    for j in i..n {
        let nxt = list.get::<Value>(j + 1)?;
        list.set(j, nxt)?;
    }
    list.set(n, Value::Nil)?;
    Ok(())
}
