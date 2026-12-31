//! Mermaid diagrams, drawn by merman without a browser.

use crate::cache::Cache;
use crate::picture::{Picture, draw_svg};
use merman::theme::{Appearance, Color, ThemeCompiler, ThemeSelection};
use merman::{OperationControl, Renderer, RendererBuilder};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

/// What a diagram looks like besides its source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DiagramStyle {
    pub dark: bool,
    /// The accent colour as `0xRRGGBB`.
    pub accent: u32,
}

impl DiagramStyle {
    /// Of the platform now.
    pub fn current() -> Self {
        let style = adw::StyleManager::default();
        let c = style.accent_color_rgba();
        let byte = |v: f32| (v * 255.0).round() as u8;
        let accent = u32::from_be_bytes([0, byte(c.red()), byte(c.green()), byte(c.blue())]);
        Self { dark: style.is_dark(), accent }
    }
}

/// A layout that takes longer is given up.
const TIME_LIMIT: Duration = Duration::from_secs(20);

/// The diagram as SVG, or what is wrong with it. Slow; [`diagram`] does it on
/// a worker.
pub fn diagram_svg(source: &str, style: &DiagramStyle) -> Result<String, String> {
    let appearance = if style.dark { Appearance::Dark } else { Appearance::Light };
    // libadwaita's colours, flat: without a browser merman draws no theme that
    // has textures or gradients.
    let document = include_str!("../data/diagram-theme.json").replace("@ACCENT@", &format!("#{:06X}", style.accent));
    let theme = ThemeCompiler::new().compile_json(document.as_bytes(), Some(appearance)).map_err(|e| e.to_string())?;
    let clear = Color::rgba(0, 0, 0, 0); // hig: no colour, the page shows through
    let ours = Renderer::builder().with_native_theme(ThemeSelection::compiled(theme)).with_background(clear);
    match draw(source, ours) {
        // Sankey diagrams, and pages that choose a theme of their own: drawn
        // in Mermaid's colours, which are made for white paper.
        Err(e) if e.contains("lacks capability") => {
            let paper = Color::rgb(255, 255, 255); // hig: paper, as the diagram's own colours expect
            draw(source, Renderer::builder().with_background(paper))
        }
        done => done,
    }
}

fn draw(source: &str, renderer: RendererBuilder) -> Result<String, String> {
    let renderer = renderer.build().map_err(|e| e.to_string())?;
    let mut request = renderer.default_svg_request();
    // Ids in the SVG begin with it; two diagrams must not share them.
    let mut hash = DefaultHasher::new();
    source.hash(&mut hash);
    request.options.diagram_id = Some(format!("diagram-{:x}", hash.finish()));
    let control = OperationControl::new().with_deadline(TIME_LIMIT);
    renderer.render_svg_with(source, request, control).map(|svg| svg.svg().to_string()).map_err(|e| e.to_string())
}

type Key = (String, DiagramStyle, u64);
thread_local! {
    static KNOWN: RefCell<Cache<Key, Result<Picture, String>>> = RefCell::new(Cache::new(200));
}

/// The diagram drawn at `scale` (device pixels per pixel, times the zoom).
/// Broken ones are remembered too.
pub async fn diagram(source: String, style: DiagramStyle, scale: f64) -> Result<Picture, String> {
    let key = (source, style, scale.to_bits());
    if let Some(known) = KNOWN.with_borrow_mut(|k| k.get(&key)) {
        return known;
    }
    let work = key.clone();
    let draw = move || {
        let svg = diagram_svg(&work.0, &work.1)?;
        let (texture, width, height) = draw_svg(&svg, scale)?;
        Ok(Picture { texture, width: width.ceil() as u32, height: height.ceil() as u32 })
    };
    let done = gtk::gio::spawn_blocking(draw).await.unwrap_or_else(|_| Err("The diagram could not be drawn".into()));
    KNOWN.with_borrow_mut(|k| k.put(key, done.clone(), 1));
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: DiagramStyle = DiagramStyle { dark: false, accent: 0x3584E4 };

    #[test]
    fn the_kinds_of_diagrams_people_write() {
        for source in [
            "flowchart LR\nA[Review] --> B{Ok?}\nB -->|yes| C[Publish]",
            "graph TD\nA --> B",
            "sequenceDiagram\nAnna->>Bob: Hi 137\nBob-->>Anna: Hello",
            "classDiagram\nAnimal <|-- Duck",
            "stateDiagram-v2\n[*] --> Open\nOpen --> [*]",
            "erDiagram\nPAGE ||--o{ LINK : has",
            "gantt\ntitle Plan\ndateFormat YYYY-MM-DD\nsection A\nTask :a1, 2026-12-01, 3d",
            "pie title Pets\n\"Dogs\" : 137\n\"Cats\" : 85",
            "sankey-beta\nNotes,Links,137",
            "mindmap\n  root((Cerbo))\n    Notes\n    Links",
        ] {
            let svg = diagram_svg(source, &STYLE).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert!(svg.contains("<svg") && !svg.contains("<foreignObject"), "{source}");
        }
    }

    #[test]
    fn a_broken_diagram_says_why() {
        let error = diagram_svg("flowchart LR\nA[Open --> ", &STYLE).unwrap_err();
        assert!(!error.trim().is_empty());
        assert!(diagram_svg("no diagram at all", &STYLE).is_err());
    }

    #[test]
    fn both_styles_differ() {
        let dark = DiagramStyle { dark: true, ..STYLE };
        assert_ne!(diagram_svg("graph TD\nA --> B", &STYLE), diagram_svg("graph TD\nA --> B", &dark));
    }
}
