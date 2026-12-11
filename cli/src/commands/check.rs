use clap::Args;
use serde_json::{json, Value};

use super::Ctx;
use crate::catalog::{reserved, Catalog};
use crate::error::{CliError, Result};
use crate::json;
use crate::module_bindings::Part;
use crate::output::{print, print_json, table};
use crate::requirements::{self, Requirement};
use crate::resolve::{match_part, part_label, resolve_project, Match, MatchedBy};
use crate::search::suggest_parts;

/// A requirement after its part reference was resolved. Duplicate parts are summed.
pub struct Need<'a> {
    pub part: &'a Part,
    pub quantity: u32,
    /// The references as written, for showing how each was matched.
    pub refs: Vec<String>,
    pub by: MatchedBy,
    pub notes: Option<String>,
}

pub struct Unresolved<'a> {
    pub req: Requirement,
    /// Empty when nothing matched.
    pub candidates: Vec<&'a Part>,
}

pub fn resolve_requirements(c: &Catalog, reqs: Vec<Requirement>) -> (Vec<Need<'_>>, Vec<Unresolved<'_>>) {
    let mut needs: Vec<Need> = Vec::new();
    let mut unresolved = Vec::new();
    for req in reqs {
        // Try the reference, then each fallback until something matches (a BOM row's part
        // number may not be in the catalog while its value is).
        let mut m = match_part(c, &req.reference);
        for alt in &req.fallbacks {
            if !matches!(m, Match::Missing) {
                break;
            }
            m = match_part(c, alt);
        }
        match m {
            Match::Found(part, by) => {
                if let Some(n) = needs.iter_mut().find(|n| n.part.id == part.id) {
                    n.quantity = n.quantity.saturating_add(req.quantity);
                    n.refs.push(req.reference);
                    if let Some(note) = req.notes {
                        n.notes = Some(match n.notes.take() {
                            Some(prev) => format!("{prev}; {note}"),
                            None => note,
                        });
                    }
                } else {
                    needs.push(Need { part, quantity: req.quantity, refs: vec![req.reference], by, notes: req.notes });
                }
            }
            Match::Ambiguous(candidates) => unresolved.push(Unresolved { req, candidates }),
            Match::Missing => unresolved.push(Unresolved { req, candidates: Vec::new() }),
        }
    }
    (needs, unresolved)
}

/// Explains why references couldn't be resolved, with candidates or suggestions.
pub fn describe_unresolved(c: &Catalog, items: &[Unresolved]) -> String {
    items
        .iter()
        .map(|u| {
            let head = format!("\"{}\" (line {})", u.req.reference, u.req.line);
            if !u.candidates.is_empty() {
                let mut lines = vec![format!("  {head} matches {} parts:", u.candidates.len())];
                lines.extend(u.candidates.iter().take(10).map(|p| format!("    {}", part_label(c, p))));
                if u.candidates.len() > 10 {
                    lines.push(format!("    … and {} more", u.candidates.len() - 10));
                }
                lines.join("\n")
            } else {
                let hints = suggest_parts(c, &u.req.reference, 5);
                let mut lines = vec![format!("  {head}: no matching part{}", if hints.is_empty() { "" } else { ". Similar:" })];
                lines.extend(hints.iter().map(|p| format!("    {}", part_label(c, p))));
                lines.join("\n")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Resolves every requirement or fails without changing anything.
pub fn require_resolved(c: &Catalog, reqs: Vec<Requirement>) -> Result<Vec<Need<'_>>> {
    let (needs, unresolved) = resolve_requirements(c, reqs);
    if !unresolved.is_empty() {
        let what = if unresolved.len() == 1 { "a part reference".to_string() } else { format!("{} part references", unresolved.len()) };
        return Err(CliError::new(format!("Nothing was changed: {what} could not be resolved.\n{}", describe_unresolved(c, &unresolved))));
    }
    Ok(needs)
}

#[derive(Args)]
pub struct CheckArgs {
    /// Requirements like "3 ESP32-S3" (quantity first; just "<part>" means 1)
    #[arg(value_name = "REQUIREMENT")]
    pub requirements: Vec<String>,
    /// Read requirements from a file ("-" for stdin)
    #[arg(short, long, value_name = "PATH|-")]
    pub file: Option<String>,
    /// Count units already assigned to this project as available to it
    #[arg(short, long)]
    pub project: Option<String>,
}

pub const CHECK_HELP: &str = "\
Each requirement is \"<qty> <part>\" (or just \"<part>\" for 1). Parts are matched by id, exact
name or part number, a unique substring, or a unique `parts search` match. Every result shows how
it was matched, so a loose match can be double-checked.

Requirement file format (one per line, \"-\" reads stdin), or a BOM CSV from KiCad, EasyEDA or
JLCPCB (Reference/Designator, Value/Comment, Footprint, Qty, MPN/LCSC Part columns; DNP rows are
skipped; matched by part number, then value + package, then value):
  3 ESP32-S3-DevKitC-1
  10x 2N2222
  2 AMS1117 -- 3.3V rail       (text after \" -- \" is a note, used by `usage add/set`)
  12                           (bare number = part id or part number; qty 1)
  # comment
or JSON: [{\"part\": \"ESP32-S3\", \"quantity\": 3, \"notes\": \"...\"}, {\"part\": 12, \"qty\": 1}]
If a part name starts with a number, give the quantity explicitly (\"1 555 timer\").

Statuses: ok, short (not enough available), ambiguous (several parts match; use an id),
missing (nothing matches; similar parts are suggested). Exit code 2 unless everything is ok.
Units on order (bought, not yet received) are shown next to a shortfall but not counted as available.

\"Available\" is owned minus units reserved by any project. With --project, units already
assigned to that project count towards its own requirements (reserved ones as available, built
ones as already done), so checking a project's own list after `usage set` or `project build`
still reports ok.

Examples:
  parts check \"2 ESP32-S3\" \"1 BME280\" \"4 10k resistor\"
  parts check --file bom.txt --project \"Weather station\" --json";

pub fn run(ctx: &Ctx, a: CheckArgs) -> Result<i32> {
    let reqs = requirements::collect(&a.requirements, a.file.as_deref())?;
    let c = ctx.s.catalog();
    let project = a.project.as_deref().map(|r| resolve_project(&c, r)).transpose()?;
    let (needs, unresolved) = resolve_requirements(&c, reqs);

    struct Row<'a> {
        n: &'a Need<'a>,
        assigned: u32,
        built: u32,
        avail: i64,
        shortfall: i64,
    }
    let rows: Vec<Row> = needs
        .iter()
        .map(|n| {
            let usage = project.and_then(|p| c.find_usage(p.id, n.part.id));
            let assigned = usage.map(|u| u.quantity).unwrap_or(0);
            // Units already built into the project need nothing more; reserved ones count as its own.
            let built = usage.map(|u| u.consumed).unwrap_or(0);
            let avail = c.available(n.part) + usage.map(reserved).unwrap_or(0) as i64;
            Row { n, assigned, built, avail, shortfall: (n.quantity as i64 - built as i64 - avail).max(0) }
        })
        .collect();
    let short = rows.iter().filter(|r| r.shortfall > 0).count();
    let ambiguous = unresolved.iter().filter(|u| !u.candidates.is_empty()).count();
    let missing = unresolved.len() - ambiguous;
    let ok = short == 0 && unresolved.is_empty();

    if ctx.json {
        let mut items: Vec<Value> = rows
            .iter()
            .map(|r| {
                let mut v = json!({
                    "status": if r.shortfall > 0 { "short" } else { "ok" },
                    "requested": r.n.refs,
                    "matched_by": r.n.by.as_str(),
                    "quantity": r.n.quantity,
                    "available": r.avail,
                    "shortfall": r.shortfall,
                    "on_order": c.on_order(r.n.part.id),
                    "notes": r.n.notes,
                    "part": json::part_ref(&c, r.n.part),
                });
                if project.is_some() {
                    v["assigned_to_project"] = json!(r.assigned);
                    v["built_into_project"] = json!(r.built);
                }
                v
            })
            .collect();
        items.extend(unresolved.iter().map(|u| {
            let refs = |list: Vec<&Part>| list.iter().map(|p| json::part_ref(&c, p)).collect::<Vec<_>>();
            let mut v = json!({
                "status": if u.candidates.is_empty() { "missing" } else { "ambiguous" },
                "requested": [u.req.reference],
                "line": u.req.line,
                "quantity": u.req.quantity,
            });
            if u.candidates.is_empty() {
                v["suggestions"] = json!(refs(suggest_parts(&c, &u.req.reference, 5)));
            } else {
                v["candidates"] = json!(refs(u.candidates.clone()));
            }
            v
        }));
        print_json(&json!({
            "ok": ok,
            "project": project.map(|p| json!({"id": p.id, "name": p.name})),
            "summary": {"ok": rows.len() - short, "short": short, "ambiguous": ambiguous, "missing": missing},
            "items": items,
        }));
    } else {
        if !rows.is_empty() {
            let body: Vec<Vec<String>> = rows
                .iter()
                .map(|r| {
                    let p = r.n.part;
                    let mpn = if !p.mpn.is_empty() && p.mpn != p.name { format!(" ({})", p.mpn) } else { String::new() };
                    let loc = c.location_path(p.location_id);
                    let refs = r.n.refs.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(", ");
                    let how = if matches!(r.n.by, MatchedBy::Id | MatchedBy::Exact) { String::new() } else { format!(" [{} match]", r.n.by.as_str()) };
                    vec![
                        match (r.shortfall, c.on_order(p.id)) {
                            (0, _) => "ok".into(),
                            (s, 0) => format!("SHORT {s}"),
                            (s, o) => format!("SHORT {s} ({o} on order)"),
                        },
                        r.n.quantity.to_string(),
                        r.avail.to_string(),
                        format!("#{} {}{mpn}", p.id, p.name),
                        if loc.is_empty() { "-".into() } else { loc },
                        format!("{refs}{how}"),
                    ]
                })
                .collect();
            print(&table(&["STATUS", "NEED", "AVAIL", "PART", "LOCATION", "REQUESTED"], &body, ""));
        }
        if !unresolved.is_empty() {
            print(&format!("{}Not resolved:", if rows.is_empty() { "" } else { "\n" }));
            print(&describe_unresolved(&c, &unresolved));
        }
        let mut parts = vec![format!("{} ok", rows.len() - short)];
        for (n, label) in [(short, "short"), (ambiguous, "ambiguous"), (missing, "missing")] {
            if n > 0 {
                parts.push(format!("{n} {label}"));
            }
        }
        let counting = project.map(|p| format!(" (counting units assigned to \"{}\")", p.name)).unwrap_or_default();
        print(&format!(
            "\n{}: {}{counting}.",
            if ok { "Everything is available" } else { "Not everything is available" },
            parts.join(", ")
        ));
    }
    Ok(if ok { 0 } else { 2 })
}
