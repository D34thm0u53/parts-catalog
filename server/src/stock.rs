//! Every change to a part's owned quantity goes through here so it is recorded in
//! `stock_movement`.

use spacetimedb::{ReducerContext, Table};

use crate::tables::{part, stock_movement, Part, StockMovement};

/// Sets `part`'s owned quantity to `quantity` (also bumping `updated_at`) and records the change.
/// Returns the updated row. Records nothing when the quantity doesn't change.
pub fn set_quantity(ctx: &ReducerContext, part: Part, quantity: u32, reason: &str, ref_id: u64, note: &str) -> Part {
    let delta = quantity as i64 - part.quantity as i64;
    let updated = ctx.db.part().id().update(Part { quantity, updated_at: ctx.timestamp, ..part });
    record(ctx, updated.id, delta, quantity, reason, ref_id, note);
    updated
}

/// Adds `delta` (may be negative, clamped so the quantity stays in 0..=u32::MAX).
pub fn add(ctx: &ReducerContext, part_id: u64, delta: i64, reason: &str, ref_id: u64, note: &str) -> Result<Part, String> {
    let p = ctx.db.part().id().find(part_id).ok_or(format!("Part {part_id} does not exist"))?;
    let quantity = (p.quantity as i64 + delta).clamp(0, u32::MAX as i64) as u32;
    Ok(set_quantity(ctx, p, quantity, reason, ref_id, note))
}

/// Records a change that was already written to the part (e.g. its initial quantity).
pub fn record(ctx: &ReducerContext, part_id: u64, delta: i64, quantity_after: u32, reason: &str, ref_id: u64, note: &str) {
    if delta == 0 {
        return;
    }
    ctx.db.stock_movement().insert(StockMovement {
        id: 0,
        part_id,
        delta,
        quantity_after,
        reason: reason.to_string(),
        ref_id,
        note: note.to_string(),
        at: ctx.timestamp,
        by: ctx.sender(),
    });
}
