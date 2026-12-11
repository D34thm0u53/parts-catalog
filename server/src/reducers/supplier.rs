use spacetimedb::{reducer, ReducerContext, Table};

use crate::reducers::editor::require_editor;
use crate::tables::{purchase_order, supplier, Supplier};
use crate::validate::{clean_name, clean_text, same_name, MAX_SHORT_LEN};

fn check_unique(ctx: &ReducerContext, name: &str, self_id: u64) -> Result<(), String> {
    if ctx.db.supplier().iter().any(|s| s.id != self_id && same_name(&s.name, name)) {
        return Err(format!("A supplier named \"{name}\" already exists"));
    }
    Ok(())
}

#[reducer]
pub fn create_supplier(ctx: &ReducerContext, name: String, website: String) -> Result<(), String> {
    require_editor(ctx)?;
    let name = clean_name(&name, "Supplier")?;
    let website = clean_text(&website, MAX_SHORT_LEN, "Website")?;
    check_unique(ctx, &name, 0)?;
    ctx.db.supplier().insert(Supplier { id: 0, name, website });
    Ok(())
}

#[reducer]
pub fn update_supplier(ctx: &ReducerContext, id: u64, name: String, website: String) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.supplier().id().find(id).ok_or(format!("Supplier {id} does not exist"))?;
    let name = clean_name(&name, "Supplier")?;
    let website = clean_text(&website, MAX_SHORT_LEN, "Website")?;
    check_unique(ctx, &name, id)?;
    ctx.db.supplier().id().update(Supplier { id, name, website });
    Ok(())
}

/// Deletes a supplier. Blocked while orders reference it.
#[reducer]
pub fn delete_supplier(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.supplier().id().find(id).ok_or(format!("Supplier {id} does not exist"))?;
    let orders = ctx.db.purchase_order().supplier_id().filter(id).count();
    if orders > 0 {
        return Err(format!("Cannot delete: {orders} order(s) are from this supplier"));
    }
    ctx.db.supplier().id().delete(id);
    Ok(())
}
