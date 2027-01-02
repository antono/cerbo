//! A search field over a list of choices, walked with the arrow keys.

use std::rc::Rc;

use rune::{El, Icon, Key, KeyEvent, TextEdit, Tx, col, icon, text};
use rune_kit::{Kit, PopupItem, PopupList, TextInput};

use cerbruno_shell::Shell;

/// What was typed and which choice is highlighted.
#[derive(Default)]
pub struct Search {
    pub edit: TextEdit,
    pub at: usize,
}

impl Search {
    pub fn starting_at(at: usize) -> Search {
        Search {
            at,
            ..Search::default()
        }
    }

    pub fn query(&self) -> String {
        self.edit.text_with_preedit().trim().to_owned()
    }

    /// Whether `label` has what was typed in it.
    pub fn finds(&self, label: &str) -> bool {
        let query = self.query().to_lowercase();
        label.to_lowercase().contains(&query)
    }
}

pub struct Choice {
    pub id: String,
    pub label: String,
    /// A second, quiet line.
    pub hint: Option<String>,
    pub icon: Option<&'static Icon>,
    /// It clears the value, so typing does not leave the highlight on it.
    pub clears: bool,
}

impl Choice {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Choice {
        Choice {
            id: id.into(),
            label: label.into(),
            hint: None,
            icon: None,
            clears: false,
        }
    }

    /// The choice of no value.
    pub fn none() -> Choice {
        Choice {
            clears: true,
            ..Choice::new("", "None")
        }
    }
}

/// Where the search is in the state, and what the person does with it.
#[derive(Clone, Copy)]
pub struct Acts {
    pub search: fn(&mut Shell) -> Option<&mut Search>,
    pub choose: fn(&mut Shell, &str, &mut Tx),
    pub cancel: fn(&mut Shell, &mut Tx),
}

pub struct List<'a> {
    /// The key of the search field; the list has it with `-list`.
    pub key: &'static str,
    /// The name of the search field.
    pub label: &'a str,
    pub placeholder: &'a str,
    pub search: &'a Search,
    pub choices: Vec<Choice>,
    /// The id of the choice the value has now.
    pub current: Option<&'a str>,
    pub note: Option<&'a str>,
    /// What an empty list says.
    pub empty: &'a str,
    pub acts: Acts,
}

impl List<'_> {
    pub fn build(self, k: &Kit) -> El {
        let acts = self.acts;
        let ids: Rc<[String]> = self.choices.iter().map(|c| c.id.clone()).collect();
        let to_clear = self.choices.first().is_some_and(|c| c.clears);
        let last = ids.len().checked_sub(1);
        // Words that nothing fits must not leave Enter on "None".
        let astray = to_clear && last == Some(0) && self.search.at > 0;
        let at = last
            .filter(|_| !astray)
            .map(|last| self.search.at.min(last));
        let muted = k.c.icon_muted;
        let field = TextInput::new(&self.search.edit)
            .autocorrect(false)
            .label(self.label)
            .placeholder(self.placeholder)
            .width(None)
            .on_edit_opt(move |s: &mut Shell| (acts.search)(s).map(|search| &mut search.edit))
            .on_change(move |s: &mut Shell, _| {
                if let Some(search) = (acts.search)(s) {
                    let typed = !search.query().is_empty();
                    search.at = usize::from(typed && to_clear);
                }
            })
            .on_key_preview(move |s: &mut Shell, ev, tx| {
                on_key(s, ev, tx, acts, at, &ids);
                walks(ev)
            })
            .build(k)
            .key(self.key);
        let items = self.choices.into_iter().map(|choice| {
            let chosen = self.current == Some(choice.id.as_str());
            let mut item = PopupItem::new(choice.id, choice.label).selected(chosen);
            if let Some(hint) = choice.hint {
                item = item.description(hint);
            }
            if let Some(of) = choice.icon {
                item = item.leading(icon(of, 16.0).color(muted));
            }
            item
        });
        let list = PopupList::new(format!("{}-list", self.key), "")
            .label(self.label)
            .items(items)
            .active(at)
            .max_height(260.0)
            .empty_message(self.empty)
            .on_active(move |s: &mut Shell, at| {
                if let Some(search) = (acts.search)(s) {
                    search.at = at;
                }
            })
            .on_choose(move |s: &mut Shell, id: &str, tx: &mut Tx| (acts.choose)(s, id, tx))
            .build_list(k);
        col()
            .w_full()
            .gap(6.0)
            .child(field)
            .children(self.note.map(|note| quiet(k, note)))
            .child(list)
    }
}

/// A line of small muted text.
pub fn quiet(k: &Kit, line: &str) -> El {
    text(line.to_owned())
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap()
}

fn walks(ev: &KeyEvent) -> bool {
    matches!(ev.key, Key::Up | Key::Down | Key::Enter | Key::Escape)
}

fn on_key(
    s: &mut Shell,
    ev: &KeyEvent,
    tx: &mut Tx,
    acts: Acts,
    at: Option<usize>,
    ids: &[String],
) {
    let to = match ev.key {
        Key::Down => at.map_or(0, |at| at + 1).min(ids.len().saturating_sub(1)),
        Key::Up => at.map_or(0, |at| at.saturating_sub(1)),
        Key::Enter => {
            if let Some(id) = at.and_then(|at| ids.get(at)) {
                (acts.choose)(s, id, tx);
            }
            return;
        }
        Key::Escape => return (acts.cancel)(s, tx),
        _ => return,
    };
    if let Some(search) = (acts.search)(s) {
        search.at = to;
    }
}
