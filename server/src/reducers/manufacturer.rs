use spacetimedb::{reducer, ReducerContext, Table};

use crate::reducers::editor::require_editor;
use crate::tables::{manufacturer, part, Manufacturer};
use crate::validate::{clean_name, clean_text, same_name, MAX_SHORT_LEN};

fn check_unique(ctx: &ReducerContext, name: &str, self_id: u64) -> Result<(), String> {
    if ctx.db.manufacturer().iter().any(|m| m.id != self_id && same_name(&m.name, name)) {
        return Err(format!("A manufacturer named \"{name}\" already exists"));
    }
    Ok(())
}

#[reducer]
pub fn create_manufacturer(ctx: &ReducerContext, name: String, website: String) -> Result<(), String> {
    require_editor(ctx)?;
    let name = clean_name(&name, "Manufacturer")?;
    let website = clean_text(&website, MAX_SHORT_LEN, "Website")?;
    check_unique(ctx, &name, 0)?;
    ctx.db.manufacturer().insert(Manufacturer { id: 0, name, website });
    Ok(())
}

#[reducer]
pub fn update_manufacturer(ctx: &ReducerContext, id: u64, name: String, website: String) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.manufacturer().id().find(id).ok_or(format!("Manufacturer {id} does not exist"))?;
    let name = clean_name(&name, "Manufacturer")?;
    let website = clean_text(&website, MAX_SHORT_LEN, "Website")?;
    check_unique(ctx, &name, id)?;
    ctx.db.manufacturer().id().update(Manufacturer { id, name, website });
    Ok(())
}

/// Deletes a manufacturer. Blocked while parts reference it.
#[reducer]
pub fn delete_manufacturer(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.manufacturer().id().find(id).ok_or(format!("Manufacturer {id} does not exist"))?;
    let parts = ctx.db.part().manufacturer_id().filter(id).count();
    if parts > 0 {
        return Err(format!("Cannot delete: {parts} part(s) use this manufacturer"));
    }
    ctx.db.manufacturer().id().delete(id);
    Ok(())
}
