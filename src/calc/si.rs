//! SI prefix parser and formatter for electronics engineering inputs.
//! Supports standard prefixes (`p`, `n`, `u`/`µ`/`μ`, `m`, `k`/`K`, `M`, `G`),
//! optional trailing unit suffixes (`Ω`, `ohm`, `F`, `H`, `V`, `A`, `Hz`, `W`, `mm`, `mil`, `oz`, `C`),
//! and component shorthand (`4k7` -> `4700`, `2u2` -> `2.2e-6`, `4R7` -> `4.7`).

/// Parses an electronics quantity string with optional SI prefix and unit suffix.
pub fn parse_si(input: &str) -> Result<f64, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Empty value".into());
    }

    // Remove spaces and underscores inside numeric expressions (e.g. "10 kΩ" -> "10kΩ").
    let compact: String = trimmed
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != ',')
        .collect();

    if compact.is_empty() {
        return Err("Empty value".into());
    }

    // Try plain float first (handles scientific notation like 1e-6, -2.5E3).
    if let Ok(v) = compact.parse::<f64>()
        && v.is_finite()
    {
        return Ok(v);
    }

    // Strip common trailing unit suffixes (order matters: longest first).
    let stripped = strip_unit_suffix(&compact);

    if let Ok(v) = stripped.parse::<f64>()
        && v.is_finite()
    {
        return Ok(v);
    }

    // Check RKM / shorthand notation like "4k7", "2u2", "4R7", "1M5", "10n5", "47p2".
    if let Some(val) = parse_rkm_shorthand(stripped) {
        return Ok(val);
    }

    // Standard "<number><prefix>" where prefix is the last char.
    let mut chars = stripped.chars();
    let Some(last) = chars.next_back() else {
        return Err(format!("Invalid value: {trimmed}"));
    };
    let num_part = chars.as_str();
    if let Some(mult) = prefix_multiplier(last)
        && let Ok(base) = num_part.parse::<f64>()
        && base.is_finite()
    {
        return Ok(base * mult);
    }

    // Handle trailing 'R' or 'r' as 1x ohm marker (e.g. "10R" -> 10.0).
    if matches!(last, 'R' | 'r')
        && let Ok(base) = num_part.parse::<f64>()
        && base.is_finite()
    {
        return Ok(base);
    }

    Err(format!("Invalid SI number: '{trimmed}'"))
}

fn strip_unit_suffix(s: &str) -> &str {
    // Be careful NOT to strip 'm' (milli) or 'M' (mega) or 'G' or 'k' or 'n' or 'p' or 'u'.
    // Strip multi-char units first, then unambiguous single-char units.
    const MULTI_UNITS: &[&str] = &[
        "ohms", "OHMS", "Ohms", "ohm", "OHM", "Ohm", "Hz", "hz", "HZ", "mil", "MIL", "mm", "MM",
        "cm", "oz", "OZ", "°C", "℃", "sec", "s",
    ];
    for unit in MULTI_UNITS {
        if let Some(rest) = s.strip_suffix(unit)
            && !rest.is_empty()
        {
            // Special guard: don't strip "mm" if it's actually "10m" + something, wait "mm" is always millimeter.
            // Guard: don't strip "s" from nothing; only strip if rest ends with digit or SI prefix.
            if *unit == "s" {
                if rest
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_ascii_digit() || prefix_multiplier(c).is_some())
                {
                    return rest;
                }
            } else {
                return rest;
            }
        }
    }

    // Single-char unambiguous unit suffixes (case-sensitive where needed to avoid SI prefix collision).
    let mut chars = s.chars();
    if let Some(last) = chars.next_back() {
        let rest = chars.as_str();
        if !rest.is_empty()
            && matches!(last, 'Ω' | 'Ω' | 'F' | 'H' | 'V' | 'v' | 'A' | 'a' | 'W' | 'w' | 'C')
        {
            return rest;
        }
    }
    s
}

fn prefix_multiplier(ch: char) -> Option<f64> {
    match ch {
        'f' => Some(1e-15),
        'p' => Some(1e-12),
        'n' => Some(1e-9),
        'u' | 'µ' | 'μ' => Some(1e-6),
        'm' => Some(1e-3),
        'k' | 'K' => Some(1e3),
        'M' => Some(1e6),
        'G' => Some(1e9),
        _ => None,
    }
}

/// Parses RKM shorthand such as `4k7` -> `4700.0`, `4R7` -> `4.7`, `2u2` -> `2.2e-6`, `-1k5` -> `-1500.0`.
fn parse_rkm_shorthand(s: &str) -> Option<f64> {
    let (sign, body) = if let Some(rest) = s.strip_prefix('-') {
        (-1.0, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (1.0, rest)
    } else {
        (1.0, s)
    };

    let mut split_pos = None;
    let mut mult = 1.0;
    for (idx, ch) in body.char_indices() {
        if ch.is_ascii_digit() {
            continue;
        }
        if split_pos.is_some() {
            return None; // More than one non-digit char -> not RKM
        }
        if matches!(ch, 'R' | 'r') {
            mult = 1.0;
            split_pos = Some((idx, ch.len_utf8()));
        } else {
            mult = prefix_multiplier(ch)?;
            split_pos = Some((idx, ch.len_utf8()));
        }
    }

    let (idx, ch_len) = split_pos?;
    let int_part = &body[..idx];
    let frac_part = &body[idx + ch_len..];
    if int_part.is_empty() || frac_part.is_empty() {
        return None;
    }
    if !int_part.chars().all(|c| c.is_ascii_digit())
        || !frac_part.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let combined = format!("{int_part}.{frac_part}");
    let base: f64 = combined.parse().ok()?;
    let val = sign * base * mult;
    val.is_finite().then_some(val)
}

/// Formats a value using engineering SI prefixes and the provided unit string (e.g., `"Ω"`, `"Hz"`, `"F"`).
pub fn format_si(value: f64, unit: &str) -> String {
    if !value.is_finite() {
        return "—".into();
    }
    if value == 0.0 {
        return if unit.is_empty() {
            "0".into()
        } else {
            format!("0 {unit}")
        };
    }

    let sign = if value < 0.0 { "-" } else { "" };
    let abs = value.abs();

    const SCALES: &[(f64, &str)] = &[
        (1e9, "G"),
        (1e6, "M"),
        (1e3, "k"),
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "µ"),
        (1e-9, "n"),
        (1e-12, "p"),
        (1e-15, "f"),
    ];

    for &(factor, prefix) in SCALES {
        if abs >= factor * 0.999_95 {
            let scaled = abs / factor;
            let num = format_compact_sig(scaled);
            return if prefix.is_empty() && unit.is_empty() {
                format!("{sign}{num}")
            } else {
                format!("{sign}{num} {prefix}{unit}")
            };
        }
    }

    if unit.is_empty() {
        format!("{sign}{abs:.3e}")
    } else {
        format!("{sign}{abs:.3e} {unit}")
    }
}

/// Formats a number cleanly to ~3-4 significant figures without ugly trailing zeros.
pub fn format_compact_sig(v: f64) -> String {
    let abs = v.abs();
    let raw = if abs >= 100.0 {
        format!("{v:.1}")
    } else if abs >= 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    };
    trim_trailing_zeros(raw)
}

fn trim_trailing_zeros(mut s: String) -> String {
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

/// Formats a resistance value cleanly for input boxes (e.g., `"4.7k"`, `"330"`, `"100"`).
pub fn format_resistor_input(ohm: f64) -> String {
    if !ohm.is_finite() || ohm <= 0.0 {
        return "0".into();
    }
    if ohm >= 1e6 {
        format!("{}M", trim_trailing_zeros(format!("{:.4}", ohm / 1e6)))
    } else if ohm >= 1e3 {
        format!("{}k", trim_trailing_zeros(format!("{:.4}", ohm / 1e3)))
    } else {
        trim_trailing_zeros(format!("{ohm:.3}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        let diff = (a - b).abs();
        diff <= b.abs() * 1e-9 + 1e-15
    }

    #[test]
    fn parses_all_si_prefixes_and_units() {
        assert!(approx(parse_si("100p").unwrap(), 100e-12));
        assert!(approx(parse_si("100pF").unwrap(), 100e-12));
        assert!(approx(parse_si("10nF").unwrap(), 10e-9));
        assert!(approx(parse_si("4.7uF").unwrap(), 4.7e-6));
        assert!(approx(parse_si("4.7µF").unwrap(), 4.7e-6));
        assert!(approx(parse_si("22μH").unwrap(), 22e-6));
        assert!(approx(parse_si("15mA").unwrap(), 15e-3));
        assert!(approx(parse_si("10k").unwrap(), 10_000.0));
        assert!(approx(parse_si("10 kΩ").unwrap(), 10_000.0));
        assert!(approx(parse_si("2.2Mohm").unwrap(), 2.2e6));
        assert!(approx(parse_si("2.4GHz").unwrap(), 2.4e9));
        assert!(approx(parse_si("1e-6").unwrap(), 1e-6));
        assert!(approx(parse_si("3.3V").unwrap(), 3.3));
        assert!(approx(parse_si("50mm").unwrap(), 50.0));
    }

    #[test]
    fn parses_rkm_shorthand() {
        assert!(approx(parse_si("4k7").unwrap(), 4700.0));
        assert!(approx(parse_si("4R7").unwrap(), 4.7));
        assert!(approx(parse_si("2u2").unwrap(), 2.2e-6));
        assert!(approx(parse_si("1M5").unwrap(), 1.5e6));
        assert!(approx(parse_si("10R").unwrap(), 10.0));
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert!(parse_si("").is_err());
        assert!(parse_si("abc").is_err());
        assert!(parse_si("10kk").is_err());
    }

    #[test]
    fn formats_si_cleanly() {
        assert_eq!(format_si(4700.0, "Ω"), "4.7 kΩ");
        assert_eq!(format_si(100e-9, "F"), "100 nF");
        assert_eq!(format_si(1591.55, "Hz"), "1.592 kHz");
        assert_eq!(format_si(0.025, "W"), "25 mW");
        assert_eq!(format_si(0.0, "V"), "0 V");
    }
}
