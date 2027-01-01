//! What the agent wrote: Markdown, and the links in it.

use cerbo_core::uri;
use cerbruno_shell::{How, MarkdownSpec, Shell, Target};
use rune::{Cx, El, Tx, col, el, row};
use rune_kit::{Kit, KitCx, Markdown, MissingImage};

use crate::code::{self, Code};
use crate::ui::{copy, quiet};

/// Between the parts of an answer, as between two paragraphs.
const BETWEEN: f32 = 18.0;
/// How far the content of a list item is from its mark.
const ITEM: f32 = 21.0;

/// Text of the agent, drawn like a page. Its tasks cannot be ticked and HTML in
/// it is only text. Code blocks have a header.
pub fn words(s: &Shell, key: &str, text: &str, cx: &mut Cx<Shell>) -> El {
    let parts = code::parts(text);
    if parts.iter().all(|part| part.code.is_none()) {
        return markdown(s, key, text, cx);
    }
    let k = cx.kit();
    // A selection goes over all parts.
    let mut all = col().w_full().gap(BETWEEN).selection_group(true);
    for (n, part) in parts.iter().enumerate() {
        let key = match n {
            0 => key.to_owned(),
            _ => format!("{key}-{n}"),
        };
        let drawn = markdown(s, &key, &part.text, cx).selection_group(false);
        let header = part.code.as_ref().map(|code| header(s, &key, code, &k));
        all = all.child(
            col()
                .w_full()
                .pl(ITEM * part.level as f32)
                .gap(2.0)
                .children(header)
                .child(drawn),
        );
    }
    all
}

/// The language of the code, and a button that copies it.
fn header(s: &Shell, key: &str, code: &Code, k: &Kit) -> El {
    let key = format!("{key}-copy");
    row()
        .w_full()
        .center_y()
        .child(quiet(k, code.language.clone()))
        .child(el().grow(1.0))
        .child(copy(s, key, "Copy code", &code.source, k))
}

fn markdown(s: &Shell, key: &str, text: &str, cx: &mut Cx<Shell>) -> El {
    // The feature for reading draws the text and follows its links, as in a page.
    if s.plugins().iter().any(|p| p.name == "read") {
        let spec = MarkdownSpec {
            key,
            text,
            from: None,
            tasks: false,
        };
        return (s.services().markdown)(s, &spec, cx);
    }
    Markdown::new(text)
        .key(key)
        .selectable(true)
        .html_as_text(true)
        .tasks_read_only()
        .missing_image(MissingImage::AltText)
        .on_link_tx(follow)
        .build(&cx.kit())
}

/// Open an object of this or another vault, or a page of the web. Anything else
/// an agent may write as an address does nothing.
fn follow(s: &mut Shell, href: &str, tx: &mut Tx) {
    if let Some(object) = uri::parse_object(href) {
        let target = Target::Object {
            uuid: object.uuid,
            at: object.fragment,
        };
        let elsewhere = |id: &String| s.vault().is_none_or(|v| v.id != *id);
        return match object.vault.filter(elsewhere) {
            Some(vault) => s.open_vault(vault, Some(target), tx),
            None => s.open(target, How::Push, tx),
        };
    }
    let scheme = href
        .split_once(':')
        .map(|(scheme, _)| scheme.to_lowercase());
    if matches!(scheme.as_deref(), Some("http" | "https" | "mailto" | "tel"))
        && let Err(e) = tx.open_url(href)
    {
        s.fail("The link cannot be opened", e);
    }
}
