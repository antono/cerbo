//! Obsidian `.canvas` boards as Canvas objects (spec `canvas-import`, design
//! D7). A board is parsed and checked as JSON Canvas, its `file` cards are
//! pointed at the imported objects and the links in its text cards are
//! rewritten like a note's.

use super::resolve::{Findings, LinkIndex, NoteEntry};
use super::rewrite;
use crate::canvas::{Canvas, NodeType};

/// The board in `text`, read from the canvas `entry`, with its links
/// pointing at the imported objects; `Err` with the reason when it is not
/// valid JSON Canvas. Everything else (positions, groups, colours, unknown
/// fields) is kept.
pub fn plan_canvas(
    text: &str,
    entry: &NoteEntry,
    index: &LinkIndex,
    findings: &mut Findings,
) -> Result<Canvas, String> {
    let mut canvas: Canvas = serde_json::from_str(text).map_err(|e| e.to_string())?;
    canvas.validate()?;
    for node in &mut canvas.nodes {
        match node.node_type {
            NodeType::File => {
                let Some(path) = node.file.as_deref() else {
                    continue;
                };
                match index.path(path) {
                    Some(res) => {
                        findings.resolved(index, &entry.rel, path, &res);
                        findings.links += 1;
                        // The `subpath` (`#Heading`) stays on the card.
                        node.file = Some(format!("cerbo:///{}", index.uuid_of(res.target)));
                    }
                    None => findings.unresolved(&entry.rel, path, None),
                }
            }
            NodeType::Text => {
                if let Some(text) = &node.text {
                    node.text = Some(rewrite::rewrite_body(text, entry, index, findings));
                }
            }
            NodeType::Link | NodeType::Group => {}
        }
    }
    Ok(canvas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault_import::resolve::FileEntry;

    fn entry(rel: &str, uuid: &str) -> NoteEntry {
        let (folder, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let title = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        NoteEntry {
            rel: rel.into(),
            folder: folder.into(),
            title: title.into(),
            uuid: uuid.into(),
        }
    }

    fn index() -> LinkIndex {
        LinkIndex::new(
            vec![entry("notes/Ann.md", "ann")],
            &[],
            vec![FileEntry {
                rel: "attachments/photo.png".into(),
                folder: "attachments".into(),
                name: "photo.png".into(),
                uuid: "photo".into(),
            }],
        )
    }

    #[test]
    fn file_cards_and_text_links_are_rewritten() {
        let text = r##"{"nodes":[
            {"id":"a","type":"file","file":"notes/Ann.md","subpath":"#Work","x":0,"y":0,"width":400,"height":400},
            {"id":"b","type":"file","file":"attachments/photo.png","x":500,"y":0,"width":400,"height":400},
            {"id":"c","type":"text","text":"See [[Ann]] and [[Nobody]]","x":0,"y":500,"width":250,"height":60,"color":"4"},
            {"id":"d","type":"link","url":"https://example.org","x":0,"y":600,"width":250,"height":60},
            {"id":"g","type":"group","label":"Box","x":-50,"y":-50,"width":1000,"height":800}
        ],"edges":[{"id":"e","fromNode":"a","toNode":"b","label":"schema:about","x-weight":137}]}"##;
        let mut findings = Findings::default();
        let canvas = plan_canvas(text, &entry("plan.canvas", "plan"), &index(), &mut findings).unwrap();
        let node = |id: &str| canvas.node(id).unwrap();
        assert_eq!(node("a").file.as_deref(), Some("cerbo:///ann"));
        assert_eq!(node("a").subpath.as_deref(), Some("#Work"));
        assert_eq!(node("b").file.as_deref(), Some("cerbo:///photo"));
        assert_eq!(
            node("c").text.as_deref(),
            Some("See [Ann](cerbo:///ann) and [[Nobody]]")
        );
        assert_eq!(node("c").color.as_deref(), Some("4"));
        assert_eq!(node("d").url.as_deref(), Some("https://example.org"));
        assert_eq!(node("g").label.as_deref(), Some("Box"));
        assert_eq!(canvas.edges[0].extra["x-weight"], 137);
        assert_eq!(findings.links, 3);
        assert!(findings.is_used(0), "the photo is referenced");
        assert_eq!(findings.unresolved.len(), 1);
        assert_eq!(findings.unresolved[0].note, "plan.canvas");
        assert_eq!(findings.unresolved[0].link, "[[Nobody]]");
    }

    #[test]
    fn missing_file_keeps_its_path() {
        let text = r#"{"nodes":[{"id":"a","type":"file","file":"gone.md","x":0,"y":0,"width":1,"height":1}],"edges":[]}"#;
        let mut findings = Findings::default();
        let canvas = plan_canvas(text, &entry("plan.canvas", "plan"), &index(), &mut findings).unwrap();
        assert_eq!(canvas.nodes[0].file.as_deref(), Some("gone.md"));
        assert_eq!(findings.unresolved[0].link, "gone.md");
        assert_eq!(findings.links, 0);
    }

    #[test]
    fn invalid_boards_are_refused_with_a_reason() {
        let mut findings = Findings::default();
        let plan = entry("plan.canvas", "plan");
        assert!(plan_canvas("not json", &plan, &index(), &mut findings).is_err());
        let dangling = r#"{"nodes":[],"edges":[{"id":"e","fromNode":"a","toNode":"b"}]}"#;
        let error = plan_canvas(dangling, &plan, &index(), &mut findings).unwrap_err();
        assert!(error.contains("\"e\""), "{error}");
    }
}
