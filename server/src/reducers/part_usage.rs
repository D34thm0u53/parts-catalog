use spacetimedb::{reducer, ReducerContext, Table};

use crate::tables::{part, part_usage, project, PartUsage};
use crate::validate::{clean_text, MAX_LONG_LEN};

/// Assigns `quantity` units of a part to a project. If the part is already in the project the
/// quantity is added to the existing row (and non-empty notes replace the old ones).
#[reducer]
pub fn add_part_usage(
    ctx: &ReducerContext,
    part_id: u64,
    project_id: u64,
    quantity: u32,
    notes: String,
) -> Result<(), String> {
    if ctx.db.part().id().find(part_id).is_none() {
        return Err(format!("Part {part_id} does not exist"));
    }
    if ctx.db.project().id().find(project_id).is_none() {
        return Err(format!("Project {project_id} does not exist"));
    }
    if quantity == 0 {
        return Err("Quantity must be at least 1".into());
    }
    let notes = clean_text(&notes, MAX_LONG_LEN, "Notes")?;
    let existing = ctx.db.part_usage().part_id().filter(part_id).find(|u| u.project_id == project_id);
    match existing {
        Some(u) => {
            let notes = if notes.is_empty() { u.notes.clone() } else { notes };
            ctx.db.part_usage().id().update(PartUsage { quantity: u.quantity.saturating_add(quantity), notes, ..u });
        }
        None => {
            ctx.db.part_usage().insert(PartUsage { id: 0, part_id, project_id, quantity, notes });
        }
    }
    Ok(())
}

#[reducer]
pub fn update_part_usage(ctx: &ReducerContext, id: u64, quantity: u32, notes: String) -> Result<(), String> {
    let existing = ctx.db.part_usage().id().find(id).ok_or(format!("Usage {id} does not exist"))?;
    if quantity == 0 {
        return Err("Quantity must be at least 1 (remove the part from the project instead)".into());
    }
    let notes = clean_text(&notes, MAX_LONG_LEN, "Notes")?;
    ctx.db.part_usage().id().update(PartUsage { quantity, notes, ..existing });
    Ok(())
}

#[reducer]
pub fn remove_part_usage(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    if !ctx.db.part_usage().id().delete(id) {
        return Err(format!("Usage {id} does not exist"));
    }
    Ok(())
}
