//! Printing: plain-text tables and key/value blocks, and JSON.

use std::io::{self, Write};

use serde_json::Value;

/// Prints a line to stdout. Exits quietly if stdout was closed (e.g. piped into `head`).
pub fn print(text: &str) {
    let mut out = io::stdout().lock();
    let res = if text.ends_with('\n') { out.write_all(text.as_bytes()) } else { writeln!(out, "{text}") };
    if let Err(e) = res
        && e.kind() == io::ErrorKind::BrokenPipe
    {
        std::process::exit(0);
    }
}

pub fn warn(text: &str) {
    eprintln!("warning: {text}");
}

pub fn print_json(value: &Value) {
    print(&serde_json::to_string_pretty(value).unwrap_or_default());
}

/// Collapses newlines so every table row stays on one line.
pub fn one_line(s: &str) -> String {
    if !s.contains('\n') {
        return s.to_string();
    }
    s.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ")
}

fn width(s: &str) -> usize {
    s.chars().count()
}

/// Cells that start with a number ("3", "-2 !", "1 → 3") right-align their column.
fn is_numeric(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    let digits = s.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && s[digits..].chars().next().is_none_or(char::is_whitespace)
}

/// Aligned columns. A column is right-aligned when every cell in it is numeric.
pub fn table(headers: &[&str], rows: &[Vec<String>], indent: &str) -> String {
    let rows: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| one_line(c)).collect()).collect();
    let numeric: Vec<bool> = (0..headers.len()).map(|i| !rows.is_empty() && rows.iter().all(|r| is_numeric(&r[i]))).collect();
    let widths: Vec<usize> = headers
        .iter()
        .enumerate()
        .map(|(i, h)| rows.iter().map(|r| width(&r[i])).max().unwrap_or(0).max(width(h)))
        .collect();
    let line = |cells: Vec<&str>| -> String {
        let last = cells.len() - 1;
        let parts: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let pad = " ".repeat(widths[i].saturating_sub(width(v)));
                if numeric[i] {
                    format!("{pad}{v}")
                } else if i == last {
                    v.to_string()
                } else {
                    format!("{v}{pad}")
                }
            })
            .collect();
        format!("{indent}{}", parts.join("  ").trim_end())
    };
    let mut out = vec![line(headers.to_vec())];
    out.extend(rows.iter().map(|r| line(r.iter().map(String::as_str).collect())));
    out.join("\n")
}

/// "Key: value" lines, skipping empty values. Multi-line values are indented.
pub fn fields(pairs: &[(&str, String)]) -> String {
    let shown: Vec<_> = pairs.iter().filter(|(_, v)| !v.is_empty()).collect();
    let w = shown.iter().map(|(k, _)| width(k)).max().unwrap_or(0);
    shown
        .iter()
        .map(|(k, v)| {
            let key = format!("{k}:");
            format!("{key:<width$} {}", v.replace('\n', &format!("\n{}", " ".repeat(w + 2))), width = w + 1)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn plural(n: usize, word: &str) -> String {
    plural_with(n, word, &format!("{word}s"))
}

pub fn plural_with(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_columns_right_align() {
        let rows = vec![vec!["a".into(), "3".into()], vec!["bbb".into(), "-12 !".into()]];
        assert_eq!(table(&["NAME", "N"], &rows, ""), "NAME      N\na         3\nbbb   -12 !");
    }

    #[test]
    fn cells_keep_indentation_but_not_newlines() {
        assert_eq!(one_line("  Drawer 3"), "  Drawer 3");
        assert_eq!(one_line("line one\n  line two\n"), "line one / line two");
    }

    #[test]
    fn numeric_detection() {
        assert!(is_numeric("12"));
        assert!(is_numeric("1 → 3"));
        assert!(!is_numeric("2N2222"));
        assert!(!is_numeric(""));
        assert!(!is_numeric("SHORT 1"));
    }
}
