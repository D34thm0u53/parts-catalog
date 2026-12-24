//! Hobby electronics parts catalog.
//!
//! Classifications (part types, storage locations, manufacturers, project statuses) are rows in
//! lookup tables, and parts and projects reference them by id. The web client subscribes to every
//! public table and filters locally.
//!
//! Anyone can read and write. The `editor` table exists but isn't enforced (see `reducers::editor`).

use spacetimedb::{reducer, ReducerContext};

mod reducers;
mod seed;
mod stock;
mod tables;
mod validate;

#[reducer(init)]
pub fn init(ctx: &ReducerContext) -> Result<(), String> {
    // Whoever publishes a fresh database becomes its first admin.
    reducers::editor::insert_editor(ctx, ctx.sender(), "Publisher", true)?;
    seed::seed(ctx)
}
