//! `parts export` (backup / spreadsheet) and `parts import` (bulk-add parts from a CSV).

use std::collections::HashMap;
use std::io::Read;

use clap::{Args, ValueEnum};
use serde_json::{json, Value};

use super::parts::update_part;
use super::Ctx;
use crate::catalog::{Catalog, Tree, TreeNode};
use crate::error::{CliError, Result};
use crate::module_bindings::*;
use crate::output::{plural, print, print_json, table, warn};
use crate::resolve::{norm, resolve_location_id, resolve_manufacturer_id, resolve_part, resolve_type_id};
use crate::fail;

// --- Export ----------------------------------------------------------------------------------------

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    /// Every table, as JSON: a complete backup
    Json,
    /// Parts only, as CSV with type / location paths: for spreadsheets, and `parts import`
    Csv,
}

pub const EXPORT_HELP: &str = "\
`--format json` (the default) writes every table: a full backup of the catalog. `--format csv`
writes one row per part with type and location as paths, in the format `parts import` reads,
so you can edit the catalog in a spreadsheet and import it back (rows keep their id).

Examples:
  parts export -o parts-backup.json
  parts export --format csv -o parts.csv";

#[derive(Args)]
pub struct ExportArgs {
    #[arg(short, long, value_enum, default_value = "json")]
    pub format: Format,
    /// Write to this file instead of stdout
    #[arg(short, long, value_name = "PATH")]
    pub output: Option<String>,
}

fn ts(t: &spacetimedb_sdk::Timestamp) -> String {
    t.to_rfc3339().unwrap_or_default()
}

fn backup(c: &Catalog) -> Value {
    let tree = |rows: Vec<Value>| json!(rows);
    json!({
        "format": "parts-catalog backup",
        "version": 1,
        "part_types": tree(c.types.all().map(|t| json!({"id": t.id, "name": t.name, "parent_id": t.parent_id, "description": t.description, "sort_order": t.sort_order})).collect()),
        "locations": tree(c.locations.all().map(|t| json!({"id": t.id, "name": t.name, "parent_id": t.parent_id, "description": t.description, "sort_order": t.sort_order})).collect()),
        "manufacturers": c.manufacturers.iter().map(|m| json!({"id": m.id, "name": m.name, "website": m.website})).collect::<Vec<_>>(),
        "project_statuses": c.statuses.iter().map(|s| json!({"id": s.id, "name": s.name, "sort_order": s.sort_order})).collect::<Vec<_>>(),
        "parts": c.parts.iter().map(|p| json!({
            "id": p.id, "name": p.name, "part_type_id": p.part_type_id, "manufacturer_id": p.manufacturer_id,
            "location_id": p.location_id, "mpn": p.mpn, "value": p.value, "package": p.package,
            "description": p.description, "quantity": p.quantity, "unit": p.unit, "min_quantity": p.min_quantity,
            "datasheet_url": p.datasheet_url, "notes": p.notes, "created_at": ts(&p.created_at), "updated_at": ts(&p.updated_at),
        })).collect::<Vec<_>>(),
        "projects": c.projects.iter().map(|p| json!({
            "id": p.id, "name": p.name, "project_status_id": p.project_status_id, "description": p.description,
            "url": p.url, "created_at": ts(&p.created_at), "updated_at": ts(&p.updated_at),
        })).collect::<Vec<_>>(),
        "part_usages": c.usages.iter().map(|u| json!({
            "id": u.id, "part_id": u.part_id, "project_id": u.project_id, "quantity": u.quantity, "consumed": u.consumed, "notes": u.notes,
        })).collect::<Vec<_>>(),
        "suppliers": c.suppliers.iter().map(|s| json!({"id": s.id, "name": s.name, "website": s.website})).collect::<Vec<_>>(),
        "purchase_orders": c.orders.iter().map(|o| json!({
            "id": o.id, "supplier_id": o.supplier_id, "order_ref": o.order_ref, "ordered_on": o.ordered_on,
            "expected_on": o.expected_on, "cancelled": o.cancelled, "currency": o.currency, "notes": o.notes,
            "created_at": ts(&o.created_at), "updated_at": ts(&o.updated_at),
        })).collect::<Vec<_>>(),
        "order_lines": c.lines.iter().map(|l| json!({
            "id": l.id, "purchase_order_id": l.purchase_order_id, "part_id": l.part_id, "quantity": l.quantity,
            "received": l.received, "unit_price": l.unit_price, "supplier_sku": l.supplier_sku, "notes": l.notes,
        })).collect::<Vec<_>>(),
        "stock_movements": c.movements.iter().map(|m| json!({
            "id": m.id, "part_id": m.part_id, "delta": m.delta, "quantity_after": m.quantity_after, "reason": m.reason,
            "ref_id": m.ref_id, "note": m.note, "at": ts(&m.at), "by": m.by.to_hex().to_string(),
        })).collect::<Vec<_>>(),
    })
}

/// Columns of the parts CSV, in order. `parts import` reads the same names.
const CSV_COLUMNS: &[&str] = &[
    "id", "name", "type", "quantity", "unit", "location", "manufacturer", "mpn", "value", "package", "min_quantity", "description",
    "datasheet_url", "notes", "available", "on_order",
];

fn parts_csv(c: &Catalog) -> Result<String> {
    let mut w = csv::Writer::from_writer(Vec::new());
    let err = |e: csv::Error| CliError::new(format!("Could not write CSV: {e}"));
    w.write_record(CSV_COLUMNS).map_err(err)?;
    for p in &c.parts {
        w.write_record([
            p.id.to_string(),
            p.name.clone(),
            c.types.path_name(p.part_type_id).replace(" > ", "/"),
            p.quantity.to_string(),
            p.unit.clone(),
            c.locations.path_name(p.location_id).replace(" > ", "/"),
            c.manufacturer_name(p.manufacturer_id),
            p.mpn.clone(),
            p.value.clone(),
            p.package.clone(),
            p.min_quantity.to_string(),
            p.description.clone(),
            p.datasheet_url.clone(),
            p.notes.clone(),
            c.available(p).to_string(),
            c.on_order(p.id).to_string(),
        ])
        .map_err(err)?;
    }
    let bytes = w.into_inner().map_err(|e| CliError::new(format!("Could not write CSV: {e}")))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn export(ctx: &Ctx, a: ExportArgs) -> Result<i32> {
    let c = ctx.s.catalog();
    let text = match a.format {
        Format::Json => serde_json::to_string_pretty(&backup(&c)).unwrap_or_default() + "\n",
        Format::Csv => parts_csv(&c)?,
    };
    match a.output {
        Some(path) if path != "-" => {
            std::fs::write(&path, text).map_err(|e| CliError::new(format!("Could not write {path}: {e}")))?;
            eprintln!("Wrote {} ({}) to {path}", plural(c.parts.len(), "part"), if matches!(a.format, Format::Json) { "full backup" } else { "CSV" });
        }
        _ => print(&text),
    }
    Ok(0)
}

// --- Import ----------------------------------------------------------------------------------------

pub const IMPORT_HELP: &str = "\
Reads a CSV with a header row. Column names are case-insensitive; only `name` and `type` are
required (a `type` column, or --type for every row):
  id               update this part (as written by `parts export --format csv`); ids that
                   don't exist in this catalog are ignored
  name, type       type is a path or name, e.g. \"Passive/Resistor\" or \"Resistor\"
  quantity (qty)   units owned
  unit, location (a path, e.g. \"Shelf A/Drawer 3\"), manufacturer, mpn (part number),
  value, package (footprint), min_quantity (min), description, datasheet_url (datasheet), notes
Other columns (like `available` from an export) are ignored.

A row updates an existing part when its id, or else its part number (mpn), matches one; without
an mpn, a part with exactly the same name and type is updated. Otherwise the row adds a part.
Updates change only the columns that are present and non-empty. The quantity is set to the CSV
value, or added to it with --add-quantity.

Everything is checked before anything changes: if any row has a problem, nothing is imported.
Use --dry-run to see what would happen. Types, locations and manufacturers must exist, unless
--create-missing is given.

Examples:
  parts import stash.csv --dry-run
  parts import stash.csv --create-missing
  parts import lcsc-order.csv --type Passive --add-quantity";

#[derive(Args)]
pub struct ImportArgs {
    /// CSV file ("-" for stdin)
    #[arg(value_name = "PATH|-")]
    pub file: String,
    /// Show what would change without changing anything
    #[arg(long)]
    pub dry_run: bool,
    /// Create types, locations and manufacturers that don't exist yet
    #[arg(long)]
    pub create_missing: bool,
    /// Add the CSV quantity to matched parts instead of setting it
    #[arg(long)]
    pub add_quantity: bool,
    /// Type for rows without a `type` column / value
    #[arg(short = 't', long = "type", value_name = "TYPE")]
    pub type_: Option<String>,
    /// Location for rows without a `location` value
    #[arg(short, long, value_name = "LOC")]
    pub location: Option<String>,
}

/// One CSV row, by canonical column name.
struct Row {
    line: usize,
    cells: HashMap<&'static str, String>,
}

impl Row {
    fn get(&self, col: &str) -> Option<&str> {
        self.cells.get(col).map(|s| s.trim()).filter(|s| !s.is_empty())
    }
}

fn canonical(header: &str) -> Option<&'static str> {
    let h = header.trim().to_lowercase().replace([' ', '-'], "_");
    Some(match h.as_str() {
        "id" | "#" => "id",
        "name" | "part" | "part_name" => "name",
        "type" | "part_type" | "category" => "type",
        "quantity" | "qty" | "owned" | "count" => "quantity",
        "unit" | "units" => "unit",
        "location" | "loc" | "storage" => "location",
        "manufacturer" | "mfr" | "mfg" | "brand" => "manufacturer",
        "mpn" | "part_number" | "manufacturer_part_number" | "mfr_part_number" | "model" => "mpn",
        "value" | "val" => "value",
        "package" | "footprint" | "pkg" => "package",
        "min_quantity" | "min" | "minimum" | "min_qty" => "min_quantity",
        "description" | "desc" => "description",
        "datasheet_url" | "datasheet" => "datasheet_url",
        "notes" | "note" | "comment" => "notes",
        _ => return None,
    })
}

fn read_rows(path: &str) -> Result<Vec<Row>> {
    let mut text = String::new();
    if path == "-" {
        std::io::stdin().read_to_string(&mut text).map_err(|e| CliError::new(format!("Could not read stdin: {e}")))?;
    } else {
        text = std::fs::read_to_string(path).map_err(|e| CliError::new(format!("Could not read {path}: {e}")))?;
    }
    let text = text.trim_start_matches('\u{feff}'); // Excel's UTF-8 BOM
    let mut r = csv::ReaderBuilder::new().flexible(true).from_reader(text.as_bytes());
    let headers: Vec<Option<&'static str>> = r.headers().map_err(|e| CliError::new(format!("Bad CSV header: {e}")))?.iter().map(canonical).collect();
    if !headers.contains(&Some("name")) {
        fail!("The CSV needs a `name` column (columns: {})", CSV_COLUMNS[..14].join(", "));
    }
    let mut rows = Vec::new();
    for (i, rec) in r.records().enumerate() {
        let rec = rec.map_err(|e| CliError::new(format!("Line {}: {e}", i + 2)))?;
        let cells: HashMap<&'static str, String> =
            headers.iter().zip(rec.iter()).filter_map(|(h, v)| h.map(|h| (h, v.to_string()))).collect();
        if cells.values().all(|v| v.trim().is_empty()) {
            continue;
        }
        rows.push(Row { line: i + 2, cells });
    }
    Ok(rows)
}

/// A lookup the import has to create first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Missing {
    Type(Vec<String>),
    Location(Vec<String>),
    Manufacturer(String),
}

impl Missing {
    fn label(&self) -> String {
        match self {
            Missing::Type(p) => format!("type {}", p.join("/")),
            Missing::Location(p) => format!("location {}", p.join("/")),
            Missing::Manufacturer(m) => format!("manufacturer {m}"),
        }
    }
}

fn split_path(path: &str) -> Vec<String> {
    path.split(['/', '>', '›']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// A reference that resolves now, or a lookup that doesn't exist yet (`--create-missing`).
enum Ref {
    Id(u64),
    Pending(Missing),
}

/// What one row will do.
enum Action {
    Create(Part),
    Update { before: Box<Part>, after: Part },
    Same,
}

struct Planned {
    line: usize,
    action: Action,
    type_ref: Ref,
    location_ref: Option<Ref>,
    manufacturer_ref: Option<Ref>,
}

fn parse_u32(row: &Row, col: &str) -> std::result::Result<Option<u32>, String> {
    row.get(col)
        .map(|v| {
            let v = v.replace([',', '_'], "");
            v.parse::<f64>().ok().filter(|n| *n >= 0.0 && n.fract() == 0.0 && *n <= u32::MAX as f64).map(|n| n as u32).ok_or(format!("{col} \"{v}\" is not a whole number"))
        })
        .transpose()
}

fn plan_row(c: &Catalog, a: &ImportArgs, row: &Row) -> std::result::Result<Planned, String> {
    let name = row.get("name").ok_or("name is empty")?.to_string();

    let tree_ref = |tree_id: std::result::Result<u64, CliError>, path: &str, make: fn(Vec<String>) -> Missing| -> std::result::Result<Ref, String> {
        match tree_id {
            Ok(id) => Ok(Ref::Id(id)),
            Err(e) if a.create_missing && e.message.starts_with("No ") => Ok(Ref::Pending(make(split_path(path)))),
            Err(e) => Err(e.message),
        }
    };
    let type_text = row.get("type").map(str::to_string).or_else(|| a.type_.clone());
    let location_text = row.get("location").map(str::to_string).or_else(|| a.location.clone());

    // Existing part: by id, else part number, else same name and type.
    let mpn = row.get("mpn").unwrap_or("");
    // An id that doesn't exist here (e.g. an export from another database) falls back to
    // matching by part number / name, so a CSV can move between catalogs.
    let by_id = row.get("id").and_then(|id| resolve_part(c, &format!("#{}", id.trim_start_matches('#'))).ok());
    let existing: Option<&Part> = if by_id.is_some() {
        by_id
    } else if !mpn.is_empty() {
        let hits: Vec<&Part> = c.parts.iter().filter(|p| !p.mpn.is_empty() && norm(&p.mpn) == norm(mpn)).collect();
        match hits.len() {
            0 => None,
            1 => Some(hits[0]),
            _ => return Err(format!("part number {mpn} matches several parts: {}", hits.iter().map(|p| format!("#{}", p.id)).collect::<Vec<_>>().join(", "))),
        }
    } else {
        None
    };

    let type_ref = match (&type_text, existing) {
        (Some(t), _) => tree_ref(resolve_type_id(c, t, false), t, Missing::Type)?,
        (None, Some(p)) => Ref::Id(p.part_type_id),
        (None, None) => return Err("no type (add a `type` column or use --type)".into()),
    };
    let existing = existing.or_else(|| {
        // Without a part number, only an exact name + type match counts as the same part.
        let Ref::Id(type_id) = type_ref else { return None };
        if !mpn.is_empty() {
            return None;
        }
        let same: Vec<&Part> = c.parts.iter().filter(|p| norm(&p.name) == norm(&name) && p.part_type_id == type_id && p.mpn.is_empty()).collect();
        (same.len() == 1).then(|| same[0])
    });
    let location_ref = location_text.as_deref().map(|l| tree_ref(resolve_location_id(c, l, true), l, Missing::Location)).transpose()?;
    let manufacturer_ref = row
        .get("manufacturer")
        .map(|m| match resolve_manufacturer_id(c, m) {
            Ok(id) => Ok(Ref::Id(id)),
            Err(e) if a.create_missing && e.message.starts_with("No ") => Ok(Ref::Pending(Missing::Manufacturer(m.to_string()))),
            Err(e) => Err(e.message),
        })
        .transpose()?;

    let qty = parse_u32(row, "quantity")?;
    let min = parse_u32(row, "min_quantity")?;
    let id_of = |r: &Option<Ref>, keep: u64| match r {
        Some(Ref::Id(id)) => *id,
        Some(Ref::Pending(_)) => 0, // filled in after the lookup is created
        None => keep,
    };
    let text = |col: &str, keep: &str| row.get(col).map(str::to_string).unwrap_or_else(|| keep.to_string());
    let base = existing.cloned();
    let b = base.clone().unwrap_or(Part {
        id: 0,
        name: String::new(),
        part_type_id: 0,
        manufacturer_id: 0,
        location_id: 0,
        mpn: String::new(),
        description: String::new(),
        quantity: 0,
        datasheet_url: String::new(),
        notes: String::new(),
        created_at: spacetimedb_sdk::Timestamp::UNIX_EPOCH,
        updated_at: spacetimedb_sdk::Timestamp::UNIX_EPOCH,
        value: String::new(),
        package: String::new(),
        unit: String::new(),
        min_quantity: 0,
    });
    let quantity = match (qty, &base) {
        (Some(q), Some(p)) if a.add_quantity => p.quantity.saturating_add(q),
        (Some(q), _) => q,
        (None, Some(p)) => p.quantity,
        (None, None) => 0,
    };
    let after = Part {
        name,
        part_type_id: match &type_ref {
            Ref::Id(id) => *id,
            Ref::Pending(_) => 0,
        },
        manufacturer_id: id_of(&manufacturer_ref, b.manufacturer_id),
        location_id: id_of(&location_ref, b.location_id),
        mpn: text("mpn", &b.mpn),
        description: text("description", &b.description),
        quantity,
        datasheet_url: text("datasheet_url", &b.datasheet_url),
        notes: text("notes", &b.notes),
        value: text("value", &b.value),
        package: text("package", &b.package),
        unit: text("unit", &b.unit),
        min_quantity: min.unwrap_or(b.min_quantity),
        ..b
    };
    let action = match base {
        None => Action::Create(after),
        Some(before) if before == after && !matches!(type_ref, Ref::Pending(_)) => Action::Same,
        Some(before) => Action::Update { before: Box::new(before), after },
    };
    Ok(Planned { line: row.line, action, type_ref, location_ref, manufacturer_ref })
}

/// Creates a tree path (only the levels that don't exist yet) and returns the leaf id.
fn create_path<T: TreeNode>(
    ctx: &Ctx,
    tree: impl Fn(&Catalog) -> &Tree<T>,
    path: &[String],
    create: impl Fn(&RemoteReducers, String, u64, crate::session::ReducerCallback) -> spacetimedb_sdk::Result<()>,
) -> Result<u64> {
    let mut parent = 0u64;
    for name in path {
        let c = ctx.s.catalog();
        let found = tree(&c).children(parent).into_iter().find(|n| norm(n.name()) == norm(name)).map(|n| n.id());
        parent = match found {
            Some(id) => id,
            None => ctx.s.create(|c| tree(c).all().map(|n| n.id()).collect(), |r, cb| create(r, name.clone(), parent, cb))?,
        };
    }
    Ok(parent)
}

pub fn import(ctx: &Ctx, a: ImportArgs) -> Result<i32> {
    let rows = read_rows(&a.file)?;
    if rows.is_empty() {
        fail!("{} has no rows", a.file);
    }
    let c = ctx.s.catalog();
    let mut plans = Vec::new();
    let mut errors = Vec::new();
    for row in &rows {
        match plan_row(&c, &a, row) {
            Ok(p) => plans.push(p),
            Err(e) => errors.push(format!("line {}: {e}", row.line)),
        }
    }
    if !errors.is_empty() {
        let shown: Vec<String> = errors.iter().take(30).map(|e| format!("  {e}")).collect();
        let more = if errors.len() > 30 { format!("\n  … and {} more", errors.len() - 30) } else { String::new() };
        let hint = if errors.iter().any(|e| e.contains("No ")) && !a.create_missing { "\n(--create-missing creates missing types, locations and manufacturers.)" } else { "" };
        fail!("Nothing was imported: {} with problems:\n{}{more}{hint}", plural(errors.len(), "row"), shown.join("\n"));
    }

    let mut missing: Vec<Missing> = Vec::new();
    for p in &plans {
        for r in [Some(&p.type_ref), p.location_ref.as_ref(), p.manufacturer_ref.as_ref()].into_iter().flatten() {
            if let Ref::Pending(m) = r
                && !missing.contains(m)
            {
                missing.push(m.clone());
            }
        }
    }
    let creates = plans.iter().filter(|p| matches!(p.action, Action::Create(_))).count();
    let updates = plans.iter().filter(|p| matches!(p.action, Action::Update { .. })).count();
    let same = plans.len() - creates - updates;

    let summary = |done: bool| {
        let verb = if done { "" } else { "would " };
        format!(
            "{}{verb}add {}, {verb}update {}, {} unchanged{}",
            if done { "Imported: " } else { "Dry run: " },
            plural(creates, "part"),
            plural(updates, "part"),
            same,
            if missing.is_empty() { String::new() } else { format!(", {verb}create {}", plural(missing.len(), "lookup")) }
        )
    };
    let describe = |p: &Planned| -> Option<Vec<String>> {
        match &p.action {
            Action::Create(x) => Some(vec![p.line.to_string(), "add".into(), x.name.clone(), x.quantity.to_string()]),
            Action::Update { before, after } => Some(vec![
                p.line.to_string(),
                format!("update #{}", before.id),
                after.name.clone(),
                if before.quantity == after.quantity { after.quantity.to_string() } else { format!("{} → {}", before.quantity, after.quantity) },
            ]),
            Action::Same => None,
        }
    };

    if a.dry_run {
        if ctx.json {
            print_json(&json!({
                "dry_run": true, "add": creates, "update": updates, "unchanged": same,
                "create_lookups": missing.iter().map(Missing::label).collect::<Vec<_>>(),
            }));
        } else {
            for m in &missing {
                print(&format!("create {}", m.label()));
            }
            let body: Vec<Vec<String>> = plans.iter().filter_map(describe).collect();
            if !body.is_empty() {
                print(&table(&["LINE", "ACTION", "NAME", "QTY"], &body, ""));
            }
            print(&format!("\n{}.", summary(false)));
        }
        return Ok(0);
    }

    // Create missing lookups, then remember their ids.
    let mut made: HashMap<Missing, u64> = HashMap::new();
    for m in &missing {
        let id = match m {
            Missing::Type(path) => create_path(ctx, |c| &c.types, path, |r, name, parent, cb| r.create_part_type_then(name, parent, String::new(), 0, cb))?,
            Missing::Location(path) => create_path(ctx, |c| &c.locations, path, |r, name, parent, cb| r.create_location_then(name, parent, String::new(), 0, cb))?,
            Missing::Manufacturer(name) => {
                let name = name.clone();
                ctx.s.create(|c| c.manufacturers.iter().map(|m| m.id).collect(), |r, cb| r.create_manufacturer_then(name, String::new(), cb))?
            }
        };
        made.insert(m.clone(), id);
    }
    let fill = |r: &Option<Ref>, id: &mut u64| {
        if let Some(Ref::Pending(m)) = r {
            *id = made[m];
        }
    };

    let mut done = 0usize;
    for p in plans {
        let line = p.line;
        let mut part = match p.action {
            Action::Same => continue,
            Action::Create(x) | Action::Update { after: x, .. } => x,
        };
        if let Ref::Pending(m) = &p.type_ref {
            part.part_type_id = made[m];
        }
        fill(&p.location_ref, &mut part.location_id);
        fill(&p.manufacturer_ref, &mut part.manufacturer_id);
        let result = if part.id == 0 {
            ctx.s.call(|r, cb| {
                r.create_part_then(
                    part.name,
                    part.part_type_id,
                    part.manufacturer_id,
                    part.location_id,
                    part.mpn,
                    part.description,
                    part.quantity,
                    part.datasheet_url,
                    part.notes,
                    part.value,
                    part.package,
                    part.unit,
                    part.min_quantity,
                    cb,
                )
            })
        } else {
            ctx.s.call(|r, cb| update_part(r, part, cb))
        };
        if let Err(e) = result {
            warn(&format!("stopped at line {line}: {}", e.message));
            fail!("Import stopped part-way: {done} row(s) before line {line} were already applied. Fix the row and re-run: rows already imported will be matched and left unchanged.");
        }
        done += 1;
    }
    if ctx.json {
        print_json(&json!({"dry_run": false, "add": creates, "update": updates, "unchanged": same, "created_lookups": missing.iter().map(Missing::label).collect::<Vec<_>>()}));
    } else {
        print(&format!("{}.", summary(true)));
    }
    Ok(0)
}
