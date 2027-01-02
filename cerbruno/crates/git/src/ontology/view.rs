//! The title line, the search and the tree of an ontology.

use cerbo_core::ontology::OntologyData;
use cerbruno_shell::{Colors, Shell, Width, icons, object_header, widgets};
use rune::{Cx, El, ScrollSpec, TextEdit, Tx, col, icon, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx, TextInput};

use super::model::{ClassLine, Line, own_label};
use super::{LIST, Ontology, add_type, card, select, state, toggle};
use crate::{ui, words};

const HEIGHT: f32 = 28.0;
const INDENT: f32 = 18.0;
const MARK: f32 = 24.0;
const CARD: f32 = 340.0;
/// The least room for the list beside the card.
const LIST_MIN: f32 = 200.0;

pub fn header(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let ontology = s.get::<Ontology>();
    let is_this = s.target().uuid() == Some(&ontology.uuid);
    let owned = ontology.data.as_ref().is_some_and(|d| d.vault_owned);
    let button = (is_this && owned).then(|| {
        let label = "Add type";
        let button = if s.width() == Width::Narrow {
            IconButton::new(&icons::PLUS)
                .variant(IconButtonVariant::Outline)
                .label(label)
                .help(label)
                .on_press(add_type::open)
                .build(&k)
        } else {
            let button = widgets::secondary(label).icon(&icons::PLUS);
            button.on_press(add_type::open).build(&k)
        };
        button.key("ontology-add-type")
    });
    object_header(s, cx, button.into_iter().collect())
}

pub fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    let ontology = s.get::<Ontology>();
    // The title line is above it.
    let page = col()
        .key("ontology")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_layout(|s: &mut Shell, [_, _, width, _]| state(s).width = width);
    // The first tick after an object was opened starts to read it.
    let is_this = s.target().uuid() == Some(&ontology.uuid);
    if is_this && !ontology.error.is_empty() {
        let error = ui::error(&k, ontology.error.clone());
        return page.child(col().w_full().px(20.0).child(error));
    }
    let Some(data) = ontology.data.as_ref().filter(|_| is_this) else {
        return page.child(col().w_full().px(20.0).child(ui::hint(&k, "Loading…")));
    };
    // The panels may leave little room in a wide window too.
    let narrow = match ontology.width {
        0.0 => s.width() == Width::Narrow,
        width => width < LIST_MIN + CARD,
    };
    let card = card::view(s, &k);
    let mut body = row().w_full().grow(1.0).min_h(0.0).items_stretch();
    match card {
        Some(card) if narrow && ontology.card_open => {
            let back = widgets::secondary("Back")
                .icon(&icons::ARROW_LEFT)
                .on_press(|s: &mut Shell, _: &mut Tx| state(s).card_open = false)
                .build(&k)
                .key("ontology-back");
            let back = row().w_full().px(12.0).pt(8.0).child(back);
            let pane = col().w_full().h_full().child(back).child(card);
            body = body.child(pane.key("ontology-card-pane"));
        }
        card => {
            body = body.child(left(ontology, &k));
            if !narrow {
                let empty = || {
                    let words = "Select a class or property to see it here.";
                    col().w_full().padding(20.0).child(ui::hint(&k, words))
                };
                let line = row().w(1.0).h_full().fill(k.c.border_base);
                let pane = col().w(CARD).h_full().child(card.unwrap_or_else(empty));
                body = body
                    .child(line)
                    .child(pane.key("ontology-card-pane").shrink_by(0.0));
            }
        }
    }
    page.child(about(data, &k))
        .child(row().w_full().h(1.0).fill(k.c.border_base))
        .child(body)
}

/// `text` in one line, and all of it under the pointer. A finger has nothing to
/// rest on it, so there it takes the lines it needs.
pub fn whole(text: El, words: String, k: &Kit) -> El {
    if k.touch_controls() {
        text.wrap_anywhere().shrink()
    } else {
        text.truncate().help(words)
    }
}

/// What the vocabulary is.
fn about(data: &OntologyData, k: &Kit) -> El {
    let quiet = |words: String| {
        let shown = text(words.clone()).font(k.ty.ui_compact);
        whole(shown, words, k).color(k.c.text_muted).min_w(0.0)
    };
    let prefix = data.prefix.as_ref().map(|p| {
        text(format!("{p}:"))
            .font(k.ty.mono)
            .color(k.c.text_base)
            .key("ontology-prefix")
    });
    let vocabulary = &data.vocabulary;
    let counts = ui::dots([
        words::count(vocabulary.classes.len(), "class", "classes"),
        words::count(vocabulary.properties.len(), "property", "properties"),
    ]);
    let line = row()
        .key("ontology-meta")
        .w_full()
        .gaps(4.0, 12.0)
        .center_y()
        .flex_wrap()
        .children(prefix)
        .children(data.namespace.clone().map(quiet))
        .child(quiet(counts))
        .children(
            data.source
                .as_ref()
                .map(|from| quiet(format!("from {from}"))),
        );
    let mut about = col().w_full().px(20.0).pb(8.0).gap(8.0).child(line);
    if let Some(description) = vocabulary.description.clone() {
        let words = ui::plain(k, description).key("ontology-description");
        let words = col()
            .key("ontology-description-box")
            .w_full()
            .max_h(72.0)
            .scroll(ScrollSpec::default())
            .child(words);
        about = about.child(words);
    }
    if let Some(why) = &data.warning {
        let words = format!("This ontology has no readable vocabulary. {why}");
        about = about.child(ui::error(k, words));
    }
    about
}

fn left(ontology: &Ontology, k: &Kit) -> El {
    let kit = k.clone();
    let rows = col().key("ontology-rows").w_full().virtual_rows(
        ontology.lines.len(),
        widgets::target(k, HEIGHT),
        |s: &Shell, i| s.get::<Ontology>().lines[i].key().into(),
        move |s: &Shell, i| line(s.get::<Ontology>(), i, &kit),
    );
    let list = k.scroll_bar(
        col()
            .key(LIST)
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(8.0)
            .pb(16.0)
            .scroll(ScrollSpec::default())
            .child(rows),
    );
    col()
        .key("ontology-tree")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(search(ontology, k))
        .child(list)
}

fn search(ontology: &Ontology, k: &Kit) -> El {
    let label = "Search classes and properties";
    let field = TextInput::new(&ontology.query)
        .autocorrect(false)
        .label(label)
        .placeholder(label)
        .on_edit(|s: &mut Shell| &mut state(s).query)
        .on_change(|s: &mut Shell, _: &mut Tx| state(s).arrange())
        .width(None)
        .build(k)
        .key("ontology-search");
    let clear = (!ontology.query.text_with_preedit().is_empty()).then(|| {
        IconButton::new(&icons::X)
            .variant(IconButtonVariant::Ghost)
            .label("Clear search")
            .help("Clear search")
            .on_press(|s: &mut Shell, tx: &mut Tx| {
                let ontology = state(s);
                ontology.query = TextEdit::default();
                ontology.arrange();
                tx.focus("ontology-search", true);
            })
            .build(k)
            .key("ontology-clear")
    });
    row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .child(
            icon(&icons::SEARCH, 14.0)
                .color(k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(col().grow(1.0).min_w(0.0).child(field))
        .children(clear)
}

fn line(ontology: &Ontology, i: usize, k: &Kit) -> El {
    match &ontology.lines[i] {
        Line::Classes => heading(ui::section(k, "Classes"), k),
        Line::NoClass(words) => heading(ui::hint(k, *words), k),
        Line::Class(class) => class_line(ontology, class, k),
        Line::Properties(n) => {
            let open = ontology.properties_open;
            let name = format!("Properties ({n})");
            heading(mark(open, k), k)
                .role("button")
                .label(name.clone())
                .expanded(open)
                .focusable(true)
                .on_press(|s: &mut Shell, _: &mut Tx| {
                    let ontology = state(s);
                    ontology.properties_open = !ontology.properties_open;
                    ontology.arrange();
                })
                .child(ui::section(k, name).a11y_hidden())
        }
        Line::Property { iri, name, label } => {
            let selected = ontology.selected.as_ref() == Some(iri);
            let term = term(iri, name, label.as_deref(), None, k);
            filled(selected, k)
                .child(row().w(widgets::target(k, MARK)))
                .child(term.a11y_selected(selected))
        }
    }
}

fn heading(inside: El, k: &Kit) -> El {
    row()
        .w_full()
        .h(widgets::target(k, HEIGHT))
        .px(4.0)
        .gap(4.0)
        .center_y()
        .child(inside)
}

fn mark(open: bool, k: &Kit) -> El {
    let mark = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    icon(mark, 14.0).color(k.c.icon_muted).a11y_hidden()
}

fn filled(selected: bool, k: &Kit) -> El {
    let colors = k.ext::<Colors>();
    let line = row()
        .w_full()
        .h(widgets::target(k, HEIGHT))
        .center_y()
        .radius(k.radius.sm);
    if selected {
        line.fill(colors.accent)
    } else {
        line.hover_fill(colors.accent_hover)
    }
}

fn class_line(ontology: &Ontology, class: &ClassLine, k: &Kit) -> El {
    let selected = !class.external && ontology.selected.as_ref() == Some(&class.iri);
    let twisty = match class.open {
        None => row().w(widgets::target(k, MARK)),
        Some(open) => {
            let label = if open { "Collapse" } else { "Expand" };
            let key = class.key.clone();
            row()
                .key("mark")
                .w(widgets::target(k, MARK))
                .h_full()
                .center()
                .role("button")
                .label(label)
                .expanded(open)
                .focusable(true)
                // A search shows all it finds.
                .disabled(!ontology.query.text_with_preedit().trim().is_empty())
                .on_press(move |s: &mut Shell, _: &mut Tx| toggle(s, &key))
                .child(mark(open, k))
        }
    };
    let pages = ontology.usage.get(&class.iri).map(Vec::len);
    let mut term = term(&class.iri, &class.name, class.label.as_deref(), pages, k);
    if class.external {
        term = term.opacity(0.7);
    }
    filled(selected, k)
        .pl(class.depth as f32 * INDENT)
        .child(twisty)
        .child(term.a11y_selected(selected))
}

/// The part of a row that selects its term.
fn term(iri: &str, name: &str, label: Option<&str>, pages: Option<usize>, k: &Kit) -> El {
    let quiet = |words: String| {
        text(words)
            .font(k.ty.ui_compact)
            .color(k.c.text_muted)
            .a11y_hidden()
    };
    let label = own_label(name, label).map(|l| quiet(l.to_owned()).truncate().min_w(0.0).shrink());
    let pages = pages.map(|n| {
        row()
            .px(6.0)
            .radius(8.0)
            .fill(k.c.layer_02)
            .help("Pages annotated with it")
            .child(quiet(n.to_string()))
    });
    let iri = iri.to_owned();
    row()
        .key("term")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .on_press(move |s: &mut Shell, tx: &mut Tx| select(s, &iri, tx))
        .child(
            text(name.to_owned())
                .font(k.ty.ui)
                .color(k.c.text_base)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .children(label)
        .children(pages)
}
