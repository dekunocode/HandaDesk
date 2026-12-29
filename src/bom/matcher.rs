//! KiCad / Generic BOM CSV parser, inventory matcher, cost aggregator, and
//! JLCPCB PCBA / Akizuki / LCSC CSV exporters.

use crate::bom::csv_util::{parse_csv, write_csv};
use crate::bom::inventory::{InventoryDb, InventoryPart};
use crate::calc::si::parse_si;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BomRow {
    pub designator: String,
    pub value: String,
    pub footprint: String,
    pub qty: u32,
    pub mpn: String,
    pub lcsc_part: String,
    pub akizuki_code: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchStatus {
    /// Matched in inventory and stock covers required quantity.
    InStock,
    /// Matched in inventory, but stock < required quantity.
    Shortage,
    /// Matched in inventory, but neither LCSC nor Akizuki code is registered.
    MissingCode,
    /// Not found in local inventory DB.
    Unregistered,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchedBomRow {
    pub bom: BomRow,
    pub matched_part_id: Option<u64>,
    pub matched_name: Option<String>,
    pub resolved_lcsc: String,
    pub resolved_akizuki: String,
    pub resolved_mpn: String,
    pub required_qty: u32,
    pub stock_qty: u32,
    pub shortage_qty: u32,
    pub unit_price_jpy: Option<f64>,
    pub unit_price_usd: Option<f64>,
    pub total_jpy: Option<f64>,
    pub total_usd: Option<f64>,
    pub shortage_jpy: Option<f64>,
    pub shortage_usd: Option<f64>,
    pub status: MatchStatus,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BomSummary {
    pub unique_lines: usize,
    pub total_components: u32,
    pub in_stock_lines: usize,
    pub shortage_lines: usize,
    pub unregistered_lines: usize,
    pub missing_code_lines: usize,
    pub total_jpy: f64,
    pub total_usd: f64,
    pub shortage_jpy: f64,
    pub shortage_usd: f64,
}

/// Parses a KiCad or generic BOM CSV into `Vec<BomRow>` with automatic header column mapping.
pub fn parse_bom_csv(csv_text: &str) -> Result<Vec<BomRow>, String> {
    let raw = parse_csv(csv_text);
    if raw.len() < 2 {
        return Err("BOM CSV must have a header row and at least one part row".into());
    }
    let headers: Vec<String> = raw[0].iter().map(|h| normalize_header(h)).collect();

    let col_desig = find_col(
        &headers,
        &[
            "designator",
            "reference",
            "references",
            "ref",
            "refs",
            "partref",
            "リファレンス",
        ],
    );
    let col_val = find_col(
        &headers,
        &["value", "comment", "val", "part", "定数", "値", "部品名"],
    );
    let col_fp = find_col(
        &headers,
        &["footprint", "package", "pkg", "case", "フットプリント", "パッケージ"],
    );
    let col_qty = find_col(&headers, &["qty", "quantity", "count", "数量", "個数"]);
    let col_lcsc = find_col(
        &headers,
        &["lcscpart", "lcsc", "lcscno", "jlcpcb", "jlcpcbpart", "lcscpart#"],
    );
    let col_akizuki = find_col(
        &headers,
        &["akizuki", "akizukicode", "通販コード", "秋月", "秋月コード"],
    );
    let col_mpn = find_col(
        &headers,
        &[
            "mpn",
            "manufacturerpart",
            "manufacturerpartnumber",
            "manufacturepartnumber",
            "mfrpart",
            "partnumber",
            "型番",
        ],
    );

    if col_desig.is_none() && col_val.is_none() {
        return Err(
            "Could not detect Designator/Reference or Value/Comment columns in CSV header".into(),
        );
    }

    let mut out = Vec::with_capacity(raw.len() - 1);
    for row in raw.iter().skip(1) {
        let get = |idx: Option<usize>| -> String {
            idx.and_then(|i| row.get(i))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };

        let designator = get(col_desig);
        let value = get(col_val);
        let footprint = get(col_fp);
        if designator.is_empty() && value.is_empty() {
            continue;
        }

        let qty_raw = get(col_qty);
        let qty = qty_raw
            .parse::<u32>()
            .ok()
            .filter(|&q| q > 0)
            .unwrap_or_else(|| infer_qty_from_designator(&designator));

        out.push(BomRow {
            designator,
            value,
            footprint,
            qty,
            mpn: get(col_mpn),
            lcsc_part: get(col_lcsc),
            akizuki_code: get(col_akizuki),
        });
    }

    if out.is_empty() {
        return Err("No valid component rows found in BOM CSV".into());
    }
    Ok(out)
}

fn normalize_header(h: &str) -> String {
    h.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-' | '.' | '/' | '(' | ')'))
        .collect::<String>()
        .to_lowercase()
}

fn find_col(headers: &[String], candidates: &[&str]) -> Option<usize> {
    for &cand in candidates {
        if let Some(pos) = headers.iter().position(|h| h == cand) {
            return Some(pos);
        }
    }
    for &cand in candidates {
        if let Some(pos) = headers.iter().position(|h| h.contains(cand)) {
            return Some(pos);
        }
    }
    None
}

fn infer_qty_from_designator(desig: &str) -> u32 {
    let count = desig
        .split([',', ' ', ';'])
        .filter(|s| !s.trim().is_empty())
        .count();
    (count as u32).max(1)
}

/// Extracts short package name from KiCad footprint (e.g. `Resistor_SMD:R_0603_1608Metric` -> `0603`).
pub fn short_footprint(fp: &str) -> String {
    let after_colon = fp.rsplit(':').next().unwrap_or(fp).trim();
    for pkg in ["0201", "0402", "0603", "0805", "1206", "1210", "2512", "SOT-23", "SOT-223", "SOIC-8", "TSSOP", "QFN"] {
        if after_colon.to_uppercase().contains(pkg) {
            return pkg.to_string();
        }
    }
    after_colon.to_string()
}

fn values_match(a: &str, b: &str) -> bool {
    let a_t = a.trim();
    let b_t = b.trim();
    if a_t.eq_ignore_ascii_case(b_t) {
        return true;
    }
    if let (Ok(va), Ok(vb)) = (parse_si(a_t), parse_si(b_t))
        && va > 0.0
        && vb > 0.0
    {
        return (va - vb).abs() <= va.abs() * 1e-4;
    }
    false
}

fn footprints_compatible(bom_fp: &str, inv_fp: &str) -> bool {
    let b = bom_fp.trim();
    let i = inv_fp.trim();
    if b.is_empty() || i.is_empty() {
        return true;
    }
    let sb = short_footprint(b).to_lowercase();
    let si = short_footprint(i).to_lowercase();
    sb == si || b.to_lowercase().contains(&si) || i.to_lowercase().contains(&sb)
}

fn find_inventory_match<'a>(row: &BomRow, db: &'a InventoryDb) -> Option<&'a InventoryPart> {
    // 1. Exact LCSC Part #
    if !row.lcsc_part.trim().is_empty()
        && let Some(p) = db
            .parts
            .iter()
            .find(|p| !p.lcsc_part.is_empty() && p.lcsc_part.eq_ignore_ascii_case(row.lcsc_part.trim()))
    {
        return Some(p);
    }
    // 2. Exact Akizuki code
    if !row.akizuki_code.trim().is_empty()
        && let Some(p) = db.parts.iter().find(|p| {
            !p.akizuki_code.is_empty()
                && p.akizuki_code.eq_ignore_ascii_case(row.akizuki_code.trim())
        })
    {
        return Some(p);
    }
    // 3. Exact MPN
    if !row.mpn.trim().is_empty()
        && let Some(p) = db
            .parts
            .iter()
            .find(|p| !p.mpn.is_empty() && p.mpn.eq_ignore_ascii_case(row.mpn.trim()))
    {
        return Some(p);
    }
    // 4. Value + Footprint match
    db.parts
        .iter()
        .find(|p| values_match(&row.value, &p.value) && footprints_compatible(&row.footprint, &p.footprint))
}

/// Matches BOM rows against the local inventory DB for `board_qty` boards and aggregates costs.
pub fn match_bom(
    bom_rows: &[BomRow],
    db: &InventoryDb,
    board_qty: u32,
) -> (Vec<MatchedBomRow>, BomSummary) {
    let mult = board_qty.max(1);
    let mut matched = Vec::with_capacity(bom_rows.len());
    let mut summary = BomSummary {
        unique_lines: bom_rows.len(),
        ..Default::default()
    };

    for row in bom_rows {
        let req = row.qty.saturating_mul(mult);
        summary.total_components = summary.total_components.saturating_add(req);

        if let Some(part) = find_inventory_match(row, db) {
            let stock = part.stock_qty;
            let shortage = req.saturating_sub(stock);
            let lcsc = if !row.lcsc_part.is_empty() {
                row.lcsc_part.clone()
            } else {
                part.lcsc_part.clone()
            };
            let akizuki = if !row.akizuki_code.is_empty() {
                row.akizuki_code.clone()
            } else {
                part.akizuki_code.clone()
            };
            let mpn = if !row.mpn.is_empty() {
                row.mpn.clone()
            } else {
                part.mpn.clone()
            };

            let total_jpy = part.unit_price_jpy.map(|u| u * req as f64);
            let total_usd = part.unit_price_usd.map(|u| u * req as f64);
            let shortage_jpy = part.unit_price_jpy.map(|u| u * shortage as f64);
            let shortage_usd = part.unit_price_usd.map(|u| u * shortage as f64);

            if let Some(v) = total_jpy {
                summary.total_jpy += v;
            }
            if let Some(v) = total_usd {
                summary.total_usd += v;
            }
            if let Some(v) = shortage_jpy {
                summary.shortage_jpy += v;
            }
            if let Some(v) = shortage_usd {
                summary.shortage_usd += v;
            }

            let status = if shortage > 0 {
                summary.shortage_lines += 1;
                MatchStatus::Shortage
            } else if lcsc.is_empty() && akizuki.is_empty() {
                summary.missing_code_lines += 1;
                MatchStatus::MissingCode
            } else {
                summary.in_stock_lines += 1;
                MatchStatus::InStock
            };

            matched.push(MatchedBomRow {
                bom: row.clone(),
                matched_part_id: Some(part.id),
                matched_name: Some(part.name.clone()),
                resolved_lcsc: lcsc,
                resolved_akizuki: akizuki,
                resolved_mpn: mpn,
                required_qty: req,
                stock_qty: stock,
                shortage_qty: shortage,
                unit_price_jpy: part.unit_price_jpy,
                unit_price_usd: part.unit_price_usd,
                total_jpy,
                total_usd,
                shortage_jpy,
                shortage_usd,
                status,
            });
        } else {
            summary.unregistered_lines += 1;
            matched.push(MatchedBomRow {
                bom: row.clone(),
                matched_part_id: None,
                matched_name: None,
                resolved_lcsc: row.lcsc_part.clone(),
                resolved_akizuki: row.akizuki_code.clone(),
                resolved_mpn: row.mpn.clone(),
                required_qty: req,
                stock_qty: 0,
                shortage_qty: req,
                unit_price_jpy: None,
                unit_price_usd: None,
                total_jpy: None,
                total_usd: None,
                shortage_jpy: None,
                shortage_usd: None,
                status: MatchStatus::Unregistered,
            });
        }
    }

    (matched, summary)
}

/// Exports JLCPCB PCBA standard BOM CSV (`Comment,Designator,Footprint,LCSC Part #`).
pub fn export_jlcpcb_csv(rows: &[MatchedBomRow]) -> String {
    let data: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            vec![
                r.bom.value.clone(),
                r.bom.designator.clone(),
                short_footprint(&r.bom.footprint),
                r.resolved_lcsc.clone(),
            ]
        })
        .collect();
    write_csv(&["Comment", "Designator", "Footprint", "LCSC Part #"], &data)
}

/// Exports Akizuki Denshi order sheet CSV (only rows with shortage > 0 if `shortage_only`, else all).
pub fn export_akizuki_csv(rows: &[MatchedBomRow], shortage_only: bool) -> String {
    let data: Vec<Vec<String>> = rows
        .iter()
        .filter(|r| !shortage_only || r.shortage_qty > 0)
        .map(|r| {
            let order_qty = if shortage_only {
                r.shortage_qty
            } else {
                r.required_qty
            };
            let unit = r
                .unit_price_jpy
                .map(|v| format!("{v:.0}"))
                .unwrap_or_default();
            let sub = r
                .unit_price_jpy
                .map(|v| format!("{:.0}", v * order_qty as f64))
                .unwrap_or_default();
            vec![
                r.resolved_akizuki.clone(),
                r.bom.value.clone(),
                short_footprint(&r.bom.footprint),
                r.required_qty.to_string(),
                r.stock_qty.to_string(),
                order_qty.to_string(),
                unit,
                sub,
                r.bom.designator.clone(),
            ]
        })
        .collect();
    write_csv(
        &[
            "Akizuki Code",
            "Value",
            "Package",
            "Required",
            "In Stock",
            "Order Qty",
            "Unit Price (JPY)",
            "Subtotal (JPY)",
            "Designator",
        ],
        &data,
    )
}

/// Exports LCSC order CSV.
pub fn export_lcsc_csv(rows: &[MatchedBomRow], shortage_only: bool) -> String {
    let data: Vec<Vec<String>> = rows
        .iter()
        .filter(|r| !shortage_only || r.shortage_qty > 0)
        .map(|r| {
            let order_qty = if shortage_only {
                r.shortage_qty
            } else {
                r.required_qty
            };
            let unit = r
                .unit_price_usd
                .map(|v| format!("{v:.4}"))
                .unwrap_or_default();
            let sub = r
                .unit_price_usd
                .map(|v| format!("{:.4}", v * order_qty as f64))
                .unwrap_or_default();
            vec![
                r.resolved_lcsc.clone(),
                r.resolved_mpn.clone(),
                r.bom.value.clone(),
                short_footprint(&r.bom.footprint),
                order_qty.to_string(),
                unit,
                sub,
            ]
        })
        .collect();
    write_csv(
        &[
            "LCSC Part #",
            "Manufacture Part Number",
            "Value",
            "Footprint",
            "Order Qty",
            "Unit Price (USD)",
            "Subtotal (USD)",
        ],
        &data,
    )
}

/// Builds a vendor search URL for copying to clipboard (compiled out in `--features offline`).
#[cfg(not(feature = "offline"))]
pub fn akizuki_search_url(query: &str) -> String {
    format!(
        "https://akizukidenshi.com/catalog/goods/search.aspx?search=x&keyword={}",
        percent_encode_query(query)
    )
}

/// Builds an LCSC search URL for copying to clipboard (compiled out in `--features offline`).
#[cfg(not(feature = "offline"))]
pub fn lcsc_search_url(query: &str) -> String {
    format!("https://www.lcsc.com/search?q={}", percent_encode_query(query))
}

#[cfg(not(feature = "offline"))]
fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.trim().as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push_str(&format!("%{other:02X}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bom::inventory::starter_inventory;
    use crate::bom::sample::SAMPLE_KICAD_BOM_CSV;

    #[test]
    fn parses_sample_kicad_bom_and_matches_inventory() {
        let rows = parse_bom_csv(SAMPLE_KICAD_BOM_CSV).unwrap();
        assert!(rows.len() >= 8);

        let db = starter_inventory();
        let (matched, summary) = match_bom(&rows, &db, 1);
        assert_eq!(summary.unique_lines, rows.len());
        assert!(summary.in_stock_lines >= 4);
        assert!(summary.shortage_lines >= 1);
        assert!(summary.unregistered_lines >= 1);
        assert!(summary.total_jpy > 0.0);
        assert!(summary.total_usd > 0.0);

        let jlcpcb = export_jlcpcb_csv(&matched);
        assert!(jlcpcb.starts_with("Comment,Designator,Footprint,LCSC Part #"));
        assert!(jlcpcb.contains("C25804"));

        let akizuki = export_akizuki_csv(&matched, false);
        assert!(akizuki.contains("116398"));

        let lcsc = export_lcsc_csv(&matched, true);
        assert!(lcsc.starts_with("LCSC Part #,Manufacture Part Number"));
    }

    #[test]
    fn infers_qty_from_grouped_designators() {
        let csv = "Reference,Value,Footprint\n\"R1, R2, R3\",10kΩ,Resistor_SMD:R_0603_1608Metric\n";
        let rows = parse_bom_csv(csv).unwrap();
        assert_eq!(rows[0].qty, 3);
        let db = starter_inventory();
        let (matched, _) = match_bom(&rows, &db, 2);
        assert_eq!(matched[0].required_qty, 6);
        assert_eq!(matched[0].resolved_lcsc, "C25804");
        assert_eq!(matched[0].status, MatchStatus::InStock);
    }
}
