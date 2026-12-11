//! Requirement lists ("what a project needs"), used by `check` and `usage add/set`.
//!
//! Text, one requirement per line:
//!   3 ESP32-S3-DevKitC-1      quantity first
//!   10x 2N2222                "x" suffix is allowed
//!   #12                       a part id; quantity defaults to 1
//!   2 AMS1117 -- 3.3V rail    text after " -- " becomes usage notes
//!   # comment                 a line starting with "# " is ignored (so is a blank line)
//! Or JSON: [{"part": "ESP32-S3" | 12, "quantity": 3, "notes": "..."}, ...] ("qty" also accepted).
//! Or a BOM CSV exported from KiCad, EasyEDA or JLCPCB (see `parse_csv_bom`).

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
    /// Other references to try, in order, if `reference` matches nothing (e.g. from a BOM row:
    /// part number first, then value + package, then value alone).
    pub fallbacks: Vec<String>,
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
    Ok(Some(Requirement { line, reference: reference.to_string(), quantity, notes, fallbacks: Vec::new() }))
}

pub fn parse(text: &str) -> Result<Vec<Requirement>> {
    if text.trim_start().starts_with('[') {
        return parse_json(text);
    }
    if let Some(bom) = parse_csv_bom(text) {
        return bom;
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
            Ok(Requirement { line: i + 1, reference, quantity, notes, fallbacks: Vec::new() })
        })
        .collect()
}

/// BOM columns we understand, by canonical name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BomCol {
    Qty,
    Refs,
    Value,
    Mpn,
    Footprint,
    Dnp,
}

fn bom_column(header: &str) -> Option<BomCol> {
    let h: String = header.trim().trim_matches('"').to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    Some(match h.as_str() {
        "qty" | "quantity" | "count" => BomCol::Qty,
        "reference" | "references" | "designator" | "designators" | "ref" | "refs" => BomCol::Refs,
        "value" | "comment" | "name" | "val" => BomCol::Value,
        "mpn" | "manufacturerpart" | "manufacturerpartnumber" | "mfrpart" | "mfrpartnumber" | "mfrno" | "partnumber" | "lcscpart" | "lcscpartnumber"
        | "lcsc" | "supplierpart" => BomCol::Mpn,
        "footprint" | "package" => BomCol::Footprint,
        "dnp" | "donotpopulate" | "exclude" => BomCol::Dnp,
        _ => return None,
    })
}

/// A short package name from an EDA footprint: "Resistor_SMD:R_0805_2012Metric" → "0805",
/// "Package_TO_SOT_SMD:SOT-23" → "SOT-23", "Package_DIP:DIP-8_W7.62mm" → "DIP-8",
/// "Resistor_THT:R_Axial_DIN0207..." → "THT". Plain names like "0603" or "SOT-23" stay as they are.
pub fn package_from_footprint(footprint: &str) -> String {
    let f = footprint.trim();
    const SIZES: &[&str] = &["01005", "0201", "0402", "0603", "0805", "1206", "1210", "1812", "2010", "2512"];
    let tokens: Vec<&str> = f.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    if let Some(size) = SIZES.iter().find(|s| tokens.contains(s)) {
        return size.to_string();
    }
    let (lib, name) = f.split_once(':').unwrap_or(("", f));
    if lib.to_uppercase().contains("THT") && !name.to_uppercase().starts_with("DIP") {
        return "THT".into();
    }
    // Package names lead the footprint name: "SOT-23", "SOIC-8_3.9x4.9mm..." → "SOIC-8".
    name.split('_').next().unwrap_or(name).trim().to_string()
}

/// Parses a BOM CSV (KiCad, EasyEDA, JLCPCB...) if `text` looks like one: a header row with a
/// value or part-number column. One requirement per row, DNP rows skipped. The reference is the
/// part number if there is one, else "value package"; the fallbacks try value + package and then
/// the value alone. The designators become the notes. Returns None if it isn't a BOM CSV.
fn parse_csv_bom(text: &str) -> Option<Result<Vec<Requirement>>> {
    let text = text.trim_start_matches('\u{feff}');
    let header = text.lines().find(|l| !l.trim().is_empty())?;
    let delim = b",;\t".iter().copied().max_by_key(|d| header.bytes().filter(|b| b == d).count())?;
    if !header.as_bytes().contains(&delim) {
        return None;
    }
    let mut r = csv::ReaderBuilder::new().delimiter(delim).flexible(true).from_reader(text.trim_start().as_bytes());
    let cols: Vec<Option<BomCol>> = r.headers().ok()?.iter().map(bom_column).collect();
    let has = |c: BomCol| cols.contains(&Some(c));
    if !(has(BomCol::Value) || has(BomCol::Mpn)) || !(has(BomCol::Qty) || has(BomCol::Refs)) {
        return None;
    }
    let mut out = Vec::new();
    for (i, rec) in r.records().enumerate() {
        let line = i + 2;
        let rec = match rec {
            Ok(rec) => rec,
            Err(e) => return Some(Err(CliError::new(format!("BOM line {line}: {e}")))),
        };
        let get = |c: BomCol| -> String {
            cols.iter().zip(rec.iter()).filter(|(h, _)| **h == Some(c)).map(|(_, v)| v.trim()).find(|v| !v.is_empty()).unwrap_or("").to_string()
        };
        let dnp = get(BomCol::Dnp).to_lowercase();
        if !dnp.is_empty() && !matches!(dnp.as_str(), "0" | "no" | "false" | "n") {
            continue;
        }
        let (value, mpn, refs) = (get(BomCol::Value), get(BomCol::Mpn), get(BomCol::Refs));
        if value.is_empty() && mpn.is_empty() {
            continue;
        }
        let quantity = match get(BomCol::Qty) {
            q if !q.is_empty() => match q.parse::<u64>() {
                Ok(n) => match check_qty(n, &format!("BOM line {line}")) {
                    Ok(n) => n,
                    Err(e) => return Some(Err(e)),
                },
                Err(_) => return Some(Err(CliError::new(format!("BOM line {line}: quantity \"{q}\" is not a whole number")))),
            },
            _ => refs.split([',', ' ', ';']).filter(|s| !s.trim().is_empty()).count().max(1) as u32,
        };
        let package = package_from_footprint(&get(BomCol::Footprint));
        let value_pkg = if package.is_empty() || value.is_empty() { value.clone() } else { format!("{value} {package}") };
        let mut candidates: Vec<String> = [mpn, value_pkg, value].into_iter().filter(|s| !s.is_empty()).collect();
        candidates.dedup();
        let reference = candidates.remove(0);
        let notes = (!refs.is_empty()).then(|| refs.split([',', ' ', ';']).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "));
        out.push(Requirement { line, reference, quantity, notes, fallbacks: candidates });
    }
    Some(Ok(out))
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

    #[test]
    fn kicad_and_jlc_boms() {
        let kicad = "\"Reference\",\"Value\",\"Datasheet\",\"Footprint\",\"Qty\",\"DNP\"\n\
            \"R1,R2,R5\",\"10k\",\"~\",\"Resistor_SMD:R_0805_2012Metric\",\"3\",\"\"\n\
            \"U1\",\"AMS1117-3.3\",\"\",\"Package_TO_SOT_SMD:SOT-223-3_TabPin2\",\"1\",\"\"\n\
            \"C9\",\"100n\",\"\",\"Capacitor_SMD:C_0603_1608Metric\",\"1\",\"DNP\"\n";
        let r = parse(kicad).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].quantity, r[0].reference.as_str(), r[0].notes.as_deref()), (3, "10k 0805", Some("R1 R2 R5")));
        assert_eq!(r[0].fallbacks, ["10k"]);
        assert_eq!(r[1].reference, "AMS1117-3.3 SOT-223-3");

        let jlc = "Comment;Designator;Footprint;LCSC Part #\n100nF;C1 C2;0603;C14663\n";
        let r = parse(jlc).unwrap();
        assert_eq!((r[0].quantity, r[0].reference.as_str()), (2, "C14663"));
        assert_eq!(r[0].fallbacks, ["100nF 0603", "100nF"]);

        // Plain text lines with commas are not a BOM.
        assert_eq!(parse("2 AMS1117 -- 3.3V, rail\n").unwrap()[0].reference, "AMS1117");
    }

    #[test]
    fn footprints_to_packages() {
        assert_eq!(package_from_footprint("Package_DIP:DIP-8_W7.62mm"), "DIP-8");
        assert_eq!(package_from_footprint("Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal"), "THT");
        assert_eq!(package_from_footprint("SOT-23"), "SOT-23");
        assert_eq!(package_from_footprint(""), "");
    }
}
