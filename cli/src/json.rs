//! JSON shapes printed with `--json`.

use serde_json::{json, Value};

use crate::catalog::Catalog;
use crate::module_bindings::{Manufacturer, Part, PartUsage, Project, ProjectStatus};

fn time(t: &spacetimedb_sdk::Timestamp) -> String {
    t.to_rfc3339().unwrap_or_default()
}

pub fn part(c: &Catalog, p: &Part) -> Value {
    json!({
        "id": p.id,
        "name": p.name,
        "mpn": p.mpn,
        "type_id": p.part_type_id,
        "type_path": c.type_path(p.part_type_id),
        "manufacturer_id": p.manufacturer_id,
        "manufacturer": c.manufacturer_name(p.manufacturer_id),
        "location_id": p.location_id,
        "location_path": c.location_path(p.location_id),
        "quantity": p.quantity,
        "used": c.used(p.id),
        "available": c.available(p),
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
        "location_id": p.location_id,
        "location_path": c.location_path(p.location_id),
        "quantity": p.quantity,
        "available": c.available(p),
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
