//! Turns user-supplied references (ids or names) into rows. A reference that matches more than one
//! row is an error listing the candidates: the CLI never guesses between them.

use crate::catalog::{Catalog, Row, Tree, TreeNode};
use crate::error::{CliError, Result};
use crate::module_bindings::{Manufacturer, Part, Project, ProjectStatus, PurchaseOrder, Supplier};
use crate::search::{search_parts, suggest_parts};

/// How a reference was matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchedBy {
    Id,
    Exact,
    Value,
    Partial,
    Search,
}

impl MatchedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Exact => "exact",
            Self::Value => "value",
            Self::Partial => "partial",
            Self::Search => "search",
        }
    }
}

pub enum Match<'a, T> {
    Found(&'a T, MatchedBy),
    Ambiguous(Vec<&'a T>),
    Missing,
}

pub fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn is_none(r: &str) -> bool {
    matches!(norm(r).as_str(), "none" | "0" | "")
}

/// Finds rows for a normalized reference (and the raw one, for paths).
type Finder<'a, T> = Box<dyn Fn(&str, &str) -> Vec<&'a T> + 'a>;
type Search<'a, T> = Box<dyn Fn(&str) -> Vec<&'a T> + 'a>;

struct Strategy<'a, T> {
    by_id: Box<dyn Fn(u64) -> Option<&'a T> + 'a>,
    exact: Finder<'a, T>,
    /// Matches by electrical value (parts only); tried after exact names.
    value: Option<Search<'a, T>>,
    partial: Finder<'a, T>,
    search: Option<Search<'a, T>>,
}

/// `#12` is always an id. A bare number is an id *or* an exact name (part numbers like "7805" are
/// common), and is ambiguous if both match different rows.
fn resolve_with<'a, T: Row>(reference: &str, s: Strategy<'a, T>) -> Match<'a, T> {
    let raw = reference.trim();
    if raw.is_empty() {
        return Match::Missing;
    }
    if let Some(id) = raw.strip_prefix('#').and_then(|d| d.parse::<u64>().ok()) {
        return (s.by_id)(id).map_or(Match::Missing, |item| Match::Found(item, MatchedBy::Id));
    }
    let n = norm(raw);
    let id_item = raw.parse::<u64>().ok().and_then(|id| (s.by_id)(id));
    let mut combined = (s.exact)(&n, raw);
    if let Some(item) = id_item
        && !combined.iter().any(|e| e.id() == item.id())
    {
        combined.insert(0, item);
    }
    match combined.len() {
        1 => {
            let by = if id_item.is_some_and(|i| i.id() == combined[0].id()) { MatchedBy::Id } else { MatchedBy::Exact };
            return Match::Found(combined[0], by);
        }
        n if n > 1 => return Match::Ambiguous(combined),
        _ => {}
    }
    if let Some(by_value) = &s.value {
        let hits = by_value(raw);
        match hits.len() {
            1 => return Match::Found(hits[0], MatchedBy::Value),
            n if n > 1 => return Match::Ambiguous(hits),
            _ => {}
        }
    }
    let partial = (s.partial)(&n, raw);
    match partial.len() {
        1 => return Match::Found(partial[0], MatchedBy::Partial),
        n if n > 1 => return Match::Ambiguous(partial),
        _ => {}
    }
    if let Some(search) = s.search {
        let hits = search(raw);
        match hits.len() {
            1 => return Match::Found(hits[0], MatchedBy::Search),
            n if n > 1 => return Match::Ambiguous(hits),
            _ => {}
        }
    }
    Match::Missing
}

const MAX_LISTED: usize = 15;

fn indent(lines: &[String]) -> String {
    lines.iter().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n")
}

fn ambiguous(what_plural: &str, reference: &str, ids: &[u64], labels: Vec<String>) -> CliError {
    let shown: Vec<String> = labels.iter().take(MAX_LISTED).cloned().collect();
    let more = if labels.len() > shown.len() { format!("\n  … and {} more", labels.len() - shown.len()) } else { String::new() };
    CliError::new(format!(
        "\"{reference}\" matches {} {what_plural}:\n{}{more}\nUse the id (e.g. {}) or a more specific name.",
        labels.len(),
        indent(&shown),
        ids.first().copied().unwrap_or(1)
    ))
}

// --- Parts ---------------------------------------------------------------------------------------

pub fn match_part<'a>(c: &'a Catalog, reference: &str) -> Match<'a, Part> {
    resolve_with(
        reference,
        Strategy {
            by_id: Box::new(|id| c.part(id)),
            exact: Box::new(|n, _| c.parts.iter().filter(|p| norm(&p.name) == n || (!p.mpn.is_empty() && norm(&p.mpn) == n)).collect()),
            value: Some(Box::new(|raw| match_by_value(c, raw))),
            partial: Box::new(|n, _| c.parts.iter().filter(|p| norm(&p.name).contains(n) || (!p.mpn.is_empty() && norm(&p.mpn).contains(n))).collect()),
            search: Some(Box::new(|raw| search_parts(c, raw, &c.parts))),
        },
    )
}

/// Parts whose value equals the value in `raw` ("10k", "100nF 0805", "4k7 resistor THT") and that
/// contain every other word (package, type, ...). Empty if `raw` has no value, or several.
fn match_by_value<'a>(c: &'a Catalog, raw: &str) -> Vec<&'a Part> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    // Package sizes like "0805" read as numbers: skip those, and prefer a value with a
    // multiplier or unit ("10k") over a bare number when there are several.
    let mut values: Vec<(usize, crate::value::Value)> = words
        .iter()
        .enumerate()
        .filter(|(_, w)| !(w.starts_with('0') && w.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit())))
        .filter_map(|(i, w)| crate::value::parse(w).map(|v| (i, v)))
        .collect();
    if values.len() > 1 {
        values.retain(|&(i, _)| words[i].contains(|ch: char| !ch.is_ascii_digit() && ch != '.'));
    }
    let [(at, v)] = values[..] else { return Vec::new() };
    let rest: String = words.iter().enumerate().filter(|&(i, _)| i != at).map(|(_, w)| *w).collect::<Vec<_>>().join(" ");
    let with_value: Vec<&Part> = c.parts.iter().filter(|p| crate::value::parse(&p.value).is_some_and(|pv| pv.same(&v))).collect();
    if rest.is_empty() { with_value } else { search_parts(c, &rest, with_value) }
}

pub fn part_label(c: &Catalog, p: &Part) -> String {
    let loc = c.location_path(p.location_id);
    let mpn = if !p.mpn.is_empty() && p.mpn != p.name { format!(" ({})", p.mpn) } else { String::new() };
    let at = if loc.is_empty() { String::new() } else { format!(" @ {loc}") };
    format!("#{} {}{mpn}{at}", p.id, p.name)
}

pub fn resolve_part<'a>(c: &'a Catalog, reference: &str) -> Result<&'a Part> {
    match match_part(c, reference) {
        Match::Found(p, _) => Ok(p),
        Match::Ambiguous(list) => Err(ambiguous(
            "parts",
            reference,
            &list.iter().map(|p| p.id).collect::<Vec<_>>(),
            list.iter().map(|p| part_label(c, p)).collect(),
        )),
        Match::Missing => {
            let hints: Vec<String> = suggest_parts(c, reference, 5).iter().map(|p| part_label(c, p)).collect();
            let similar = if hints.is_empty() { String::new() } else { format!("\nSimilar parts:\n{}", indent(&hints)) };
            Err(CliError::new(format!("No part matches \"{reference}\".{similar}")))
        }
    }
}

// --- Trees (types, locations) --------------------------------------------------------------------

fn split_path(raw: &str) -> Vec<String> {
    raw.split(['>', '›', '/']).map(norm).filter(|s| !s.is_empty()).collect()
}

fn segments<T: TreeNode>(tree: &Tree<T>, id: u64) -> Vec<String> {
    tree.path(id).iter().map(|n| norm(n.name())).collect()
}

/// `want` matches the end of the node's path, so "Drawer 3/Bin 2" finds "Shelf A > Drawer 3 > Bin 2".
fn suffix_match(have: &[String], want: &[String], eq: impl Fn(&str, &str) -> bool) -> bool {
    have.len() >= want.len() && want.iter().zip(&have[have.len() - want.len()..]).all(|(w, h)| eq(h, w))
}

fn match_tree<'a, T: TreeNode>(tree: &'a Tree<T>, reference: &str) -> Match<'a, T> {
    resolve_with(
        reference,
        Strategy {
            by_id: Box::new(|id| tree.get(id)),
            exact: Box::new(|n, raw| {
                let want = split_path(raw);
                let hits: Vec<&T> = tree
                    .all()
                    .filter(|node| norm(node.name()) == n || (!want.is_empty() && suffix_match(&segments(tree, node.id()), &want, |h, w| h == w)))
                    .collect();
                // A full path from the top level beats a suffix that happens to match elsewhere.
                let rooted: Vec<&T> = hits.iter().copied().filter(|node| segments(tree, node.id()).len() == want.len()).collect();
                if hits.len() > 1 && rooted.len() == 1 { rooted } else { sorted(tree, hits) }
            }),
            value: None,
            partial: Box::new(|_, raw| {
                let want = split_path(raw);
                if want.is_empty() {
                    return Vec::new();
                }
                sorted(tree, tree.all().filter(|node| suffix_match(&segments(tree, node.id()), &want, |h, w| h.contains(w))).collect())
            }),
            search: None,
        },
    )
}

/// Candidates in tree display order, so error messages are stable.
fn sorted<'a, T: TreeNode>(tree: &'a Tree<T>, mut nodes: Vec<&'a T>) -> Vec<&'a T> {
    let order: std::collections::HashMap<u64, usize> = tree.flatten().iter().enumerate().map(|(i, (n, _))| (n.id(), i)).collect();
    nodes.sort_by_key(|n| order.get(&n.id()).copied().unwrap_or(usize::MAX));
    nodes
}

fn tree_id<T: TreeNode>(tree: &Tree<T>, reference: &str, what: &str, allow_none: bool) -> Result<u64> {
    if allow_none && is_none(reference) {
        return Ok(0);
    }
    match match_tree(tree, reference) {
        Match::Found(node, _) => Ok(node.id()),
        Match::Ambiguous(list) => {
            let labels = list.iter().map(|n| format!("#{} {}", n.id(), tree.path_name(n.id()))).collect();
            Err(ambiguous(&format!("{what}s"), reference, &list.iter().map(|n| n.id()).collect::<Vec<_>>(), labels))
        }
        Match::Missing => Err(CliError::new(format!("No {what} matches \"{reference}\". Run `parts {what} list` to see them all."))),
    }
}

/// Type id. With `allow_none`, "none" gives 0 (top level).
pub fn resolve_type_id(c: &Catalog, reference: &str, allow_none: bool) -> Result<u64> {
    tree_id(&c.types, reference, "type", allow_none)
}

/// Location id. With `allow_none`, "none" gives 0 (no location / top level).
pub fn resolve_location_id(c: &Catalog, reference: &str, allow_none: bool) -> Result<u64> {
    tree_id(&c.locations, reference, "location", allow_none)
}

// --- Flat lookups (projects, manufacturers, statuses) ----------------------------------------------

trait Named: Row {
    fn name(&self) -> &str;
}

macro_rules! named {
    ($($t:ty),*) => { $(impl Named for $t { fn name(&self) -> &str { &self.name } })* };
}
named!(Project, Manufacturer, ProjectStatus, Supplier);

fn resolve_named<'a, T: Named>(rows: &'a [T], reference: &str, what: &str, what_plural: &str) -> Result<&'a T> {
    let m = resolve_with(
        reference,
        Strategy {
            by_id: Box::new(|id| rows.iter().find(|r| r.id() == id)),
            exact: Box::new(|n, _| rows.iter().filter(|r| norm(r.name()) == n).collect()),
            value: None,
            partial: Box::new(|n, _| {
                let prefix: Vec<&T> = rows.iter().filter(|r| norm(r.name()).starts_with(n)).collect();
                if prefix.len() == 1 { prefix } else { rows.iter().filter(|r| norm(r.name()).contains(n)).collect() }
            }),
            search: None,
        },
    );
    match m {
        Match::Found(r, _) => Ok(r),
        Match::Ambiguous(list) => Err(ambiguous(
            what_plural,
            reference,
            &list.iter().map(|r| r.id()).collect::<Vec<_>>(),
            list.iter().map(|r| format!("#{} {}", r.id(), r.name())).collect(),
        )),
        Match::Missing => Err(CliError::new(format!("No {what} matches \"{reference}\". Run `parts {what} list` to see them all."))),
    }
}

pub fn resolve_project<'a>(c: &'a Catalog, reference: &str) -> Result<&'a Project> {
    resolve_named(&c.projects, reference, "project", "projects")
}

pub fn resolve_manufacturer<'a>(c: &'a Catalog, reference: &str) -> Result<&'a Manufacturer> {
    resolve_named(&c.manufacturers, reference, "manufacturer", "manufacturers")
}

/// Manufacturer id, or 0 for "none".
pub fn resolve_manufacturer_id(c: &Catalog, reference: &str) -> Result<u64> {
    if is_none(reference) { Ok(0) } else { resolve_manufacturer(c, reference).map(|m| m.id) }
}

pub fn resolve_status<'a>(c: &'a Catalog, reference: &str) -> Result<&'a ProjectStatus> {
    resolve_named(&c.statuses, reference, "status", "statuses")
}

/// Status id, or 0 for "none".
pub fn resolve_status_id(c: &Catalog, reference: &str) -> Result<u64> {
    if is_none(reference) { Ok(0) } else { resolve_status(c, reference).map(|s| s.id) }
}

pub fn resolve_supplier<'a>(c: &'a Catalog, reference: &str) -> Result<&'a Supplier> {
    resolve_named(&c.suppliers, reference, "supplier", "suppliers")
}

/// An order by id (`#7` or `7`) or by its reference (exact, then a unique substring). A bare
/// number that is both an id and another order's reference is ambiguous.
pub fn resolve_order<'a>(c: &'a Catalog, reference: &str) -> Result<&'a PurchaseOrder> {
    let m = resolve_with(
        reference,
        Strategy {
            by_id: Box::new(|id| c.order(id)),
            exact: Box::new(|n, _| c.orders.iter().filter(|o| !o.order_ref.is_empty() && norm(&o.order_ref) == n).collect()),
            value: None,
            partial: Box::new(|n, _| c.orders.iter().filter(|o| norm(&o.order_ref).contains(n)).collect()),
            search: None,
        },
    );
    match m {
        Match::Found(o, _) => Ok(o),
        Match::Ambiguous(list) => Err(ambiguous(
            "orders",
            reference,
            &list.iter().map(|o| o.id).collect::<Vec<_>>(),
            list.iter().map(|o| format!("#{} {} ({}, {})", o.id, c.order_label(o), o.ordered_on, c.order_status(o).as_str())).collect(),
        )),
        Match::Missing => Err(CliError::new(format!("No order matches \"{reference}\". Run `parts order list --all` to see them all."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::fixture;

    fn name(c: &Catalog, r: &str) -> String {
        match match_part(c, r) {
            Match::Found(p, _) => p.name.clone(),
            Match::Ambiguous(_) => "ambiguous".into(),
            Match::Missing => "missing".into(),
        }
    }

    #[test]
    fn parts_resolve_by_id_exact_partial_then_search() {
        let c = fixture::catalog();
        assert_eq!(name(&c, "#3"), "10k resistor");
        assert_eq!(name(&c, "#99"), "missing");
        assert_eq!(name(&c, "esp32-s3-devkitc-1-n8r8"), "ESP32-S3-DevKitC-1"); // MPN, any case
        assert_eq!(name(&c, "supermini"), "ESP32-C3 SuperMini"); // substring
        assert_eq!(name(&c, "esp32"), "ambiguous");
        assert_eq!(name(&c, "espressif s3"), "ESP32-S3-DevKitC-1"); // search: manufacturer + type
        assert_eq!(name(&c, "0805 1%"), "10k resistor"); // search: description
        assert_eq!(name(&c, "nothing like this"), "missing");
    }

    #[test]
    fn bare_numbers_are_ids_or_names() {
        let c = fixture::catalog();
        assert_eq!(name(&c, "1"), "ESP32-S3-DevKitC-1"); // only an id matches
        assert_eq!(name(&c, "7805"), "7805"); // only a name matches
        assert!(matches!(match_part(&c, "5"), Match::Found(_, MatchedBy::Id)));
        assert_eq!(name(&c, "555"), "555 timer"); // substring; no part #555
        assert_eq!(name(&c, "2"), "ambiguous"); // part #2 vs part number "2"
        assert_eq!(name(&c, "#2"), "ESP32-C3 SuperMini"); // "#" forces the id
        // By value, however it is written, narrowed by the other words.
        assert!(matches!(match_part(&c, "4700R"), Match::Found(p, MatchedBy::Value) if p.id == 7));
        assert!(matches!(match_part(&c, "0.1uF 0805"), Match::Found(p, MatchedBy::Value) if p.id == 8));
        assert_eq!(name(&c, "100n"), "ambiguous");
    }

    #[test]
    fn ambiguous_parts_list_candidates() {
        let c = fixture::catalog();
        let err = resolve_part(&c, "esp32").unwrap_err().message;
        assert!(err.contains("matches 2 parts") && err.contains("#1 "), "{err}");
    }

    #[test]
    fn locations_resolve_by_path_suffix_and_name() {
        let c = fixture::catalog();
        assert_eq!(resolve_location_id(&c, "Shelf A/Drawer 3", false).unwrap(), 2);
        assert_eq!(resolve_location_id(&c, "shelf b > drawer 3", false).unwrap(), 4);
        assert_eq!(resolve_location_id(&c, "Shelf B › Drawer 3", false).unwrap(), 4);
        assert_eq!(resolve_location_id(&c, "#3", false).unwrap(), 3);
        assert_eq!(resolve_location_id(&c, "I/O boards", false).unwrap(), 5); // name containing "/"
        assert_eq!(resolve_location_id(&c, "none", true).unwrap(), 0);
        assert!(resolve_location_id(&c, "none", false).is_err());
        assert!(resolve_location_id(&c, "Drawer 3", false).unwrap_err().message.contains("matches 2 locations"));
    }

    #[test]
    fn types_resolve_by_path_and_partial_name() {
        let c = fixture::catalog();
        assert_eq!(resolve_type_id(&c, "ESP32/ESP32-S3", false).unwrap(), 3);
        assert_eq!(resolve_type_id(&c, "ESP32", false).unwrap(), 2); // exact beats substrings
        assert_eq!(resolve_type_id(&c, "resist", false).unwrap(), 6);
        assert!(resolve_type_id(&c, "Capacitor", false).unwrap_err().message.contains("No type matches"));
    }
}
