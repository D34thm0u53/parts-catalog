use crate::catalog::{natural_cmp, Catalog};
use crate::module_bindings::Part;
use crate::value;

pub fn terms(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(String::from).collect()
}

fn haystack(c: &Catalog, p: &Part) -> String {
    [&p.name, &p.mpn, &p.value, &p.package, &p.description, &p.notes, &c.manufacturer_name(p.manufacturer_id), &c.type_path(p.part_type_id)]
        .map(|s| s.as_str())
        .join("\n")
        .to_lowercase()
}

/// A search term: its text, and its value if it reads as one ("10k", "100nF").
struct Term {
    text: String,
    value: Option<value::Value>,
}

impl Term {
    fn new(text: String) -> Self {
        Self { value: value::parse(&text), text }
    }

    /// The term appears in the haystack, or it is a value equal to the part's value
    /// (so "10k" finds a part whose value is "10000" or "10kΩ").
    fn matches(&self, hay: &str, p: &Part) -> bool {
        hay.contains(self.text.as_str()) || self.value.is_some_and(|v| value::parse(&p.value).is_some_and(|pv| pv.same(&v)))
    }
}

/// Parts where any term appears somewhere in the name, part number, value, package, description,
/// notes, manufacturer or type path (a value term also matches an equal value written differently).
/// Parts whose name or part number contain more of the terms come first.
pub fn search_parts<'a>(c: &Catalog, query: &str, pool: impl IntoIterator<Item = &'a Part>) -> Vec<&'a Part> {
    let t: Vec<Term> = terms(query).into_iter().map(Term::new).collect();
    let mut scored: Vec<(&Part, usize)> = pool
        .into_iter()
        .filter_map(|p| {
            if t.is_empty() {
                return Some((p, 0));
            }
            let hay = haystack(c, p);
            // OR search: any one matching term is enough to be a hit.
            if !t.iter().any(|term| term.matches(&hay, p)) {
                return None;
            }
            // Ranking is unchanged: parts whose name or part number hold more of the terms come first.
            let id = format!("{}\n{}", p.name, p.mpn).to_lowercase();
            Some((p, t.iter().filter(|term| id.contains(term.text.as_str())).count()))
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
    fn any_term_matches_and_name_hits_rank_first() {
        let c = fixture::catalog();
        assert_eq!(names(&c, "esp32"), ["ESP32-C3 SuperMini", "ESP32-S3-DevKitC-1"]);
        // OR: "esp32" still matches the C3 board, so both come back, the board holding more of
        // the terms in its name first.
        assert_eq!(names(&c, "esp32 s3"), ["ESP32-S3-DevKitC-1", "ESP32-C3 SuperMini"]);
        // A term matching only outside the name still finds its part.
        assert!(names(&c, "passive 10k").contains(&"10k resistor".to_string()));
        assert!(names(&c, "regulator").contains(&"7805".to_string()));
    }

    #[test]
    fn value_terms_match_equal_values() {
        let c = fixture::catalog();
        assert_eq!(names(&c, "4.7kΩ"), ["Resistor 4k7 THT"]);
        assert!(names(&c, "4700 tht").contains(&"Resistor 4k7 THT".to_string()));
        assert_eq!(names(&c, "0.1uF"), ["Cap 100n 0805", "Ceramic cap"]);
        // Both caps match the value, but only one has "0805" in its name, so it ranks first.
        let hits = names(&c, "0.1uF 0805");
        assert!(hits.contains(&"Cap 100n 0805".to_string()));
        assert_eq!(hits.first().map(String::as_str), Some("Cap 100n 0805"));
    }
}
