//! JSON shapes printed with `--json`.

use serde_json::{json, Value};

use crate::catalog::Catalog;
use crate::module_bindings::{Manufacturer, OrderLine, Part, PartUsage, Project, ProjectStatus, PurchaseOrder, StockMovement, Supplier};

fn time(t: &spacetimedb_sdk::Timestamp) -> String {
    t.to_rfc3339().unwrap_or_default()
}

pub fn part(c: &Catalog, p: &Part) -> Value {
    json!({
        "id": p.id,
        "name": p.name,
        "mpn": p.mpn,
        "value": p.value,
        "package": p.package,
        "unit": p.unit,
        "min_quantity": p.min_quantity,
        "low": c.is_low(p),
        "last_price": c.last_price(p.id).map(|(x, cur)| json!({"unit_price": x, "currency": cur})),
        "type_id": p.part_type_id,
        "type_path": c.type_path(p.part_type_id),
        "manufacturer_id": p.manufacturer_id,
        "manufacturer": c.manufacturer_name(p.manufacturer_id),
        "location_id": p.location_id,
        "location_path": c.location_path(p.location_id),
        "quantity": p.quantity,
        "used": c.used(p.id),
        "available": c.available(p),
        "on_order": c.on_order(p.id),
        "description": p.description,
        "datasheet_url": p.datasheet_url,
        "notes": p.notes,
        "created_at": time(&p.created_at),
        "updated_at": time(&p.updated_at),
    })
}

/// Compact part summary for embedding in other objects.
pub fn part_ref(c: &Catalog, p: &Part) -> Value {
    json!({
        "id": p.id,
        "name": p.name,
        "mpn": p.mpn,
        "value": p.value,
        "package": p.package,
        "location_id": p.location_id,
        "location_path": c.location_path(p.location_id),
        "quantity": p.quantity,
        "available": c.available(p),
        "on_order": c.on_order(p.id),
    })
}

pub fn usage(c: &Catalog, u: &PartUsage) -> Value {
    let part = c.part(u.part_id);
    json!({
        "id": u.id,
        "project_id": u.project_id,
        "project": c.project(u.project_id).map(|p| p.name.as_str()).unwrap_or(""),
        "part_id": u.part_id,
        "part": part.map(|p| p.name.as_str()).unwrap_or(""),
        "mpn": part.map(|p| p.mpn.as_str()).unwrap_or(""),
        "quantity": u.quantity,
        "consumed": u.consumed,
        "reserved": crate::catalog::reserved(u),
        "notes": u.notes,
        "location_id": part.map(|p| p.location_id).unwrap_or(0),
        "location_path": part.map(|p| c.location_path(p.location_id)).unwrap_or_default(),
        "part_quantity": part.map(|p| p.quantity).unwrap_or(0),
        "part_available": part.map(|p| c.available(p)).unwrap_or(0),
    })
}

pub fn project(c: &Catalog, p: &Project) -> Value {
    let usages = c.usages_of_project(p.id);
    json!({
        "id": p.id,
        "name": p.name,
        "status_id": p.project_status_id,
        "status": c.status_name(p.project_status_id),
        "description": p.description,
        "url": p.url,
        "part_count": usages.len(),
        "unit_count": usages.iter().map(|u| u.quantity as u64).sum::<u64>(),
        "built_unit_count": usages.iter().map(|u| u.consumed as u64).sum::<u64>(),
        "created_at": time(&p.created_at),
        "updated_at": time(&p.updated_at),
    })
}

pub fn manufacturer(c: &Catalog, m: &Manufacturer) -> Value {
    json!({
        "id": m.id,
        "name": m.name,
        "website": m.website,
        "part_count": c.parts.iter().filter(|p| p.manufacturer_id == m.id).count(),
    })
}

pub fn status(c: &Catalog, s: &ProjectStatus) -> Value {
    json!({
        "id": s.id,
        "name": s.name,
        "sort_order": s.sort_order,
        "project_count": c.projects.iter().filter(|p| p.project_status_id == s.id).count(),
    })
}

pub fn supplier(c: &Catalog, s: &Supplier) -> Value {
    json!({
        "id": s.id,
        "name": s.name,
        "website": s.website,
        "order_count": c.orders.iter().filter(|o| o.supplier_id == s.id).count(),
    })
}

pub fn order(c: &Catalog, o: &PurchaseOrder) -> Value {
    let lines = c.lines_of_order(o.id);
    json!({
        "id": o.id,
        "supplier_id": o.supplier_id,
        "supplier": c.supplier_name(o.supplier_id),
        "order_ref": o.order_ref,
        "ordered_on": o.ordered_on,
        "expected_on": o.expected_on,
        "status": c.order_status(o).as_str(),
        "cancelled": o.cancelled,
        "line_count": lines.len(),
        "outstanding": c.outstanding(o),
        "currency": o.currency,
        "total": c.order_total(o),
        "notes": o.notes,
        "created_at": time(&o.created_at),
        "updated_at": time(&o.updated_at),
    })
}

pub fn order_line(c: &Catalog, l: &OrderLine) -> Value {
    let part = c.part(l.part_id);
    json!({
        "id": l.id,
        "order_id": l.purchase_order_id,
        "order": c.order(l.purchase_order_id).map(|o| c.order_label(o)).unwrap_or_default(),
        "part_id": l.part_id,
        "part": part.map(|p| p.name.as_str()).unwrap_or(""),
        "mpn": part.map(|p| p.mpn.as_str()).unwrap_or(""),
        "quantity": l.quantity,
        "received": l.received,
        "outstanding": l.quantity.saturating_sub(l.received),
        "unit_price": if l.unit_price > 0.0 { json!(l.unit_price) } else { Value::Null },
        "supplier_sku": l.supplier_sku,
        "notes": l.notes,
    })
}

pub fn movement(c: &Catalog, m: &StockMovement) -> Value {
    json!({
        "id": m.id,
        "part_id": m.part_id,
        "delta": m.delta,
        "quantity_after": m.quantity_after,
        "reason": m.reason,
        "ref_id": m.ref_id,
        "source": movement_source(c, m),
        "note": m.note,
        "at": time(&m.at),
    })
}

/// What a movement came from: the order for (un)received, the project for (un)built.
pub fn movement_source(c: &Catalog, m: &StockMovement) -> String {
    match m.reason.as_str() {
        "received" | "unreceived" => c
            .lines
            .iter()
            .find(|l| l.id == m.ref_id)
            .and_then(|l| c.order(l.purchase_order_id))
            .map(|o| format!("order {}", c.order_label(o)))
            .unwrap_or_default(),
        "built" | "unbuilt" => c
            .usages
            .iter()
            .find(|u| u.id == m.ref_id)
            .and_then(|u| c.project(u.project_id))
            .map(|p| format!("project {}", p.name))
            .unwrap_or_default(),
        _ => String::new(),
    }
}
