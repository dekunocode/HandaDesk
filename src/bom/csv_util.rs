//! Lightweight RFC 4180 CSV parser & writer (UTF-8 BOM safe, auto-delimiter detection).

/// Detects the most likely delimiter (comma, tab, or semicolon) from the first non-empty line.
pub fn detect_delimiter(text: &str) -> char {
    let first_line = text
        .trim_start_matches('\u{feff}')
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    let commas = count_outside_quotes(first_line, ',');
    let tabs = count_outside_quotes(first_line, '\t');
    let semis = count_outside_quotes(first_line, ';');
    if tabs > commas && tabs >= semis && tabs > 0 {
        '\t'
    } else if semis > commas && semis > 0 {
        ';'
    } else {
        ','
    }
}

fn count_outside_quotes(line: &str, target: char) -> usize {
    let mut in_quotes = false;
    let mut count = 0;
    for ch in line.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && ch == target {
            count += 1;
        }
    }
    count
}

/// Parses CSV text into rows of fields, handling UTF-8 BOM, quoted commas/newlines, and escaped `""`.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let clean = text.trim_start_matches('\u{feff}');
    if clean.trim().is_empty() {
        return Vec::new();
    }
    let delim = detect_delimiter(clean);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = clean.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() {
            in_quotes = true;
        } else if ch == delim {
            row.push(field.trim().to_string());
            field.clear();
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(field.trim().to_string());
            field.clear();
            if row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else if ch == '\n' {
            row.push(field.trim().to_string());
            field.clear();
            if row.iter().any(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            field.push(ch);
        }
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        if row.iter().any(|c| !c.is_empty()) {
            rows.push(row);
        }
    }

    rows
}

/// Escapes a single CSV field according to RFC 4180.
pub fn escape_csv_field(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        let escaped = field.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        field.to_string()
    }
}

/// Serializes rows into RFC 4180 CSV with CRLF line endings (Excel / JLCPCB friendly).
pub fn write_csv(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    out.push_str(
        &headers
            .iter()
            .map(|h| escape_csv_field(h))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push_str("\r\n");
    for r in rows {
        out.push_str(
            &r.iter()
                .map(|c| escape_csv_field(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_commas_and_bom() {
        let csv = "\u{feff}\"Reference\",\"Value\",\"Footprint\",\"Qty\"\r\n\"R1, R2\",\"10k\",\"R_0603\",\"2\"\r\n";
        let rows = parse_csv(csv);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], vec!["Reference", "Value", "Footprint", "Qty"]);
        assert_eq!(rows[1], vec!["R1, R2", "10k", "R_0603", "2"]);
    }

    #[test]
    fn handles_semicolon_and_tab_delimiters() {
        let semi = "Ref;Value;Qty\nC1;100nF;4\n";
        let rows = parse_csv(semi);
        assert_eq!(rows[1], vec!["C1", "100nF", "4"]);

        let tsv = "Ref\tValue\tQty\nL1\t10uH\t1\n";
        let rows_tsv = parse_csv(tsv);
        assert_eq!(rows_tsv[1], vec!["L1", "10uH", "1"]);
    }

    #[test]
    fn escapes_commas_and_quotes_on_write() {
        let out = write_csv(&["Comment", "Designator"], &[vec!["10k 1%".into(), "R1, R2".into()]]);
        assert!(out.contains("\"R1, R2\""));
    }
}
