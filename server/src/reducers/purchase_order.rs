//! Supplier orders and their lines. Receiving a line adds the units to the part's quantity.

use spacetimedb::{reducer, ReducerContext, Table};

use crate::stock;
use crate::reducers::editor::require_editor;
use crate::tables::{order_line, part, purchase_order, supplier, OrderLine, PurchaseOrder};
use crate::validate::{clean_date, clean_text, MAX_LONG_LEN, MAX_NAME_LEN};

struct Fields {
    order_ref: String,
    ordered_on: String,
    expected_on: String,
    notes: String,
    currency: String,
}

fn check(ctx: &ReducerContext, supplier_id: u64, order_ref: &str, ordered_on: &str, expected_on: &str, notes: &str, currency: &str) -> Result<Fields, String> {
    if ctx.db.supplier().id().find(supplier_id).is_none() {
        return Err(if supplier_id == 0 { "An order must have a supplier".into() } else { format!("Supplier {supplier_id} does not exist") });
    }
    Ok(Fields {
        order_ref: clean_text(order_ref, MAX_NAME_LEN, "Order reference")?,
        ordered_on: clean_date(ordered_on, "Order date", true)?,
        expected_on: clean_date(expected_on, "Expected date", false)?,
        notes: clean_text(notes, MAX_LONG_LEN, "Notes")?,
        currency: clean_currency(currency)?,
    })
}

fn find_order(ctx: &ReducerContext, id: u64) -> Result<PurchaseOrder, String> {
    ctx.db.purchase_order().id().find(id).ok_or(format!("Order {id} does not exist"))
}

fn find_line(ctx: &ReducerContext, id: u64) -> Result<OrderLine, String> {
    ctx.db.order_line().id().find(id).ok_or(format!("Order line {id} does not exist"))
}

/// Longest allowed currency code.
const MAX_CURRENCY_LEN: usize = 10;

/// A unit price must be a finite, non-negative number (0 = unknown).
fn check_price(price: f64) -> Result<f64, String> {
    if !price.is_finite() || price < 0.0 {
        return Err(format!("Unit price must be 0 or more, not {price}"));
    }
    Ok(price)
}

fn clean_currency(currency: &str) -> Result<String, String> {
    Ok(clean_text(currency, MAX_CURRENCY_LEN, "Currency")?.to_uppercase())
}

fn touch(ctx: &ReducerContext, order: PurchaseOrder) {
    ctx.db.purchase_order().id().update(PurchaseOrder { updated_at: ctx.timestamp, ..order });
}

/// Creates an order. `ordered_on` is required; `expected_on` and `currency` may be empty.
#[reducer]
#[allow(clippy::too_many_arguments)]
pub fn create_purchase_order(
    ctx: &ReducerContext,
    supplier_id: u64,
    order_ref: String,
    ordered_on: String,
    expected_on: String,
    notes: String,
    currency: String,
) -> Result<(), String> {
    require_editor(ctx)?;
    let f = check(ctx, supplier_id, &order_ref, &ordered_on, &expected_on, &notes, &currency)?;
    ctx.db.purchase_order().insert(PurchaseOrder {
        id: 0,
        supplier_id,
        order_ref: f.order_ref,
        ordered_on: f.ordered_on,
        expected_on: f.expected_on,
        cancelled: false,
        notes: f.notes,
        created_at: ctx.timestamp,
        updated_at: ctx.timestamp,
        currency: f.currency,
    });
    Ok(())
}

#[reducer]
#[allow(clippy::too_many_arguments)]
pub fn update_purchase_order(
    ctx: &ReducerContext,
    id: u64,
    supplier_id: u64,
    order_ref: String,
    ordered_on: String,
    expected_on: String,
    cancelled: bool,
    notes: String,
    currency: String,
) -> Result<(), String> {
    require_editor(ctx)?;
    let existing = find_order(ctx, id)?;
    let f = check(ctx, supplier_id, &order_ref, &ordered_on, &expected_on, &notes, &currency)?;
    ctx.db.purchase_order().id().update(PurchaseOrder {
        supplier_id,
        order_ref: f.order_ref,
        ordered_on: f.ordered_on,
        expected_on: f.expected_on,
        cancelled,
        notes: f.notes,
        updated_at: ctx.timestamp,
        currency: f.currency,
        ..existing
    });
    Ok(())
}

/// Deletes an order and its lines. Units already received stay in stock.
#[reducer]
pub fn delete_purchase_order(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    find_order(ctx, id)?;
    ctx.db.order_line().purchase_order_id().delete(id);
    ctx.db.purchase_order().id().delete(id);
    Ok(())
}

/// Puts `quantity` units of a part on an order. If the part is already on it, the quantity is
/// added to the existing line (non-empty SKU / notes and a non-zero price replace the old ones).
/// `unit_price` 0 means unknown.
#[reducer]
pub fn add_order_line(
    ctx: &ReducerContext,
    purchase_order_id: u64,
    part_id: u64,
    quantity: u32,
    supplier_sku: String,
    notes: String,
    unit_price: f64,
) -> Result<(), String> {
    require_editor(ctx)?;
    let unit_price = check_price(unit_price)?;
    let order = find_order(ctx, purchase_order_id)?;
    if ctx.db.part().id().find(part_id).is_none() {
        return Err(format!("Part {part_id} does not exist"));
    }
    if quantity == 0 {
        return Err("Quantity must be at least 1".into());
    }
    let sku = clean_text(&supplier_sku, MAX_NAME_LEN, "Supplier SKU")?;
    let notes = clean_text(&notes, MAX_LONG_LEN, "Notes")?;
    let existing = ctx.db.order_line().purchase_order_id().filter(purchase_order_id).find(|l| l.part_id == part_id);
    match existing {
        Some(l) => {
            let supplier_sku = if sku.is_empty() { l.supplier_sku.clone() } else { sku };
            let notes = if notes.is_empty() { l.notes.clone() } else { notes };
            let unit_price = if unit_price > 0.0 { unit_price } else { l.unit_price };
            ctx.db.order_line().id().update(OrderLine { quantity: l.quantity.saturating_add(quantity), supplier_sku, notes, unit_price, ..l });
        }
        None => {
            ctx.db.order_line().insert(OrderLine { id: 0, purchase_order_id, part_id, quantity, received: 0, supplier_sku: sku, notes, unit_price });
        }
    }
    touch(ctx, order);
    Ok(())
}

#[reducer]
pub fn update_order_line(ctx: &ReducerContext, id: u64, quantity: u32, supplier_sku: String, notes: String, unit_price: f64) -> Result<(), String> {
    require_editor(ctx)?;
    let line = find_line(ctx, id)?;
    let unit_price = check_price(unit_price)?;
    if quantity == 0 {
        return Err("Quantity must be at least 1 (remove the line instead)".into());
    }
    if quantity < line.received {
        return Err(format!("Quantity can't be less than the {} already received", line.received));
    }
    let supplier_sku = clean_text(&supplier_sku, MAX_NAME_LEN, "Supplier SKU")?;
    let notes = clean_text(&notes, MAX_LONG_LEN, "Notes")?;
    let order = find_order(ctx, line.purchase_order_id)?;
    ctx.db.order_line().id().update(OrderLine { quantity, supplier_sku, notes, unit_price, ..line });
    touch(ctx, order);
    Ok(())
}

/// Removes a line. Not allowed once units on it were received (un-receive them first).
#[reducer]
pub fn remove_order_line(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    let line = find_line(ctx, id)?;
    if line.received > 0 {
        return Err(format!("{} unit(s) on this line were already received; un-receive them first", line.received));
    }
    ctx.db.order_line().id().delete(id);
    if let Ok(order) = find_order(ctx, line.purchase_order_id) {
        touch(ctx, order);
    }
    Ok(())
}

fn receive(ctx: &ReducerContext, line: OrderLine, quantity: u32) -> Result<(), String> {
    let remaining = line.quantity.saturating_sub(line.received);
    if quantity == 0 || quantity > remaining {
        return Err(format!("Can receive 1 to {remaining} unit(s) on this line, not {quantity}"));
    }
    stock::add(ctx, line.part_id, quantity as i64, "received", line.id, "")?;
    ctx.db.order_line().id().update(OrderLine { received: line.received + quantity, ..line });
    Ok(())
}

/// Records that `quantity` units on a line arrived: adds them to the part's stock.
#[reducer]
pub fn receive_order_line(ctx: &ReducerContext, id: u64, quantity: u32) -> Result<(), String> {
    require_editor(ctx)?;
    let line = find_line(ctx, id)?;
    let order = find_order(ctx, line.purchase_order_id)?;
    if order.cancelled {
        return Err("This order is cancelled".into());
    }
    receive(ctx, line, quantity)?;
    touch(ctx, order);
    Ok(())
}

/// Receives everything still outstanding on every line of an order.
#[reducer]
pub fn receive_order(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    let order = find_order(ctx, id)?;
    if order.cancelled {
        return Err("This order is cancelled".into());
    }
    let open: Vec<OrderLine> = ctx.db.order_line().purchase_order_id().filter(id).filter(|l| l.received < l.quantity).collect();
    if open.is_empty() {
        return Err("Nothing left to receive on this order".into());
    }
    for line in open {
        let remaining = line.quantity - line.received;
        receive(ctx, line, remaining)?;
    }
    touch(ctx, order);
    Ok(())
}

/// Undoes receiving `quantity` units on a line (e.g. a mis-click): removes them from stock again.
#[reducer]
pub fn unreceive_order_line(ctx: &ReducerContext, id: u64, quantity: u32) -> Result<(), String> {
    require_editor(ctx)?;
    let line = find_line(ctx, id)?;
    if quantity == 0 || quantity > line.received {
        return Err(format!("Can un-receive 1 to {} unit(s) on this line, not {quantity}", line.received));
    }
    let order = find_order(ctx, line.purchase_order_id)?;
    stock::add(ctx, line.part_id, -(quantity as i64), "unreceived", line.id, "")?;
    ctx.db.order_line().id().update(OrderLine { received: line.received - quantity, ..line });
    touch(ctx, order);
    Ok(())
}
