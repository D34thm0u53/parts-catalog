use spacetimedb::{reducer, ReducerContext, Table};

use crate::reducers::editor::require_editor;
use crate::tables::{project, project_status, ProjectStatus};
use crate::validate::{clean_name, same_name};

fn check_unique(ctx: &ReducerContext, name: &str, self_id: u64) -> Result<(), String> {
    if ctx.db.project_status().iter().any(|s| s.id != self_id && same_name(&s.name, name)) {
        return Err(format!("A status named \"{name}\" already exists"));
    }
    Ok(())
}

/// Inserts a status. Shared with seeding.
pub fn insert_project_status(ctx: &ReducerContext, name: &str, sort_order: i32) -> Result<u64, String> {
    let name = clean_name(name, "Status")?;
    check_unique(ctx, &name, 0)?;
    Ok(ctx.db.project_status().insert(ProjectStatus { id: 0, name, sort_order }).id)
}

#[reducer]
pub fn create_project_status(ctx: &ReducerContext, name: String, sort_order: i32) -> Result<(), String> {
    require_editor(ctx)?;
    insert_project_status(ctx, &name, sort_order).map(|_| ())
}

#[reducer]
pub fn update_project_status(ctx: &ReducerContext, id: u64, name: String, sort_order: i32) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.project_status().id().find(id).ok_or(format!("Status {id} does not exist"))?;
    let name = clean_name(&name, "Status")?;
    check_unique(ctx, &name, id)?;
    ctx.db.project_status().id().update(ProjectStatus { id, name, sort_order });
    Ok(())
}

/// Deletes a status. Blocked while projects use it.
#[reducer]
pub fn delete_project_status(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.project_status().id().find(id).ok_or(format!("Status {id} does not exist"))?;
    let projects = ctx.db.project().project_status_id().filter(id).count();
    if projects > 0 {
        return Err(format!("Cannot delete: {projects} project(s) have this status"));
    }
    ctx.db.project_status().id().delete(id);
    Ok(())
}
