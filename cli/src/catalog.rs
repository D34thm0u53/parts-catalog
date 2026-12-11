//! A snapshot of the whole catalog, with the indexes and derived values the commands need.
//! Mirrors `web/src/state.ts`.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use spacetimedb_sdk::Table;

use crate::module_bindings::*;

/// Separator used when printing tree paths. Input paths may also use `/` or `›`.
pub const PATH_SEP: &str = " > ";

/// Case-insensitive comparison that orders embedded numbers numerically ("Bin 2" < "Bin 10").
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(ch) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(ch);
                        it.next();
                    }
                    s
                };
                let (n, m) = (take(&mut x), take(&mut y));
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let ord = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Rows with an id.
pub trait Row {
    fn id(&self) -> u64;
}

/// Rows of a parent_id tree (part types, locations).
pub trait TreeNode: Row + Clone {
    fn parent_id(&self) -> u64;
    fn name(&self) -> &str;
    fn sort_order(&self) -> i32;
    fn description(&self) -> &str;
}

macro_rules! row {
    ($($t:ty),*) => { $(impl Row for $t { fn id(&self) -> u64 { self.id } })* };
}
row!(PartType, Location, Manufacturer, ProjectStatus, Part, Project, PartUsage, Supplier, PurchaseOrder, OrderLine);

macro_rules! tree_node {
    ($($t:ty),*) => {
        $(impl TreeNode for $t {
            fn parent_id(&self) -> u64 { self.parent_id }
            fn name(&self) -> &str { &self.name }
            fn sort_order(&self) -> i32 { self.sort_order }
            fn description(&self) -> &str { &self.description }
        })*
    };
}
tree_node!(PartType, Location);

/// Index over a tree table. Id 0 is the virtual root.
pub struct Tree<T: TreeNode> {
    by_id: HashMap<u64, T>,
    children: HashMap<u64, Vec<u64>>,
}

impl<T: TreeNode> Tree<T> {
    pub fn new(rows: impl IntoIterator<Item = T>) -> Self {
        let by_id: HashMap<u64, T> = rows.into_iter().map(|r| (r.id(), r)).collect();
        let mut children: HashMap<u64, Vec<u64>> = HashMap::new();
        for row in by_id.values() {
            // A row whose parent is missing is shown at the top level rather than lost.
            let parent = if by_id.contains_key(&row.parent_id()) { row.parent_id() } else { 0 };
            children.entry(parent).or_default().push(row.id());
        }
        for list in children.values_mut() {
            list.sort_by(|a, b| {
                let (a, b) = (&by_id[a], &by_id[b]);
                a.sort_order().cmp(&b.sort_order()).then_with(|| natural_cmp(a.name(), b.name()))
            });
        }
        Self { by_id, children }
    }

    pub fn get(&self, id: u64) -> Option<&T> {
        self.by_id.get(&id)
    }

    pub fn all(&self) -> impl Iterator<Item = &T> {
        self.by_id.values()
    }

    pub fn children(&self, id: u64) -> Vec<&T> {
        self.children.get(&id).map(|ids| ids.iter().map(|i| &self.by_id[i]).collect()).unwrap_or_default()
    }

    /// Nodes from the top level down to `id` (empty if `id` doesn't exist).
    pub fn path(&self, id: u64) -> Vec<&T> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut node = self.by_id.get(&id);
        while let Some(n) = node {
            if !seen.insert(n.id()) {
                break;
            }
            out.push(n);
            node = self.by_id.get(&n.parent_id());
        }
        out.reverse();
        out
    }

    pub fn path_name(&self, id: u64) -> String {
        self.path(id).iter().map(|n| n.name()).collect::<Vec<_>>().join(PATH_SEP)
    }

    /// `id` and every id below it.
    pub fn descendants(&self, id: u64) -> HashSet<u64> {
        let mut out = HashSet::new();
        let mut stack = vec![id];
        while let Some(next) = stack.pop() {
            if out.insert(next) {
                stack.extend(self.children.get(&next).into_iter().flatten());
            }
        }
        out
    }

    /// Depth-first list for indented display.
    pub fn flatten(&self) -> Vec<(&T, usize)> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        self.walk(0, 0, &mut out, &mut seen);
        out
    }

    fn walk<'a>(&'a self, parent: u64, depth: usize, out: &mut Vec<(&'a T, usize)>, seen: &mut HashSet<u64>) {
        for id in self.children.get(&parent).into_iter().flatten() {
            if seen.insert(*id) {
                out.push((&self.by_id[id], depth));
                self.walk(*id, depth + 1, out, seen);
            }
        }
    }
}

/// Units of a usage still reserved: assigned but not yet used up by building the project.
pub fn reserved(u: &PartUsage) -> u32 {
    u.quantity.saturating_sub(u.consumed)
}

/// Everything in the database, sorted for display.
pub struct Catalog {
    pub types: Tree<PartType>,
    pub locations: Tree<Location>,
    pub manufacturers: Vec<Manufacturer>,
    pub statuses: Vec<ProjectStatus>,
    pub parts: Vec<Part>,
    pub projects: Vec<Project>,
    pub usages: Vec<PartUsage>,
    pub suppliers: Vec<Supplier>,
    /// Newest first (by order date, then id).
    pub orders: Vec<PurchaseOrder>,
    pub lines: Vec<OrderLine>,
    /// Stock history, newest first.
    pub movements: Vec<StockMovement>,
    part_index: HashMap<u64, usize>,
    project_index: HashMap<u64, usize>,
    used: HashMap<u64, u64>,
    on_order: HashMap<u64, u64>,
}

/// Derived order status: cancelled flag, else received once every line is fully received.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderStatus {
    Open,
    Partial,
    Received,
    Cancelled,
}

impl OrderStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Partial => "partly received",
            Self::Received => "received",
            Self::Cancelled => "cancelled",
        }
    }

    /// Open or partly received: units may still arrive.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Open | Self::Partial)
    }
}

impl Catalog {
    pub fn new(
        types: Vec<PartType>,
        locations: Vec<Location>,
        mut manufacturers: Vec<Manufacturer>,
        mut statuses: Vec<ProjectStatus>,
        mut parts: Vec<Part>,
        mut projects: Vec<Project>,
        usages: Vec<PartUsage>,
    ) -> Self {
        manufacturers.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        statuses.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| natural_cmp(&a.name, &b.name)));
        parts.sort_by(|a, b| natural_cmp(&a.name, &b.name).then(a.id.cmp(&b.id)));
        projects.sort_by(|a, b| natural_cmp(&a.name, &b.name).then(a.id.cmp(&b.id)));
        let mut used: HashMap<u64, u64> = HashMap::new();
        for u in &usages {
            *used.entry(u.part_id).or_default() += reserved(u) as u64;
        }
        Self {
            types: Tree::new(types),
            locations: Tree::new(locations),
            part_index: parts.iter().enumerate().map(|(i, p)| (p.id, i)).collect(),
            project_index: projects.iter().enumerate().map(|(i, p)| (p.id, i)).collect(),
            manufacturers,
            statuses,
            parts,
            projects,
            usages,
            used,
            suppliers: Vec::new(),
            orders: Vec::new(),
            lines: Vec::new(),
            movements: Vec::new(),
            on_order: HashMap::new(),
        }
    }

    /// Adds suppliers and orders (kept out of `new` so test fixtures stay short).
    pub fn with_orders(mut self, mut suppliers: Vec<Supplier>, mut orders: Vec<PurchaseOrder>, lines: Vec<OrderLine>) -> Self {
        suppliers.sort_by(|a, b| natural_cmp(&a.name, &b.name));
        orders.sort_by(|a, b| b.ordered_on.cmp(&a.ordered_on).then(b.id.cmp(&a.id)));
        let cancelled: HashSet<u64> = orders.iter().filter(|o| o.cancelled).map(|o| o.id).collect();
        let mut on_order: HashMap<u64, u64> = HashMap::new();
        for l in &lines {
            if l.received < l.quantity && !cancelled.contains(&l.purchase_order_id) {
                *on_order.entry(l.part_id).or_default() += (l.quantity - l.received) as u64;
            }
        }
        self.suppliers = suppliers;
        self.orders = orders;
        self.lines = lines;
        self.on_order = on_order;
        self
    }

    pub fn from_conn(conn: &DbConnection) -> Self {
        let db = &conn.db;
        Self::new(
            db.part_type().iter().collect(),
            db.location().iter().collect(),
            db.manufacturer().iter().collect(),
            db.project_status().iter().collect(),
            db.part().iter().collect(),
            db.project().iter().collect(),
            db.part_usage().iter().collect(),
        )
        .with_orders(db.supplier().iter().collect(), db.purchase_order().iter().collect(), db.order_line().iter().collect())
        .with_movements(db.stock_movement().iter().collect())
    }

    pub fn with_movements(mut self, mut movements: Vec<StockMovement>) -> Self {
        movements.sort_by_key(|m| std::cmp::Reverse(m.id));
        self.movements = movements;
        self
    }

    /// A part's stock history, newest first.
    pub fn movements_of_part(&self, part_id: u64) -> Vec<&StockMovement> {
        self.movements.iter().filter(|m| m.part_id == part_id).collect()
    }

    /// Below its minimum stock: available + on order < min (only when a minimum is set).
    pub fn is_low(&self, p: &Part) -> bool {
        p.min_quantity > 0 && self.available(p) + (self.on_order(p.id) as i64) < p.min_quantity as i64
    }

    /// How many units to buy to cover what projects have reserved and get back to the minimum:
    /// max(0, min - (available + on order)). With no minimum that is the over-allocation not
    /// already on order.
    pub fn to_buy(&self, p: &Part) -> u64 {
        let have = self.available(p) + self.on_order(p.id) as i64;
        (p.min_quantity as i64 - have).max(0) as u64
    }

    pub fn part(&self, id: u64) -> Option<&Part> {
        self.part_index.get(&id).map(|&i| &self.parts[i])
    }

    pub fn project(&self, id: u64) -> Option<&Project> {
        self.project_index.get(&id).map(|&i| &self.projects[i])
    }

    pub fn manufacturer(&self, id: u64) -> Option<&Manufacturer> {
        self.manufacturers.iter().find(|m| m.id == id)
    }

    pub fn status(&self, id: u64) -> Option<&ProjectStatus> {
        self.statuses.iter().find(|s| s.id == id)
    }

    /// Sum of quantity × unit price over the order's lines, or None if no line has a price.
    pub fn order_total(&self, o: &PurchaseOrder) -> Option<f64> {
        let lines = self.lines_of_order(o.id);
        lines.iter().any(|l| l.unit_price > 0.0).then(|| lines.iter().map(|l| l.quantity as f64 * l.unit_price).sum())
    }

    /// The most recent price paid for a part (by order date) and that order's currency.
    pub fn last_price(&self, part_id: u64) -> Option<(f64, &str)> {
        // `orders` is newest first.
        self.orders.iter().filter(|o| !o.cancelled).find_map(|o| {
            self.lines_of_order(o.id).into_iter().find(|l| l.part_id == part_id && l.unit_price > 0.0).map(|l| (l.unit_price, o.currency.as_str()))
        })
    }

    /// The most recent order line for a part (by order date, cancelled orders skipped), with its order.
    pub fn last_line(&self, part_id: u64) -> Option<(&OrderLine, &PurchaseOrder)> {
        self.orders.iter().filter(|o| !o.cancelled).find_map(|o| self.lines_of_order(o.id).into_iter().find(|l| l.part_id == part_id).map(|l| (l, o)))
    }

    /// Units of a part reserved by projects (assigned and not yet used up).
    pub fn used(&self, part_id: u64) -> u64 {
        self.used.get(&part_id).copied().unwrap_or(0)
    }

    /// Owned minus assigned to projects (negative = over-allocated).
    pub fn available(&self, p: &Part) -> i64 {
        p.quantity as i64 - self.used(p.id) as i64
    }

    /// Units of a part ordered but not yet received (cancelled orders excluded).
    pub fn on_order(&self, part_id: u64) -> u64 {
        self.on_order.get(&part_id).copied().unwrap_or(0)
    }

    pub fn supplier(&self, id: u64) -> Option<&Supplier> {
        self.suppliers.iter().find(|s| s.id == id)
    }

    pub fn supplier_name(&self, id: u64) -> String {
        self.supplier(id).map(|s| s.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    pub fn order(&self, id: u64) -> Option<&PurchaseOrder> {
        self.orders.iter().find(|o| o.id == id)
    }

    /// An order's lines, sorted by part name.
    pub fn lines_of_order(&self, order_id: u64) -> Vec<&OrderLine> {
        let mut out: Vec<&OrderLine> = self.lines.iter().filter(|l| l.purchase_order_id == order_id).collect();
        out.sort_by(|a, b| natural_cmp(self.part_name(a.part_id), self.part_name(b.part_id)));
        out
    }

    /// A part's order lines, newest order first.
    pub fn lines_of_part(&self, part_id: u64) -> Vec<&OrderLine> {
        let order_pos: HashMap<u64, usize> = self.orders.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
        let mut out: Vec<&OrderLine> = self.lines.iter().filter(|l| l.part_id == part_id).collect();
        out.sort_by_key(|l| order_pos.get(&l.purchase_order_id).copied().unwrap_or(usize::MAX));
        out
    }

    pub fn order_status(&self, o: &PurchaseOrder) -> OrderStatus {
        if o.cancelled {
            return OrderStatus::Cancelled;
        }
        let lines: Vec<&OrderLine> = self.lines.iter().filter(|l| l.purchase_order_id == o.id).collect();
        if !lines.is_empty() && lines.iter().all(|l| l.received >= l.quantity) {
            OrderStatus::Received
        } else if lines.iter().any(|l| l.received > 0) {
            OrderStatus::Partial
        } else {
            OrderStatus::Open
        }
    }

    /// Units still to arrive on an order (0 if cancelled).
    pub fn outstanding(&self, o: &PurchaseOrder) -> u64 {
        if o.cancelled {
            return 0;
        }
        self.lines.iter().filter(|l| l.purchase_order_id == o.id).map(|l| l.quantity.saturating_sub(l.received) as u64).sum()
    }

    /// "Mouser 123-456" or "Mouser #7" when the order has no reference.
    pub fn order_label(&self, o: &PurchaseOrder) -> String {
        let r = if o.order_ref.is_empty() { format!("#{}", o.id) } else { o.order_ref.clone() };
        format!("{} {r}", self.supplier_name(o.supplier_id))
    }

    pub fn usages_of_part(&self, part_id: u64) -> Vec<&PartUsage> {
        self.usages.iter().filter(|u| u.part_id == part_id).collect()
    }

    /// A project's usages, sorted by part name.
    pub fn usages_of_project(&self, project_id: u64) -> Vec<&PartUsage> {
        let mut out: Vec<&PartUsage> = self.usages.iter().filter(|u| u.project_id == project_id).collect();
        out.sort_by(|a, b| natural_cmp(self.part_name(a.part_id), self.part_name(b.part_id)));
        out
    }

    pub fn find_usage(&self, project_id: u64, part_id: u64) -> Option<&PartUsage> {
        self.usages.iter().find(|u| u.project_id == project_id && u.part_id == part_id)
    }

    pub fn part_name(&self, id: u64) -> &str {
        self.part(id).map(|p| p.name.as_str()).unwrap_or("?")
    }

    pub fn type_path(&self, id: u64) -> String {
        self.types.path_name(id)
    }

    /// Location path, or "" for no location.
    pub fn location_path(&self, id: u64) -> String {
        if id == 0 { String::new() } else { self.locations.path_name(id) }
    }

    pub fn manufacturer_name(&self, id: u64) -> String {
        if id == 0 {
            return String::new();
        }
        self.manufacturer(id).map(|m| m.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }

    pub fn status_name(&self, id: u64) -> String {
        if id == 0 {
            return String::new();
        }
        self.status(id).map(|s| s.name.clone()).unwrap_or_else(|| format!("#{id}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["Bin 10", "bin 2", "Bin 1", "Alpha"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["Alpha", "Bin 1", "bin 2", "Bin 10"]);
    }
}

/// A small hand-built catalog for unit tests.
#[cfg(test)]
pub mod fixture {
    use super::*;
    use spacetimedb_sdk::Timestamp;

    fn node<T>(make: impl Fn(u64, String, u64) -> T, id: u64, name: &str, parent: u64) -> T {
        make(id, name.to_string(), parent)
    }

    fn part(id: u64, name: &str, mpn: &str, part_type_id: u64, manufacturer_id: u64, location_id: u64, description: &str) -> Part {
        Part {
            id,
            name: name.into(),
            part_type_id,
            manufacturer_id,
            location_id,
            mpn: mpn.into(),
            description: description.into(),
            quantity: 1,
            datasheet_url: String::new(),
            notes: String::new(),
            created_at: Timestamp::UNIX_EPOCH,
            updated_at: Timestamp::UNIX_EPOCH,
            value: String::new(),
            package: String::new(),
            unit: String::new(),
            min_quantity: 0,
        }
    }

    pub fn catalog() -> Catalog {
        let ty = |id, name, parent_id| PartType { id, name, parent_id, description: String::new(), sort_order: 0 };
        let loc = |id, name, parent_id| Location { id, name, parent_id, description: String::new(), sort_order: 0 };
        Catalog::new(
            vec![
                node(ty, 1, "Microcontroller", 0),
                node(ty, 2, "ESP32", 1),
                node(ty, 3, "ESP32-S3", 2),
                node(ty, 4, "ESP32-C3", 2),
                node(ty, 5, "Passive", 0),
                node(ty, 6, "Resistor", 5),
            ],
            vec![
                node(loc, 1, "Shelf A", 0),
                node(loc, 2, "Drawer 3", 1),
                node(loc, 3, "Shelf B", 0),
                node(loc, 4, "Drawer 3", 3),
                node(loc, 5, "I/O boards", 3),
            ],
            vec![Manufacturer { id: 1, name: "Espressif".into(), website: String::new() }],
            vec![],
            vec![
                part(1, "ESP32-S3-DevKitC-1", "ESP32-S3-DevKitC-1-N8R8", 3, 1, 2, ""),
                part(2, "ESP32-C3 SuperMini", "", 4, 0, 0, ""),
                part(3, "10k resistor", "RC0805-10K", 6, 0, 0, "0805 1%"),
                part(4, "555 timer", "NE555", 0, 0, 0, ""),
                part(5, "7805", "L7805CV", 0, 0, 0, "5V regulator"),
                // Part number "2" clashes with part #2.
                part(6, "Jumper wire", "2", 0, 0, 0, ""),
                Part { value: "4.7k".into(), package: "THT".into(), ..part(7, "Resistor 4k7 THT", "", 6, 0, 0, "") },
                Part { value: "100nF".into(), package: "0805".into(), ..part(8, "Cap 100n 0805", "", 5, 0, 0, "") },
                Part { value: "100nF".into(), package: "THT".into(), ..part(9, "Ceramic cap", "", 5, 0, 0, "") },
            ],
            vec![],
            vec![],
        )
    }
}
