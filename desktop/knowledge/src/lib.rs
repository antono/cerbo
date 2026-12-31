//! Search with the command palette, links, similar notes and the SPARQL console.

mod dialog;
mod links;
mod search;
mod sparql;

pub use links::{Requests, requests};

use cerbo_ui::{AppMsg, Area, AreaCx, AreaId, Panel, Slot};
use relm4::{Component, ComponentController, ComponentParts, ComponentSender, Controller};

/// Opens and closes the area's two windows.
struct Knowledge {
    cx: AreaCx,
    recent: search::Recent,
    last_query: sparql::LastQuery,
    /// The window that is open, or was the last one.
    search: Option<Controller<search::Search>>,
    console: Option<Controller<sparql::Console>>,
}

#[derive(Debug)]
enum Msg {
    App(AppMsg),
    /// The query of the last start was read.
    LastQuery(Option<String>),
}

impl Component for Knowledge {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    // The windows are dialogs; the component itself shows nothing.
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::Box::default()
    }

    fn init(cx: AreaCx, _: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();
        cx.ask_always(
            |s| s.ui_settings(),
            move |r| match r {
                Ok(settings) => input.emit(Msg::LastQuery(settings.last_sparql_query)),
                Err(e) => eprintln!("ui_settings: {e}"),
            },
        );
        let model =
            Knowledge { cx, recent: Default::default(), last_query: Default::default(), search: None, console: None };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, _: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::LastQuery(query) => {
                // A query may have been run by now.
                let mut last = self.last_query.borrow_mut();
                if last.is_none() {
                    *last = query;
                }
            }
            Msg::App(AppMsg::OpenSearch { prefill }) => match &self.search {
                Some(open) if self.cx.dialogs.front().as_deref() == Some(search::NAME) => {
                    open.emit(search::Msg::Prefill(prefill));
                }
                _ => {
                    self.cx.dialogs.close(search::NAME);
                    self.open_search(prefill);
                }
            },
            Msg::App(AppMsg::ToggleSearch { prefill }) => {
                if !self.cx.dialogs.close(search::NAME) {
                    self.open_search(prefill);
                }
            }
            Msg::App(AppMsg::ToggleSparql) => {
                if !self.cx.dialogs.close(sparql::NAME) {
                    let init = sparql::Init { cx: self.cx.clone(), last: self.last_query.clone() };
                    let console = sparql::Console::builder().launch(init).detach();
                    self.cx.dialogs.present(sparql::NAME, console.widget());
                    self.console = Some(console);
                }
            }
            Msg::App(AppMsg::ClearSearchHistory) => {
                let Some(vault) = self.cx.state.read().vault.clone() else { return };
                let cx = self.cx.clone();
                self.cx.write(
                    move |s| s.search_history_clear(&vault),
                    move |r| match r {
                        Ok(()) => cx.toast("Search history cleared"),
                        Err(e) => cx.failed("clear the search history", &e),
                    },
                );
            }
            Msg::App(other) => debug_assert!(false, "not a request for this area: {other:?}"),
        }
    }
}

impl Knowledge {
    fn open_search(&mut self, prefill: String) {
        let init = search::Init { cx: self.cx.clone(), prefill, recent: self.recent.clone() };
        let search = search::Search::builder().launch(init).detach();
        self.cx.dialogs.present(search::NAME, search.widget());
        self.search = Some(search);
    }
}

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    cerbo_ui::style::add(include_str!("style.css"));
    let links = links::Links::builder().launch(cx.clone()).detach();
    let root = Knowledge::builder().launch(cx).detach();
    let inbox = root.sender().clone();
    Area::new(AreaId::Knowledge, move |msg| inbox.emit(Msg::App(msg)))
        .part(Slot::Panel(Panel::Links), links.widget())
        .keep(links)
        .keep(root)
}
