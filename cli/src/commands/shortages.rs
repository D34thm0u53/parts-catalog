//! `parts shortages`: what to buy, and optionally an order for it.

use clap::Args;
use serde_json::json;

use super::orders::{money, today};
use super::parts::with_unit;
use super::Ctx;
use crate::catalog::Catalog;
use crate::error::{CliError, Result};
use crate::module_bindings::*;
use crate::output::{plural, print, print_json, table};
use crate::resolve::resolve_supplier;
use crate::{fail, json};

pub const SHORTAGES_HELP: &str = "\
A part is short when projects have reserved more than you own (after counting what is on order),
or when available + on order is below the part's minimum (`parts part edit <part> --min N`).
TO BUY is the number of units that brings it back to zero, or up to the minimum.

The last supplier, SKU and price come from the part's most recent order.

Examples:
  parts shortages
  parts shortages --supplier LCSC                      only parts last bought from LCSC
  parts shortages --supplier LCSC --create-order        put them all on a new LCSC order";

#[derive(Args)]
pub struct ShortagesArgs {
    /// Only parts last ordered from this supplier (and the supplier for --create-order)
    #[arg(short, long, value_name = "SUPPLIER")]
    pub supplier: Option<String>,
    /// Create an order with the supplier for everything listed
    #[arg(long, requires = "supplier")]
    pub create_order: bool,
    /// Order reference for --create-order
    #[arg(long = "ref", value_name = "TEXT", requires = "create_order")]
    pub order_ref: Option<String>,
}

pub struct Shortage<'a> {
    pub part: &'a Part,
    pub to_buy: u64,
    /// True when projects need more than owned + on order (not just below the minimum).
    pub for_projects: bool,
    pub last: Option<(&'a OrderLine, &'a PurchaseOrder)>,
}

pub fn shortages(c: &Catalog) -> Vec<Shortage<'_>> {
    c.parts
        .iter()
        .filter_map(|p| {
            let to_buy = c.to_buy(p);
            (to_buy > 0).then(|| Shortage {
                part: p,
                to_buy,
                for_projects: c.available(p) + (c.on_order(p.id) as i64) < 0,
                last: c.last_line(p.id),
            })
        })
        .collect()
}

pub fn run(ctx: &Ctx, a: ShortagesArgs) -> Result<i32> {
    let s = &ctx.s;
    let c = s.catalog();
    let supplier = a.supplier.as_deref().map(|r| resolve_supplier(&c, r)).transpose()?;
    let mut rows = shortages(&c);
    if let Some(sup) = supplier
        && !a.create_order
    {
        rows.retain(|r| r.last.is_some_and(|(_, o)| o.supplier_id == sup.id));
    }

    if a.create_order {
        let sup = supplier.expect("clap requires --supplier");
        if rows.is_empty() {
            fail!("Nothing is short, so no order was created.");
        }
        let lines: Vec<(u64, u32, String, f64)> = rows
            .iter()
            .map(|r| {
                // Reuse the SKU and price from the last order with this supplier, if any.
                let prev = c
                    .orders
                    .iter()
                    .filter(|o| o.supplier_id == sup.id)
                    .find_map(|o| c.lines_of_order(o.id).into_iter().find(|l| l.part_id == r.part.id));
                (r.part.id, r.to_buy.min(u32::MAX as u64) as u32, prev.map(|l| l.supplier_sku.clone()).unwrap_or_default(), prev.map(|l| l.unit_price).unwrap_or(0.0))
            })
            .collect();
        let (sid, order_ref) = (sup.id, a.order_ref.clone().unwrap_or_default());
        let currency = c.orders.iter().find(|o| o.supplier_id == sid).map(|o| o.currency.clone()).unwrap_or_default();
        let id = s.create(|c| c.orders.iter().map(|o| o.id).collect(), |r, cb| r.create_purchase_order_then(sid, order_ref, today(), String::new(), String::new(), currency, cb))?;
        for (part_id, qty, sku, price) in lines {
            s.call(|r, cb| r.add_order_line_then(id, part_id, qty, sku, String::new(), price, cb))
                .map_err(|e| CliError::new(format!("Created order #{id}, but adding part #{part_id} failed: {}", e.message)))?;
        }
        let c = s.catalog();
        let o = c.order(id).expect("created order");
        if ctx.json {
            let mut v = json::order(&c, o);
            v["lines"] = json!(c.lines_of_order(id).iter().map(|l| json::order_line(&c, l)).collect::<Vec<_>>());
            print_json(&v);
        } else {
            print(&format!(
                "Created order #{id} {} with {} ({} units). Mark it received with `parts order receive \"#{id}\"` when it arrives.",
                c.order_label(o),
                plural(c.lines_of_order(id).len(), "line"),
                c.outstanding(o)
            ));
        }
        return Ok(0);
    }

    if ctx.json {
        print_json(&json!(rows
            .iter()
            .map(|r| json!({
                "part": json::part_ref(&c, r.part),
                "to_buy": r.to_buy,
                "reason": if r.for_projects { "projects" } else { "minimum" },
                "min_quantity": r.part.min_quantity,
                "last_supplier": r.last.map(|(_, o)| c.supplier_name(o.supplier_id)),
                "last_sku": r.last.map(|(l, _)| l.supplier_sku.as_str()),
                "last_price": c.last_price(r.part.id).map(|(x, cur)| json!({"unit_price": x, "currency": cur})),
            }))
            .collect::<Vec<_>>()));
        return Ok(0);
    }
    if rows.is_empty() {
        print("Nothing is short: every reservation is covered and nothing is below its minimum.");
        return Ok(0);
    }
    let body: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let p = r.part;
            vec![
                p.id.to_string(),
                p.name.clone(),
                with_unit(r.to_buy as i64, &p.unit),
                c.available(p).to_string(),
                c.on_order(p.id).to_string(),
                if p.min_quantity > 0 { p.min_quantity.to_string() } else { "-".into() },
                if r.for_projects { "projects".into() } else { "minimum".into() },
                r.last.map(|(_, o)| c.supplier_name(o.supplier_id)).unwrap_or_else(|| "-".into()),
                r.last.map(|(l, _)| l.supplier_sku.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "-".into()),
                c.last_price(p.id).map(|(x, cur)| money(x, cur)).unwrap_or_else(|| "-".into()),
            ]
        })
        .collect();
    print(&table(&["ID", "NAME", "TO BUY", "AVAIL", "ON ORDER", "MIN", "WHY", "LAST SUPPLIER", "SKU", "LAST PRICE"], &body, ""));
    print(&format!("\n{} to restock.", plural(rows.len(), "part")));
    Ok(0)
}
