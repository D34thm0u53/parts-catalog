use std::collections::HashMap;

use clap::Args;
use serde_json::json;

use super::parts::{filter, Filters};
use super::Ctx;
use crate::catalog::{reserved, Catalog};
use crate::error::Result;
use crate::json;
use crate::module_bindings::Part;
use crate::output::{plural, print, print_json, table};
use crate::resolve::{resolve_part, resolve_project};
use crate::search::search_parts;

/// A part and, in pick-list mode, how many the project needs.
type Item<'a> = (&'a Part, Option<u32>);

/// Prints parts grouped by location, in tree order, with "no location" last. `need` gives the
/// quantity a project needs (pick-list mode).
pub fn print_by_location(ctx: &Ctx, c: &Catalog, items: &[(&Part, Option<u32>)], pick_list: bool) {
    let order: HashMap<u64, usize> = c.locations.flatten().iter().enumerate().map(|(i, (n, _))| (n.id, i)).collect();
    let mut groups: Vec<(u64, Vec<Item>)> = Vec::new();
    for &(part, need) in items {
        let loc = if c.locations.get(part.location_id).is_some() { part.location_id } else { 0 };
        match groups.iter_mut().find(|(l, _)| *l == loc) {
            Some((_, list)) => list.push((part, need)),
            None => groups.push((loc, vec![(part, need)])),
        }
    }
    groups.sort_by_key(|(loc, _)| if *loc == 0 { usize::MAX } else { order.get(loc).copied().unwrap_or(usize::MAX - 1) });

    if ctx.json {
        return print_json(&json!(groups
            .iter()
            .map(|(loc, list)| json!({
                "location_id": loc,
                "location_path": c.location_path(*loc),
                "parts": list.iter().map(|(p, need)| {
                    let mut v = json::part_ref(c, p);
                    if let Some(n) = need { v["need"] = json!(n); }
                    v
                }).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()));
    }
    if items.is_empty() {
        return print("No parts match.");
    }
    for (loc, list) in &groups {
        print(&if *loc == 0 { "(no location)".to_string() } else { c.location_path(*loc) });
        let headers: &[&str] = if pick_list { &["PART", "NAME", "MPN", "NEED", "OWNED", "AVAIL"] } else { &["PART", "NAME", "MPN", "OWNED", "AVAIL"] };
        let rows: Vec<Vec<String>> = list
            .iter()
            .map(|(p, need)| {
                let avail = c.available(p);
                let mut row = vec![p.id.to_string(), p.name.clone(), p.mpn.clone()];
                if pick_list {
                    row.push(need.unwrap_or(0).to_string());
                }
                row.push(p.quantity.to_string());
                row.push(if avail < 0 { format!("{avail} !") } else { avail.to_string() });
                row
            })
            .collect();
        print(&table(headers, &rows, "  "));
        print("");
    }
    print(&format!("{} in {}", plural(items.len(), "part"), plural(groups.len(), "location")));
}

#[derive(Args)]
pub struct WhereArgs {
    /// Only these parts (any reference `parts part show` accepts)
    #[arg(value_name = "PART")]
    pub parts: Vec<String>,
    /// Only parts assigned to this project, with the quantity it needs
    #[arg(short, long)]
    pub project: Option<String>,
    /// Only parts matching this search
    #[arg(short, long, value_name = "TEXT")]
    pub search: Option<String>,
    #[command(flatten)]
    pub filters: Filters,
}

pub const WHERE_HELP: &str = "\
With no arguments, lists every part grouped by storage location.

Examples:
  parts where --project \"Weather station\"   pick list: each assigned part, how many are needed, where it is
  parts where ESP32-S3 BME280               where specific parts are
  parts where --location \"Shelf A\"          everything in Shelf A and below
  parts where --search resistor             matching parts, grouped by location";

pub fn run(ctx: &Ctx, a: WhereArgs) -> Result<i32> {
    let c = ctx.s.catalog();
    let project = a.project.as_deref().map(|r| resolve_project(&c, r)).transpose()?;
    // A pick list only shows what is still to be picked: reserved, not yet built in.
    let mut pool: Vec<&Part> =
        c.parts.iter().filter(|p| project.is_none_or(|pr| c.find_usage(pr.id, p.id).is_some_and(|u| reserved(u) > 0))).collect();
    if !a.parts.is_empty() {
        let wanted = a.parts.iter().map(|r| resolve_part(&c, r).map(|p| p.id)).collect::<Result<Vec<_>>>()?;
        pool.retain(|p| wanted.contains(&p.id));
    }
    if let Some(q) = &a.search {
        pool = search_parts(&c, q, pool);
    }
    let parts = filter(&c, &a.filters, pool)?;
    let items: Vec<(&Part, Option<u32>)> =
        parts.into_iter().map(|p| (p, project.and_then(|pr| c.find_usage(pr.id, p.id)).map(reserved))).collect();
    print_by_location(ctx, &c, &items, project.is_some());
    Ok(0)
}
