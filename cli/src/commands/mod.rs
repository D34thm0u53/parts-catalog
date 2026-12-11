pub mod access;
pub mod check;
pub mod config_cmd;
pub mod lookups;
pub mod orders;
pub mod parts;
pub mod projects;
pub mod shortages;
pub mod transfer;
pub mod usage;
pub mod where_;

use crate::error::Result;
use crate::fail;
use crate::session::Session;

/// What every connected command gets.
pub struct Ctx {
    pub json: bool,
    pub s: Session,
}

/// Refuses to run a destructive command without --yes, after describing what it would do.
pub fn require_yes(yes: bool, what: &str) -> Result<()> {
    if !yes {
        fail!("This would delete {what}. Re-run with --yes to confirm.");
    }
    Ok(())
}
