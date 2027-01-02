//! The card of the selected class or property.

use cerbruno_shell::{How, Shell, Target, icons, widgets::Row};
use rune::{El, ScrollSpec, TextStyle, Tx, col, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit};

use super::model::{self, Card, Kind, Term};
use super::view::whole;
use super::{COPIED, Ontology, select, state};
use crate::ui;

pub fn view(s: &Shell, k: &Kit) -> Option<El> {
    let ontology = s.get::<Ontology>();
    let iri = ontology.selected.as_ref()?;
    let card = model::card(ontology.data.as_ref()?, iri, &ontology.usage)?;
    let (kind, parents, children) = match card.kind {
        Kind::Class => ("Class", "Parents", "Subclasses"),
        Kind::Property => ("Property", "Parent properties", "Subproperties"),
        Kind::External => ("Not in this vocabulary", "Parents", "Subclasses"),
    };
    let title = card.label.as_ref().unwrap_or(&card.name);
    let title = text(title.clone())
        .font(TextStyle::new(18.0, 600.0).lh(26.0))
        .color(k.c.text_base)
        .role("heading")
        .wrap_anywhere()
        .w_full();
    let mut body = col()
        .w_full()
        .padding(20.0)
        .gap(8.0)
        .child(ui::hint(k, kind))
        .child(title)
        .child(ui::mono(k, card.name.clone()))
        .child(address(&card, ontology.copied_until.is_some(), k));
    if let Some(comment) = &card.comment {
        body = body.child(ui::plain(k, comment.clone()));
    }
    let around = [
        (parents, &card.parents),
        (children, &card.children),
        ("Domain", &card.domain),
        ("Range", &card.range),
    ];
    for (name, terms) in around {
        if !terms.is_empty() {
            let terms = terms.iter().map(|t| link(t, k));
            body = body.child(section(name, links().children(terms), k));
        }
    }
    if !card.properties.is_empty() {
        let lines = card.properties.iter().map(|(property, range)| {
            let arrow = text("→").font(k.ty.ui).color(k.c.text_muted);
            let arrow = (!range.is_empty()).then_some(arrow);
            links()
                .key(property.iri.clone())
                .child(link(property, k))
                .children(arrow)
                .children(range.iter().map(|t| link(t, k)))
        });
        let lines = col().w_full().gap(4.0).children(lines);
        body = body.child(section("Properties", lines, k));
    }
    if card.kind != Kind::Property {
        body = body.child(section("Pages using it", pages(s, &card, k), k));
    }
    let scrolled = col()
        .key(format!("ontology-card-{}", card.iri))
        .role("article")
        .label(card.name)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(body);
    Some(scrolled)
}

fn address(card: &Card, copied: bool, k: &Kit) -> El {
    let quiet = |words: String| text(words).font(k.ty.ui_compact).color(k.c.text_muted);
    let iri = card.iri.clone();
    let copy = IconButton::new(&icons::COPY)
        .variant(IconButtonVariant::Ghost)
        .label("Copy IRI")
        .help("Copy IRI")
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            tx.copy(iri.clone());
            state(s).copied_until = Some(tx.clock() + COPIED);
        })
        .build(k)
        .key("ontology-copy");
    let address = whole(quiet(card.iri.clone()), card.iri.clone(), k)
        .min_w(0.0)
        .shrink();
    row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(address)
        .child(copy)
        .children(copied.then(|| quiet("Copied".into()).role("status")))
}

fn section(name: &str, inside: El, k: &Kit) -> El {
    col()
        .key(name.to_owned())
        .role("group")
        .label(name.to_owned())
        .w_full()
        .pt(8.0)
        .gap(4.0)
        .child(ui::section(k, name))
        .child(inside)
}

fn links() -> El {
    row().w_full().gaps(4.0, 6.0).center_y().flex_wrap()
}

fn link(term: &Term, k: &Kit) -> El {
    let iri = term.iri.clone();
    let button = ui::small(term.name.clone())
        .on_press(move |s: &mut Shell, tx: &mut Tx| select(s, &iri, tx))
        .build(k)
        .help(term.iri.clone())
        .key(term.iri.clone());
    if term.external {
        button.opacity(0.7)
    } else {
        button
    }
}

fn pages(s: &Shell, card: &Card, k: &Kit) -> El {
    if card.pages.is_empty() {
        return ui::hint(k, "No page of this vault is annotated with it.");
    }
    let page = |uuid: &String| {
        let target = Target::object(uuid.clone());
        Row::object(s.objects(), uuid)
            .build(k)
            .role("button")
            .label(s.objects().label(uuid).to_owned())
            .focusable(true)
            .on_press(move |s: &mut Shell, tx: &mut Tx| s.open(target.clone(), How::Push, tx))
            .key(format!("ontology-page-{uuid}"))
    };
    col().w_full().children(card.pages.iter().map(page))
}
