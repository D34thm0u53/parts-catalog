use crate::catalog::{natural_cmp, Catalog};
use crate::module_bindings::Part;

pub fn terms(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(String::from).collect()
}

fn haystack(c: &Catalog, p: &Part) -> String {
    [&p.name, &p.mpn, &p.description, &p.notes, &c.manufacturer_name(p.manufacturer_id), &c.type_path(p.part_type_id)]
        .map(|s| s.as_str())
        .join("\n")
        .to_lowercase()
}

/// Parts where every term appears somewhere in the name, part number, description, notes,
/// manufacturer or type path. Parts whose name or part number contain more of the terms come first.
pub fn search_parts<'a>(c: &Catalog, query: &str, pool: impl IntoIterator<Item = &'a Part>) -> Vec<&'a Part> {
    let t = terms(query);
    let mut scored: Vec<(&Part, usize)> = pool
        .into_iter()
        .filter_map(|p| {
            if t.is_empty() {
                return Some((p, 0));
            }
            let hay = haystack(c, p);
            if !t.iter().all(|term| hay.contains(term.as_str())) {
                return None;
            }
            let id = format!("{}\n{}", p.name, p.mpn).to_lowercase();
            Some((p, t.iter().filter(|term| id.contains(term.as_str())).count()))
        })
        .collect();
    scored.sort_by(|(a, sa), (b, sb)| sb.cmp(sa).then_with(|| natural_cmp(&a.name, &b.name)));
    scored.into_iter().map(|(p, _)| p).collect()
}

/// Loose matches for "did you mean": parts matching any term of 2+ characters, best first.
pub fn suggest_parts<'a>(c: &'a Catalog, query: &str, limit: usize) -> Vec<&'a Part> {
    let t: Vec<String> = terms(query).into_iter().filter(|t| t.chars().count() >= 2).collect();
    if t.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(&Part, usize)> = c
        .parts
        .iter()
        .map(|p| {
            let hay = haystack(c, p);
            (p, t.iter().filter(|term| hay.contains(term.as_str())).count())
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    scored.sort_by(|(a, sa), (b, sb)| sb.cmp(sa).then_with(|| natural_cmp(&a.name, &b.name)));
    scored.into_iter().take(limit).map(|(p, _)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::fixture;

    fn names(c: &Catalog, q: &str) -> Vec<String> {
        search_parts(c, q, &c.parts).iter().map(|p| p.name.clone()).collect()
    }

    #[test]
    fn every_term_must_match_and_name_hits_rank_first() {
        let c = fixture::catalog();
        assert_eq!(names(&c, "esp32"), ["ESP32-C3 SuperMini", "ESP32-S3-DevKitC-1"]);
        assert_eq!(names(&c, "esp32 s3"), ["ESP32-S3-DevKitC-1"]);
        assert_eq!(names(&c, "passive 10k"), ["10k resistor"]);
        assert_eq!(names(&c, "regulator"), ["7805"]);
    }
}
