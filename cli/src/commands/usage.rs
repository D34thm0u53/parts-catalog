use clap::{Args, Subcommand};
use serde_json::json;

use super::check::{require_resolved, Need};
use super::Ctx;
use crate::catalog::{natural_cmp, Catalog};
use crate::error::{CliError, Result};
use crate::module_bindings::*;
use crate::output::{plural, print, print_json, table, warn};
use crate::requirements::{self, Requirement};
use crate::resolve::{resolve_part, resolve_project};
use crate::session::Session;
use crate::{fail, json};

#[derive(Args)]
pub struct BatchArgs {
    /// The project (id or name)
    pub project: String,
    /// One part (with -q), or requirement lines like "3 ESP32-S3"
    #[arg(value_name = "PART|REQUIREMENT")]
    pub items: Vec<String>,
    /// Quantity, when a single part is given
    #[arg(short, long, value_name = "N")]
    pub qty: Option<u32>,
    /// Notes (for every line that has none of its own)
    #[arg(long, value_name = "TEXT")]
    pub notes: Option<String>,
    /// Requirement list, same format as `parts check` ("-" for stdin)
    #[arg(short, long, value_name = "PATH|-")]
    pub file: Option<String>,
}

#[derive(Subcommand)]
pub enum UsageCmd {
    /// List part assignments (which projects use which parts)
    List {
        /// Only this project
        #[arg(short, long)]
        project: Option<String>,
        /// Only this part
        #[arg(long)]
        part: Option<String>,
    },
    /// Mark parts as used by a project, adding to any quantity already assigned
    #[command(after_help = "Use `usage set` instead when re-running a plan: it is idempotent, `add` is not.\n\nExamples:\n  parts usage add \"Weather station\" ESP32-S3-DevKitC-1 -q 1 --notes \"main board\"\n  parts usage add \"Weather station\" \"2 BME280\" \"4 10k resistor\"\n  parts usage add \"Weather station\" --file bom.txt")]
    Add(BatchArgs),
    /// Set exactly how many of each part a project uses (creates or updates; safe to re-run)
    #[command(after_help = "Notes are only changed when given. With --prune, parts assigned to the project but not in the\nlist are removed, so the project's assignments end up exactly matching the list.\n\nExamples:\n  parts usage set \"Weather station\" BME280 -q 1\n  parts usage set \"Weather station\" --file bom.txt --prune")]
    Set {
        #[command(flatten)]
        batch: BatchArgs,
        /// Remove assignments that are not in the list
        #[arg(long)]
        prune: bool,
    },
    /// Unassign parts from a project (the parts stay in the catalog)
    Remove {
        project: String,
        #[arg(required = true)]
        parts: Vec<String>,
    },
}

/// Parts to assign: either one part with -q, or requirement lines from the arguments and/or
/// --file. Everything is resolved before anything is changed.
fn gather<'a>(c: &'a Catalog, a: &BatchArgs) -> Result<Vec<Need<'a>>> {
    let mut reqs: Vec<Requirement> = match a.qty {
        Some(qty) => {
            if a.items.len() != 1 || a.file.is_some() {
                fail!("-q/--qty needs exactly one part (use \"<qty> <part>\" lines for several)");
            }
            if qty == 0 {
                fail!("--qty must be at least 1");
            }
            vec![Requirement { line: 1, reference: a.items[0].clone(), quantity: qty, notes: None, fallbacks: Vec::new() }]
        }
        None => requirements::collect(&a.items, a.file.as_deref())?,
    };
    if let Some(notes) = &a.notes {
        for r in &mut reqs {
            r.notes.get_or_insert_with(|| notes.clone());
        }
    }
    require_resolved(c, reqs)
}

struct Change {
    action: &'static str,
    part_id: u64,
    part_name: String,
    before: u32,
    after: u32,
}

type Step<'a> = (String, Box<dyn FnOnce() -> Result<Change> + 'a>);

/// Applies changes one by one; on failure, reports what had already been applied.
fn apply(steps: Vec<Step<'_>>) -> Result<Vec<Change>> {
    let mut done: Vec<Change> = Vec::new();
    for (label, step) in steps {
        match step() {
            Ok(ch) => done.push(ch),
            Err(e) => {
                let applied: Vec<String> =
                    done.iter().filter(|d| d.action != "unchanged").map(|d| format!("{} #{} {}", d.action, d.part_id, d.part_name)).collect();
                let tail = if applied.is_empty() { "\nNothing was changed.".to_string() } else { format!("\nAlready applied: {}", applied.join(", ")) };
                return Err(CliError::new(format!("Failed on {label}: {e}{tail}")));
            }
        }
    }
    Ok(done)
}

fn report(ctx: &Ctx, c: &Catalog, project_id: u64, changes: &[Change]) {
    let project = c.project(project_id).map(|p| p.name.clone()).unwrap_or_default();
    let mut over: Vec<&Part> = Vec::new();
    for ch in changes {
        if let Some(p) = c.part(ch.part_id)
            && c.available(p) < 0
            && !over.iter().any(|o| o.id == p.id)
        {
            over.push(p);
        }
    }
    if ctx.json {
        return print_json(&json!({
            "project": {"id": project_id, "name": project},
            "changes": changes.iter().map(|ch| json!({"action": ch.action, "part_id": ch.part_id, "part": ch.part_name, "quantity_before": ch.before, "quantity": ch.after})).collect::<Vec<_>>(),
            "over_allocated": over.iter().map(|p| json::part_ref(c, p)).collect::<Vec<_>>(),
        }));
    }
    print(&format!("Project #{project_id} {project}:"));
    let rows: Vec<Vec<String>> = changes
        .iter()
        .map(|ch| {
            let p = c.part(ch.part_id);
            let loc = p.map(|p| c.location_path(p.location_id)).unwrap_or_default();
            vec![
                ch.action.to_string(),
                ch.part_id.to_string(),
                ch.part_name.clone(),
                if ch.before > 0 && ch.before != ch.after { format!("{} → {}", ch.before, ch.after) } else { ch.after.to_string() },
                p.map(|p| c.available(p).to_string()).unwrap_or_else(|| "-".into()),
                if loc.is_empty() { "-".into() } else { loc },
            ]
        })
        .collect();
    print(&table(&["ACTION", "PART", "NAME", "QTY", "AVAIL", "LOCATION"], &rows, "  "));
    for p in over {
        warn(&format!("#{} {} is over-allocated: {} more assigned to projects than owned ({})", p.id, p.name, -c.available(p), p.quantity));
    }
}

fn add_step<'a>(s: &'a Session, project_id: u64, n: &Need) -> Step<'a> {
    let (part_id, part_name, quantity, notes) = (n.part.id, n.part.name.clone(), n.quantity, n.notes.clone().unwrap_or_default());
    (
        format!("#{part_id} {part_name}"),
        Box::new(move || {
            let before = s.catalog().find_usage(project_id, part_id).map(|u| u.quantity).unwrap_or(0);
            s.call(|r, cb| r.add_part_usage_then(part_id, project_id, quantity, notes, cb))?;
            let action = if before > 0 { "increased" } else { "added" };
            Ok(Change { action, part_id, part_name, before, after: before.saturating_add(quantity) })
        }),
    )
}

fn set_step<'a>(s: &'a Session, project_id: u64, n: &Need) -> Step<'a> {
    let (part_id, part_name, quantity, notes) = (n.part.id, n.part.name.clone(), n.quantity, n.notes.clone());
    (
        format!("#{part_id} {part_name}"),
        Box::new(move || {
            let existing = s.catalog().find_usage(project_id, part_id).cloned();
            let Some(u) = existing else {
                s.call(|r, cb| r.add_part_usage_then(part_id, project_id, quantity, notes.unwrap_or_default(), cb))?;
                return Ok(Change { action: "added", part_id, part_name, before: 0, after: quantity });
            };
            let notes = notes.unwrap_or_else(|| u.notes.clone());
            if u.quantity == quantity && notes == u.notes {
                return Ok(Change { action: "unchanged", part_id, part_name, before: quantity, after: quantity });
            }
            s.call(|r, cb| r.update_part_usage_then(u.id, quantity, notes, cb))?;
            Ok(Change { action: "updated", part_id, part_name, before: u.quantity, after: quantity })
        }),
    )
}

fn remove_step<'a>(s: &'a Session, u: &PartUsage, part_name: String) -> Step<'a> {
    let (usage_id, part_id, before) = (u.id, u.part_id, u.quantity);
    (
        format!("removing #{part_id} {part_name}"),
        Box::new(move || {
            s.call(|r, cb| r.remove_part_usage_then(usage_id, cb))?;
            Ok(Change { action: "removed", part_id, part_name, before, after: 0 })
        }),
    )
}

pub fn run(ctx: &Ctx, cmd: Option<UsageCmd>) -> Result<i32> {
    let s = &ctx.s;
    match cmd.unwrap_or(UsageCmd::List { project: None, part: None }) {
        UsageCmd::List { project, part } => {
            let c = s.catalog();
            let project_id = project.as_deref().map(|r| resolve_project(&c, r).map(|p| p.id)).transpose()?;
            let part_id = part.as_deref().map(|r| resolve_part(&c, r).map(|p| p.id)).transpose()?;
            let mut rows: Vec<&PartUsage> =
                c.usages.iter().filter(|u| project_id.is_none_or(|id| u.project_id == id) && part_id.is_none_or(|id| u.part_id == id)).collect();
            let project_name = |id: u64| c.project(id).map(|p| p.name.as_str()).unwrap_or("");
            rows.sort_by(|a, b| natural_cmp(project_name(a.project_id), project_name(b.project_id)).then_with(|| natural_cmp(c.part_name(a.part_id), c.part_name(b.part_id))));
            if ctx.json {
                print_json(&json!(rows.iter().map(|u| json::usage(&c, u)).collect::<Vec<_>>()));
            } else if rows.is_empty() {
                print("No part assignments match.");
            } else {
                let body: Vec<Vec<String>> = rows
                    .iter()
                    .map(|u| {
                        let p = c.part(u.part_id);
                        let loc = p.map(|p| c.location_path(p.location_id)).unwrap_or_default();
                        vec![
                            format!("#{} {}", u.project_id, project_name(u.project_id)),
                            u.part_id.to_string(),
                            c.part_name(u.part_id).to_string(),
                            u.quantity.to_string(),
                            if u.consumed == 0 { "-".into() } else { u.consumed.to_string() },
                            p.map(|p| c.available(p).to_string()).unwrap_or_default(),
                            if loc.is_empty() { "-".into() } else { loc },
                            u.notes.clone(),
                        ]
                    })
                    .collect();
                print(&table(&["PROJECT", "PART", "NAME", "QTY", "BUILT", "AVAIL", "LOCATION", "NOTES"], &body, ""));
            }
        }
        UsageCmd::Add(a) => {
            let c = s.catalog();
            let project_id = resolve_project(&c, &a.project)?.id;
            let needs = gather(&c, &a)?;
            let changes = apply(needs.iter().map(|n| add_step(s, project_id, n)).collect())?;
            report(ctx, &s.catalog(), project_id, &changes);
        }
        UsageCmd::Set { batch, prune } => {
            let c = s.catalog();
            let project_id = resolve_project(&c, &batch.project)?.id;
            let needs = gather(&c, &batch)?;
            let mut steps: Vec<Step> = needs.iter().map(|n| set_step(s, project_id, n)).collect();
            if prune {
                for u in c.usages_of_project(project_id) {
                    if !needs.iter().any(|n| n.part.id == u.part_id) {
                        steps.push(remove_step(s, u, c.part_name(u.part_id).to_string()));
                    }
                }
            }
            let changes = apply(steps)?;
            report(ctx, &s.catalog(), project_id, &changes);
        }
        UsageCmd::Remove { project, parts } => {
            let c = s.catalog();
            let p = resolve_project(&c, &project)?;
            let mut steps = Vec::new();
            for r in &parts {
                let part = resolve_part(&c, r)?;
                let Some(u) = c.find_usage(p.id, part.id) else {
                    fail!("Nothing was changed: #{} {} is not assigned to \"{}\"", part.id, part.name, p.name);
                };
                steps.push(remove_step(s, u, part.name.clone()));
            }
            let changes = apply(steps)?;
            if ctx.json {
                report(ctx, &s.catalog(), p.id, &changes);
            } else {
                let names: Vec<String> = changes.iter().map(|ch| format!("#{} {}", ch.part_id, ch.part_name)).collect();
                print(&format!("Removed {} from \"{}\": {}", plural(changes.len(), "part"), p.name, names.join(", ")));
            }
        }
    }
    Ok(0)
}
