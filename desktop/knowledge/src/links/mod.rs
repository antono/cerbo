//! The Links tab: what links to the open object, what it links to, and for a
//! page the notes close to it in meaning.

mod lists;
mod section;
mod similar;

use adw::prelude::*;
use cerbo_core::object::ObjectType;
use cerbo_core::semantic::{BacklinkEntry, SearchHit};
use cerbo_services::local::SemanticProgress;
use cerbo_services::{AppEvent, IndexError};
use cerbo_ui::{AppMsg, AreaCx, Change, News, Panel, Subscription};
use lists::{Gate, LinkList, Subject};
use relm4::{Component, ComponentParts, ComponentSender};
use section::{Entry, Section};
use similar::{Similar, Status};
use std::cell::Cell;

/// How often each list was asked for, for the tests: a hidden tab must ask
/// for nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Requests {
    pub backlinks: u64,
    pub outgoing: u64,
    pub similar: u64,
}

thread_local! {
    static REQUESTS: Cell<Requests> = const { Cell::new(Requests { backlinks: 0, outgoing: 0, similar: 0 }) };
}

/// The lists asked for since the start.
pub fn requests() -> Requests {
    REQUESTS.get()
}

fn count(add: impl FnOnce(&mut Requests)) {
    let mut now = REQUESTS.get();
    add(&mut now);
    REQUESTS.set(now);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Backlinks,
    Outgoing,
}

impl Kind {
    fn title(self) -> &'static str {
        match self {
            Kind::Backlinks => "Backlinks",
            Kind::Outgoing => "Outgoing Links",
        }
    }

    /// The list at the start of a sentence.
    fn subject(self) -> &'static str {
        match self {
            Kind::Backlinks => "Backlinks",
            Kind::Outgoing => "Outgoing links",
        }
    }

    fn loading(self) -> &'static str {
        match self {
            Kind::Backlinks => "Loading backlinks…",
            Kind::Outgoing => "Loading outgoing links…",
        }
    }

    fn empty(self) -> &'static str {
        match self {
            Kind::Backlinks => "No pages link here.",
            Kind::Outgoing => "This page links to no pages.",
        }
    }
}

pub struct Links {
    cx: AreaCx,
    gate: Gate,
    /// The newest question; answers to older ones are dropped.
    turn: u64,
    /// What the lists are about; they stay while the tab is hidden.
    shown: Option<Subject>,
    similar: Similar,
    ui: Ui,
    _news: Subscription,
}

struct Ui {
    backlinks: Section,
    outgoing: Section,
    similar: section::SimilarSection,
}

#[derive(Debug)]
pub enum Msg {
    /// The open object, the panel or the vault may have changed.
    Look,
    /// Another vault is open.
    Vault,
    /// The index of a vault is ready, or failed: the answers may differ now.
    Index(String),
    Progress(String, SemanticProgress),
    Listed(Kind, u64, Result<Vec<BacklinkEntry>, IndexError>),
    Close(String, Result<Vec<SearchHit>, IndexError>),
    Enable,
    Enabled(Result<(), IndexError>),
    /// Ask for the similar notes again.
    Again,
    Open(String),
}

impl Component for Links {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::ScrolledWindow;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::ScrolledWindow::builder()
            .name("area-knowledge-links")
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();
        let open = {
            let input = input.clone();
            move |uuid: String| input.emit(Msg::Open(uuid))
        };
        let ui = Ui {
            backlinks: Section::new("backlinks", Kind::Backlinks.title(), open.clone()),
            outgoing: Section::new("outgoing", Kind::Outgoing.title(), open.clone()),
            similar: section::SimilarSection::new(open, {
                let input = input.clone();
                move |again| input.emit(if again { Msg::Again } else { Msg::Enable })
            }),
        };
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(6)
            .margin_end(6)
            .build();
        content.append(ui.backlinks.widget());
        content.append(ui.outgoing.widget());
        content.append(ui.similar.widget());
        root.set_child(Some(&content));

        let news = cx.events.subscribe(move |news| match news {
            News::State(Change::Main | Change::Layout) => input.emit(Msg::Look),
            News::State(Change::Vault) => input.emit(Msg::Vault),
            News::Service(AppEvent::IndexReady { vault } | AppEvent::IndexFailed { vault, .. }) => {
                input.emit(Msg::Index(vault.clone()));
            }
            News::Service(AppEvent::Semantic { vault, progress }) => {
                input.emit(Msg::Progress(vault.clone(), *progress));
            }
            _ => {}
        });
        sender.input(Msg::Look);
        let model =
            Links { cx, gate: Gate::default(), turn: 0, shown: None, similar: Similar::default(), ui, _news: news };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::Look => self.look(&sender),
            Msg::Vault => {
                self.similar = Similar::default();
                self.look(&sender);
            }
            Msg::Index(vault) => {
                if let Some(subject) = self.gate.now().filter(|s| s.vault == vault).cloned() {
                    self.load(&subject, &sender);
                }
            }
            Msg::Progress(vault, progress) => {
                if self.is_open(&vault) && self.similar.progressed(progress) {
                    self.ui.similar.show(&self.similar);
                }
            }
            Msg::Listed(kind, turn, answer) => {
                if turn == self.turn {
                    self.show_list(kind, LinkList::from_answer(answer, kind.subject()));
                }
            }
            Msg::Close(page, answer) => {
                let open = self.cx.state.read().page().map(str::to_owned);
                if self.similar.answered(open.as_deref(), &page, answer) {
                    self.ui.similar.show(&self.similar);
                }
            }
            Msg::Enable => self.enable(&sender),
            Msg::Enabled(result) => {
                let worked = result.is_ok();
                self.similar.enabled(result);
                if worked {
                    self.load_similar(&sender);
                }
                self.ui.similar.show(&self.similar);
            }
            Msg::Again => {
                self.load_similar(&sender);
                self.ui.similar.show(&self.similar);
            }
            Msg::Open(uuid) => {
                self.cx.send(AppMsg::CloseDrawers);
                self.cx.send(AppMsg::open(uuid));
            }
        }
    }
}

impl Links {
    fn is_open(&self, vault: &str) -> bool {
        self.cx.state.read().vault.as_deref() == Some(vault)
    }

    /// Load the lists if the tab shows another object than before, or is shown
    /// again.
    fn look(&mut self, sender: &ComponentSender<Self>) {
        let now = {
            let state = self.cx.state.read();
            let seen = state.right_shown && state.panel() == Some(Panel::Links);
            let object = state.open_uuid().zip(state.vault.as_deref()).filter(|_| seen);
            object.map(|(uuid, vault)| Subject { vault: vault.into(), uuid: uuid.into() })
        };
        let Some(subject) = self.gate.turn(now) else { return };
        if self.shown.as_ref() != Some(&subject) {
            for kind in [Kind::Backlinks, Kind::Outgoing] {
                self.show_list(kind, LinkList::Loading);
            }
            self.shown = Some(subject.clone());
        }
        self.load(&subject, sender);
    }

    fn load(&mut self, subject: &Subject, sender: &ComponentSender<Self>) {
        self.turn += 1;
        let turn = self.turn;
        for kind in [Kind::Backlinks, Kind::Outgoing] {
            let Subject { vault, uuid } = subject.clone();
            let input = sender.input_sender().clone();
            count(|r| match kind {
                Kind::Backlinks => r.backlinks += 1,
                Kind::Outgoing => r.outgoing += 1,
            });
            self.cx.ask(
                move |s| match kind {
                    Kind::Backlinks => s.backlinks(&vault, &uuid),
                    Kind::Outgoing => s.outgoing_links(&vault, &uuid),
                },
                move |answer| input.emit(Msg::Listed(kind, turn, answer)),
            );
        }
        self.load_similar(sender);
        self.ui.similar.show(&self.similar);
    }

    /// Ask for the notes close to the open page. Other objects have none.
    fn load_similar(&mut self, sender: &ComponentSender<Self>) {
        let state = self.cx.state.read();
        let page = state.page().map(str::to_owned);
        let vault = state.vault.clone();
        drop(state);
        self.ui.similar.widget().set_visible(page.is_some());
        let Some((page, vault)) = page.zip(vault) else { return };
        self.similar.asked(&page);
        if self.similar.status == Status::Enabling || self.gate.now().is_none() {
            return;
        }
        count(|r| r.similar += 1);
        let input = sender.input_sender().clone();
        let asked = page.clone();
        self.cx.ask(
            move |s| s.similar(&vault, &asked, similar::LIMIT),
            move |answer| input.emit(Msg::Close(page, answer)),
        );
    }

    fn enable(&mut self, sender: &ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        if self.similar.enable() {
            let input = sender.input_sender().clone();
            self.cx
                .ask(move |s| s.embeddings_refresh(&vault).map(drop), move |result| input.emit(Msg::Enabled(result)));
            self.ui.similar.show(&self.similar);
        }
    }

    fn show_list(&self, kind: Kind, list: LinkList) {
        let section = match kind {
            Kind::Backlinks => &self.ui.backlinks,
            Kind::Outgoing => &self.ui.outgoing,
        };
        match list {
            LinkList::Loading => section.say(kind.loading()),
            LinkList::Unavailable(why) => section.say(&why),
            LinkList::Ready(entries) if entries.is_empty() => section.say(kind.empty()),
            LinkList::Ready(entries) => {
                let state = self.cx.state.read();
                let entry = |e: &BacklinkEntry| {
                    let file = state.object(&e.uuid).and_then(|o| o.file.clone());
                    Entry::link(e, file.as_deref())
                };
                section.list(entries.iter().map(entry).collect());
            }
        }
    }
}

impl Entry {
    fn link(entry: &BacklinkEntry, file: Option<&str>) -> Self {
        let view = entry.object_type == ObjectType::View;
        Self {
            uuid: entry.uuid.clone(),
            icon: cerbo_ui::icons::of_object(entry.object_type, Some(file.unwrap_or(&entry.title))),
            title: entry.title.clone(),
            tooltip: if view { format!("View: {}", entry.title) } else { entry.title.clone() },
            spoken: if view { format!("View {}", entry.title) } else { entry.title.clone() },
            score: None,
        }
    }

    fn close(hit: &SearchHit) -> Self {
        let score = similar::percent(hit.score);
        let tooltip = format!("{} ({score} similar)", hit.title);
        Self {
            uuid: hit.uuid.clone(),
            icon: cerbo_ui::icons::NOTE,
            title: hit.title.clone(),
            spoken: tooltip.clone(),
            tooltip,
            score: Some(score),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_ui::icons;

    fn entry(title: &str, object_type: ObjectType, file: Option<&str>) -> Entry {
        Entry::link(&BacklinkEntry { uuid: "object-137".into(), title: title.into(), object_type }, file)
    }

    #[test]
    fn a_link_shows_what_it_leads_to() {
        for (object_type, icon) in [
            (ObjectType::Note, icons::of_object(ObjectType::Note, None)),
            (ObjectType::View, icons::of_object(ObjectType::View, None)),
            (ObjectType::Memory, icons::of_object(ObjectType::Memory, None)),
            (ObjectType::Database, icons::of_object(ObjectType::Database, None)),
        ] {
            assert_eq!(entry("Shelf", object_type, None).icon, icon);
        }
        assert_ne!(entry("Shelf", ObjectType::Memory, None).icon, entry("Shelf", ObjectType::Note, None).icon);
        assert_eq!(entry("Scan", ObjectType::Attachment, Some("scan-137.pdf")).icon, icons::PDF);
    }

    #[test]
    fn only_a_view_says_what_it_is() {
        let page = entry("Berlin", ObjectType::Note, None);
        assert_eq!((page.tooltip.as_str(), page.spoken.as_str()), ("Berlin", "Berlin"));
        let view = entry("Shelf", ObjectType::View, None);
        assert_eq!((view.tooltip.as_str(), view.spoken.as_str()), ("View: Shelf", "View Shelf"));
    }

    #[test]
    fn a_similar_note_says_how_similar() {
        let hit = SearchHit { uuid: "page-137".into(), title: "Berlin".into(), score: 0.137, section: None };
        let entry = Entry::close(&hit);
        assert_eq!((entry.score.as_deref(), entry.tooltip.as_str()), (Some("14%"), "Berlin (14% similar)"));
    }
}
