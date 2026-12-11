//! Supplier orders: parts bought but not yet arrived. Receiving units adds them to stock.

use clap::{Args, Subcommand};
use serde_json::json;

use super::check::require_resolved;
use super::Ctx;
use crate::catalog::{Catalog, OrderStatus};
use crate::error::{CliError, Result};
use crate::module_bindings::*;
use crate::output::{fields, plural, print, print_json, table};
use crate::requirements::{self, Requirement};
use crate::resolve::{resolve_order, resolve_part, resolve_supplier};
use crate::{fail, json};

pub const ORDER_HELP: &str = "\
An order is placed with a supplier and has lines (part + quantity). Units not yet received are
\"on order\": shown next to the available count, but not counted as available. `receive` adds
arrived units to the quantity owned.

Parts must exist in the catalog before they can be ordered: add new ones with
`parts part add ... -q 0`, then put them on the order.

Orders are referred to by id (\"#7\") or by their reference (order number).

Examples:
  parts supplier add Mouser --website https://mouser.com
  parts order add --supplier Mouser --ref 270012345 --expected 2026-12-20 \"10 2N2222\" \"2 ESP32-S3\"
  parts order add --supplier DigiKey --file bom.txt
  parts order list                       open orders and what is still to arrive
  parts order receive 270012345          everything on the order arrived
  parts order receive 270012345 2N2222 5 only 5 of the 2N2222 arrived";

#[derive(Args)]
pub struct LineArgs {
    /// Requirement lines like "10 2N2222" (quantity first; just "<part>" means 1)
    #[arg(value_name = "LINE")]
    pub items: Vec<String>,
    /// Read lines from a file, same format as `parts check` ("-" for stdin)
    #[arg(short, long, value_name = "PATH|-")]
    pub file: Option<String>,
}

#[derive(Subcommand)]
pub enum OrderCmd {
    /// List orders (default: open ones) with what is still to arrive
    List {
        /// Show every order, whatever its status
        #[arg(long, conflicts_with = "status")]
        all: bool,
        /// open (includes partly received), received, cancelled or all
        #[arg(long, value_name = "STATUS")]
        status: Option<String>,
        /// Only orders from this supplier
        #[arg(short, long, value_name = "SUPPLIER")]
        supplier: Option<String>,
    },
    /// Show an order and its lines
    Show { order: String },
    /// Create an order, optionally with lines
    Add {
        /// Supplier (id or name)
        #[arg(short, long, value_name = "SUPPLIER")]
        supplier: String,
        /// The supplier's order number / your reference
        #[arg(short, long = "ref", value_name = "TEXT")]
        order_ref: Option<String>,
        /// Order date, YYYY-MM-DD (default: today)
        #[arg(long, value_name = "DATE")]
        ordered: Option<String>,
        /// Expected delivery date, YYYY-MM-DD
        #[arg(short, long, value_name = "DATE")]
        expected: Option<String>,
        /// Notes
        #[arg(long, value_name = "TEXT")]
        notes: Option<String>,
        /// Currency of the line prices, e.g. AUD
        #[arg(long, value_name = "CODE")]
        currency: Option<String>,
        #[command(flatten)]
        lines: LineArgs,
    },
    /// Change an order's supplier, reference, dates or notes
    Edit {
        order: String,
        #[arg(short, long, value_name = "SUPPLIER")]
        supplier: Option<String>,
        #[arg(short, long = "ref", value_name = "TEXT")]
        order_ref: Option<String>,
        /// YYYY-MM-DD
        #[arg(long, value_name = "DATE")]
        ordered: Option<String>,
        /// YYYY-MM-DD, or "none" to clear
        #[arg(short, long, value_name = "DATE")]
        expected: Option<String>,
        #[arg(long, value_name = "TEXT")]
        notes: Option<String>,
        /// Currency of the line prices, e.g. AUD
        #[arg(long, value_name = "CODE")]
        currency: Option<String>,
    },
    /// Add, change or remove order lines
    Line {
        #[command(subcommand)]
        cmd: LineCmd,
    },
    /// Record arrived units: the whole order, one part, or some units of one part
    #[command(after_help = "Received units are added to the part's quantity owned.\n\nExamples:\n  parts order receive 270012345\n  parts order receive 270012345 2N2222\n  parts order receive \"#7\" 2N2222 5")]
    Receive {
        order: String,
        /// Only this part (default: everything outstanding)
        part: Option<String>,
        /// How many arrived (default: all outstanding for that part)
        qty: Option<u32>,
    },
    /// Undo a receipt: removes the units from the quantity owned again
    Unreceive { order: String, part: String, qty: u32 },
    /// Mark an order as cancelled (its outstanding units no longer count as on order)
    Cancel {
        order: String,
        /// Re-open a cancelled order instead
        #[arg(long)]
        undo: bool,
    },
    /// Delete an order and its lines (units already received stay in stock)
    Delete {
        order: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum LineCmd {
    /// Put parts on an order (adds to the quantity if the part is already on it)
    Add {
        order: String,
        #[command(flatten)]
        lines: LineArgs,
        /// Supplier part number (only with a single line)
        #[arg(long, value_name = "SKU")]
        sku: Option<String>,
        /// Price per unit, in the order's currency (only with a single line)
        #[arg(long, value_name = "PRICE")]
        price: Option<f64>,
    },
    /// Set the quantity ordered (and optionally the SKU / notes / price) of a part already on the order
    Set {
        order: String,
        part: String,
        qty: u32,
        #[arg(long, value_name = "SKU")]
        sku: Option<String>,
        #[arg(long, value_name = "TEXT")]
        notes: Option<String>,
        /// Price per unit (0 = unknown)
        #[arg(long, value_name = "PRICE")]
        price: Option<f64>,
    },
    /// Take a part off an order (only if none of it was received)
    Remove { order: String, part: String },
}

/// A price with 2 decimals (more if needed for sub-cent parts), plus the currency if known.
pub fn money(amount: f64, currency: &str) -> String {
    let s = if (amount * 100.0).fract().abs() > 1e-9 { format!("{amount:.4}").trim_end_matches('0').to_string() } else { format!("{amount:.2}") };
    if currency.is_empty() { s } else { format!("{s} {currency}") }
}

/// Today's date as YYYY-MM-DD: local time via `date`, falling back to UTC.
pub fn today() -> String {
    if let Ok(out) = std::process::Command::new("date").arg("+%F").output() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
            return s;
        }
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    civil_date((secs / 86_400) as i64)
}

/// Days since 1970-01-01 → YYYY-MM-DD (Howard Hinnant's civil_from_days).
fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn find_line<'a>(c: &'a Catalog, order: &PurchaseOrder, part: &Part) -> Result<&'a OrderLine> {
    c.lines_of_order(order.id)
        .into_iter()
        .find(|l| l.part_id == part.id)
        .ok_or_else(|| CliError::new(format!("#{} {} is not on order {}", part.id, part.name, c.order_label(order))))
}

fn status_filter(all: bool, status: Option<&str>) -> Result<Option<Vec<OrderStatus>>> {
    use OrderStatus::*;
    Ok(match (all, status.map(|s| s.trim().to_lowercase())) {
        (true, _) => None,
        (false, None) => Some(vec![Open, Partial]),
        (false, Some(s)) => match s.as_str() {
            "all" => None,
            "open" => Some(vec![Open, Partial]),
            "partial" | "partly received" => Some(vec![Partial]),
            "received" => Some(vec![Received]),
            "cancelled" | "canceled" => Some(vec![Cancelled]),
            other => fail!("Unknown status \"{other}\": use open, partial, received, cancelled or all"),
        },
    })
}

fn print_order(ctx: &Ctx, c: &Catalog, o: &PurchaseOrder) {
    let lines = c.lines_of_order(o.id);
    if ctx.json {
        let mut v = json::order(c, o);
        v["lines"] = json!(lines.iter().map(|l| json::order_line(c, l)).collect::<Vec<_>>());
        return print_json(&v);
    }
    print(&format!("Order #{} {}", o.id, c.order_label(o)));
    let status = c.order_status(o);
    let overdue = status.is_open() && !o.expected_on.is_empty() && o.expected_on < today();
    print(&fields(&[
        ("Supplier", c.supplier_name(o.supplier_id)),
        ("Reference", o.order_ref.clone()),
        ("Status", format!("{}{}", status.as_str(), if overdue { " (overdue)" } else { "" })),
        ("Ordered", o.ordered_on.clone()),
        ("Expected", o.expected_on.clone()),
        ("To arrive", plural(c.outstanding(o) as usize, "unit")),
        ("Total", c.order_total(o).map(|t| money(t, &o.currency)).unwrap_or_default()),
        ("Notes", o.notes.clone()),
    ]));
    if lines.is_empty() {
        print("\nNo lines yet. Add some with `parts order line add`.");
        return;
    }
    print("");
    let rows: Vec<Vec<String>> = lines
        .iter()
        .map(|l| {
            let p = c.part(l.part_id);
            let mpn = p.filter(|p| !p.mpn.is_empty() && p.mpn != p.name).map(|p| format!(" ({})", p.mpn)).unwrap_or_default();
            vec![
                l.part_id.to_string(),
                format!("{}{mpn}", c.part_name(l.part_id)),
                l.quantity.to_string(),
                l.received.to_string(),
                l.quantity.saturating_sub(l.received).to_string(),
                if l.unit_price > 0.0 { money(l.unit_price, "") } else { "-".into() },
                l.supplier_sku.clone(),
                l.notes.clone(),
            ]
        })
        .collect();
    print(&table(&["PART", "NAME", "ORDERED", "RECEIVED", "TO ARRIVE", "PRICE", "SKU", "NOTES"], &rows, "  "));
}

fn line_reqs(lines: &LineArgs, required: bool) -> Result<Vec<Requirement>> {
    if !required && lines.items.is_empty() && lines.file.is_none() {
        return Ok(Vec::new());
    }
    requirements::collect(&lines.items, lines.file.as_deref())
}

/// Puts resolved lines on an order, one reducer call each. Reports what was already applied on failure.
fn add_lines(ctx: &Ctx, order_id: u64, reqs: Vec<Requirement>, sku: Option<String>, price: Option<f64>) -> Result<()> {
    let c = ctx.s.catalog();
    let needs = require_resolved(&c, reqs)?;
    if (sku.is_some() || price.is_some()) && needs.len() != 1 {
        fail!("--sku and --price can only be used with a single line");
    }
    let price = price.unwrap_or(0.0);
    let mut done: Vec<String> = Vec::new();
    for n in &needs {
        let (part_id, qty, notes) = (n.part.id, n.quantity, n.notes.clone().unwrap_or_default());
        let sku = sku.clone().unwrap_or_default();
        if let Err(e) = ctx.s.call(|r, cb| r.add_order_line_then(order_id, part_id, qty, sku, notes, price, cb)) {
            let tail = if done.is_empty() { "\nNo lines were added.".to_string() } else { format!("\nAlready added: {}", done.join(", ")) };
            return Err(CliError::new(format!("Failed on #{} {}: {}{tail}", n.part.id, n.part.name, e.message)));
        }
        done.push(format!("{} × #{} {}", qty, n.part.id, n.part.name));
    }
    Ok(())
}

pub fn run(ctx: &Ctx, cmd: Option<OrderCmd>) -> Result<i32> {
    let s = &ctx.s;
    match cmd.unwrap_or(OrderCmd::List { all: false, status: None, supplier: None }) {
        OrderCmd::List { all, status, supplier } => {
            let c = s.catalog();
            let want = status_filter(all, status.as_deref())?;
            let supplier_id = supplier.as_deref().map(|r| resolve_supplier(&c, r).map(|x| x.id)).transpose()?;
            let rows: Vec<&PurchaseOrder> = c
                .orders
                .iter()
                .filter(|o| supplier_id.is_none_or(|id| o.supplier_id == id))
                .filter(|o| want.as_ref().is_none_or(|w| w.contains(&c.order_status(o))))
                .collect();
            if ctx.json {
                print_json(&json!(rows.iter().map(|o| json::order(&c, o)).collect::<Vec<_>>()));
            } else if rows.is_empty() {
                print(if c.orders.is_empty() { "No orders yet." } else { "No orders match (use --all to see every order)." });
            } else {
                let today = today();
                let body: Vec<Vec<String>> = rows
                    .iter()
                    .map(|o| {
                        let st = c.order_status(o);
                        let overdue = st.is_open() && !o.expected_on.is_empty() && o.expected_on < today;
                        vec![
                            o.id.to_string(),
                            c.supplier_name(o.supplier_id),
                            if o.order_ref.is_empty() { "-".into() } else { o.order_ref.clone() },
                            st.as_str().to_string(),
                            o.ordered_on.clone(),
                            format!("{}{}", if o.expected_on.is_empty() { "-" } else { &o.expected_on }, if overdue { " (overdue)" } else { "" }),
                            c.lines_of_order(o.id).len().to_string(),
                            c.outstanding(o).to_string(),
                        ]
                    })
                    .collect();
                print(&table(&["ID", "SUPPLIER", "REF", "STATUS", "ORDERED", "EXPECTED", "LINES", "TO ARRIVE"], &body, ""));
                let units: u64 = rows.iter().map(|o| c.outstanding(o)).sum();
                print(&format!("\n{} · {} to arrive", plural(rows.len(), "order"), plural(units as usize, "unit")));
            }
        }
        OrderCmd::Show { order } => {
            let c = s.catalog();
            print_order(ctx, &c, resolve_order(&c, &order)?);
        }
        OrderCmd::Add { supplier, order_ref, ordered, expected, notes, currency, lines } => {
            let c = s.catalog();
            let supplier_id = resolve_supplier(&c, &supplier)?.id;
            // Resolve the lines before creating anything, so a bad line leaves no empty order behind.
            let reqs = line_reqs(&lines, false)?;
            require_resolved(&c, reqs.clone())?;
            let id = s.create(
                |c| c.orders.iter().map(|o| o.id).collect(),
                |r, cb| {
                    r.create_purchase_order_then(
                        supplier_id,
                        order_ref.unwrap_or_default(),
                        ordered.unwrap_or_else(today),
                        expected.unwrap_or_default(),
                        notes.unwrap_or_default(),
                        currency.unwrap_or_default(),
                        cb,
                    )
                },
            )?;
            if !reqs.is_empty() {
                add_lines(ctx, id, reqs, None, None).map_err(|e| CliError::new(format!("Created order #{id}, but: {}", e.message)))?;
            }
            let c = s.catalog();
            if !ctx.json {
                print(&format!("Created order #{id}\n"));
            }
            print_order(ctx, &c, c.order(id).expect("created order"));
        }
        OrderCmd::Edit { order, supplier, order_ref, ordered, expected, notes, currency } => {
            if supplier.is_none() && order_ref.is_none() && ordered.is_none() && expected.is_none() && notes.is_none() && currency.is_none() {
                fail!("Nothing to change: pass at least one option");
            }
            let c = s.catalog();
            let o = resolve_order(&c, &order)?.clone();
            let supplier_id = match &supplier {
                Some(r) => resolve_supplier(&c, r)?.id,
                None => o.supplier_id,
            };
            let expected = expected.map(|e| if e.trim().eq_ignore_ascii_case("none") { String::new() } else { e });
            s.call(|r, cb| {
                r.update_purchase_order_then(
                    o.id,
                    supplier_id,
                    order_ref.unwrap_or(o.order_ref.clone()),
                    ordered.unwrap_or(o.ordered_on.clone()),
                    expected.unwrap_or(o.expected_on.clone()),
                    o.cancelled,
                    notes.unwrap_or(o.notes.clone()),
                    currency.unwrap_or(o.currency.clone()),
                    cb,
                )
            })?;
            let c = s.catalog();
            print_order(ctx, &c, c.order(o.id).expect("updated order"));
        }
        OrderCmd::Line { cmd } => {
            let c = s.catalog();
            let order_id = match &cmd {
                LineCmd::Add { order, .. } | LineCmd::Set { order, .. } | LineCmd::Remove { order, .. } => resolve_order(&c, order)?.id,
            };
            match cmd {
                LineCmd::Add { lines, sku, price, .. } => add_lines(ctx, order_id, line_reqs(&lines, true)?, sku, price)?,
                LineCmd::Set { part, qty, sku, notes, price, .. } => {
                    let o = c.order(order_id).expect("order");
                    let l = find_line(&c, o, resolve_part(&c, &part)?)?;
                    let (id, sku, notes, price) = (l.id, sku.unwrap_or(l.supplier_sku.clone()), notes.unwrap_or(l.notes.clone()), price.unwrap_or(l.unit_price));
                    s.call(|r, cb| r.update_order_line_then(id, qty, sku, notes, price, cb))?;
                }
                LineCmd::Remove { part, .. } => {
                    let o = c.order(order_id).expect("order");
                    let id = find_line(&c, o, resolve_part(&c, &part)?)?.id;
                    s.call(|r, cb| r.remove_order_line_then(id, cb))?;
                }
            }
            let c = s.catalog();
            print_order(ctx, &c, c.order(order_id).expect("order"));
        }
        OrderCmd::Receive { order, part, qty } => {
            let c = s.catalog();
            let o = resolve_order(&c, &order)?;
            let order_id = o.id;
            let before: Vec<(u64, u32)> = c.lines_of_order(order_id).iter().map(|l| (l.id, l.received)).collect();
            match part {
                None => {
                    if qty.is_some() {
                        fail!("Give a part to receive a specific quantity");
                    }
                    s.call(|r, cb| r.receive_order_then(order_id, cb))?;
                }
                Some(part) => {
                    let l = find_line(&c, o, resolve_part(&c, &part)?)?;
                    let remaining = l.quantity.saturating_sub(l.received);
                    let n = qty.unwrap_or(remaining);
                    if n == 0 {
                        fail!("Nothing left to receive for #{} {} on this order", l.part_id, c.part_name(l.part_id));
                    }
                    let id = l.id;
                    s.call(|r, cb| r.receive_order_line_then(id, n, cb))?;
                }
            }
            let c = s.catalog();
            let o = c.order(order_id).expect("order");
            let received: Vec<(&OrderLine, u32)> = c
                .lines_of_order(order_id)
                .into_iter()
                .filter_map(|l| {
                    let was = before.iter().find(|(id, _)| *id == l.id).map(|(_, r)| *r).unwrap_or(0);
                    (l.received > was).then_some((l, l.received - was))
                })
                .collect();
            if ctx.json {
                print_json(&json!({
                    "order": json::order(&c, o),
                    "received": received.iter().map(|(l, n)| json!({"part_id": l.part_id, "part": c.part_name(l.part_id), "quantity": n, "owned_now": c.part(l.part_id).map(|p| p.quantity).unwrap_or(0)})).collect::<Vec<_>>(),
                }));
            } else {
                print(&format!("Received into stock (order {}):", c.order_label(o)));
                let rows: Vec<Vec<String>> = received
                    .iter()
                    .map(|(l, n)| {
                        let p = c.part(l.part_id);
                        vec![format!("+{n}"), format!("#{} {}", l.part_id, c.part_name(l.part_id)), p.map(|p| p.quantity.to_string()).unwrap_or_default(), p.map(|p| c.location_path(p.location_id)).unwrap_or_default()]
                    })
                    .collect();
                print(&table(&["QTY", "PART", "OWNED NOW", "LOCATION"], &rows, "  "));
                print(&format!("\nOrder is now {}; {} still to arrive.", c.order_status(o).as_str(), plural(c.outstanding(o) as usize, "unit")));
            }
        }
        OrderCmd::Unreceive { order, part, qty } => {
            let c = s.catalog();
            let o = resolve_order(&c, &order)?;
            let l = find_line(&c, o, resolve_part(&c, &part)?)?;
            let (id, order_id) = (l.id, o.id);
            s.call(|r, cb| r.unreceive_order_line_then(id, qty, cb))?;
            let c = s.catalog();
            print_order(ctx, &c, c.order(order_id).expect("order"));
        }
        OrderCmd::Cancel { order, undo } => {
            let c = s.catalog();
            let o = resolve_order(&c, &order)?.clone();
            let id = o.id;
            s.call(|r, cb| {
                r.update_purchase_order_then(
                    id,
                    o.supplier_id,
                    o.order_ref.clone(),
                    o.ordered_on.clone(),
                    o.expected_on.clone(),
                    !undo,
                    o.notes.clone(),
                    o.currency.clone(),
                    cb,
                )
            })?;
            let c = s.catalog();
            print_order(ctx, &c, c.order(id).expect("order"));
        }
        OrderCmd::Delete { order, yes } => {
            let c = s.catalog();
            let o = resolve_order(&c, &order)?;
            let label = c.order_label(o);
            super::require_yes(yes, &format!("order #{} {label} and its {} (received units stay in stock)", o.id, plural(c.lines_of_order(o.id).len(), "line")))?;
            let id = o.id;
            s.call(|r, cb| r.delete_purchase_order_then(id, cb))?;
            if ctx.json { print_json(&json!({"deleted": {"id": id, "order": label}})) } else { print(&format!("Deleted order #{id} {label}")) }
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(19_782), "2024-02-29");
        assert_eq!(civil_date(20_797), "2026-12-10");
    }

    #[test]
    fn status_filters() {
        assert_eq!(status_filter(false, None).unwrap(), Some(vec![OrderStatus::Open, OrderStatus::Partial]));
        assert_eq!(status_filter(true, None).unwrap(), None);
        assert_eq!(status_filter(false, Some("Received")).unwrap(), Some(vec![OrderStatus::Received]));
        assert!(status_filter(false, Some("lost")).is_err());
    }
}
