use spacetimedb::{reducer, ReducerContext, Table};

use crate::reducers::editor::require_editor;
use crate::tables::{part, part_type, PartType};
use crate::validate::{clean_name, clean_text, same_name, would_cycle, MAX_LONG_LEN};

/// Max tree depth walked when checking for cycles.
const MAX_DEPTH: usize = 64;

fn check_parent(ctx: &ReducerContext, parent_id: u64) -> Result<(), String> {
    if parent_id != 0 && ctx.db.part_type().id().find(parent_id).is_none() {
        return Err(format!("Parent type {parent_id} does not exist"));
    }
    Ok(())
}

fn check_sibling_name(ctx: &ReducerContext, parent_id: u64, name: &str, self_id: u64) -> Result<(), String> {
    let clash = ctx
        .db
        .part_type()
        .parent_id()
        .filter(parent_id)
        .any(|t| t.id != self_id && same_name(&t.name, name));
    if clash {
        return Err(format!("A type named \"{name}\" already exists at this level"));
    }
    Ok(())
}

/// Inserts a type. Shared with seeding; returns the new id.
pub fn insert_part_type(
    ctx: &ReducerContext,
    name: &str,
    parent_id: u64,
    description: &str,
    sort_order: i32,
) -> Result<u64, String> {
    let name = clean_name(name, "Type")?;
    let description = clean_text(description, MAX_LONG_LEN, "Description")?;
    check_parent(ctx, parent_id)?;
    check_sibling_name(ctx, parent_id, &name, 0)?;
    let row = ctx.db.part_type().insert(PartType { id: 0, name, parent_id, description, sort_order });
    Ok(row.id)
}

/// Creates a part type. `parent_id` 0 makes it top-level.
#[reducer]
pub fn create_part_type(
    ctx: &ReducerContext,
    name: String,
    parent_id: u64,
    description: String,
    sort_order: i32,
) -> Result<(), String> {
    require_editor(ctx)?;
    insert_part_type(ctx, &name, parent_id, &description, sort_order).map(|_| ())
}

/// Renames, re-describes or moves a part type. Moving under itself or a descendant is rejected.
#[reducer]
pub fn update_part_type(
    ctx: &ReducerContext,
    id: u64,
    name: String,
    parent_id: u64,
    description: String,
    sort_order: i32,
) -> Result<(), String> {
    require_editor(ctx)?;
    let existing = ctx.db.part_type().id().find(id).ok_or(format!("Type {id} does not exist"))?;
    let name = clean_name(&name, "Type")?;
    let description = clean_text(&description, MAX_LONG_LEN, "Description")?;
    check_parent(ctx, parent_id)?;
    if would_cycle(id, parent_id, MAX_DEPTH, |n| ctx.db.part_type().id().find(n).map(|t| t.parent_id)) {
        return Err("A type cannot be moved under itself or one of its sub-types".into());
    }
    check_sibling_name(ctx, parent_id, &name, id)?;
    ctx.db.part_type().id().update(PartType { name, parent_id, description, sort_order, ..existing });
    Ok(())
}

/// Deletes a part type. Blocked while it has sub-types or parts.
#[reducer]
pub fn delete_part_type(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    if ctx.db.part_type().id().find(id).is_none() {
        return Err(format!("Type {id} does not exist"));
    }
    let children = ctx.db.part_type().parent_id().filter(id).count();
    let parts = ctx.db.part().part_type_id().filter(id).count();
    if children > 0 || parts > 0 {
        return Err(format!(
            "Cannot delete: type has {children} sub-type(s) and {parts} part(s). Move or delete them first."
        ));
    }
    ctx.db.part_type().id().delete(id);
    Ok(())
}
