use spacetimedb::{reducer, ReducerContext, Table};

use crate::reducers::editor::require_editor;
use crate::tables::{part_usage, project, project_status, Project};
use crate::validate::{clean_name, clean_text, MAX_LONG_LEN, MAX_SHORT_LEN};

struct Fields {
    name: String,
    description: String,
    url: String,
}

fn check(ctx: &ReducerContext, name: &str, project_status_id: u64, description: &str, url: &str) -> Result<Fields, String> {
    if project_status_id != 0 && ctx.db.project_status().id().find(project_status_id).is_none() {
        return Err(format!("Status {project_status_id} does not exist"));
    }
    Ok(Fields {
        name: clean_name(name, "Project")?,
        description: clean_text(description, MAX_LONG_LEN, "Description")?,
        url: clean_text(url, MAX_SHORT_LEN, "URL")?,
    })
}

/// Creates a project. `project_status_id` 0 means no status.
#[reducer]
pub fn create_project(
    ctx: &ReducerContext,
    name: String,
    project_status_id: u64,
    description: String,
    url: String,
) -> Result<(), String> {
    require_editor(ctx)?;
    let f = check(ctx, &name, project_status_id, &description, &url)?;
    ctx.db.project().insert(Project {
        id: 0,
        name: f.name,
        project_status_id,
        description: f.description,
        url: f.url,
        created_at: ctx.timestamp,
        updated_at: ctx.timestamp,
    });
    Ok(())
}

#[reducer]
pub fn update_project(
    ctx: &ReducerContext,
    id: u64,
    name: String,
    project_status_id: u64,
    description: String,
    url: String,
) -> Result<(), String> {
    require_editor(ctx)?;
    let existing = ctx.db.project().id().find(id).ok_or(format!("Project {id} does not exist"))?;
    let f = check(ctx, &name, project_status_id, &description, &url)?;
    ctx.db.project().id().update(Project {
        name: f.name,
        project_status_id,
        description: f.description,
        url: f.url,
        updated_at: ctx.timestamp,
        ..existing
    });
    Ok(())
}

/// Deletes a project and its part assignments (the parts themselves are kept).
#[reducer]
pub fn delete_project(ctx: &ReducerContext, id: u64) -> Result<(), String> {
    require_editor(ctx)?;
    ctx.db.project().id().find(id).ok_or(format!("Project {id} does not exist"))?;
    ctx.db.part_usage().project_id().delete(id);
    ctx.db.project().id().delete(id);
    Ok(())
}
