use clap::{Args, Subcommand};
use serde_json::json;

use super::Ctx;
use crate::catalog::Catalog;
use crate::error::Result;
use crate::module_bindings::*;
use crate::output::{fields, plural, print, print_json, table, warn};
use crate::resolve::{resolve_location_id, resolve_manufacturer_id, resolve_part, resolve_type_id};
use crate::search::search_parts;
use super::orders::money;
use crate::{fail, json};

// --- Filtering (shared with `search`, `where`) -----------------------------------------------------

#[derive(Args, Default)]
pub struct Filters {
    /// Only this type and its sub-types (id, name or path)
    #[arg(short = 't', long = "type", value_name = "TYPE")]
    pub type_: Option<String>,
    /// Only this location and below; "none" = parts with no location
    #[arg(short, long, value_name = "LOC")]
    pub location: Option<String>,
    /// Only this manufacturer
    #[arg(short, long, value_name = "MFR")]
    pub manufacturer: Option<String>,
    /// Only parts with at least one unit available
    #[arg(long)]
    pub in_stock: bool,
    /// Only parts with this package / footprint (e.g. 0805, SOT-23)
    #[arg(long, value_name = "PKG")]
    pub package: Option<String>,
    /// Only parts below their minimum stock (available + on order < min)
    #[arg(long)]
    pub low: bool,
}

pub fn filter<'a>(c: &'a Catalog, f: &Filters, pool: Vec<&'a Part>) -> Result<Vec<&'a Part>> {
    let type_ids = f.type_.as_deref().map(|r| resolve_type_id(c, r, false)).transpose()?.map(|id| c.types.descendants(id));
    let loc_id = f.location.as_deref().map(|r| resolve_location_id(c, r, true)).transpose()?;
    let loc_ids = loc_id.filter(|&id| id != 0).map(|id| c.locations.descendants(id));
    let mfr_id = f.manufacturer.as_deref().map(|r| resolve_manufacturer_id(c, r)).transpose()?;
    Ok(pool
        .into_iter()
        .filter(|p| {
            type_ids.as_ref().is_none_or(|ids| ids.contains(&p.part_type_id))
                && match (loc_id, &loc_ids) {
                    (None, _) => true,
                    (Some(_), Some(ids)) => ids.contains(&p.location_id),
                    (Some(_), None) => p.location_id == 0,
                }
                && mfr_id.is_none_or(|m| p.manufacturer_id == m)
                && (!f.in_stock || c.available(p) > 0)
                && f.package.as_deref().is_none_or(|k| p.package.eq_ignore_ascii_case(k.trim()))
                && (!f.low || c.is_low(p))
        })
        .collect())
}

pub fn print_list(ctx: &Ctx, c: &Catalog, rows: &[&Part]) {
    if ctx.json {
        return print_json(&json!(rows.iter().map(|p| json::part(c, p)).collect::<Vec<_>>()));
    }
    if rows.is_empty() {
        return print(if c.parts.is_empty() { "The catalog has no parts yet." } else { "No parts match." });
    }
    // Optional columns only appear when some listed part has a value for them.
    let specs = rows.iter().any(|p| !p.value.is_empty() || !p.package.is_empty());
    let ordered = rows.iter().any(|p| c.on_order(p.id) > 0);
    let mut head = vec!["ID", "NAME", "MPN"];
    if specs {
        head.extend(["VALUE", "PACKAGE"]);
    }
    head.extend(["TYPE", "LOCATION", "OWNED", "AVAIL"]);
    if ordered {
        head.push("ON ORDER");
    }
    let body: Vec<Vec<String>> = rows
        .iter()
        .map(|p| {
            let loc = c.location_path(p.location_id);
            let mut r = vec![p.id.to_string(), p.name.clone(), p.mpn.clone()];
            if specs {
                r.extend([p.value.clone(), p.package.clone()]);
            }
            r.extend([
                c.type_path(p.part_type_id),
                if loc.is_empty() { "-".into() } else { loc },
                with_unit(p.quantity as i64, &p.unit),
                format!("{}{}", c.available(p), if c.is_low(p) { " low" } else { "" }),
            ]);
            if ordered {
                r.push(c.on_order(p.id).to_string());
            }
            r
        })
        .collect();
    print(&table(&head, &body, ""));
    let units: u64 = rows.iter().map(|p| p.quantity as u64).sum();
    print(&format!("\n{} · {} owned", plural(rows.len(), "part"), plural(units as usize, "unit")));
}

/// "5" for pieces, "5 m" when the part has a unit.
pub fn with_unit(n: i64, unit: &str) -> String {
    if unit.is_empty() { n.to_string() } else { format!("{n} {unit}") }
}

pub fn print_part(ctx: &Ctx, c: &Catalog, p: &Part, heading: &str) {
    let usages = c.usages_of_part(p.id);
    let project_name = |id: u64| c.project(id).map(|p| p.name.clone()).unwrap_or_else(|| "?".into());
    if ctx.json {
        let mut v = json::part(c, p);
        v["usages"] = json!(usages
            .iter()
            .map(|u| json!({"usage_id": u.id, "project_id": u.project_id, "project": project_name(u.project_id), "quantity": u.quantity, "consumed": u.consumed, "notes": u.notes}))
            .collect::<Vec<_>>());
        v["order_lines"] = json!(c.lines_of_part(p.id).iter().map(|l| {
            let mut j = json::order_line(c, l);
            j["order_status"] = json!(c.order(l.purchase_order_id).map(|o| c.order_status(o).as_str()).unwrap_or(""));
            j["expected_on"] = json!(c.order(l.purchase_order_id).map(|o| o.expected_on.as_str()).unwrap_or(""));
            j
        }).collect::<Vec<_>>());
        return print_json(&v);
    }
    let avail = c.available(p);
    if !heading.is_empty() {
        print(heading);
    }
    print(&format!("#{} {}", p.id, p.name));
    let loc = c.location_path(p.location_id);
    let in_projects = if usages.is_empty() { String::new() } else { format!(" (in {})", plural(usages.len(), "project")) };
    let over = if avail < 0 { format!("  (over-allocated by {})", -avail) } else { String::new() };
    let low = if c.is_low(p) { "  (below minimum)" } else { "" };
    print(&fields(&[
        ("Part number", p.mpn.clone()),
        ("Value", p.value.clone()),
        ("Package", p.package.clone()),
        ("Type", c.type_path(p.part_type_id)),
        ("Manufacturer", c.manufacturer_name(p.manufacturer_id)),
        ("Location", if loc.is_empty() { "(none)".into() } else { loc }),
        ("Owned", with_unit(p.quantity as i64, &p.unit)),
        ("Reserved", format!("{}{in_projects}", c.used(p.id))),
        ("Available", format!("{avail}{over}{low}")),
        ("Minimum", if p.min_quantity > 0 { p.min_quantity.to_string() } else { String::new() }),
        ("On order", match c.on_order(p.id) { 0 => String::new(), n => n.to_string() }),
        ("Last price", c.last_price(p.id).map(|(x, cur)| money(x, cur)).unwrap_or_default()),
        ("Datasheet", p.datasheet_url.clone()),
        ("Description", p.description.clone()),
        ("Notes", p.notes.clone()),
    ]));
    if !usages.is_empty() {
        print("\nUsed by:");
        let rows: Vec<Vec<String>> =
            usages.iter().map(|u| vec![u.project_id.to_string(), project_name(u.project_id), u.quantity.to_string(), u.consumed.to_string(), u.notes.clone()]).collect();
        print(&table(&["PROJECT", "NAME", "QTY", "BUILT", "NOTES"], &rows, "  "));
    }
    let open: Vec<(&OrderLine, &PurchaseOrder)> = c
        .lines_of_part(p.id)
        .into_iter()
        .filter_map(|l| c.order(l.purchase_order_id).map(|o| (l, o)))
        .filter(|(l, o)| c.order_status(o).is_open() && l.received < l.quantity)
        .collect();
    if !open.is_empty() {
        print("\nOn order:");
        let rows: Vec<Vec<String>> = open
            .iter()
            .map(|(l, o)| {
                vec![
                    o.id.to_string(),
                    c.order_label(o),
                    (l.quantity - l.received).to_string(),
                    o.ordered_on.clone(),
                    if o.expected_on.is_empty() { "-".into() } else { o.expected_on.clone() },
                ]
            })
            .collect();
        print(&table(&["ORDER", "SUPPLIER / REF", "TO ARRIVE", "ORDERED", "EXPECTED"], &rows, "  "));
    }
}

// --- Commands ------------------------------------------------------------------------------------

#[derive(Args)]
pub struct SearchArgs {
    /// Words to look for (all must match)
    #[arg(required = true, value_name = "TERMS")]
    pub terms: Vec<String>,
    #[command(flatten)]
    pub filters: Filters,
}

pub fn search(ctx: &Ctx, a: SearchArgs) -> Result<i32> {
    let c = ctx.s.catalog();
    let hits = search_parts(&c, &a.terms.join(" "), &c.parts);
    print_list(ctx, &c, &filter(&c, &a.filters, hits)?);
    Ok(0)
}

#[derive(Args, Default)]
pub struct PartFields {
    /// Part name
    #[arg(short, long)]
    pub name: Option<String>,
    /// Part type (id, name or path, e.g. "Passive/Resistor")
    #[arg(short = 't', long = "type", value_name = "TYPE")]
    pub type_: Option<String>,
    /// Manufacturer (id or name; "none" to clear)
    #[arg(short, long, value_name = "MFR")]
    pub manufacturer: Option<String>,
    /// Storage location (id, name or path; "none" to clear)
    #[arg(short, long, value_name = "LOC")]
    pub location: Option<String>,
    /// Manufacturer part number / model
    #[arg(long, value_name = "TEXT")]
    pub mpn: Option<String>,
    /// Electrical value, e.g. 10k, 100nF, 3.3V (matched however it is written: 10k = 10kΩ = 10000)
    #[arg(long, value_name = "VALUE")]
    pub value: Option<String>,
    /// Package / footprint, e.g. 0805, SOT-23, THT, DIP-8
    #[arg(long, value_name = "PKG")]
    pub package: Option<String>,
    /// Units owned in total
    #[arg(short, long, value_name = "N")]
    pub qty: Option<u32>,
    /// Unit the quantity is counted in, e.g. m for wire ("" = pieces)
    #[arg(long, value_name = "UNIT")]
    pub unit: Option<String>,
    /// Minimum stock: flagged as low when available + on order drops below it (0 = none)
    #[arg(long, value_name = "N")]
    pub min: Option<u32>,
    /// Description
    #[arg(short, long, value_name = "TEXT")]
    pub description: Option<String>,
    /// Datasheet URL
    #[arg(long, value_name = "URL")]
    pub datasheet: Option<String>,
    /// Notes
    #[arg(long, value_name = "TEXT")]
    pub notes: Option<String>,
}

impl PartFields {
    fn any(&self) -> bool {
        self.name.is_some()
            || self.type_.is_some()
            || self.manufacturer.is_some()
            || self.location.is_some()
            || self.mpn.is_some()
            || self.value.is_some()
            || self.package.is_some()
            || self.unit.is_some()
            || self.min.is_some()
            || self.qty.is_some()
            || self.description.is_some()
            || self.datasheet.is_some()
            || self.notes.is_some()
    }

    /// The full field set for create_part/update_part: given flags, else `base`'s values.
    fn resolve(self, c: &Catalog, base: Option<&Part>) -> Result<Part> {
        let or = |v: Option<String>, b: Option<&String>| v.or_else(|| b.cloned()).unwrap_or_default();
        Ok(Part {
            id: base.map(|b| b.id).unwrap_or(0),
            part_type_id: match &self.type_ {
                Some(r) => resolve_type_id(c, r, false)?,
                None => base.map(|b| b.part_type_id).unwrap_or(0),
            },
            manufacturer_id: match &self.manufacturer {
                Some(r) => resolve_manufacturer_id(c, r)?,
                None => base.map(|b| b.manufacturer_id).unwrap_or(0),
            },
            location_id: match &self.location {
                Some(r) => resolve_location_id(c, r, true)?,
                None => base.map(|b| b.location_id).unwrap_or(0),
            },
            quantity: self.qty.or(base.map(|b| b.quantity)).unwrap_or(0),
            name: or(self.name, base.map(|b| &b.name)),
            mpn: or(self.mpn, base.map(|b| &b.mpn)),
            description: or(self.description, base.map(|b| &b.description)),
            datasheet_url: or(self.datasheet, base.map(|b| &b.datasheet_url)),
            notes: or(self.notes, base.map(|b| &b.notes)),
            created_at: base.map(|b| b.created_at).unwrap_or(spacetimedb_sdk::Timestamp::UNIX_EPOCH),
            updated_at: base.map(|b| b.updated_at).unwrap_or(spacetimedb_sdk::Timestamp::UNIX_EPOCH),
            value: or(self.value, base.map(|b| &b.value)),
            package: or(self.package, base.map(|b| &b.package)),
            unit: or(self.unit, base.map(|b| &b.unit)),
            min_quantity: self.min.or(base.map(|b| b.min_quantity)).unwrap_or(0),
        })
    }
}

#[derive(Subcommand)]
pub enum PartCmd {
    /// List parts with type, location, owned and available counts
    List {
        /// Same matching as `parts search`
        #[arg(short, long, value_name = "TEXT")]
        search: Option<String>,
        #[command(flatten)]
        filters: Filters,
    },
    /// Show every field of a part, where it is stored, and which projects use it
    Show {
        /// Id, name, part number, or a unique search
        part: String,
    },
    /// Add a part to the catalog (--name and --type are required)
    #[command(after_help = "Examples:\n  parts part add -n \"ESP32-S3-DevKitC-1\" -t ESP32-S3 -m Espressif -l \"Shelf A/Bin 3\" -q 2\n  parts part add -n 2N2222 -t \"BJT NPN\" --mpn PN2222A -q 50\n  parts part add -n \"10k 0805\" -t Resistor --value 10k --package 0805 -q 200 --min 50\n  parts part add -n \"Hookup wire red\" -t \"Cable / Wire\" -q 10 --unit m")]
    Add(PartFields),
    /// Change any fields of a part (fields not given are kept)
    #[command(after_help = "Use --qty to set the total owned, or `parts part adjust` to add/remove units.\n\nExamples:\n  parts part edit 12 --location \"Shelf B/Drawer 1\"\n  parts part edit ESP32-S3-DevKitC-1 --qty 4 --notes \"2 have headers soldered\"")]
    Edit {
        part: String,
        #[command(flatten)]
        fields: PartFields,
    },
    /// Add or remove owned units (e.g. bought 10 more, used up 2). Clamped at 0
    #[command(after_help = "Changes the total owned. To reserve parts for a project use `parts usage` instead.\n\nExamples:\n  parts part adjust 2N2222 +20\n  parts part adjust 12 -1")]
    Adjust {
        part: String,
        /// Change in units owned, e.g. +5 or -2
        #[arg(allow_hyphen_values = true, value_name = "+N|-N")]
        change: String,
        /// Why (kept in the stock history), e.g. "bought at Jaycar"
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Show every change to a part's quantity owned, newest first
    History {
        part: String,
        /// Show at most this many entries
        #[arg(short = 'n', long, value_name = "N", default_value_t = 20)]
        limit: usize,
    },
    /// Delete a part and its project assignments
    Delete {
        part: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

pub fn run(ctx: &Ctx, cmd: Option<PartCmd>) -> Result<i32> {
    let cmd = cmd.unwrap_or(PartCmd::List { search: None, filters: Filters::default() });
    let s = &ctx.s;
    match cmd {
        PartCmd::List { search, filters } => {
            let c = s.catalog();
            let pool = match &search {
                Some(q) => search_parts(&c, q, &c.parts),
                None => c.parts.iter().collect(),
            };
            print_list(ctx, &c, &filter(&c, &filters, pool)?);
        }
        PartCmd::Show { part } => {
            let c = s.catalog();
            print_part(ctx, &c, resolve_part(&c, &part)?, "");
        }
        PartCmd::Add(fields) => {
            if fields.name.as_deref().is_none_or(str::is_empty) {
                fail!("--name is required");
            }
            if fields.type_.is_none() {
                fail!("--type is required (see `parts type list`)");
            }
            let c = s.catalog();
            let p = fields.resolve(&c, None)?;
            warn_duplicate_mpn(&c, &p);
            let id = s.create(
                |c| c.parts.iter().map(|p| p.id).collect(),
                |r, cb| {
                    r.create_part_then(
                        p.name,
                        p.part_type_id,
                        p.manufacturer_id,
                        p.location_id,
                        p.mpn,
                        p.description,
                        p.quantity,
                        p.datasheet_url,
                        p.notes,
                        p.value,
                        p.package,
                        p.unit,
                        p.min_quantity,
                        cb,
                    )
                },
            )?;
            let c = s.catalog();
            print_part(ctx, &c, c.part(id).expect("created part"), "Created part:");
        }
        PartCmd::Edit { part, fields } => {
            if !fields.any() {
                fail!("Nothing to change: pass at least one field option");
            }
            let c = s.catalog();
            let base = resolve_part(&c, &part)?;
            let p = fields.resolve(&c, Some(base))?;
            if p.mpn != base.mpn {
                warn_duplicate_mpn(&c, &p);
            }
            let id = p.id;
            s.call(|r, cb| update_part(r, p, cb))?;
            let c = s.catalog();
            print_part(ctx, &c, c.part(id).expect("updated part"), "Updated part:");
        }
        PartCmd::Adjust { part, change, note } => {
            let Ok(delta) = change.trim().trim_start_matches('+').parse::<i32>() else {
                fail!("Change must be a whole number like +5 or -2, got \"{change}\"");
            };
            let c = s.catalog();
            let p = resolve_part(&c, &part)?;
            s.call(|r, cb| r.adjust_part_quantity_then(p.id, delta, note.unwrap_or_default(), cb))?;
            let after = s.catalog();
            let new = after.part(p.id).unwrap_or(p);
            if ctx.json {
                print_json(&json::part(&after, new));
            } else {
                print(&format!("#{} {}: owned {} → {}, available {}", p.id, p.name, p.quantity, new.quantity, after.available(new)));
            }
        }
        PartCmd::History { part, limit } => {
            let c = s.catalog();
            let p = resolve_part(&c, &part)?;
            let moves = c.movements_of_part(p.id);
            if ctx.json {
                print_json(&json!(moves.iter().take(limit).map(|m| json::movement(&c, m)).collect::<Vec<_>>()));
            } else if moves.is_empty() {
                print(&format!("No recorded changes for #{} {} (history starts with this version of the catalog).", p.id, p.name));
            } else {
                print(&format!("#{} {}: owned {}", p.id, p.name, with_unit(p.quantity as i64, &p.unit)));
                let rows: Vec<Vec<String>> = moves
                    .iter()
                    .take(limit)
                    .map(|m| {
                        vec![
                            m.at.to_rfc3339().unwrap_or_default().chars().take(16).collect::<String>().replace('T', " "),
                            format!("{:+}", m.delta),
                            m.quantity_after.to_string(),
                            m.reason.clone(),
                            json::movement_source(&c, m),
                            m.note.clone(),
                        ]
                    })
                    .collect();
                print(&table(&["WHEN (UTC)", "CHANGE", "OWNED", "REASON", "FROM", "NOTE"], &rows, "  "));
                if moves.len() > limit {
                    print(&format!("  … {} older (use -n)", moves.len() - limit));
                }
            }
        }
        PartCmd::Delete { part, yes } => {
            let c = s.catalog();
            let p = resolve_part(&c, &part)?;
            let n = c.usages_of_part(p.id).len();
            let cascade = if n > 0 { format!(" and its {}", plural(n, "project assignment")) } else { String::new() };
            super::require_yes(yes, &format!("part #{} \"{}\"{cascade}", p.id, p.name))?;
            s.call(|r, cb| r.delete_part_then(p.id, cb))?;
            if ctx.json {
                print_json(&json!({"deleted": {"id": p.id, "name": p.name}, "removed_usages": n}));
            } else {
                print(&format!("Deleted part #{} \"{}\"{}", p.id, p.name, if n > 0 { format!(" and {}", plural(n, "project assignment")) } else { String::new() }));
            }
        }
    }
    Ok(0)
}

/// Calls `update_part` with every field of `p`.
pub fn update_part(r: &RemoteReducers, p: Part, cb: crate::session::ReducerCallback) -> spacetimedb_sdk::Result<()> {
    r.update_part_then(
        p.id,
        p.name,
        p.part_type_id,
        p.manufacturer_id,
        p.location_id,
        p.mpn,
        p.description,
        p.quantity,
        p.datasheet_url,
        p.notes,
        p.value,
        p.package,
        p.unit,
        p.min_quantity,
        cb,
    )
}

/// Warns (doesn't fail) when another part already has the same part number.
fn warn_duplicate_mpn(c: &Catalog, p: &Part) {
    if p.mpn.trim().is_empty() {
        return;
    }
    let dupes: Vec<String> = c
        .parts
        .iter()
        .filter(|o| o.id != p.id && o.mpn.trim().eq_ignore_ascii_case(p.mpn.trim()))
        .map(|o| format!("#{} {}", o.id, o.name))
        .collect();
    if !dupes.is_empty() {
        warn(&format!("part number {} is already used by {} (consider `parts part adjust` instead)", p.mpn.trim(), dupes.join(", ")));
    }
}
