//! What the context pill and its summary say about a [`UsageReport`].

use cerbo_core::rpc::UsageReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Fine,
    Filling,
    Full,
}

/// 137 is "137", 74000 "74k" and 1250000 "1.3M".
pub fn tokens(count: u64) -> String {
    let short = |count: f64, unit: &str| {
        let number = format!("{count:.1}");
        format!("{}{unit}", number.strip_suffix(".0").unwrap_or(&number))
    };
    match count {
        0..1000 => count.to_string(),
        1000..10_000 => short(count as f64 / 1e3, "k"),
        10_000..1_000_000 => format!("{:.0}k", (count as f64 / 1e3).round()),
        _ => short((count as f64 / 1e5).round() / 10.0, "M"),
    }
}

/// How full the window is, 0 to 100, when its size is known.
pub fn percent(u: &UsageReport) -> Option<u32> {
    let size = u.size.filter(|size| *size > 0)?;
    Some(((u.used as f64 / size as f64) * 100.0).round().min(100.0) as u32)
}

pub fn level(u: &UsageReport) -> Level {
    match percent(u).unwrap_or_default() {
        0..70 => Level::Fine,
        70..90 => Level::Filling,
        _ => Level::Full,
    }
}

/// "74k of 200k tokens"
pub fn in_use(u: &UsageReport, without_size: &str) -> String {
    match u.size.filter(|size| *size > 0) {
        Some(size) => format!("{} of {} tokens", tokens(u.used), tokens(size)),
        None => format!("{} {without_size}", tokens(u.used)),
    }
}

/// A colour of a part, or what the rest of the bar means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Indigo,
    Violet,
    Sky,
    Emerald,
    Amber,
    Pink,
    Used,
    Other,
    Free,
}

/// The same label always has the same colour.
pub fn tone(label: &str) -> Tone {
    const REST: [Tone; 6] = [
        Tone::Indigo,
        Tone::Violet,
        Tone::Sky,
        Tone::Emerald,
        Tone::Amber,
        Tone::Pink,
    ];
    match label.trim().to_lowercase().as_str() {
        "system prompt" | "system" => Tone::Indigo,
        "tools" | "tool definitions" => Tone::Violet,
        "conversation" | "messages" | "chat" => Tone::Sky,
        "files" => Tone::Emerald,
        "reasoning" | "thinking" => Tone::Amber,
        "media" => Tone::Pink,
        _ => {
            let hash = label.chars().fold(0_u32, |hash, c| {
                hash.wrapping_mul(31).wrapping_add(c.into())
            });
            REST[hash as usize % REST.len()]
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub label: String,
    pub tokens: u64,
    /// Percent of the whole.
    pub share: f32,
    pub tone: Tone,
}

fn part(label: &str, tokens: u64, of: u64, tone: Tone) -> Part {
    Part {
        label: label.to_owned(),
        tokens,
        share: tokens as f32 * 100.0 / of.max(1) as f32,
        tone,
    }
}

/// What the agent says fills the window, the biggest first, with its share of
/// all parts.
pub fn parts(u: &UsageReport) -> Vec<Part> {
    let all = u.parts.iter().map(|p| p.tokens).sum();
    let parts = u.parts.iter();
    let mut parts: Vec<_> = parts
        .map(|p| part(&p.label, p.tokens, all, tone(&p.label)))
        .collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.tokens));
    parts
}

/// The bar across the window: the parts, what they miss of the use as "Other",
/// and the free room.
pub fn bar(u: &UsageReport) -> Vec<Part> {
    let known: u64 = u.parts.iter().map(|p| p.tokens).sum();
    let filled = u.used.max(known);
    let whole = u.size.unwrap_or_default().max(filled);
    let mut bar: Vec<_> = parts(u)
        .into_iter()
        .map(|p| part(&p.label, p.tokens, whole, p.tone))
        .collect();
    if bar.is_empty() {
        bar.push(part("In use", filled, whole, Tone::Used));
    } else {
        bar.push(part("Other", filled - known, whole, Tone::Other));
    }
    bar.push(part("Free", whole - filled, whole, Tone::Free));
    bar.retain(|p| p.tokens > 0);
    bar
}

#[cfg(test)]
mod tests {
    use cerbo_core::rpc::UsagePart;

    use super::*;

    fn report(used: u64, size: u64, parts: &[(&str, u64)]) -> UsageReport {
        let parts = parts.iter().map(|(label, tokens)| UsagePart {
            label: (*label).into(),
            tokens: *tokens,
        });
        UsageReport {
            used,
            size: (size > 0).then_some(size),
            parts: parts.collect(),
            ..UsageReport::default()
        }
    }

    fn tones(parts: &[Part]) -> Vec<(&str, Tone)> {
        parts.iter().map(|p| (p.label.as_str(), p.tone)).collect()
    }

    #[test]
    fn counts_are_short() {
        let counts = [137, 1000, 1500, 9999, 74_000, 1_250_000, 2_000_000];
        let short = ["137", "1k", "1.5k", "10k", "74k", "1.3M", "2M"];
        assert_eq!(counts.map(tokens), short);
    }

    #[test]
    fn the_pill_knows_how_full_the_window_is() {
        let full = |used| {
            let u = report(used, 200_000, &[]);
            (percent(&u), level(&u))
        };
        assert_eq!(full(74_000), (Some(37), Level::Fine));
        assert_eq!(full(139_000), (Some(70), Level::Filling));
        assert_eq!(full(150_000), (Some(75), Level::Filling));
        assert_eq!(full(185_000), (Some(93), Level::Full));
        assert_eq!(full(300_000), (Some(100), Level::Full));
        let unknown = report(74_000, 0, &[]);
        assert_eq!((percent(&unknown), level(&unknown)), (None, Level::Fine));
        assert_eq!(in_use(&unknown, "tokens"), "74k tokens");
        let known = report(74_000, 200_000, &[]);
        assert_eq!(in_use(&known, "tokens"), "74k of 200k tokens");
    }

    #[test]
    fn parts_are_sorted_with_their_share() {
        let u = report(
            3000,
            131_072,
            &[
                ("System prompt", 700),
                ("Tools", 1900),
                ("Conversation", 400),
            ],
        );
        let shares: Vec<_> = parts(&u)
            .iter()
            .map(|p| (p.label.clone(), p.share.round() as u32))
            .collect();
        let expected = [("Tools", 63), ("System prompt", 23), ("Conversation", 13)];
        assert_eq!(shares, expected.map(|(label, share)| (label.into(), share)));
        assert!(parts(&report(1, 0, &[])).is_empty());
        assert_eq!(tone("Something else"), tone("Something else"));
    }

    #[test]
    fn the_bar_shows_the_parts_and_the_free_room() {
        let u = report(
            74_000,
            200_000,
            &[
                ("System prompt", 1370),
                ("Tools", 60_000),
                ("Conversation", 12_630),
            ],
        );
        let segments = bar(&u);
        let expected = [
            ("Tools", Tone::Violet),
            ("Conversation", Tone::Sky),
            ("System prompt", Tone::Indigo),
            ("Free", Tone::Free),
        ];
        assert_eq!(tones(&segments), expected);
        assert_eq!(segments[3].tokens, 126_000);
        let sum: f32 = segments.iter().map(|p| p.share).sum();
        assert!((sum - 100.0).abs() < 0.1);
    }

    #[test]
    fn the_bar_shows_what_the_parts_miss() {
        let other = bar(&report(10_000, 20_000, &[("Tools", 6000)]));
        let expected = [
            ("Tools", Tone::Violet),
            ("Other", Tone::Other),
            ("Free", Tone::Free),
        ];
        assert_eq!(tones(&other), expected);
        let plain = bar(&report(4000, 10_000, &[]));
        let expected = [("In use", Tone::Used), ("Free", Tone::Free)];
        assert_eq!(tones(&plain), expected);
        assert_eq!(tones(&bar(&report(4000, 0, &[]))), expected[..1]);
        assert!(bar(&report(0, 0, &[])).is_empty());
    }
}
