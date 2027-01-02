//! Which model works and how hard, for the shown session and for new ones.

use std::rc::Rc;

use cerbo_core::rpc::{AgentChoice, AgentChoiceKind, AgentKind};
use cerbruno_shell::{Shell, icons, widgets};
use rune::{Cx, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text};
use rune_kit::{
    ControlSize, Kit, KitCx, Popover, PopupItem, PopupList, Select, SelectAppearance, SelectOption,
    TextInput,
};

use crate::chat::{self, Chat};
use crate::choices::{self, Choice, NOT_OFFERED, ROWS};
use crate::context;
use crate::ui::{Panel, panel, quiet, small_icon};

/// What the open list of models chooses for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    Session,
    New(AgentKind),
}

impl For {
    fn key(self) -> &'static str {
        match self {
            For::Session => "agent-model",
            For::New(_) => "agent-default-model",
        }
    }

    fn choose(self, s: &mut Shell, kind: AgentChoiceKind, value: &str) {
        let value = value.to_owned();
        match self {
            For::Session => chat::set_choice(s, kind, value),
            For::New(agent) => chat::set_default(s, agent, kind, value),
        }
    }
}

/// The open list of models.
pub struct Models {
    of: For,
    edit: TextEdit,
    at: usize,
}

/// The models, the effort and the use of the context, under the header.
pub fn row_of(s: &Shell, cx: &mut Cx<Shell>, layer: &mut Vec<El>) -> Option<El> {
    let chat = s.get::<Chat>();
    let k = cx.kit();
    let offered = chat.choices();
    let model = choices::of_kind(offered, AgentChoiceKind::Model);
    let effort = choices::of_kind(offered, AgentChoiceKind::Effort);
    let usage = chat.feed().and_then(|feed| feed.usage.as_ref());
    if model.is_none() && effort.is_none() && usage.is_none() {
        return None;
    }
    let current = |choice: &AgentChoice| choice.current.clone().unwrap_or_default();
    let mut line = row()
        .key("agent-choices")
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(4.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base);
    if let Some(model) = model {
        let choices = choices::for_session(model);
        line = line.child(pick_model(
            s,
            For::Session,
            choices,
            current(model),
            &k,
            layer,
        ));
    }
    if let Some(effort) = effort {
        let choices = choices::for_session(effort);
        line = line.child(pick_effort(
            s,
            For::Session,
            choices,
            &current(effort),
            &k,
            layer,
        ));
    }
    line = line.child(el().grow(1.0));
    Some(line.children(usage.map(|usage| context::pill(s, usage, &k, layer))))
}

pub fn pick_effort(
    s: &Shell,
    of: For,
    list: Vec<Choice>,
    current: &str,
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let panel = s.get::<Panel>();
    let (key, state) = match of {
        For::Session => ("agent-effort", &panel.effort),
        For::New(_) => ("agent-default-effort", &panel.default_effort),
    };
    let label = list.iter().find(|c| c.value == current);
    let label = label.map_or(current, |c| &c.label).to_owned();
    let options = list.iter().map(|c| {
        // The list shows only labels; a detail is for screen readers.
        match c.hint.as_deref() {
            Some(NOT_OFFERED) => {
                SelectOption::new(&c.value, format!("{} · {NOT_OFFERED}", c.label))
            }
            Some(hint) => SelectOption::new(&c.value, &c.label).detail(hint),
            None => SelectOption::new(&c.value, &c.label),
        }
    });
    let was = current.to_owned();
    let select = Select::options(key, options);
    let select = match of {
        For::Session => select.control_size(ControlSize::Small).width(110.0),
        For::New(_) => select
            .appearance(SelectAppearance::Field)
            .fill()
            .match_trigger_width(),
    };
    select
        .current(Some(current))
        .label("Effort")
        .help(format!("Effort: {label}"))
        .open_state(state, move |s: &mut Shell| match of {
            For::Session => &mut self::panel(s).effort,
            For::New(_) => &mut self::panel(s).default_effort,
        })
        .on_choose(move |s: &mut Shell, id: &str, _: &mut Tx| {
            if id != was {
                of.choose(s, AgentChoiceKind::Effort, id);
            }
        })
        .build(k, layer)
}

/// A button with the model; it opens a list to search in.
pub fn pick_model(
    s: &Shell,
    of: For,
    list: Vec<Choice>,
    current: String,
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let open = s.get::<Panel>().models.as_ref().filter(|m| m.of == of);
    let label = list.iter().find(|c| c.value == current);
    let label = label.map_or(current.as_str(), |c| &c.label);
    let start = list.iter().position(|c| c.value == current).unwrap_or(0);
    let help = format!("Model: {label}");
    let toggle = move |s: &mut Shell, tx: &mut Tx| {
        let models = &mut panel(s).models;
        *models = match models.take_if(|m| m.of == of) {
            Some(_) => None,
            None => Some(Models {
                of,
                edit: TextEdit::default(),
                at: start.min(ROWS - 1),
            }),
        };
        tx.focus_when_shown(SEARCH, true);
    };
    let trigger = match of {
        For::Session => row()
            .role("combobox")
            .label("Model")
            .help(help)
            .expanded(open.is_some())
            .focusable(true)
            .h(widgets::target(k, 26.0))
            .px(8.0)
            .gap(4.0)
            .shrink()
            .min_w(0.0)
            .max_w(220.0)
            .center_y()
            .radius(k.radius.sm)
            .border(1.0, k.c.border_base)
            .hover_fill(k.c.hover)
            .on_press(toggle)
            .child(
                text(label)
                    .font(k.ty.small)
                    .color(k.c.text_base)
                    .truncate()
                    .min_w(0.0),
            )
            .child(small_icon(&icons::CHEVRONS_UP_DOWN, k)),
        // Like the other fields of the settings.
        For::New(_) => Select::options(of.key(), Vec::<SelectOption>::new())
            .current_label(Some(label))
            .label("Model")
            .help(help)
            .appearance(SelectAppearance::Field)
            .fill()
            .open(open.is_some())
            .on_toggle_tx(toggle)
            .trigger(k),
    };
    let trigger = trigger.key(of.key());
    if let Some(models) = open {
        Popover::new("agent-models")
            .anchor_key(of.key())
            .label("Models")
            .open(true)
            .width(340.0)
            .padding(8.0)
            .focus_return_key(of.key())
            .close_on_escape(true)
            .on_close(|s: &mut Shell| panel(s).models = None)
            .child(models.list(list, current, k))
            .build_overlay(k, layer);
    }
    trigger
}

const SEARCH: &str = "agent-model-search";

impl Models {
    fn list(&self, list: Vec<Choice>, current: String, k: &Kit) -> El {
        let of = self.of;
        let found = choices::search(&list, &self.edit.text_with_preedit());
        let more = found.len().saturating_sub(ROWS);
        let shown: Vec<&Choice> = found.iter().take(ROWS).map(|i| &list[*i]).collect();
        let at = self.at.min(shown.len().saturating_sub(1));
        let ids: Rc<[String]> = shown.iter().map(|c| c.value.clone()).collect();
        let items = shown.iter().map(|c| {
            let is_current = c.value == current;
            let mut item = PopupItem::new(c.value.clone(), c.label.clone()).selected(is_current);
            if let Some(hint) = c.hint.as_deref().filter(|hint| *hint != c.label) {
                item = item.description(hint);
            }
            if is_current {
                // The list itself marks only the row the keys are on.
                item = item.trailing(small_icon(&icons::CHECK, k).key("agent-model-current"));
            }
            item
        });
        let was: Rc<str> = current.as_str().into();
        let choose = move |s: &mut Shell, value: &str, tx: &mut Tx| {
            panel(s).models = None;
            tx.focus_when_shown(of.key(), true);
            if value != &*was {
                of.choose(s, AgentChoiceKind::Model, value);
            }
        };
        let choose = Rc::new(choose);
        let by_key = choose.clone();
        let field = TextInput::new(&self.edit)
            .autocorrect(false)
            .label("Find a model")
            .placeholder("Find a model…")
            .width(None)
            .on_edit_opt(|s: &mut Shell| panel(s).models.as_mut().map(|m| &mut m.edit))
            .on_change(|s: &mut Shell, _| {
                if let Some(models) = &mut panel(s).models {
                    models.at = 0;
                }
            })
            .on_key_preview(move |s: &mut Shell, ev: &KeyEvent, tx| {
                let to = match ev.key {
                    Key::Down => (at + 1).min(ids.len().saturating_sub(1)),
                    Key::Up => at.saturating_sub(1),
                    Key::Enter => {
                        if let Some(id) = ids.get(at) {
                            by_key(s, id, tx);
                        }
                        return true;
                    }
                    _ => return false,
                };
                if let Some(models) = &mut panel(s).models {
                    models.at = to;
                }
                true
            })
            .build(k)
            .key(SEARCH);
        let popup = PopupList::new("agent-model-list", "")
            .label("Models")
            .items(items)
            .active((!shown.is_empty()).then_some(at))
            .max_height(320.0)
            .empty_message("Nothing matches.")
            .on_active(|s: &mut Shell, at| {
                if let Some(models) = &mut panel(s).models {
                    models.at = at;
                }
            })
            .on_choose(move |s: &mut Shell, id: &str, tx: &mut Tx| choose(s, id, tx))
            .build_list(k);
        col()
            .w_full()
            .shrink()
            .min_h(0.0)
            .gap(6.0)
            .child(field)
            .child(popup)
            .children((more > 0).then(|| quiet(k, format!("{more} more: type to narrow down."))))
    }
}
