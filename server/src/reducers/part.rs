use spacetimedb::{reducer, ReducerContext, Table};

use crate::stock;
use crate::reducers::editor::require_editor;
use crate::tables::{location, manufacturer, order_line, part, part_type, part_usage, purchase_order, stock_movement, Part};
use crate::validate::{clean_text, clean_name, MAX_LONG_LEN, MAX_NAME_LEN, MAX_SHORT_LEN};

/// Longest allowed `unit` label.
const MAX_UNIT_LEN: usize = 20;

/// The editable fields of a part, as passed to `create_part` / `update_part`.
struct Fields {
    name: String,
    mpn: String,
    description: String,
    datasheet_url: String,
    notes: String,
    value: String,
    package: String,
    unit: String,
}

#[allow(clippy::too_many_arguments)]
fn check(
    ctx: &ReducerContext,
    name: &str,
    part_type_id: u64,
    manufacturer_id: u64,
    location_id: u64,
    mpn: &str,
    description: &str,
    datasheet_url: &str,
    notes: &str,
    value: &str,
    package: &str,
    unit: &str,
) -> Result<Fields, String> {
    if ctx.db.part_type().id().find(part_type_id).is_none() {
        return Err(if part_type_id == 0 { "A part must have a type".into() } else { format!("Type {part_type_id} does not exist") });
    }
    if manufacturer_id != 0 && ctx.db.manufacturer().id().find(manufacturer_id).is_none() {
        return Err(format!("Manufacturer {manufacturer_id} does not exist"));
    }
    if location_id != 0 && ctx.db.location().id().find(location_id).is_none() {
        return Err(format!("Location {location_id} does not exist"));
    }
    Ok(Fields {
        name: clean_name(name, "Part")?,
        mpn: clean_text(mpn, MAX_NAME_LEN, "Part number")?,
        description: clean_text(description, MAX_LONG_LEN, "Description")?,
        datasheet_url: clean_text(datasheet_url, MAX_SHORT_LEN, "Datasheet URL")?,
        notes: clean_text(notes, MAX_LONG_LEN, "Notes")?,
        value: clean_text(value, MAX_NAME_LEN, "Value")?,
        package: clean_text(package, MAX_NAME_LEN, "Package")?,
        unit: clean_text(unit, MAX_UNIT_LEN, "Unit")?,
    })
}

/// Creates a part. `manufacturer_id` / `location_id` 0 mean none. `unit` empty means pieces;
/// `min_quantity` 0 means no restock threshold.
#[reducer]
#[allow(clippy::too_many_arguments)]
pub fn create_part(
    ctx: &ReducerContext,
    name: String,
    part_type_id: u64,
    manufacturer_id: u64,
    location_id: u64,
    mpn: String,
    description: String,
    quantity: u32,
    datasheet_url: String,
    notes: String,
    value: String,
    package: String,
    unit: String,
    min_quantity: u32,
) -> Result<(), String> {
    require_editor(ctx)?;
    let f = check(ctx, &name, part_type_id, manufacturer_id, location_id, &mpn, &description, &datasheet_url, &notes, &value, &package, &unit)?;
    let p = ctx.db.part().insert(Part {
        id: 0,
        name: f.name,
        part_type_id,
        manufacturer_id,
        location_id,
        mpn: f.mpn,
        description: f.description,
        quantity,
        datasheet_url: f.datasheet_url,
        notes: f.notes,
        created_at: ctx.timestamp,
        updated_at: ctx.timestamp,
        value: f.value,
        package: f.package,
        unit: f.unit,
        min_quantity,
    });
    stock::record(ctx, p.id, quantity as i64, quantity, "added", 0, "");
    Ok(())
}

#[reducer]
#[allow(clippy::too_many_arguments)]
pub fn update_part(
    ctx: &ReducerContext,
    id: u64,
    name: String,
    part_type_id: u64,
    manufacturer_id: u64,
    location_id: u64,
    mpn: String,
    description: String,
    quantity: u32,
    datasheet_url: String,
    notes: String,
    value: String,
    package: String,
    unit: String,
    min_quantity: u32,
) -> Result<(), String> {
    require_editor(ctx)?;
    let existing = ctx.db.part().id().find(id).ok_or(format!("Part {id} does not exist"))?;
    let f = check(ctx, &name, part_type_id, manufacturer_id, location_id, &mpn, &description, &datasheet_url, &notes, &value, &package, &unit)?;
    let delta = quantity as i64 - existing.quantity as i64;
    ctx.db.part().id().update(Part {
        name: f.name,
        part_type_id,
        manufacturer_id,
        location_id,
        mpn: f.mpn,
        description: f.description,
        quantity,
        datasheet_url: f.datasheet_url,
        notes: f.notes,
        updated_at: ctx.timestamp,
        value: f.value,
        package: f.package,
        unit: f.unit,
        min_quantity,
        ..existing
    });
    stock::record(ctx, id, delta, quantity, "edited", 0, "");
    Ok(())
}

/// Adds `delta` (may be negative) to a part's owned quantity, clamped at 0. For quick +/- buttons
/// and "bought 10 more / used 2". `note` is kept in the stock history.
#[reducer]
pub fn adjust_part_quantity(ctx: &ReducerContext, id: u64, delta: i32, note: String) -> Result<(), String> {
    require_editor(ctx)?;
    let note = clean_text(&note, MAX_SHORT_LEN, "Note")?;
    stock::add(ctx, id, delta as i64, "adjusted", 0, &note)?;
    Ok(())
}

/// Deletes a part, its project assignments, its order lines and its stock history. Blocked
/// while units of it are still on order (not received, order not cancelled).
#[reducer]
pub fn delete_part(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.part().id().find(id).ok_or(format!("Part {id} does not exist"))?;
    let pending = ctx
        .db
        .order_line()
        .part_id()
        .filter(id)
        .filter(|l| l.received < l.quantity)
        .filter(|l| ctx.db.purchase_order().id().find(l.purchase_order_id).is_some_and(|o| !o.cancelled))
        .count();
    if pending > 0 {
        return Err(format!("Cannot delete: the part is still on {pending} open order line(s)"));
    }
    ctx.db.order_line().part_id().delete(id);
    ctx.db.part_usage().part_id().delete(id);
    ctx.db.stock_movement().part_id().delete(id);
    ctx.db.part().id().delete(id);
    Ok(())
}
