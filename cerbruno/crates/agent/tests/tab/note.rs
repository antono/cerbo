//! Stands in for the features that show a page: the text of the open page to
//! select in, a button and a field.

use std::path::PathBuf;

use cerbruno_shell::{Plugin, Shell, Viewer};
use rune::{ScrollSpec, TextEdit, TextStyle, Tx, col, text, text_input};

#[derive(Default)]
pub struct Note {
    pub pressed: usize,
    /// The pointer is over the button.
    pub hovered: bool,
    pub field: TextEdit,
    pub dropped: Vec<PathBuf>,
}

pub static NOTE: Plugin = Plugin {
    name: "note",
    init: |s| s.insert(Note::default()),
    viewers: &[Viewer {
        id: "note",
        fits: |s, target| s.doc_for(target).map(|_| 10),
        view: |s, _, _| {
            let words = s.doc().map_or("", |doc| doc.text()).to_owned();
            let style = TextStyle::new(14.0, 400.0);
            col()
                .w_full()
                .grow(1.0)
                .padding(40.0)
                .gap(20.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .on_drop_files(|s: &mut Shell, files: &[PathBuf], _: &mut Tx| {
                    s.get_mut::<Note>().dropped = files.to_vec();
                })
                .child(text(words).key("note-text").selectable(true))
                .child(
                    text("Press")
                        .key("note-button")
                        .role("button")
                        .label("Press")
                        .on_hover_change(|s: &mut Shell, on, _: &mut Tx| {
                            s.get_mut::<Note>().hovered = on;
                        })
                        .on_press(|s: &mut Shell, _: &mut Tx| s.get_mut::<Note>().pressed += 1),
                )
                .child(
                    text_input(&s.get::<Note>().field, style)
                        .key("note-field")
                        .w_full()
                        .on_edit(|s: &mut Shell| &mut s.get_mut::<Note>().field),
                )
                .child(rune::el().h(2000.0))
        },
        header: None,
        tabs: &["agent"],
    }],
    ..Plugin::EMPTY
};
