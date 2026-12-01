use spacetimedb::{reducer, ReducerContext, Table};

use crate::tables::{location, manufacturer, part, part_type, part_usage, Part};
use crate::validate::{clean_name, clean_text, MAX_LONG_LEN, MAX_NAME_LEN, MAX_SHORT_LEN};

struct Fields {
    name: String,
    mpn: String,
    description: String,
    datasheet_url: String,
    notes: String,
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
    })
}

/// Creates a part. `manufacturer_id` / `location_id` 0 mean none.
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
) -> Result<(), String> {
    let f = check(ctx, &name, part_type_id, manufacturer_id, location_id, &mpn, &description, &datasheet_url, &notes)?;
    ctx.db.part().insert(Part {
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
    });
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
) -> Result<(), String> {
    let existing = ctx.db.part().id().find(id).ok_or(format!("Part {id} does not exist"))?;
    let f = check(ctx, &name, part_type_id, manufacturer_id, location_id, &mpn, &description, &datasheet_url, &notes)?;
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
        ..existing
    });
    Ok(())
}

/// Adds `delta` (may be negative) to a part's owned quantity, clamped at 0. For quick +/- buttons.
#[reducer]
pub fn adjust_part_quantity(ctx: &ReducerContext, id: u64, delta: i32) -> Result<(), String> {
    let existing = ctx.db.part().id().find(id).ok_or(format!("Part {id} does not exist"))?;
    let quantity = (existing.quantity as i64 + delta as i64).clamp(0, u32::MAX as i64) as u32;
    ctx.db.part().id().update(Part { quantity, updated_at: ctx.timestamp, ..existing });
    Ok(())
}

/// Deletes a part and its project assignments.
#[reducer]
pub fn delete_part(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    ctx.db.part().id().find(id).ok_or(format!("Part {id} does not exist"))?;
    ctx.db.part_usage().part_id().delete(id);
    ctx.db.part().id().delete(id);
    Ok(())
}
