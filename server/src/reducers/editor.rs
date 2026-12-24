//! Write access. Every table is readable by anyone; every reducer that changes data first calls
//! [`require_editor`]. Admins manage the `editor` table.
//!
//! **Currently open:** [`require_editor`] lets every identity write, and `my_access` reports
//! "editor" for anyone not in the table. The `editor` table and admin reducers are kept (so the
//! schema is unchanged) and enforcement can be switched back on in [`require_editor`] and `my_access`.
//!
//! Bootstrapping: a fresh database makes its publisher an admin in `init`. A database that
//! already existed before access control can be claimed once with `claim_admin`, which only works
//! while the `editor` table is empty.
//!
//! The `editor` table is private. Clients learn their own role from `my_access`, and admins see
//! the full list through `editor_list`.

use spacetimedb::{reducer, view, Identity, ReducerContext, SpacetimeType, Table, ViewContext};

use crate::tables::{editor, editor__view, Editor};
use crate::validate::{clean_text, MAX_NAME_LEN};

/// The caller's own access level.
#[derive(SpacetimeType)]
pub struct MyAccess {
    /// "admin", "editor" or "read-only".
    pub role: String,
    /// The caller's editor name (empty when read-only).
    pub name: String,
    /// True while nobody is an editor, i.e. `claim_admin` would succeed.
    pub unclaimed: bool,
}

/// Exactly one row: the caller's role.
#[view(accessor = my_access, public)]
pub fn my_access(ctx: &ViewContext) -> Option<MyAccess> {
    let me = ctx.db.editor().identity().find(ctx.sender());
    Some(MyAccess {
        role: match &me {
            Some(e) if e.admin => "admin",
            // Write access is open to everyone (see module docs), so non-editors can write too.
            _ => "editor",
        }
        .into(),
        name: me.map(|e| e.name).unwrap_or_default(),
        unclaimed: ctx.db.editor().count() == 0,
    })
}

/// Every editor, but only for admins. Empty for everyone else.
#[view(accessor = editor_list, public)]
pub fn editor_list(ctx: &ViewContext) -> Vec<Editor> {
    match ctx.db.editor().identity().find(ctx.sender()) {
        Some(e) if e.admin => ctx.db.editor().admin().filter(true).chain(ctx.db.editor().admin().filter(false)).collect(),
        _ => Vec::new(),
    }
}

/// Call it first in every reducer that writes. Write access is currently open to everyone, so it
/// always succeeds. To enforce the `editor` table again, fail when the caller isn't in it.
pub fn require_editor(_ctx: &ReducerContext) -> Result<(), String> {
    Ok(())
}

fn require_admin(ctx: &ReducerContext) -> Result<(), String> {
    match ctx.db.editor().identity().find(ctx.sender()) {
        Some(e) if e.admin => Ok(()),
        _ => Err("Only an admin can manage editors".into()),
    }
}

fn admin_count(ctx: &ReducerContext) -> usize {
    ctx.db.editor().iter().filter(|e| e.admin).count()
}

/// Adds `identity` as an editor (admin or not). Used by `init` too.
pub fn insert_editor(ctx: &ReducerContext, identity: Identity, name: &str, admin: bool) -> Result<(), String> {
    let name = clean_text(name, MAX_NAME_LEN, "Name")?;
    ctx.db.editor().insert(Editor { identity, name, admin, added_at: ctx.timestamp, added_by: ctx.sender() });
    log::info!("Editor added: {identity} (admin: {admin})");
    Ok(())
}

/// Makes the caller the first admin. Only works while there are no editors at all.
#[reducer]
pub fn claim_admin(ctx: &ReducerContext, name: String) -> Result<(), String> {
    if ctx.db.editor().count() > 0 {
        return Err("This catalog already has editors; ask an admin to add you".into());
    }
    insert_editor(ctx, ctx.sender(), &name, true)
}

/// Adds an editor, or updates the name / admin flag of an existing one.
#[reducer]
pub fn set_editor(ctx: &ReducerContext, identity: Identity, name: String, admin: bool) -> Result<(), String> {
    require_admin(ctx)?;
    match ctx.db.editor().identity().find(identity) {
        None => insert_editor(ctx, identity, &name, admin),
        Some(existing) => {
            if existing.admin && !admin && admin_count(ctx) == 1 {
                return Err("Can't remove the last admin".into());
            }
            let name = clean_text(&name, MAX_NAME_LEN, "Name")?;
            ctx.db.editor().identity().update(Editor { name, admin, ..existing });
            Ok(())
        }
    }
}

/// Removes an editor (back to read-only). The last admin can't be removed.
#[reducer]
pub fn remove_editor(ctx: &ReducerContext, identity: Identity) -> Result<(), String> {
    require_admin(ctx)?;
    let existing = ctx.db.editor().identity().find(identity).ok_or(format!("{identity} is not an editor"))?;
    if existing.admin && admin_count(ctx) == 1 {
        return Err("Can't remove the last admin".into());
    }
    ctx.db.editor().identity().delete(identity);
    log::info!("Editor removed: {identity}");
    Ok(())
}
