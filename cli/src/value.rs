//! Electrical values as hobbyists write them: "10k", "10kΩ", "4k7", "100nF", "0.1µ", "4R7",
//! "1Meg", "3.3V". Normalised so that equal values compare equal however they were written.

/// A parsed value: the number in base units, and the unit if one was written ("ohm", "F", "H",
/// "V", "A", "W", "Hz").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub number: f64,
    pub unit: Option<&'static str>,
}

impl Value {
    /// Same number (to 6 significant digits) and no conflicting units.
    pub fn same(&self, other: &Value) -> bool {
        let (a, b) = (self.number, other.number);
        let close = if a == 0.0 || b == 0.0 { a == b } else { ((a - b) / a.abs().max(b.abs())).abs() < 1e-6 };
        close && (self.unit.is_none() || other.unit.is_none() || self.unit == other.unit)
    }
}

/// Unit suffixes, longest first so "ohms" wins over "s" style partial matches.
const UNITS: &[(&str, &str)] =
    &[("ohms", "ohm"), ("ohm", "ohm"), ("Ω", "ohm"), ("ω", "ohm"), ("hz", "Hz"), ("f", "F"), ("h", "H"), ("v", "V"), ("a", "A"), ("w", "W")];

fn multiplier(c: char) -> Option<f64> {
    Some(match c {
        'p' => 1e-12,
        'n' => 1e-9,
        'u' | 'µ' | 'μ' => 1e-6,
        'm' => 1e-3,
        'r' | 'R' => 1.0,
        'k' | 'K' => 1e3,
        'M' => 1e6,
        'G' => 1e9,
        _ => return None,
    })
}

/// Parses one value token. Returns `None` for anything that isn't clearly a value (part numbers
/// like "2N2222" or "ESP32" don't parse).
pub fn parse(text: &str) -> Option<Value> {
    let s: String = text.trim().chars().filter(|c| !c.is_whitespace()).collect();
    if s.is_empty() || !s.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    // Strip a unit suffix (case-insensitive, except that a lone "m"/"M" is a multiplier).
    let lower = s.to_lowercase();
    let mut body = s.as_str();
    let mut unit = None;
    for (suffix, name) in UNITS {
        if lower.ends_with(suffix) {
            let cut = s.len() - suffix.len();
            if s.is_char_boundary(cut) && cut > 0 {
                body = &s[..cut];
                unit = Some(*name);
                break;
            }
        }
    }
    // "1Meg" / "1meg" = mega (SPICE style), as opposed to "1m" = milli.
    let mega;
    if body.to_lowercase().ends_with("meg") {
        mega = format!("{}M", &body[..body.len() - 3]);
        body = &mega;
    }
    // A trailing "R" means ohms when no other unit was given ("10R", "4R7").
    if unit.is_none() && body.contains(['r', 'R']) {
        unit = Some("ohm");
    }

    let digits_end = body.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(body.len());
    let (num, rest) = body.split_at(digits_end);
    if num.is_empty() || num.matches('.').count() > 1 {
        return None;
    }
    let mut chars = rest.chars();
    let number = match chars.next() {
        None => num.parse::<f64>().ok()?,
        Some(m) => {
            let factor = multiplier(m)?;
            let tail = chars.as_str();
            if tail.is_empty() {
                num.parse::<f64>().ok()? * factor
            } else {
                // Embedded multiplier as decimal point: "4k7" = 4.7k. At most 3 digits after it,
                // and only for a whole-number prefix, so part numbers like "2N2222A" don't parse.
                if num.contains('.') || tail.len() > 3 || !tail.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                format!("{num}.{tail}").parse::<f64>().ok()? * factor
            }
        }
    };
    number.is_finite().then_some(Value { number, unit })
}

/// True if both texts parse as values and are the same value.
#[cfg(test)]
pub fn same(a: &str, b: &str) -> bool {
    matches!((parse(a), parse(b)), (Some(x), Some(y)) if x.same(&y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> f64 {
        parse(s).unwrap_or_else(|| panic!("{s} should parse")).number
    }

    #[test]
    fn spellings_of_the_same_value_are_equal() {
        for s in ["10k", "10K", "10kΩ", "10 kohm", "10kohms", "10000", "10000R", "10.0k"] {
            assert!(same(s, "10k"), "{s}");
        }
        for s in ["100n", "100nF", "0.1u", "0.1uF", "0.1µF", "100 nF"] {
            assert!(same(s, "100nF"), "{s}");
        }
        assert!(same("1Meg", "1M"));
        assert!(same("1M", "1000k"));
    }

    #[test]
    fn embedded_multipliers() {
        assert!((n("4k7") - 4700.0).abs() < 1e-9);
        assert!((n("4R7") - 4.7).abs() < 1e-9);
        assert!((n("2u2") - 2.2e-6).abs() < 1e-15);
        assert!((n("1M5") - 1.5e6).abs() < 1e-6);
    }

    #[test]
    fn milli_vs_mega_and_units() {
        assert!((n("10mH") - 0.01).abs() < 1e-12);
        assert!(!same("1m", "1M"));
        assert!(!same("10V", "10Ω"));
        assert!(same("3.3V", "3.3"));
    }

    #[test]
    fn part_numbers_are_not_values() {
        for s in ["2N2222", "2N2222A", "ESP32", "NE555", "BC547", "AMS1117", "1N4148", "", "k10"] {
            assert!(parse(s).is_none(), "{s}");
        }
    }
}
