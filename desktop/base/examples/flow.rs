//! The message flow in one small component, the pattern every area follows.
//! `desktop/e2e/tests/flow.rs` presses its buttons.
//!
//! ```text
//! button ──> Msg::Count ──> cx.ask ──> (background) ──> Msg::Counted ──> label
//! button ──> AppMsg::Toast ──> owner: shell ──> toast
//! toast  ──> "Undo" ──> AppMsg ──> owner: this area's inbox ──> Msg::App
//! AppState changes ──> News::State ──> Msg::ModeChanged ──> label
//! ```

use adw::prelude::*;
use cerbo_ui::actions::{Action, Hotkey};
use cerbo_ui::{AppMsg, Area, AreaCx, AreaId, Change, MainView, Mode, News, Slot, Subscription, Toast, icons};
use relm4::{Component, ComponentController, ComponentParts, ComponentSender};

struct Flow {
    cx: AreaCx,
    count: usize,
    counted: gtk::Label,
    mode: gtk::Label,
    /// Dropping it would end the news.
    _news: Subscription,
}

#[derive(Debug)]
enum Msg {
    Count,
    /// The answer from the background.
    Counted(usize),
    SayIt,
    ModeChanged,
    /// A request from another area.
    App(AppMsg),
}

impl Component for Flow {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> Self::Root {
        gtk::Box::builder()
            .name("area-tree-flow")
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let button = |name: &str, label: &str, msg: fn() -> Msg| {
            let button = gtk::Button::builder().name(name).label(label).build();
            let input = sender.input_sender().clone();
            button.connect_clicked(move |_| input.emit(msg()));
            root.append(&button);
        };
        button("flow-count", "Count in the Background", || Msg::Count);
        button("flow-toast", "Say It", || Msg::SayIt);
        let counted = gtk::Label::builder().name("flow-counted").label("Not counted").build();
        let mode = gtk::Label::builder().name("flow-mode").label("preview").build();
        root.append(&counted);
        root.append(&mode);

        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| {
            if let News::State(Change::Mode) = news {
                input.emit(Msg::ModeChanged);
            }
        });
        cx.actions.contribute(
            Action::new("flow.write", "Write Something", icons::EDIT, AppMsg::SetMode(Mode::Write))
                .hotkey(Hotkey::named(&["m"]).ctrl().alt()),
            None,
        );
        ComponentParts { model: Flow { cx, count: 0, counted, mode, _news: news }, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::Count => {
                let (count, input) = (self.count, sender.input_sender().clone());
                self.cx.ask(move |_| count + 137, move |answer| input.emit(Msg::Counted(answer)));
            }
            Msg::Counted(count) => {
                self.count = count;
                self.counted.set_label(&format!("Counted to {count}"));
            }
            Msg::SayIt => self.cx.toast(Toast::new("Said it").undo(AppMsg::Step(-1))),
            Msg::ModeChanged => {
                let write = self.cx.state.read().mode == Mode::Write;
                self.mode.set_label(if write { "write" } else { "preview" });
            }
            Msg::App(msg) => self.counted.set_label(&format!("Asked for {msg:?}")),
        }
    }
}

fn launch(cx: AreaCx) -> Area {
    let flow = Flow::builder().launch(cx).detach();
    let root = flow.widget().clone();
    let inbox = flow.sender().clone();
    Area::new(AreaId::Tree, move |msg| inbox.emit(Msg::App(msg))).part(Slot::Main(MainView::Empty), &root).keep(flow)
}

fn main() {
    cerbo_test_driver::standalone::run(AreaId::Tree, launch);
}
