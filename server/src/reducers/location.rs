use spacetimedb::{reducer, ReducerContext, Table};

use crate::reducers::editor::require_editor;
use crate::tables::{part, location, Location};
use crate::validate::{clean_name, clean_text, same_name, would_cycle, MAX_LONG_LEN};

/// Max tree depth walked when checking for cycles.
const MAX_DEPTH: usize = 64;

fn check_parent(ctx: &ReducerContext, parent_id: u64) -> Result<(), String> {
    if parent_id != 0 && ctx.db.location().id().find(parent_id).is_none() {
        return Err(format!("Parent location {parent_id} does not exist"));
    }
    Ok(())
}

fn check_sibling_name(ctx: &ReducerContext, parent_id: u64, name: &str, self_id: u64) -> Result<(), String> {
    let clash = ctx
        .db
        .location()
        .parent_id()
        .filter(parent_id)
        .any(|t| t.id != self_id && same_name(&t.name, name));
    if clash {
        return Err(format!("A location named \"{name}\" already exists at this level"));
    }
    Ok(())
}

/// Inserts a location. Shared with seeding; returns the new id.
pub fn insert_location(
    ctx: &ReducerContext,
    name: &str,
    parent_id: u64,
    description: &str,
    sort_order: i32,
) -> Result<u64, String> {
    let name = clean_name(name, "Location")?;
    let description = clean_text(description, MAX_LONG_LEN, "Description")?;
    check_parent(ctx, parent_id)?;
    check_sibling_name(ctx, parent_id, &name, 0)?;
    let row = ctx.db.location().insert(Location { id: 0, name, parent_id, description, sort_order });
    Ok(row.id)
}

/// Creates a storage location. `parent_id` 0 makes it top-level.
#[reducer]
pub fn create_location(
    ctx: &ReducerContext,
    name: String,
    parent_id: u64,
    description: String,
    sort_order: i32,
) -> Result<(), String> {
    require_editor(ctx)?;
    insert_location(ctx, &name, parent_id, &description, sort_order).map(|_| ())
}

/// Renames, re-describes or moves a location. Moving under itself or a descendant is rejected.
#[reducer]
pub fn update_location(
    ctx: &ReducerContext,
    id: u64,
    name: String,
    parent_id: u64,
    description: String,
    sort_order: i32,
) -> Result<(), String> {
    require_editor(ctx)?;
    let existing = ctx.db.location().id().find(id).ok_or(format!("Location {id} does not exist"))?;
    let name = clean_name(&name, "Location")?;
    let description = clean_text(&description, MAX_LONG_LEN, "Description")?;
    check_parent(ctx, parent_id)?;
    if would_cycle(id, parent_id, MAX_DEPTH, |n| ctx.db.location().id().find(n).map(|t| t.parent_id)) {
        return Err("A location cannot be moved under itself or one of its sub-locations".into());
    }
    check_sibling_name(ctx, parent_id, &name, id)?;
    ctx.db.location().id().update(Location { name, parent_id, description, sort_order, ..existing });
    Ok(())
}

/// Deletes a location. Blocked while it has sub-locations or parts.
#[reducer]
pub fn delete_location(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    if ctx.db.location().id().find(id).is_none() {
        return Err(format!("Location {id} does not exist"));
    }
    let children = ctx.db.location().parent_id().filter(id).count();
    let parts = ctx.db.part().location_id().filter(id).count();
    if children > 0 || parts > 0 {
        return Err(format!(
            "Cannot delete: location has {children} sub-location(s) and {parts} part(s). Move or delete them first."
        ));
    }
    ctx.db.location().id().delete(id);
    Ok(())
}
