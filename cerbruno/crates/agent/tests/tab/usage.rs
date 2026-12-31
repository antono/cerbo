use cerbruno_testkit::covers;
use rune::{Color, ElementInfo};
use serde_json::{Value, json};

use crate::home::{App, turns};

const MUTED: (u32, u32) = (0x64748b, 0x94a3b8);
const FILLING: (u32, u32) = (0xb45309, 0xfbbf24);
const FULL: (u32, u32) = (0xdc2626, 0xf87171);

/// One of two colours: for the light and for the dark theme.
fn color(app: &App, (light, dark): (u32, u32)) -> Color {
    Color::srgb(if app.ui.shell().is_dark() {
        dark
    } else {
        light
    })
}

fn used(tokens: u64, answer: &str) -> Value {
    json!([{ "do": "usage", "used": tokens, "size": 200_000 }, { "do": "text", "text": answer }])
}

fn color_of(app: &App, words: &str) -> Option<Color> {
    let mut elements = app.ui.rt.elements().into_iter();
    let found = elements.find(|e| e.text.as_deref() == Some(words));
    found
        .unwrap_or_else(|| panic!("no text {words}"))
        .text_color
}

#[test]
fn the_pill_shows_how_full_the_context_is() {
    covers!("agent-61");
    let mut app = turns(json!([
        [{ "do": "text", "text": "Zero." }],
        used(74_000, "One."),
        used(140_000, "Two."),
        used(180_000, "Three."),
        [{ "do": "usage", "used": 74_000 }, { "do": "text", "text": "Four." }],
    ]));
    app.ask("a", "Zero.");
    assert!(!app.ui.shows("agent-context"), "nothing was told yet");

    app.ask("b", "One.");
    let pill = app.ui.look("agent-context");
    let title = Some("Context: 74k of 200k tokens");
    assert_eq!(pill.accessible_name.as_deref(), title);
    assert_eq!(pill.help.as_deref(), title);
    assert_eq!(color_of(&app, "37%"), Some(color(&app, MUTED)));
    let meter = |app: &App| app.ui.look("agent-context-level");
    assert!((meter(&app).rect[2] - 28.0 * 0.37).abs() < 0.5);
    let fine = meter(&app).fill;

    app.ask("c", "Two.");
    let filling = color(&app, FILLING);
    assert_eq!(color_of(&app, "70%"), Some(filling));
    assert_eq!(meter(&app).fill, filling);
    assert_ne!(fine, filling);

    app.ask("d", "Three.");
    let full = color(&app, FULL);
    assert_eq!(color_of(&app, "90%"), Some(full));
    assert_eq!(meter(&app).fill, full);
    assert!((meter(&app).rect[2] - 28.0 * 0.9).abs() < 0.5);

    // Without the size of the window there is only a number.
    app.ask("e", "Four.");
    assert_eq!(color_of(&app, "74k"), Some(color(&app, MUTED)));
    assert!(!app.ui.shows("agent-context-level"));
    let pill = app.ui.look("agent-context");
    assert_eq!(pill.help.as_deref(), Some("Context: 74k tokens"));
}

/// The pieces of the bar from left to right, by their tooltips.
fn segments(app: &App) -> Vec<(String, ElementInfo)> {
    let elements = app.ui.rt.elements().into_iter();
    let mut found: Vec<_> = elements
        .filter(|e| !e.exiting)
        .filter_map(|e| Some((e.help.clone()?, e)))
        .filter(|(help, _)| help.ends_with(" tokens") && !help.starts_with("Context: "))
        .collect();
    found.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    found
}

#[test]
fn the_pill_opens_to_what_fills_the_context() {
    covers!("agent-62", "agent-63");
    let part = |label: &str, tokens: u64| json!({ "label": label, "tokens": tokens });
    let mut app = turns(json!([[
        { "do": "usage", "used": 100_000, "size": 200_000, "cost": 1.37, "meta": {
            "cerbo/spent": 1_370_000,
            "cerbo/estimated": true,
            "cerbo/parts": [
                part("System prompt", 1370),
                part("Tools", 60_000),
                part("Media", 137),
                part("Conversation", 12_630),
                part("Files", 1000),
                part("Reasoning", 500),
            ],
        } },
        { "do": "text", "text": "Told." },
    ]]));
    app.ask("a", "Told.");
    app.ui.click_key("agent-context");
    app.ui.until_shown("list", "What fills it");
    app.ui.frame(1.0);
    assert!(app.ui.has("dialog", "Context window"));
    for words in [
        "Context window",
        "100k",
        "of 200k tokens",
        "Spent in this session",
        "1.4M",
        "Cost",
        "$1.37",
        "What fills it",
        "estimated",
    ] {
        assert!(app.ui.says(words), "{words}");
    }

    // The biggest first, each with its share of what is known.
    let mut above = 0.0;
    for name in [
        "Tools: 60k tokens, 79%",
        "Conversation: 13k tokens, 17%",
        "System prompt: 1.4k tokens, 2%",
        "Files: 1k tokens, 1%",
        "Reasoning: 500 tokens, 1%",
        "Media: 137 tokens, 0%",
    ] {
        let rows = app.ui.rt.find_all_by_role("listitem", name);
        assert_eq!(rows.len(), 1, "{name}");
        assert!(rows[0].rect[1] > above, "{name} is in its place");
        above = rows[0].rect[1];
    }

    let title = "Context: 100k of 200k tokens";
    let bar = app.ui.rt.find_all_by_role("img", title)[0].rect;
    let segments = segments(&app);
    let names: Vec<_> = segments.iter().map(|(name, _)| name.as_str()).collect();
    let expected = [
        "Tools: 60k tokens",
        "Conversation: 13k tokens",
        "System prompt: 1.4k tokens",
        "Files: 1k tokens",
        "Reasoning: 500 tokens",
        "Media: 137 tokens",
        "Other: 24k tokens",
        "Free: 100k tokens",
    ];
    assert_eq!(names, expected);
    let share = |at: usize| segments[at].1.rect[2] / bar[2];
    assert!((share(0) - 0.30).abs() < 0.04, "Tools: {}", share(0));
    assert!((share(6) - 0.12).abs() < 0.04, "Other: {}", share(6));
    assert!((share(7) - 0.50).abs() < 0.05, "Free: {}", share(7));
    let colors = [
        (0x8b5cf6, 0xa78bfa),
        (0x0ea5e9, 0x38bdf8),
        (0x6366f1, 0x818cf8),
        (0x10b981, 0x34d399),
        (0xd97706, 0xfbbf24),
        (0xdb2777, 0xf472b6),
    ];
    for ((name, segment), expected) in segments.iter().zip(colors) {
        assert_eq!(segment.fill, color(&app, expected), "{name}");
    }

    app.ui.keys("escape");
    app.until_gone("list", "What fills it");
}

#[test]
fn an_agent_may_tell_only_the_total() {
    covers!("agent-62");
    let mut app = turns(json!([
        used(74_000, "With a size."),
        [{ "do": "usage", "used": 137 }, { "do": "text", "text": "Without." }],
    ]));
    app.ask("a", "With a size.");
    app.ui.click_key("agent-context");
    let only = "This agent tells only the total, not what fills it.";
    app.ui.until_said(only);
    assert!(app.ui.says("of 200k tokens"));
    for words in ["estimated", "Spent in this session", "Cost"] {
        assert!(!app.ui.says(words), "{words}");
    }
    let names: Vec<_> = segments(&app).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["In use: 74k tokens", "Free: 126k tokens"]);
    app.ui.keys("escape");
    app.ui.frame(1.0);
    app.ask("b", "Without.");
    app.ui.click_key("agent-context");
    app.ui.until_said("tokens in use");
    assert!(app.ui.says("137") && app.ui.says(only));
}
