//! How a table is sorted by a column.

use std::cmp::Ordering;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const CURRENCY: [char; 6] = ['$', '€', '£', '¥', '₽', '₴'];

/// The number a cell shows. A sign, a currency sign or a percent are fine, so
/// are digit groups (`1 234`, `1'234`, `1,234`) and a decimal comma.
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    let (negative, rest) = match text.strip_prefix(['-', '−']) {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let rest = rest.strip_prefix(CURRENCY).unwrap_or(rest).trim_start();
    let rest = rest.strip_suffix(CURRENCY).or(rest.strip_suffix('%')).unwrap_or(rest).trim_end();
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut digits: String = rest.chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    match (digits.rfind(','), digits.rfind('.')) {
        // The later separator is the decimal one.
        (Some(comma), Some(dot)) if comma > dot => digits = digits.replace('.', "").replacen(',', ".", 1),
        (Some(_), Some(_)) => digits = digits.replace(',', ""),
        (Some(_), None) => {
            let mut groups = digits.split(',');
            let first = groups.next().unwrap_or("").len();
            // `1,234,567` groups thousands; `1,5` has a decimal comma.
            let grouped = (1..=3).contains(&first) && groups.all(|g| g.len() == 3);
            digits = if grouped { digits.replace(',', "") } else { digits.replacen(',', ".", 1) };
        }
        _ => {}
    }
    let (whole, part) = digits.split_once('.').unwrap_or((&digits, "0"));
    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(whole) || !all_digits(part) {
        return None;
    }
    let n: f64 = digits.parse().ok()?;
    Some(if negative { -n } else { n })
}

/// Ascending: numbers by value, text in natural order (`a2` before `a10`)
/// without case or accents, empty cells last.
pub fn compare(a: &str, b: &str) -> Ordering {
    if let (Some(a), Some(b)) = (number(a), number(b)) {
        return a.total_cmp(&b);
    }
    let (a, b) = (a.trim(), b.trim());
    a.is_empty().cmp(&b.is_empty()).then_with(|| natural(&fold(a), &fold(b)))
}

fn fold(text: &str) -> Vec<char> {
    text.nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

fn natural(mut a: &[char], mut b: &[char]) -> Ordering {
    let digits = |s: &[char]| s.iter().take_while(|c| c.is_ascii_digit()).count();
    loop {
        let (n, m) = (digits(a), digits(b));
        let order = if n > 0 && m > 0 {
            let value = |s: &[char]| s.iter().copied().skip_while(|c| *c == '0').collect::<Vec<_>>();
            let (x, y) = (value(&a[..n]), value(&b[..m]));
            (a, b) = (&a[n..], &b[m..]);
            x.len().cmp(&y.len()).then(x.cmp(&y))
        } else {
            match (a.first(), b.first()) {
                (None, None) => return Ordering::Equal,
                (x, y) if x != y => return x.cmp(&y),
                _ => {}
            }
            (a, b) = (&a[1..], &b[1..]);
            Ordering::Equal
        };
        if order.is_ne() {
            return order;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_people_write_them() {
        for (text, n) in [
            ("137", 137.0),
            ("-137", -137.0),
            ("−137", -137.0),
            ("+137", 137.0),
            ("1.5", 1.5),
            ("1,5", 1.5),
            ("1,234", 1234.0),
            ("1,234,567", 1234567.0),
            ("1 234,50", 1234.5),
            ("1\u{202f}234", 1234.0),
            ("1'234", 1234.0),
            ("1.234,50", 1234.5),
            ("1,234.50", 1234.5),
            ("$137", 137.0),
            ("137 €", 137.0),
            ("13.7%", 13.7),
        ] {
            assert_eq!(number(text), Some(n), "{text}");
        }
        for text in ["", "abc", "v1.2", "137 apples", "2026-12-17", "1.2.3", "$", "137."] {
            assert_eq!(number(text), None, "{text}");
        }
    }

    fn sorted<const N: usize>(mut cells: [&str; N]) -> [&str; N] {
        cells.sort_by(|a, b| compare(a, b));
        cells
    }

    #[test]
    fn order_of_cells() {
        assert_eq!(sorted(["137", "9", "-1", "1,5"]), ["-1", "1,5", "9", "137"]);
        assert_eq!(sorted(["item10", "Item2", "item1"]), ["item1", "Item2", "item10"]);
        assert_eq!(sorted(["b", "", "a"]), ["a", "b", ""]);
        assert_eq!(sorted(["Zug", "über", "Ufer"]), ["über", "Ufer", "Zug"]);
    }
}
