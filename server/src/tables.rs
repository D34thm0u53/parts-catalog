//! All tables. Every table is public: the web client subscribes to all of them and does its
//! filtering locally. In id columns that point at another row, `0` means "none" (or "root" for
//! `parent_id` in the tree tables). Auto-increment ids start at 1, so 0 is never a real row.

use spacetimedb::Timestamp;

/// Hierarchical part classification, e.g. Microcontroller > Dev Board > ESP32 > ESP32-S3.
/// Parts point at a type by id; filtering by a type also matches all of its descendants.
#[spacetimedb::table(accessor = part_type, public)]
pub struct PartType {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    /// Parent type id, or 0 for a top-level type.
    #[index(btree)]
    pub parent_id: u64,
    pub description: String,
    /// Display order among siblings (ascending, then by name).
    pub sort_order: i32,
}

/// Hierarchical storage location, e.g. Shelf A > Drawer 3 > Bin 12.
#[spacetimedb::table(accessor = location, public)]
pub struct Location {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    /// Parent location id, or 0 for a top-level location.
    #[index(btree)]
    pub parent_id: u64,
    pub description: String,
    /// Display order among siblings (ascending, then by name).
    pub sort_order: i32,
}

/// Part manufacturer (Espressif, Arduino, onsemi, ...).
#[spacetimedb::table(accessor = manufacturer, public)]
pub struct Manufacturer {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    pub website: String,
}

/// Project lifecycle status (Planned, Active, ...).
#[spacetimedb::table(accessor = project_status, public)]
pub struct ProjectStatus {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    pub sort_order: i32,
}

/// A catalogued part. One row per distinct part (not per physical unit): `quantity` counts the
/// units owned. Units assigned to projects are tracked in `part_usage`.
#[spacetimedb::table(accessor = part, public)]
pub struct Part {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    /// `part_type.id` (required).
    #[index(btree)]
    pub part_type_id: u64,
    /// `manufacturer.id`, or 0 if unknown.
    #[index(btree)]
    pub manufacturer_id: u64,
    /// `location.id`, or 0 if unassigned.
    #[index(btree)]
    pub location_id: u64,
    /// Manufacturer part number / model.
    pub mpn: String,
    pub description: String,
    /// Units owned in total (including those assigned to projects).
    pub quantity: u32,
    pub datasheet_url: String,
    pub notes: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Something you build that uses parts.
#[spacetimedb::table(accessor = project, public)]
pub struct Project {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    /// `project_status.id`, or 0 if none.
    #[index(btree)]
    pub project_status_id: u64,
    pub description: String,
    pub url: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Units of a part assigned to a project. At most one row per (part, project) pair.
#[spacetimedb::table(accessor = part_usage, public)]
pub struct PartUsage {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    #[index(btree)]
    pub part_id: u64,
    #[index(btree)]
    pub project_id: u64,
    pub quantity: u32,
    pub notes: String,
}
