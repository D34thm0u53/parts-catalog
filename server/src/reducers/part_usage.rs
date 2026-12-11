use spacetimedb::{reducer, ReducerContext, Table};

use crate::stock;
use crate::reducers::editor::require_editor;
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
    require_editor(ctx)?;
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
            ctx.db.part_usage().insert(PartUsage { id: 0, part_id, project_id, quantity, notes, consumed: 0 });
        }
    }
    Ok(())
}

#[reducer]
pub fn update_part_usage(ctx: &ReducerContext, id: u64, quantity: u32, notes: String) -> Result<(), String> {
    require_editor(ctx)?;
    let existing = ctx.db.part_usage().id().find(id).ok_or(format!("Usage {id} does not exist"))?;
    if quantity == 0 {
        return Err("Quantity must be at least 1 (remove the part from the project instead)".into());
    }
    if quantity < existing.consumed {
        return Err(format!("Quantity can't be less than the {} already used up (un-build them first)", existing.consumed));
    }
    let notes = clean_text(&notes, MAX_LONG_LEN, "Notes")?;
    ctx.db.part_usage().id().update(PartUsage { quantity, notes, ..existing });
    Ok(())
}

/// Removes a part from a project. Units already used up stay subtracted from stock.
#[reducer]
pub fn remove_part_usage(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    if !ctx.db.part_usage().id().delete(id) {
        return Err(format!("Usage {id} does not exist"));
    }
    Ok(())
}

/// Moves `quantity` units of a usage from reserved to used up, subtracting them from the part's
/// stock. Fails (changing nothing) if fewer units are owned.
fn consume(ctx: &ReducerContext, u: PartUsage, quantity: u32) -> Result<(), String> {
    let outstanding = u.quantity - u.consumed;
    if quantity == 0 || quantity > outstanding {
        return Err(format!("Can use up 1 to {outstanding} unit(s) of this assignment, not {quantity}"));
    }
    let p = ctx.db.part().id().find(u.part_id).ok_or(format!("Part {} does not exist", u.part_id))?;
    if p.quantity < quantity {
        return Err(format!("\"{}\": only {} owned, can't use up {quantity}. Correct the quantity owned first", p.name, p.quantity));
    }
    let left = p.quantity - quantity;
    stock::set_quantity(ctx, p, left, "built", u.id, "");
    ctx.db.part_usage().id().update(PartUsage { consumed: u.consumed + quantity, ..u });
    Ok(())
}

/// Records that `quantity` units assigned to a project were used (e.g. soldered in): they leave
/// stock and are no longer reserved.
#[reducer]
pub fn consume_part_usage(ctx: &ReducerContext, id: u64, quantity: u32) -> Result<(), String> {
    require_editor(ctx)?;
    let u = ctx.db.part_usage().id().find(id).ok_or(format!("Usage {id} does not exist"))?;
    consume(ctx, u, quantity)
}

/// Undoes `consume_part_usage`: puts `quantity` units back into stock and reserves them again.
#[reducer]
pub fn unconsume_part_usage(ctx: &ReducerContext, id: u64, quantity: u32) -> Result<(), String> {
    require_editor(ctx)?;
    let u = ctx.db.part_usage().id().find(id).ok_or(format!("Usage {id} does not exist"))?;
    if quantity == 0 || quantity > u.consumed {
        return Err(format!("Can put back 1 to {} unit(s) of this assignment, not {quantity}", u.consumed));
    }
    stock::add(ctx, u.part_id, quantity as i64, "unbuilt", u.id, "")?;
    ctx.db.part_usage().id().update(PartUsage { consumed: u.consumed - quantity, ..u });
    Ok(())
}

/// Builds a project: uses up every unit still reserved for it. All or nothing: if any part has
/// fewer units owned than needed, nothing changes.
#[reducer]
pub fn build_project(ctx: &ReducerContext, project_id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    if ctx.db.project().id().find(project_id).is_none() {
        return Err(format!("Project {project_id} does not exist"));
    }
    let open: Vec<PartUsage> = ctx.db.part_usage().project_id().filter(project_id).filter(|u| u.consumed < u.quantity).collect();
    if open.is_empty() {
        return Err("Nothing left to use up: every part of this project is already built".into());
    }
    for u in open {
        let n = u.quantity - u.consumed;
        consume(ctx, u, n)?;
    }
    Ok(())
}
