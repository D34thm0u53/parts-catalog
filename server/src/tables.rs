//! All tables. Every table except `editor` is public: the web client subscribes to all of them and does its
//! filtering locally. In id columns that point at another row, `0` means "none" (or "root" for
//! `parent_id` in the tree tables). Auto-increment ids start at 1, so 0 is never a real row.

use spacetimedb::{Identity, Timestamp};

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
    /// Electrical value as written by the user, e.g. "10k", "100nF", "3.3V". Compared after
    /// normalising (10k = 10kΩ = 10000) by clients.
    #[default("")]
    pub value: String,
    /// Package / footprint, e.g. "0805", "SOT-23", "THT", "DIP-8".
    #[default("")]
    pub package: String,
    /// Unit `quantity` is counted in, e.g. "m" for wire. Empty = pieces.
    #[default("")]
    pub unit: String,
    /// Restock threshold: the part is "low" when available + on order is below this. 0 = none.
    #[default(0u32)]
    pub min_quantity: u32,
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
/// `quantity - consumed` units are *reserved* (count against availability). `consumed` units
/// were used up by building the project and already subtracted from `part.quantity`.
#[spacetimedb::table(accessor = part_usage, public)]
pub struct PartUsage {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    #[index(btree)]
    pub part_id: u64,
    #[index(btree)]
    pub project_id: u64,
    /// Units the project needs in total (≥ 1, ≥ `consumed`).
    pub quantity: u32,
    pub notes: String,
    /// Units used up by building the project (≤ `quantity`).
    #[default(0u32)]
    pub consumed: u32,
}

/// Where parts are bought (Mouser, DigiKey, AliExpress, ...).
#[spacetimedb::table(accessor = supplier, public)]
pub struct Supplier {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub name: String,
    pub website: String,
}

/// An order placed with a supplier. Its status is derived: cancelled if `cancelled`, received
/// once every line is fully received, otherwise open. Units still to arrive are "on order".
#[spacetimedb::table(accessor = purchase_order, public)]
pub struct PurchaseOrder {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    /// `supplier.id` (required).
    #[index(btree)]
    pub supplier_id: u64,
    /// The supplier's order number / your reference. May be empty.
    pub order_ref: String,
    /// `YYYY-MM-DD`.
    pub ordered_on: String,
    /// `YYYY-MM-DD`, or empty if unknown.
    pub expected_on: String,
    pub cancelled: bool,
    pub notes: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Currency of the line prices, e.g. "AUD". Empty = unspecified.
    #[default("")]
    pub currency: String,
}

/// Units of a part on an order. At most one row per (order, part) pair. Receiving units adds
/// them to `part.quantity`.
#[spacetimedb::table(accessor = order_line, public)]
pub struct OrderLine {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    #[index(btree)]
    pub purchase_order_id: u64,
    #[index(btree)]
    pub part_id: u64,
    /// Units ordered (≥ 1, ≥ `received`).
    pub quantity: u32,
    /// Units that have arrived and were added to stock.
    pub received: u32,
    /// The supplier's own part number.
    pub supplier_sku: String,
    pub notes: String,
    /// Price paid per unit, in the order's currency. 0 = unknown.
    #[default(0.0f64)]
    pub unit_price: f64,
}

/// One change to a part's owned quantity (append-only history). Written by every reducer that
/// changes `part.quantity`; deleted together with the part.
#[spacetimedb::table(accessor = stock_movement, public)]
pub struct StockMovement {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    #[index(btree)]
    pub part_id: u64,
    /// Change in units owned (negative = removed).
    pub delta: i64,
    /// Units owned after the change.
    pub quantity_after: u32,
    /// added, edited, adjusted, received, unreceived, built, unbuilt.
    pub reason: String,
    /// Row the change came from: `order_line.id` for received/unreceived, `part_usage.id` for
    /// built/unbuilt, else 0.
    pub ref_id: u64,
    pub note: String,
    pub at: Timestamp,
    /// Who made the change.
    pub by: Identity,
}

/// An identity allowed to change the catalog. Everyone else can read but not write. Admins can
/// also add and remove editors. Private: clients see it only through the `my_access` and
/// `editor_list` views.
#[spacetimedb::table(accessor = editor)]
pub struct Editor {
    #[primary_key]
    pub identity: Identity,
    /// Who this is, e.g. "Kyran's laptop". For display only.
    pub name: String,
    /// Indexed so views (which can't scan whole tables) can list editors.
    #[index(btree)]
    pub admin: bool,
    pub added_at: Timestamp,
    pub added_by: Identity,
}
