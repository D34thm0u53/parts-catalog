use clap::{Args, Subcommand};
use serde_json::json;

use super::Ctx;
use crate::catalog::{reserved, Catalog};
use crate::error::Result;
use crate::module_bindings::*;
use crate::output::{fields, plural, plural_with, print, print_json, table};
use crate::resolve::{resolve_part, resolve_project, resolve_status_id};
use crate::{fail, json};

/// Parts table for a project: owned/available per part, flagging over-allocated parts.
pub fn print_project_parts(c: &Catalog, project_id: u64, indent: &str) {
    let usages = c.usages_of_project(project_id);
    if usages.is_empty() {
        return print(&format!("{indent}No parts assigned yet."));
    }
    let mut short = 0;
    let rows: Vec<Vec<String>> = usages
        .iter()
        .map(|u| {
            let p = c.part(u.part_id);
            let avail = p.map(|p| c.available(p)).unwrap_or(0);
            if avail < 0 && reserved(u) > 0 {
                short += 1;
            }
            let loc = p.map(|p| c.location_path(p.location_id)).unwrap_or_default();
            vec![
                u.part_id.to_string(),
                c.part_name(u.part_id).to_string(),
                p.map(|p| p.mpn.clone()).unwrap_or_default(),
                u.quantity.to_string(),
                if u.consumed == 0 { "-".into() } else { u.consumed.to_string() },
                p.map(|p| p.quantity).unwrap_or(0).to_string(),
                if avail < 0 && reserved(u) > 0 { format!("{avail} !") } else { avail.to_string() },
                if loc.is_empty() { "-".into() } else { loc },
                u.notes.clone(),
            ]
        })
        .collect();
    print(&table(&["PART", "NAME", "MPN", "QTY", "BUILT", "OWNED", "AVAIL", "LOCATION", "NOTES"], &rows, indent));
    let units: u64 = usages.iter().map(|u| u.quantity as u64).sum();
    let built: u64 = usages.iter().map(|u| u.consumed as u64).sum();
    let built = match built {
        0 => String::new(),
        b if b == units => " · all built".into(),
        b => format!(" · {b} built"),
    };
    print(&format!("\n{indent}{} · {}{built}", plural(usages.len(), "part"), plural(units as usize, "unit")));
    if short > 0 {
        print(&format!("{indent}! {} over-allocated (more assigned to projects than owned).", plural_with(short, "part is", "parts are")));
    }
}

pub fn print_project(ctx: &Ctx, c: &Catalog, p: &Project, heading: &str) {
    if ctx.json {
        let mut v = json::project(c, p);
        v["parts"] = json!(c.usages_of_project(p.id).iter().map(|u| json::usage(c, u)).collect::<Vec<_>>());
        return print_json(&v);
    }
    if !heading.is_empty() {
        print(heading);
    }
    print(&format!("#{} {}", p.id, p.name));
    let status = c.status_name(p.project_status_id);
    print(&fields(&[
        ("Status", if status.is_empty() { "(none)".into() } else { status }),
        ("Link", p.url.clone()),
        ("Description", p.description.clone()),
    ]));
    print("\nParts:");
    print_project_parts(c, p.id, "  ");
}

#[derive(Args, Default)]
pub struct ProjectFields {
    /// Project name
    #[arg(short, long)]
    pub name: Option<String>,
    /// Status (id or name, e.g. Planned; "none" to clear)
    #[arg(short, long)]
    pub status: Option<String>,
    /// Description
    #[arg(short, long, value_name = "TEXT")]
    pub description: Option<String>,
    /// Link (repo, notes, ...)
    #[arg(long)]
    pub url: Option<String>,
}

impl ProjectFields {
    fn any(&self) -> bool {
        self.name.is_some() || self.status.is_some() || self.description.is_some() || self.url.is_some()
    }

    /// (name, status id, description, url) from flags, falling back to `base`. New projects
    /// default to the first status (normally Planned), like the web UI.
    fn resolve(self, c: &Catalog, base: Option<&Project>) -> Result<(String, u64, String, String)> {
        let status = match &self.status {
            Some(r) => resolve_status_id(c, r)?,
            None => base.map(|b| b.project_status_id).or_else(|| c.statuses.first().map(|s| s.id)).unwrap_or(0),
        };
        Ok((
            self.name.or_else(|| base.map(|b| b.name.clone())).unwrap_or_default(),
            status,
            self.description.or_else(|| base.map(|b| b.description.clone())).unwrap_or_default(),
            self.url.or_else(|| base.map(|b| b.url.clone())).unwrap_or_default(),
        ))
    }
}

#[derive(Subcommand)]
pub enum ProjectCmd {
    /// List projects with status and part counts
    List {
        /// Only projects with this status
        #[arg(short, long)]
        status: Option<String>,
    },
    /// Show a project and the parts assigned to it, with stock and storage location
    Show { project: String },
    /// Create a project (status defaults to the first one, normally Planned)
    #[command(after_help = "Example:\n  parts project add -n \"Weather station\" -d \"ESP32-S3 + BME280, solar powered\" --url https://github.com/me/wx")]
    Add(ProjectFields),
    /// Change a project's name, status, description or link (fields not given are kept)
    Edit {
        project: String,
        #[command(flatten)]
        fields: ProjectFields,
    },
    /// Record that a project was built: its reserved parts are used up (removed from stock)
    #[command(after_help = "Units used up are subtracted from the quantity owned and stop counting as reserved, so they\nno longer reduce what is available for other projects. All or nothing: if a part has fewer\nunits owned than needed, nothing changes. `unbuild` undoes it.\n\nExamples:\n  parts project build \"Weather station\"              everything still reserved\n  parts project build \"Weather station\" BME280       one part\n  parts project build \"Weather station\" 10k -q 4     4 units of one part")]
    Build {
        project: String,
        /// Only this part (default: every part still reserved)
        part: Option<String>,
        /// How many units of that part (default: all still reserved)
        #[arg(short, long, value_name = "N", requires = "part")]
        qty: Option<u32>,
    },
    /// Undo `build`: put used-up units back into stock and reserve them again
    Unbuild {
        project: String,
        /// Only this part (default: every part)
        part: Option<String>,
        /// How many units of that part (default: all used up)
        #[arg(short, long, value_name = "N", requires = "part")]
        qty: Option<u32>,
    },
    /// Delete a project and its part assignments (the parts themselves are kept)
    Delete {
        project: String,
        /// Confirm the deletion
        #[arg(long)]
        yes: bool,
    },
}

pub fn run(ctx: &Ctx, cmd: Option<ProjectCmd>) -> Result<i32> {
    let s = &ctx.s;
    match cmd.unwrap_or(ProjectCmd::List { status: None }) {
        ProjectCmd::List { status } => {
            let c = s.catalog();
            let status_id = status.as_deref().map(|r| resolve_status_id(&c, r)).transpose()?;
            let rows: Vec<&Project> = c.projects.iter().filter(|p| status_id.is_none_or(|id| p.project_status_id == id)).collect();
            if ctx.json {
                print_json(&json!(rows.iter().map(|p| json::project(&c, p)).collect::<Vec<_>>()));
            } else if rows.is_empty() {
                print(if c.projects.is_empty() { "No projects yet." } else { "No projects match." });
            } else {
                let body: Vec<Vec<String>> = rows
                    .iter()
                    .map(|p| {
                        let usages = c.usages_of_project(p.id);
                        let status = c.status_name(p.project_status_id);
                        vec![
                            p.id.to_string(),
                            p.name.clone(),
                            if status.is_empty() { "-".into() } else { status },
                            usages.len().to_string(),
                            usages.iter().map(|u| u.quantity as u64).sum::<u64>().to_string(),
                        ]
                    })
                    .collect();
                print(&table(&["ID", "NAME", "STATUS", "PARTS", "UNITS"], &body, ""));
            }
        }
        ProjectCmd::Show { project } => {
            let c = s.catalog();
            print_project(ctx, &c, resolve_project(&c, &project)?, "");
        }
        ProjectCmd::Add(fields) => {
            if fields.name.as_deref().is_none_or(str::is_empty) {
                fail!("--name is required");
            }
            let (name, status, description, url) = fields.resolve(&s.catalog(), None)?;
            let id = s.create(|c| c.projects.iter().map(|p| p.id).collect(), |r, cb| r.create_project_then(name, status, description, url, cb))?;
            let c = s.catalog();
            print_project(ctx, &c, c.project(id).expect("created project"), "Created project:");
        }
        ProjectCmd::Edit { project, fields } => {
            if !fields.any() {
                fail!("Nothing to change: pass at least one field option");
            }
            let c = s.catalog();
            let p = resolve_project(&c, &project)?;
            let id = p.id;
            let (name, status, description, url) = fields.resolve(&c, Some(p))?;
            s.call(|r, cb| r.update_project_then(id, name, status, description, url, cb))?;
            let c = s.catalog();
            print_project(ctx, &c, c.project(id).expect("updated project"), "Updated project:");
        }
        ProjectCmd::Build { project, part, qty } => {
            let c = s.catalog();
            let p = resolve_project(&c, &project)?;
            let id = p.id;
            match part {
                None => s.call(|r, cb| r.build_project_then(id, cb))?,
                Some(part) => {
                    let part = resolve_part(&c, &part)?;
                    let Some(u) = c.find_usage(id, part.id) else {
                        fail!("#{} {} is not assigned to \"{}\"", part.id, part.name, p.name);
                    };
                    let n = qty.unwrap_or(reserved(u));
                    if n == 0 {
                        fail!("Nothing left to build: all {} unit(s) of #{} {} are already used up", u.consumed, part.id, part.name);
                    }
                    let uid = u.id;
                    s.call(|r, cb| r.consume_part_usage_then(uid, n, cb))?;
                }
            }
            let c = s.catalog();
            print_project(ctx, &c, c.project(id).expect("project"), "Built:");
        }
        ProjectCmd::Unbuild { project, part, qty } => {
            let c = s.catalog();
            let p = resolve_project(&c, &project)?;
            let id = p.id;
            let targets: Vec<(u64, u32)> = match part {
                None => c.usages_of_project(id).into_iter().filter(|u| u.consumed > 0).map(|u| (u.id, u.consumed)).collect(),
                Some(part) => {
                    let part = resolve_part(&c, &part)?;
                    let Some(u) = c.find_usage(id, part.id) else {
                        fail!("#{} {} is not assigned to \"{}\"", part.id, part.name, p.name);
                    };
                    vec![(u.id, qty.unwrap_or(u.consumed))]
                }
            };
            if targets.iter().all(|&(_, n)| n == 0) {
                fail!("Nothing to undo: no units of \"{}\" are used up", p.name);
            }
            for (uid, n) in targets {
                s.call(|r, cb| r.unconsume_part_usage_then(uid, n, cb))?;
            }
            let c = s.catalog();
            print_project(ctx, &c, c.project(id).expect("project"), "Un-built:");
        }
        ProjectCmd::Delete { project, yes } => {
            let c = s.catalog();
            let p = resolve_project(&c, &project)?;
            let n = c.usages_of_project(p.id).len();
            let cascade = if n > 0 { format!(" and its {} (parts are kept)", plural(n, "part assignment")) } else { String::new() };
            super::require_yes(yes, &format!("project #{} \"{}\"{cascade}", p.id, p.name))?;
            s.call(|r, cb| r.delete_project_then(p.id, cb))?;
            if ctx.json {
                print_json(&json!({"deleted": {"id": p.id, "name": p.name}, "removed_usages": n}));
            } else {
                print(&format!("Deleted project #{} \"{}\"{}", p.id, p.name, if n > 0 { format!(" and {}", plural(n, "part assignment")) } else { String::new() }));
            }
        }
    }
    Ok(0)
}
