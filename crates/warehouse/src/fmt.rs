//! Number and date formats used on printed documents and in CSV files, the
//! way a Spanish reader (and a Spanish Excel) expects them.

use chrono::NaiveDate;

/// "3500" cents as "35,00"; thousands are grouped with a dot when `group`.
pub fn money_plain(cents: i64, group: bool) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    let units = (cents / 100).to_string();
    let units = if group { group_thousands(&units) } else { units };
    format!("{sign}{units},{:02}", cents % 100)
}

/// "1234,50 €" with grouped thousands, for printed documents.
pub fn money(cents: i64) -> String {
    format!("{} €", money_plain(cents, true))
}

/// An integer with grouped thousands: 12345 -> "12.345".
pub fn int(n: i64) -> String {
    let sign = if n < 0 { "-" } else { "" };
    format!("{sign}{}", group_thousands(&n.unsigned_abs().to_string()))
}

fn group_thousands(digits: &str) -> String {
    let mut out = String::new();
    for (index, c) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// A percentage with one decimal and a comma: 37.25 -> "37,3 %".
pub fn percent(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    // Half away from zero, as people round: 37,25 -> 37,3.
    format!("{:.1} %", (value * 10.0).round() / 10.0).replace('.', ",")
}

/// "2026-11-18" (or a timestamp starting with it) as "18/11/2026"; anything
/// else is passed through.
pub fn date(iso: &str) -> String {
    let day = iso.get(..10).unwrap_or(iso);
    NaiveDate::parse_from_str(day, "%Y-%m-%d").map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|_| iso.to_string())
}

/// A name that is valid as a Windows file name: no `<>:"/\|?*`, no control
/// characters, no trailing dot or space, not empty.
pub fn safe_name(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_end_matches(['.', ' ']).to_string();
    if trimmed.is_empty() {
        "documento".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_and_numbers_read_the_spanish_way() {
        assert_eq!(money_plain(3500, false), "35,00");
        assert_eq!(money_plain(-5, false), "-0,05");
        assert_eq!(money_plain(123456789, true), "1.234.567,89");
        assert_eq!(money(199900), "1.999,00 €");
        assert_eq!(int(1234567), "1.234.567");
        assert_eq!(int(-12), "-12");
        assert_eq!(percent(37.25), "37,3 %");
    }

    #[test]
    fn dates_and_file_names() {
        assert_eq!(date("2026-11-18"), "18/11/2026");
        assert_eq!(date("2026-11-18T10:30:00"), "18/11/2026");
        assert_eq!(date("x"), "x");
        assert_eq!(safe_name("Albarán: A/23?"), "Albarán A 23");
        assert_eq!(safe_name("Nota. "), "Nota");
        assert_eq!(safe_name("<>"), "documento");
    }
}
