//! Who can change the catalog. Anyone can read; only editors can write, and only admins can add
//! or remove editors.

use clap::Subcommand;
use serde_json::{json, Value};
use spacetimedb_sdk::Identity;

use super::Ctx;
use crate::error::Result;
use crate::fail;
use crate::module_bindings::*;
use crate::output::{print, print_json, table};

pub const ACCESS_HELP: &str = "\
Anyone who can connect can read the catalog, but only editors can change it. Each machine (and
each browser) has its own identity, stored with its token in the config file. To give a new
machine write access:
  on the new machine:   parts access              prints its identity
  on an admin machine:  parts access add <identity> --name \"Workshop PC\"

Only admins can see the list of editors. A catalog with no editors yet (one created before access control existed) can be claimed once
with `parts access claim`; whoever claims it first becomes the admin.";

#[derive(Subcommand)]
pub enum AccessCmd {
    /// Show this client's identity, whether it can write, and the list of editors (default)
    Show,
    /// Give an identity write access (admin only). Re-running updates its name / admin flag.
    Add {
        /// The identity (64 hex digits, as printed by `parts access` on that machine)
        identity: String,
        /// Who or what this is, e.g. "Workshop PC"
        #[arg(short, long, default_value = "")]
        name: String,
        /// Also allow it to add and remove editors
        #[arg(long)]
        admin: bool,
    },
    /// Take away write access (admin only). The identity can still read.
    Remove {
        /// Identity, or an editor's name
        editor: String,
        /// Confirm
        #[arg(long)]
        yes: bool,
    },
    /// Become the first admin of a catalog that has no editors yet
    Claim {
        /// A name for this machine, e.g. "Kyran's laptop"
        #[arg(short, long, default_value = "")]
        name: String,
    },
}

fn parse_identity(s: &str) -> Option<Identity> {
    let hex = s.trim().trim_start_matches("0x");
    (hex.len() == 64).then(|| Identity::from_hex(hex).ok()).flatten()
}

fn editor_json(e: &Editor, me: Identity) -> Value {
    json!({ "identity": e.identity.to_hex().to_string(), "name": e.name, "admin": e.admin, "you": e.identity == me })
}

pub fn run(ctx: &Ctx, cmd: Option<AccessCmd>) -> Result<i32> {
    let s = &ctx.s;
    let me = s.identity();
    match cmd.unwrap_or(AccessCmd::Show) {
        AccessCmd::Show => {
            let access = s.my_access();
            let role = access.role.as_str();
            let editors = s.editors();
            if ctx.json {
                let mut out = json!({ "identity": me.to_hex().to_string(), "access": role, "name": access.name, "unclaimed": access.unclaimed });
                if role == "admin" {
                    out["editors"] = json!(editors.iter().map(|e| editor_json(e, me)).collect::<Vec<_>>());
                }
                print_json(&out);
                return Ok(0);
            }
            let name = if access.name.is_empty() { String::new() } else { format!(" ({})", access.name) };
            print(&format!("Identity: {}\nAccess:   {role}{name}", me.to_hex()));
            if access.unclaimed {
                print("\nThis catalog has no editors yet. Run `parts access claim` to become its admin.");
            } else if role == "read-only" {
                print("\nTo get write access, send the identity above to an admin (`parts access add <identity>`).");
            } else if role == "admin" {
                let rows: Vec<Vec<String>> = editors
                    .iter()
                    .map(|e| {
                        let name = if e.identity == me { format!("{} (you)", e.name) } else { e.name.clone() };
                        vec![e.identity.to_hex().to_string(), name, if e.admin { "admin".into() } else { "editor".into() }]
                    })
                    .collect();
                print(&format!("\nEditors:\n{}", table(&["IDENTITY", "NAME", "ROLE"], &rows, "  ")));
            }
        }
        AccessCmd::Add { identity, name, admin } => {
            let Some(id) = parse_identity(&identity) else {
                fail!("\"{identity}\" is not an identity (expected 64 hex digits; run `parts access` on that machine)");
            };
            s.call(|r, cb| r.set_editor_then(id, name.clone(), admin, cb))?;
            if ctx.json {
                let e = s.editors().into_iter().find(|e| e.identity == id).expect("added editor");
                print_json(&editor_json(&e, me));
            } else {
                print(&format!("{} can now edit{}", id.to_abbreviated_hex(), if admin { " and manage editors" } else { "" }));
            }
        }
        AccessCmd::Remove { editor, yes } => {
            let editors = s.editors();
            if s.my_access().role != "admin" {
                fail!("Only an admin can manage editors");
            }
            let found: Vec<&Editor> = match parse_identity(&editor) {
                Some(id) => editors.iter().filter(|e| e.identity == id).collect(),
                None => editors.iter().filter(|e| e.name.eq_ignore_ascii_case(editor.trim())).collect(),
            };
            let e = match found.as_slice() {
                [e] => *e,
                [] => fail!("No editor matches \"{editor}\""),
                _ => fail!("Several editors are named \"{editor}\"; use the identity instead"),
            };
            super::require_yes(yes, &format!("write access for {} \"{}\"", e.identity.to_abbreviated_hex(), e.name))?;
            let id = e.identity;
            s.call(|r, cb| r.remove_editor_then(id, cb))?;
            if ctx.json { print_json(&json!({ "removed": id.to_hex().to_string() })) } else { print(&format!("Removed write access for {}", id.to_abbreviated_hex())) }
        }
        AccessCmd::Claim { name } => {
            s.call(|r, cb| r.claim_admin_then(name, cb))?;
            if ctx.json { print_json(&json!({ "identity": me.to_hex().to_string(), "access": "admin" })) } else { print(&format!("You are now the admin of this catalog ({})", me.to_hex())) }
        }
    }
    Ok(0)
}
