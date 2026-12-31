//! How full the agent's context window is, in words and parts.

use cerbo_core::rpc::UsageReport;
use cerbo_ui::widgets::{Hue, SizePart};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Filling,
    Full,
}

impl Level {
    pub fn class(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Filling => "filling",
            Level::Full => "full",
        }
    }
}

/// `137`, `7.4k`, `74k`, `1.3M`.
pub fn tokens(n: u64) -> String {
    let short = |value: f64, unit: char| {
        let text = format!("{value:.1}");
        format!("{}{unit}", text.strip_suffix(".0").unwrap_or(&text))
    };
    match n {
        0..1000 => n.to_string(),
        1000..10_000 => short(n as f64 / 1e3, 'k'),
        10_000..1_000_000 => format!("{}k", (n as f64 / 1e3).round()),
        _ => short(n as f64 / 1e6, 'M'),
    }
}

/// 0 to 100, when the window's size is known.
pub fn percent(u: &UsageReport) -> Option<u8> {
    let size = u.size.filter(|s| *s > 0)?;
    Some((u.used as f64 / size as f64 * 100.0).round().min(100.0) as u8)
}

pub fn level(u: &UsageReport) -> Level {
    match percent(u) {
        Some(90..) => Level::Full,
        Some(70..) => Level::Filling,
        _ => Level::Ok,
    }
}

pub fn short(u: &UsageReport) -> String {
    percent(u).map_or_else(|| tokens(u.used), |p| format!("{p}%"))
}

/// "74k of 200k tokens".
pub fn long(u: &UsageReport) -> String {
    match u.size.filter(|s| *s > 0) {
        Some(size) => format!("{} of {} tokens", tokens(u.used), tokens(size)),
        None => format!("{} tokens", tokens(u.used)),
    }
}

pub fn cost(micro_usd: u64) -> String {
    format!("${:.2}", micro_usd as f64 / 1e6)
}

/// The same label always has the same colour.
fn hue(label: &str) -> Hue {
    const ALL: [Hue; 6] = [Hue::Blue, Hue::Purple, Hue::Teal, Hue::Green, Hue::Yellow, Hue::Pink];
    match label.trim().to_lowercase().as_str() {
        "system prompt" | "system" => Hue::Blue,
        "tools" | "tool definitions" => Hue::Purple,
        "conversation" | "messages" | "chat" => Hue::Teal,
        "files" => Hue::Green,
        "reasoning" | "thinking" => Hue::Yellow,
        "media" => Hue::Pink,
        _ => {
            let hash = label.chars().fold(0_u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
            ALL[hash as usize % ALL.len()]
        }
    }
}

/// What the window holds, biggest first, then what no part names, then the
/// room that is left.
pub fn parts(u: &UsageReport) -> Vec<SizePart> {
    let mut parts: Vec<_> = u.parts.iter().filter(|p| p.tokens > 0).collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.tokens));
    let part = |id: &str, label: &str, size: u64, hue: Hue| SizePart::new(id, label, size, tokens(size), hue);
    let mut out: Vec<SizePart> = parts.iter().map(|p| part(&p.label, &p.label, p.tokens, hue(&p.label))).collect();
    let named: u64 = parts.iter().map(|p| p.tokens).sum();
    let filled = u.used.max(named);
    if out.is_empty() {
        out.push(part("used", "In Use", filled, Hue::Blue));
    } else {
        out.push(part("other", "Other", filled - named, Hue::Slate));
    }
    out.push(part("free", "Free", u.size.unwrap_or(0).saturating_sub(filled), Hue::Faint));
    out.retain(|p| p.size > 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::rpc::UsagePart;

    fn usage(used: u64, size: Option<u64>, parts: &[(&str, u64)]) -> UsageReport {
        let parts = parts.iter().map(|(l, t)| UsagePart { label: (*l).into(), tokens: *t }).collect();
        UsageReport { used, size, parts, ..Default::default() }
    }

    fn drawn(u: &UsageReport) -> Vec<(String, u64)> {
        parts(u).into_iter().map(|p| (p.id, p.size)).collect()
    }

    #[test]
    fn token_counts_are_short() {
        assert_eq!([137, 1000, 1500, 74_000, 1_250_001].map(tokens), ["137", "1k", "1.5k", "74k", "1.3M"]);
    }

    #[test]
    fn the_pill_shows_the_share_or_the_tokens() {
        let of = |used, size| {
            let u = usage(used, size, &[]);
            (short(&u), level(&u))
        };
        assert_eq!(of(74_000, Some(200_000)), ("37%".into(), Level::Ok));
        assert_eq!(of(150_000, Some(200_000)), ("75%".into(), Level::Filling));
        assert_eq!(of(185_000, Some(200_000)), ("93%".into(), Level::Full));
        assert_eq!(of(300_000, Some(200_000)), ("100%".into(), Level::Full));
        assert_eq!(of(74_000, None), ("74k".into(), Level::Ok));
        assert_eq!(long(&usage(74_000, Some(200_000), &[])), "74k of 200k tokens");
        assert_eq!(cost(137_000), "$0.14");
    }

    #[test]
    fn the_window_is_parts_and_room() {
        let u = usage(74_000, Some(200_000), &[("System prompt", 1_370), ("Tools", 60_000), ("Conversation", 12_630)]);
        let ids = ["Tools", "Conversation", "System prompt", "free"];
        assert_eq!(drawn(&u).into_iter().map(|(id, _)| id).collect::<Vec<_>>(), ids);
        assert_eq!(drawn(&u)[3].1, 126_000);
    }

    #[test]
    fn what_no_part_names_is_other() {
        let of = |used, size, parts: &[(&str, u64)]| drawn(&usage(used, size, parts));
        let expect = |all: &[(&str, u64)]| all.iter().map(|(i, s)| ((*i).into(), *s)).collect::<Vec<(String, u64)>>();
        let tools = [("Tools", 6_000)];
        assert_eq!(of(10_000, Some(20_000), &tools), expect(&[("Tools", 6_000), ("other", 4_000), ("free", 10_000)]));
        assert_eq!(of(4_000, Some(10_000), &[]), expect(&[("used", 4_000), ("free", 6_000)]));
        assert_eq!(of(4_000, None, &[]), expect(&[("used", 4_000)]));
        assert!(of(0, None, &[]).is_empty());
    }

    #[test]
    fn a_part_keeps_its_colour() {
        assert_eq!((hue("Tools"), hue("System prompt")), (Hue::Purple, Hue::Blue));
        assert_eq!(hue("Something else"), hue("Something else"));
    }
}
