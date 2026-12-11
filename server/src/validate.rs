//! Pure validation helpers, kept free of database access so they can be unit-tested.

pub const MAX_NAME_LEN: usize = 200;
pub const MAX_SHORT_LEN: usize = 500;
pub const MAX_LONG_LEN: usize = 10_000;

/// Trims a name and checks it is non-empty and not too long.
pub fn clean_name(name: &str, what: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("{what} name cannot be empty"));
    }
    if name.chars().count() > MAX_NAME_LEN {
        return Err(format!("{what} name is longer than {MAX_NAME_LEN} characters"));
    }
    Ok(name.to_string())
}

/// Trims a free-text field and checks its length.
pub fn clean_text(text: &str, max: usize, field: &str) -> Result<String, String> {
    let text = text.trim();
    if text.chars().count() > max {
        return Err(format!("{field} is longer than {max} characters"));
    }
    Ok(text.to_string())
}

/// Case-insensitive name comparison used for uniqueness checks.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// True if giving node `id` the parent `new_parent` would create a cycle, i.e. `new_parent` is
/// `id` itself or one of its descendants. `parent_of` returns a node's current parent id
/// (0 for root) or `None` if the node doesn't exist. Stops after `limit` steps so an already
/// corrupt tree can't loop forever (reported as a cycle).
pub fn would_cycle(id: u64, new_parent: u64, limit: usize, parent_of: impl Fn(u64) -> Option<u64>) -> bool {
    let mut current = new_parent;
    for _ in 0..=limit {
        if current == 0 {
            return false;
        }
        if current == id {
            return true;
        }
        match parent_of(current) {
            Some(p) => current = p,
            None => return false,
        }
    }
    true
}

/// Checks a calendar date written as `YYYY-MM-DD` (trimmed). Empty is allowed unless `required`.
pub fn clean_date(date: &str, field: &str, required: bool) -> Result<String, String> {
    let date = date.trim();
    if date.is_empty() {
        return if required { Err(format!("{field} is required")) } else { Ok(String::new()) };
    }
    let bad = || format!("{field} must be a date like 2026-12-31, not \"{date}\"");
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return Err(bad());
    }
    let num = |r: std::ops::Range<usize>| date[r].parse::<u32>().ok().filter(|_| b.iter().all(|c| c.is_ascii_digit() || *c == b'-'));
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else { return Err(bad()) };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(bad()),
    };
    if y < 1900 || d == 0 || d > days {
        return Err(bad());
    }
    Ok(date.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    // 1 -> root, 2 -> 1, 3 -> 2, 4 -> root
    fn tree() -> HashMap<u64, u64> {
        HashMap::from([(1, 0), (2, 1), (3, 2), (4, 0)])
    }

    fn check(id: u64, parent: u64) -> bool {
        let t = tree();
        would_cycle(id, parent, 100, |n| t.get(&n).copied())
    }

    #[test]
    fn root_parent_never_cycles() {
        assert!(!check(1, 0));
    }

    #[test]
    fn self_parent_cycles() {
        assert!(check(2, 2));
    }

    #[test]
    fn descendant_parent_cycles() {
        assert!(check(1, 3));
        assert!(check(1, 2));
    }

    #[test]
    fn unrelated_parent_ok() {
        assert!(!check(3, 4));
        assert!(!check(4, 3));
        assert!(!check(3, 1));
    }

    #[test]
    fn corrupt_tree_is_reported_as_cycle() {
        let t: HashMap<u64, u64> = HashMap::from([(5, 6), (6, 5)]);
        assert!(would_cycle(1, 5, 10, |n| t.get(&n).copied()));
    }

    #[test]
    fn names() {
        assert_eq!(clean_name("  ESP32-S3 ", "Type").unwrap(), "ESP32-S3");
        assert!(clean_name("   ", "Type").is_err());
        assert!(clean_name(&"x".repeat(MAX_NAME_LEN + 1), "Type").is_err());
        assert!(same_name("Esp32", " ESP32 "));
        assert!(clean_text(&"y".repeat(11), 10, "Notes").is_err());
    }

    #[test]
    fn dates() {
        assert_eq!(clean_date(" 2026-12-10 ", "Date", true).unwrap(), "2026-12-10");
        assert_eq!(clean_date("", "Date", false).unwrap(), "");
        assert!(clean_date("", "Date", true).is_err());
        assert!(clean_date("2024-02-29", "Date", true).is_ok());
        assert!(clean_date("2025-02-29", "Date", true).is_err());
        assert!(clean_date("2026-13-01", "Date", true).is_err());
        assert!(clean_date("2026-04-31", "Date", true).is_err());
        assert!(clean_date("2026-1-01", "Date", true).is_err());
        assert!(clean_date("2026/01/01", "Date", true).is_err());
        assert!(clean_date("+026-01-01", "Date", true).is_err());
    }
}
