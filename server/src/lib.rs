//! Hobby electronics parts catalog.
//!
//! Classifications (part types, storage locations, manufacturers, project statuses) are rows in
//! lookup tables, and parts and projects reference them by id. The web client subscribes to every
//! table and filters locally.

use spacetimedb::{reducer, ReducerContext};

mod reducers;
mod seed;
mod tables;
mod validate;

#[reducer(init)]
pub fn init(ctx: &ReducerContext) -> Result<(), String> {
    seed::seed(ctx)
}
