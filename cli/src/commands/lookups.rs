//! Part types and locations (trees), manufacturers, suppliers and project statuses.

use clap::{Args, Subcommand};
use serde_json::json;

use super::parts::print_list;
use super::where_::print_by_location;
use super::Ctx;
use crate::catalog::{Catalog, Tree, TreeNode};
use crate::error::Result;
use crate::module_bindings::*;
use crate::output::{fields, print, print_json, table};
use crate::resolve::{resolve_location_id, resolve_manufacturer, resolve_status, resolve_supplier, resolve_type_id};
use crate::session::{ReducerCallback, Session};
use crate::{fail, json};

// --- Trees: part types and locations ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Type,
    Location,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Type => "type",
            Kind::Location => "location",
        }
    }
}

#[derive(Args)]
pub struct NodeFields {
    /// Parent (id, name or path; "none" for top level)
    #[arg(long)]
    pub parent: Option<String>,
    /// Description
    #[arg(short, long, value_name = "TEXT")]
    pub description: Option<String>,
    /// Sort position among siblings (default: last)
    #[arg(long, allow_hyphen_values = true, value_name = "N")]
    pub order: Option<i32>,
}

#[derive(Subcommand)]
pub enum TreeCmd {
    /// Show the tree with part counts (including everything below each node)
    List {
        /// Only this node and everything below it
        #[arg(long, value_name = "NODE")]
        under: Option<String>,
        /// One full path per line instead of an indented tree
        #[arg(long)]
        flat: bool,
    },
    /// Show a node and every part in it or below it (for locations: grouped by sub-location)
    Show { node: String },
    /// Create a node
    #[command(after_help = "Examples:\n  parts location add \"Shelf A\"\n  parts location add \"Drawer 3\" --parent \"Shelf A\"\n  parts location add \"Bin 12\" --parent \"Shelf A/Drawer 3\" -d \"SMD resistors\"\n  parts type add \"Voltage Regulator\" --parent \"Semiconductor/IC\"")]
    Add {
        name: String,
        #[command(flatten)]
        fields: NodeFields,
    },
    /// Rename, move or re-describe a node (fields not given are kept)
    Edit {
        node: String,
        /// New name
        #[arg(short, long)]
        name: Option<String>,
        #[command(flatten)]
        fields: NodeFields,
    },
    /// Delete a node (only when it has nothing below it and no parts)
    Delete {
        node: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

/// A tree node's editable fields, independent of its table.
struct Node {
    id: u64,
    name: String,
    parent_id: u64,
    description: String,
    sort_order: i32,
}

fn to_node(n: &impl TreeNode) -> Node {
    Node { id: n.id(), name: n.name().to_string(), parent_id: n.parent_id(), description: n.description().to_string(), sort_order: n.sort_order() }
}

/// Operations that differ between the two tree tables.
struct Ops {
    kind: Kind,
    plural: &'static str,
}

impl Ops {
    fn resolve(&self, c: &Catalog, r: &str, allow_none: bool) -> Result<u64> {
        match self.kind {
            Kind::Type => resolve_type_id(c, r, allow_none),
            Kind::Location => resolve_location_id(c, r, allow_none),
        }
    }

    fn path(&self, c: &Catalog, id: u64) -> String {
        match self.kind {
            Kind::Type => c.type_path(id),
            Kind::Location => c.location_path(id),
        }
    }

    fn node(&self, c: &Catalog, id: u64) -> Option<Node> {
        match self.kind {
            Kind::Type => c.types.get(id).map(to_node),
            Kind::Location => c.locations.get(id).map(to_node),
        }
    }

    /// (node, depth) in display order.
    fn flatten(&self, c: &Catalog) -> Vec<(Node, usize)> {
        fn go<T: TreeNode>(t: &Tree<T>) -> Vec<(Node, usize)> {
            t.flatten().into_iter().map(|(n, d)| (to_node(n), d)).collect()
        }
        match self.kind {
            Kind::Type => go(&c.types),
            Kind::Location => go(&c.locations),
        }
    }

    fn descendants(&self, c: &Catalog, id: u64) -> std::collections::HashSet<u64> {
        match self.kind {
            Kind::Type => c.types.descendants(id),
            Kind::Location => c.locations.descendants(id),
        }
    }

    fn child_count(&self, c: &Catalog, id: u64) -> usize {
        match self.kind {
            Kind::Type => c.types.children(id).len(),
            Kind::Location => c.locations.children(id).len(),
        }
    }

    fn children(&self, c: &Catalog, id: u64) -> Vec<(u64, String)> {
        match self.kind {
            Kind::Type => c.types.children(id).iter().map(|n| (n.id, n.name.clone())).collect(),
            Kind::Location => c.locations.children(id).iter().map(|n| (n.id, n.name.clone())).collect(),
        }
    }

    fn part_key(&self, p: &Part) -> u64 {
        match self.kind {
            Kind::Type => p.part_type_id,
            Kind::Location => p.location_id,
        }
    }

    fn counts(&self, c: &Catalog, id: u64) -> (usize, usize) {
        let ids = self.descendants(c, id);
        let direct = c.parts.iter().filter(|p| self.part_key(p) == id).count();
        let total = c.parts.iter().filter(|p| ids.contains(&self.part_key(p))).count();
        (direct, total)
    }

    fn node_json(&self, c: &Catalog, n: &Node) -> serde_json::Value {
        let (direct, total) = self.counts(c, n.id);
        json!({
            "id": n.id, "name": n.name, "parent_id": n.parent_id, "path": self.path(c, n.id),
            "description": n.description, "sort_order": n.sort_order, "part_count": direct, "total_part_count": total,
        })
    }

    fn create(&self, s: &Session, n: Node) -> Result<u64> {
        match self.kind {
            Kind::Type => s.create(
                |c| c.types.all().map(|t| t.id).collect(),
                |r, cb: ReducerCallback| r.create_part_type_then(n.name, n.parent_id, n.description, n.sort_order, cb),
            ),
            Kind::Location => s.create(
                |c| c.locations.all().map(|l| l.id).collect(),
                |r, cb: ReducerCallback| r.create_location_then(n.name, n.parent_id, n.description, n.sort_order, cb),
            ),
        }
    }

    fn update(&self, s: &Session, n: Node) -> Result<()> {
        match self.kind {
            Kind::Type => s.call(|r, cb| r.update_part_type_then(n.id, n.name, n.parent_id, n.description, n.sort_order, cb)),
            Kind::Location => s.call(|r, cb| r.update_location_then(n.id, n.name, n.parent_id, n.description, n.sort_order, cb)),
        }
    }

    fn delete(&self, s: &Session, id: u64) -> Result<()> {
        match self.kind {
            Kind::Type => s.call(|r, cb| r.delete_part_type_then(id, cb)),
            Kind::Location => s.call(|r, cb| r.delete_location_then(id, cb)),
        }
    }
}

pub fn run_tree(ctx: &Ctx, kind: Kind, cmd: Option<TreeCmd>) -> Result<i32> {
    let ops = Ops { kind, plural: if kind == Kind::Type { "types" } else { "locations" } };
    let what = kind.name();
    let s = &ctx.s;
    match cmd.unwrap_or(TreeCmd::List { under: None, flat: false }) {
        TreeCmd::List { under, flat } => {
            let c = s.catalog();
            let under = under.as_deref().map(|r| ops.resolve(&c, r, false)).transpose()?;
            let keep = under.map(|id| ops.descendants(&c, id));
            let rows: Vec<(Node, usize)> = ops.flatten(&c).into_iter().filter(|(n, _)| keep.as_ref().is_none_or(|k| k.contains(&n.id))).collect();
            if ctx.json {
                print_json(&json!(rows.iter().map(|(n, _)| ops.node_json(&c, n)).collect::<Vec<_>>()));
            } else if rows.is_empty() {
                print(&format!("No {} yet. Add one with `parts {what} add <name>`.", ops.plural));
            } else {
                let base = rows.first().map(|(_, d)| *d).unwrap_or(0);
                let body: Vec<Vec<String>> = rows
                    .iter()
                    .map(|(n, depth)| {
                        let label = if flat { ops.path(&c, n.id) } else { format!("{}{}", "  ".repeat(depth - base), n.name) };
                        vec![n.id.to_string(), label, ops.counts(&c, n.id).1.to_string()]
                    })
                    .collect();
                print(&table(&["ID", if flat { "PATH" } else { "NAME" }, "PARTS"], &body, ""));
            }
        }
        TreeCmd::Show { node } => {
            let c = s.catalog();
            let id = ops.resolve(&c, &node, false)?;
            let n = ops.node(&c, id).expect("resolved node");
            let ids = ops.descendants(&c, id);
            let parts: Vec<&Part> = c.parts.iter().filter(|p| ids.contains(&ops.part_key(p))).collect();
            let children = ops.children(&c, id);
            if ctx.json {
                let mut v = ops.node_json(&c, &n);
                v["children"] = json!(children.iter().map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>());
                v["parts"] = json!(parts.iter().map(|p| json::part(&c, p)).collect::<Vec<_>>());
                print_json(&v);
            } else {
                print(&format!("#{id} {}", ops.path(&c, id)));
                print(&fields(&[
                    ("Description", n.description.clone()),
                    (if kind == Kind::Type { "Sub-types" } else { "Sub-locations" }, children.iter().map(|(id, name)| format!("{name} (#{id})")).collect::<Vec<_>>().join(", ")),
                ]));
                print("");
                if kind == Kind::Location {
                    print_by_location(ctx, &c, &parts.iter().map(|p| (*p, None)).collect::<Vec<_>>(), false);
                } else {
                    print_list(ctx, &c, &parts);
                }
            }
        }
        TreeCmd::Add { name, fields } => {
            let c = s.catalog();
            let parent_id = fields.parent.as_deref().map(|r| ops.resolve(&c, r, true)).transpose()?.unwrap_or(0);
            let sort_order = fields.order.unwrap_or(ops.child_count(&c, parent_id) as i32);
            let id = ops.create(s, Node { id: 0, name, parent_id, description: fields.description.unwrap_or_default(), sort_order })?;
            let c = s.catalog();
            if ctx.json {
                print_json(&ops.node_json(&c, &ops.node(&c, id).expect("created node")));
            } else {
                print(&format!("Created {what} #{id} {}", ops.path(&c, id)));
            }
        }
        TreeCmd::Edit { node, name, fields } => {
            if name.is_none() && fields.parent.is_none() && fields.description.is_none() && fields.order.is_none() {
                fail!("Nothing to change: pass at least one option");
            }
            let c = s.catalog();
            let id = ops.resolve(&c, &node, false)?;
            let n = ops.node(&c, id).expect("resolved node");
            let parent_id = match &fields.parent {
                Some(r) => ops.resolve(&c, r, true)?,
                None => n.parent_id,
            };
            ops.update(
                s,
                Node {
                    id,
                    name: name.unwrap_or(n.name),
                    parent_id,
                    description: fields.description.unwrap_or(n.description),
                    sort_order: fields.order.unwrap_or(n.sort_order),
                },
            )?;
            let c = s.catalog();
            if ctx.json {
                print_json(&ops.node_json(&c, &ops.node(&c, id).expect("updated node")));
            } else {
                print(&format!("Updated {what} #{id} {}", ops.path(&c, id)));
            }
        }
        TreeCmd::Delete { node, yes } => {
            let c = s.catalog();
            let id = ops.resolve(&c, &node, false)?;
            let path = ops.path(&c, id);
            super::require_yes(yes, &format!("{what} #{id} \"{path}\""))?;
            ops.delete(s, id)?;
            if ctx.json {
                print_json(&json!({"deleted": {"id": id, "path": path}}));
            } else {
                print(&format!("Deleted {what} #{id} \"{path}\""));
            }
        }
    }
    Ok(0)
}

// --- Manufacturers -------------------------------------------------------------------------------

#[derive(Subcommand)]
pub enum ManufacturerCmd {
    /// List manufacturers with part counts
    List,
    /// Create a manufacturer
    Add {
        name: String,
        /// Website
        #[arg(short, long)]
        website: Option<String>,
    },
    /// Rename a manufacturer or change its website
    Edit {
        manufacturer: String,
        /// New name
        #[arg(short, long)]
        name: Option<String>,
        /// Website
        #[arg(short, long)]
        website: Option<String>,
    },
    /// Delete a manufacturer (only when no parts use it)
    Delete {
        manufacturer: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

pub fn run_manufacturer(ctx: &Ctx, cmd: Option<ManufacturerCmd>) -> Result<i32> {
    let s = &ctx.s;
    match cmd.unwrap_or(ManufacturerCmd::List) {
        ManufacturerCmd::List => {
            let c = s.catalog();
            if ctx.json {
                print_json(&json!(c.manufacturers.iter().map(|m| json::manufacturer(&c, m)).collect::<Vec<_>>()));
            } else if c.manufacturers.is_empty() {
                print("No manufacturers yet.");
            } else {
                let rows: Vec<Vec<String>> = c
                    .manufacturers
                    .iter()
                    .map(|m| vec![m.id.to_string(), m.name.clone(), c.parts.iter().filter(|p| p.manufacturer_id == m.id).count().to_string(), m.website.clone()])
                    .collect();
                print(&table(&["ID", "NAME", "PARTS", "WEBSITE"], &rows, ""));
            }
        }
        ManufacturerCmd::Add { name, website } => {
            let id = s.create(|c| c.manufacturers.iter().map(|m| m.id).collect(), |r, cb| r.create_manufacturer_then(name, website.unwrap_or_default(), cb))?;
            let c = s.catalog();
            let m = c.manufacturer(id).expect("created manufacturer");
            if ctx.json { print_json(&json::manufacturer(&c, m)) } else { print(&format!("Created manufacturer #{} {}", m.id, m.name)) }
        }
        ManufacturerCmd::Edit { manufacturer, name, website } => {
            if name.is_none() && website.is_none() {
                fail!("Nothing to change: pass --name and/or --website");
            }
            let c = s.catalog();
            let m = resolve_manufacturer(&c, &manufacturer)?;
            let id = m.id;
            s.call(|r, cb| r.update_manufacturer_then(id, name.unwrap_or(m.name.clone()), website.unwrap_or(m.website.clone()), cb))?;
            let c = s.catalog();
            let m = c.manufacturer(id).expect("updated manufacturer");
            if ctx.json { print_json(&json::manufacturer(&c, m)) } else { print(&format!("Updated manufacturer #{} {}", m.id, m.name)) }
        }
        ManufacturerCmd::Delete { manufacturer, yes } => {
            let c = s.catalog();
            let m = resolve_manufacturer(&c, &manufacturer)?;
            super::require_yes(yes, &format!("manufacturer #{} \"{}\"", m.id, m.name))?;
            s.call(|r, cb| r.delete_manufacturer_then(m.id, cb))?;
            if ctx.json { print_json(&json!({"deleted": {"id": m.id, "name": m.name}})) } else { print(&format!("Deleted manufacturer #{} \"{}\"", m.id, m.name)) }
        }
    }
    Ok(0)
}

// --- Suppliers -----------------------------------------------------------------------------------

#[derive(Subcommand)]
pub enum SupplierCmd {
    /// List suppliers with order counts
    List,
    /// Create a supplier
    Add {
        name: String,
        /// Website
        #[arg(short, long)]
        website: Option<String>,
    },
    /// Rename a supplier or change its website
    Edit {
        supplier: String,
        /// New name
        #[arg(short, long)]
        name: Option<String>,
        /// Website
        #[arg(short, long)]
        website: Option<String>,
    },
    /// Delete a supplier (only when no orders are from it)
    Delete {
        supplier: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

pub fn run_supplier(ctx: &Ctx, cmd: Option<SupplierCmd>) -> Result<i32> {
    let s = &ctx.s;
    match cmd.unwrap_or(SupplierCmd::List) {
        SupplierCmd::List => {
            let c = s.catalog();
            if ctx.json {
                print_json(&json!(c.suppliers.iter().map(|x| json::supplier(&c, x)).collect::<Vec<_>>()));
            } else if c.suppliers.is_empty() {
                print("No suppliers yet.");
            } else {
                let rows: Vec<Vec<String>> = c
                    .suppliers
                    .iter()
                    .map(|x| vec![x.id.to_string(), x.name.clone(), c.orders.iter().filter(|o| o.supplier_id == x.id).count().to_string(), x.website.clone()])
                    .collect();
                print(&table(&["ID", "NAME", "ORDERS", "WEBSITE"], &rows, ""));
            }
        }
        SupplierCmd::Add { name, website } => {
            let id = s.create(|c| c.suppliers.iter().map(|x| x.id).collect(), |r, cb| r.create_supplier_then(name, website.unwrap_or_default(), cb))?;
            let c = s.catalog();
            let x = c.supplier(id).expect("created supplier");
            if ctx.json { print_json(&json::supplier(&c, x)) } else { print(&format!("Created supplier #{} {}", x.id, x.name)) }
        }
        SupplierCmd::Edit { supplier, name, website } => {
            if name.is_none() && website.is_none() {
                fail!("Nothing to change: pass --name and/or --website");
            }
            let c = s.catalog();
            let x = resolve_supplier(&c, &supplier)?;
            let id = x.id;
            s.call(|r, cb| r.update_supplier_then(id, name.unwrap_or(x.name.clone()), website.unwrap_or(x.website.clone()), cb))?;
            let c = s.catalog();
            let x = c.supplier(id).expect("updated supplier");
            if ctx.json { print_json(&json::supplier(&c, x)) } else { print(&format!("Updated supplier #{} {}", x.id, x.name)) }
        }
        SupplierCmd::Delete { supplier, yes } => {
            let c = s.catalog();
            let x = resolve_supplier(&c, &supplier)?;
            super::require_yes(yes, &format!("supplier #{} \"{}\"", x.id, x.name))?;
            s.call(|r, cb| r.delete_supplier_then(x.id, cb))?;
            if ctx.json { print_json(&json!({"deleted": {"id": x.id, "name": x.name}})) } else { print(&format!("Deleted supplier #{} \"{}\"", x.id, x.name)) }
        }
    }
    Ok(0)
}

// --- Project statuses ----------------------------------------------------------------------------

#[derive(Subcommand)]
pub enum StatusCmd {
    /// List project statuses in order, with project counts
    List,
    /// Create a project status
    Add {
        name: String,
        /// Sort position (default: last)
        #[arg(long, allow_hyphen_values = true, value_name = "N")]
        order: Option<i32>,
    },
    /// Rename or reorder a project status
    Edit {
        status: String,
        /// New name
        #[arg(short, long)]
        name: Option<String>,
        /// Sort position
        #[arg(long, allow_hyphen_values = true, value_name = "N")]
        order: Option<i32>,
    },
    /// Delete a project status (only when no projects use it)
    Delete {
        status: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

pub fn run_status(ctx: &Ctx, cmd: Option<StatusCmd>) -> Result<i32> {
    let s = &ctx.s;
    match cmd.unwrap_or(StatusCmd::List) {
        StatusCmd::List => {
            let c = s.catalog();
            if ctx.json {
                print_json(&json!(c.statuses.iter().map(|st| json::status(&c, st)).collect::<Vec<_>>()));
            } else if c.statuses.is_empty() {
                print("No statuses yet.");
            } else {
                let rows: Vec<Vec<String>> = c
                    .statuses
                    .iter()
                    .map(|st| {
                        let n = c.projects.iter().filter(|p| p.project_status_id == st.id).count();
                        vec![st.id.to_string(), st.name.clone(), st.sort_order.to_string(), n.to_string()]
                    })
                    .collect();
                print(&table(&["ID", "NAME", "ORDER", "PROJECTS"], &rows, ""));
            }
        }
        StatusCmd::Add { name, order } => {
            let order = order.unwrap_or(s.catalog().statuses.len() as i32);
            let id = s.create(|c| c.statuses.iter().map(|st| st.id).collect(), |r, cb| r.create_project_status_then(name, order, cb))?;
            let c = s.catalog();
            let st = c.status(id).expect("created status");
            if ctx.json { print_json(&json::status(&c, st)) } else { print(&format!("Created status #{} {}", st.id, st.name)) }
        }
        StatusCmd::Edit { status, name, order } => {
            if name.is_none() && order.is_none() {
                fail!("Nothing to change: pass --name and/or --order");
            }
            let c = s.catalog();
            let st = resolve_status(&c, &status)?;
            let id = st.id;
            s.call(|r, cb| r.update_project_status_then(id, name.unwrap_or(st.name.clone()), order.unwrap_or(st.sort_order), cb))?;
            let c = s.catalog();
            let st = c.status(id).expect("updated status");
            if ctx.json { print_json(&json::status(&c, st)) } else { print(&format!("Updated status #{} {}", st.id, st.name)) }
        }
        StatusCmd::Delete { status, yes } => {
            let c = s.catalog();
            let st = resolve_status(&c, &status)?;
            super::require_yes(yes, &format!("status #{} \"{}\"", st.id, st.name))?;
            s.call(|r, cb| r.delete_project_status_then(st.id, cb))?;
            if ctx.json { print_json(&json!({"deleted": {"id": st.id, "name": st.name}})) } else { print(&format!("Deleted status #{} \"{}\"", st.id, st.name)) }
        }
    }
    Ok(0)
}
