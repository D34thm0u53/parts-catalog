//! Requirement lists ("what a project needs"), used by `check` and `usage add/set`.
//!
//! Text, one requirement per line:
//!   3 ESP32-S3-DevKitC-1      quantity first
//!   10x 2N2222                "x" suffix is allowed
//!   #12                       a part id; quantity defaults to 1
//!   2 AMS1117 -- 3.3V rail    text after " -- " becomes usage notes
//!   # comment                 a line starting with "# " is ignored (so is a blank line)
//! Or JSON: [{"part": "ESP32-S3" | 12, "quantity": 3, "notes": "..."}, ...] ("qty" also accepted).

use std::io::Read;

use serde_json::Value;

use crate::error::{CliError, Result};
use crate::fail;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// 1-based line (text) or item (JSON) number, for error messages.
    pub line: usize,
    pub reference: String,
    pub quantity: u32,
    pub notes: Option<String>,
}

fn check_qty(q: u64, place: &str) -> Result<u32> {
    if q == 0 || q > u32::MAX as u64 {
        fail!("{place}: quantity must be a whole number of at least 1");
    }
    Ok(q as u32)
}

/// Splits "<qty>[x] <part>" into its parts. The quantity must be followed by whitespace (or by
/// "x" and whitespace), so names like "2N2222" or a lone "555" are part references.
fn split_quantity(body: &str) -> Option<(&str, &str)> {
    let digits = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let after = &body[digits..];
    let trimmed = after.trim_start();
    let after_x = trimmed.strip_prefix(['x', 'X', '×']).filter(|r| r.starts_with(char::is_whitespace));
    let rest = match after_x {
        Some(r) => r.trim_start(),
        None if trimmed.len() < after.len() => trimmed,
        None => return None,
    };
    (!rest.is_empty()).then(|| (&body[..digits], rest))
}

pub fn parse_line(text: &str, line: usize) -> Result<Option<Requirement>> {
    let mut body = text.trim();
    if body.is_empty() || body == "#" || body.starts_with("# ") {
        return Ok(None);
    }
    let mut notes = None;
    if let Some(i) = body.find(" -- ") {
        let n = body[i + 4..].trim();
        notes = (!n.is_empty()).then(|| n.to_string());
        body = body[..i].trim();
    }
    let (quantity, reference) = match split_quantity(body) {
        Some((q, r)) => (check_qty(q.parse().unwrap_or(0), &format!("Line {line}"))?, r.trim()),
        None => (1, body),
    };
    if reference.is_empty() {
        fail!("Line {line}: missing part");
    }
    Ok(Some(Requirement { line, reference: reference.to_string(), quantity, notes }))
}

pub fn parse(text: &str) -> Result<Vec<Requirement>> {
    if text.trim_start().starts_with('[') {
        return parse_json(text);
    }
    let mut out = Vec::new();
    for (i, l) in text.lines().enumerate() {
        out.extend(parse_line(l, i + 1)?);
    }
    Ok(out)
}

fn parse_json(text: &str) -> Result<Vec<Requirement>> {
    let data: Value = serde_json::from_str(text).map_err(|e| CliError::new(format!("Requirements are not valid JSON: {e}")))?;
    let Value::Array(items) = data else { fail!("JSON requirements must be an array") };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let place = format!("Item {}", i + 1);
            let Value::Object(o) = item else { fail!("{place}: expected an object like {{\"part\": \"...\", \"quantity\": 1}}") };
            let part = o.get("part").or_else(|| o.get("part_id")).or_else(|| o.get("id"));
            let reference = match part {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) if n.as_u64().is_some() => format!("#{n}"),
                _ => fail!("{place}: \"part\" must be a name, part number or id"),
            };
            let quantity = match o.get("quantity").or_else(|| o.get("qty")) {
                None | Some(Value::Null) => 1,
                Some(Value::Number(n)) => check_qty(n.as_u64().unwrap_or(0), &place)?,
                Some(Value::String(s)) => check_qty(s.trim().parse().unwrap_or(0), &place)?,
                Some(_) => fail!("{place}: quantity must be a number"),
            };
            let notes = match o.get("notes") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(v) => Some(v.to_string()),
            };
            Ok(Requirement { line: i + 1, reference, quantity, notes })
        })
        .collect()
}

/// Reads a requirements file, or stdin for "-".
pub fn read_file(path: &str) -> Result<Vec<Requirement>> {
    let text = if path == "-" {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).map_err(|e| CliError::new(format!("Cannot read stdin: {e}")))?;
        s
    } else {
        std::fs::read_to_string(path).map_err(|e| CliError::new(format!("Cannot read {path}: {e}")))?
    };
    parse(&text)
}

/// Requirements from arguments ("3 ESP32-S3", ...) plus an optional file.
pub fn collect(args: &[String], file: Option<&str>) -> Result<Vec<Requirement>> {
    let mut all = Vec::new();
    for (i, a) in args.iter().enumerate() {
        all.extend(parse_line(a, i + 1)?);
    }
    if let Some(f) = file {
        all.extend(read_file(f)?);
    }
    if all.is_empty() {
        fail!("No requirements given. Pass lines like \"3 ESP32-S3\" or --file <path|->");
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(s: &str) -> Option<(u32, String, Option<String>)> {
        parse_line(s, 1).unwrap().map(|r| (r.quantity, r.reference, r.notes))
    }

    #[test]
    fn quantity_forms() {
        assert_eq!(line("3 ESP32-S3"), Some((3, "ESP32-S3".into(), None)));
        assert_eq!(line("10x 2N2222"), Some((10, "2N2222".into(), None)));
        assert_eq!(line("10 x 2N2222"), Some((10, "2N2222".into(), None)));
        assert_eq!(line("3 xbox"), Some((3, "xbox".into(), None)));
        assert_eq!(line("2N2222"), Some((1, "2N2222".into(), None)));
        assert_eq!(line("555"), Some((1, "555".into(), None)));
        assert_eq!(line("3x"), Some((1, "3x".into(), None)));
        assert_eq!(line("1 555 timer"), Some((1, "555 timer".into(), None)));
    }

    #[test]
    fn notes_and_comments() {
        assert_eq!(line("2 AMS1117 -- 3.3V rail"), Some((2, "AMS1117".into(), Some("3.3V rail".into()))));
        assert_eq!(line("#12"), Some((1, "#12".into(), None)));
        assert_eq!(line("# a comment"), None);
        assert_eq!(line("   "), None);
        assert!(parse_line("0 ESP32", 1).is_err());
    }

    #[test]
    fn text_and_json_files() {
        let text = parse("# BOM\n1 ESP32-S3\n\n4 10k\n").unwrap();
        assert_eq!(text.iter().map(|r| (r.line, r.quantity, r.reference.as_str())).collect::<Vec<_>>(), [(2, 1, "ESP32-S3"), (4, 4, "10k")]);
        let json = parse(r#"[{"part": "ESP32-S3", "quantity": 2, "notes": "main"}, {"part": 12, "qty": 3}, {"part": "x"}]"#).unwrap();
        assert_eq!(
            json.iter().map(|r| (r.reference.as_str(), r.quantity, r.notes.as_deref())).collect::<Vec<_>>(),
            [("ESP32-S3", 2, Some("main")), ("#12", 3, None), ("x", 1, None)]
        );
        assert!(parse(r#"[{"quantity": 2}]"#).is_err());
    }
}
