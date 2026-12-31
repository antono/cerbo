//! The sidebar: the view selector and the filter, temporary objects, and the
//! tree. It owns what is collapsed and hidden, and which view is shown.

use crate::changes::{self, Placed, ViewEdit};
use crate::dialogs;
use crate::drag::{self, Target};
use crate::head::Head;
use crate::keys::{Command, command};
use crate::list::List;
use crate::menus::{self, Menus};
use crate::row::RowButton;
use crate::shown::{OwnView, Shown, key_of_place, node_place, outline};
use crate::temporary::Section;
use crate::text::{self, quoted};
use adw::prelude::*;
use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbo_core::rpc::{Event, TemporaryChange};
use cerbo_core::tree::TreeLayout;
use cerbo_core::view::ViewTree;
use cerbo_services::model::page_tree::{
    Move, Step, TreeKeyAction, TreeRow, build_page_tree, carry_collapsed, move_by, prune_collapsed, reveal_path,
    steppable, tree_key_action, visible_rows,
};
use cerbo_services::model::tree_drag::{drop_at_root, drop_placement};
use cerbo_services::model::view_tree::{build_view_tree, view_to_show};
use cerbo_services::{AppEvent, ServiceResult};
use cerbo_ui::actions::KeyPress;
use cerbo_ui::widgets::context_menu;
use cerbo_ui::{AppMsg, AreaCx, Change, News, Subscription, Toast, Viewer};
use gtk::glib;
use relm4::{Component, ComponentParts, ComponentSender};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;

/// What `ui.toml` remembers of a vault's tree.
#[derive(Debug, Default)]
pub struct Remembered {
    pub collapsed: Vec<String>,
    pub view: Option<String>,
    pub hidden: Vec<String>,
}

#[derive(Debug)]
pub enum Msg {
    App(AppMsg),
    State(Change),
    /// The index answers queries again: those of the view too.
    IndexReady,
    /// The rows came on screen.
    OnScreen,
    Temporary {
        uuid: String,
        change: TemporaryChange,
    },
    Remembered(ServiceResult<Remembered>),
    /// A row was clicked.
    Activate(u32),
    Key(Command),
    /// Move a row past its neighbour; `None` is the one with the focus.
    Step {
        key: Option<String>,
        step: Step,
    },
    Drop {
        row: TreeRow,
        target: Target,
    },
    RemoveNode(String),
    /// A view was made.
    ViewMade(String),
    /// Show or hide a type.
    Show(ObjectType, bool),
    /// Show all types.
    ShowAll,
    /// Expand the folder at the path and those around it.
    Expand(Option<String>),
    /// A folder has a new path: what is collapsed in it stays so.
    FolderMoved {
        from: String,
        to: String,
        placed: Placed,
    },
    Placed {
        result: ServiceResult<Placed>,
        moved: Option<Move>,
    },
    /// `focus`: the row that has the keyboard after the edit.
    ViewEdited {
        result: ServiceResult<ViewTree>,
        focus: Option<String>,
    },
    ViewRead {
        asked: u64,
        uuid: String,
        result: ServiceResult<ViewTree>,
    },
}

impl std::fmt::Debug for Placed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Placed({} objects)", self.objects.len())
    }
}

/// A change of the order that waits for the one before it.
enum Waiting {
    Step(Option<String>, Step),
    Drop(TreeRow, Target),
    Remove(String),
}

pub struct Sidebar {
    cx: AreaCx,
    input: relm4::Sender<Msg>,
    head: Head,
    temporary: Section,
    list: List,
    shown: Shown,
    pages: gtk::Stack,
    failed: adw::StatusPage,
    /// The whole reason under it.
    reason: gtk::Label,
    empty: adw::StatusPage,
    show_all: gtk::Button,
    no_vault: adw::StatusPage,
    add_vault: gtk::Button,
    choose_vault: gtk::Button,

    /// The vault's settings were read.
    ready: bool,
    objects: Vec<ObjectEntry>,
    layout: TreeLayout,
    collapsed: Vec<String>,
    hidden: Vec<ObjectType>,
    /// The own view, as last read.
    view: Option<ViewTree>,
    view_error: Option<String>,
    /// Folders closed in it. Views keep nothing.
    view_collapsed: HashSet<String>,
    /// Older answers than this one are not shown.
    asked: u64,
    /// A view that was just made, until the lists have it. `true`: ask for its
    /// name then.
    next_view: Option<(String, bool)>,
    /// The row to focus once it is there.
    next_focus: Option<String>,
    /// The object that was open last.
    open: Option<String>,
    working: bool,
    waiting: VecDeque<Waiting>,
    _news: Subscription,
}

const LIST: &str = "list";
const EMPTY: &str = "empty";
const NO_VAULT: &str = "no-vault";
const FAILED: &str = "failed";
const LOADING: &str = "loading";

fn status(name: &str, title: &str) -> adw::StatusPage {
    adw::StatusPage::builder().name(name).title(title).css_classes(["compact"]).vexpand(true).build()
}

fn pill(name: &str, label: &str) -> gtk::Button {
    gtk::Button::builder().name(name).label(label).halign(gtk::Align::Center).css_classes(["pill"]).build()
}

impl Component for Sidebar {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = gtk::Box;
    type Widgets = ();

    fn init_root() -> gtk::Box {
        gtk::Box::builder().name("area-tree-sidebar").orientation(gtk::Orientation::Vertical).build()
    }

    fn init(cx: AreaCx, root: gtk::Box, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let input = sender.input_sender().clone();
        let shown = Shown::default();
        let head = Head::new(&cx, &input);
        let temporary = Section::new(&cx);

        let c = cx.clone();
        let list = List::new(
            &shown,
            Rc::new(move |button, row| {
                let folder = |row: &TreeRow| if let TreeRow::Folder(f) = row { Some(f.path.clone()) } else { None };
                let uuid = if let TreeRow::Object(o) = row { Some(o.uuid.clone()) } else { None };
                c.send(match button {
                    RowButton::NewNote => AppMsg::NewNote { folder: folder(row) },
                    RowButton::RenameFolder => AppMsg::AskRenameFolder { path: folder(row).unwrap_or_default() },
                    RowButton::Move => AppMsg::AskMove { uuid },
                    RowButton::Rename => AppMsg::AskRename { uuid },
                    RowButton::Delete => AppMsg::Delete { uuid },
                });
            }),
        );
        let i = input.clone();
        list.view.connect_activate(move |_, position| i.emit(Msg::Activate(position)));
        let i = input.clone();
        list.view.connect_map(move |_| i.emit(Msg::OnScreen));
        // In preview mode plain letters are hotkeys of the page; a focused row
        // has its own.
        list.view.add_css_class("own-letters");
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let i = input.clone();
        keys.connect_key_pressed(move |_, key, code, state| match command(&KeyPress::new(key, code, state)) {
            Some(command) => {
                i.emit(Msg::Key(command));
                glib::Propagation::Stop
            }
            None => glib::Propagation::Proceed,
        });
        list.view.add_controller(keys);

        let parts = drag::Parts::new(&list.scroller);
        let area = parts.overlay.clone();
        let i = input.clone();
        drag::install(parts, &list.scroller, list.finder(), &shown, move |row, target| {
            i.emit(Msg::Drop { row, target })
        });
        let menus = Menus { cx: cx.clone(), shown: shown.clone(), sidebar: input.clone() };
        let (finder, over, s) = (list.finder(), area.downgrade(), shown.clone());
        context_menu(&area, "tree-menu", move |place| {
            let key = match place {
                None => Some(finder.focused()?),
                Some((x, y)) => {
                    let point = gtk::graphene::Point::new(x as f32, y as f32);
                    let y = over.upgrade()?.compute_point(&finder.view()?, &point)?.y();
                    finder.at(y.into()).map(|p| p.key)
                }
            };
            match key {
                Some(key) => Some(menus.of_row(&s.row(&key)?)),
                None => menus.of_space(),
            }
        });

        let pages = gtk::Stack::builder().vexpand(true).vhomogeneous(false).build();
        pages.add_named(&gtk::Box::builder().name("tree-loading").build(), Some(LOADING));
        pages.add_named(&area, Some(LIST));
        let empty = status("tree-empty", "No Pages Yet");
        let menus = Menus { cx: cx.clone(), shown: shown.clone(), sidebar: input.clone() };
        context_menu(&empty, "tree-menu", move |_| menus.of_space());
        let show_all = pill("tree-show-all", "Show All Types");
        let i = input.clone();
        show_all.connect_clicked(move |_| i.emit(Msg::ShowAll));
        empty.set_child(Some(&show_all));
        pages.add_named(&empty, Some(EMPTY));
        let no_vault = status("tree-no-vault", "No Vault");
        let (add_vault, choose_vault) =
            (pill("tree-add-vault", "Add Vault…"), pill("tree-choose-vault", "Choose Vault…"));
        let c = cx.clone();
        add_vault.connect_clicked(move |_| c.send(AppMsg::AddVault));
        let c = cx.clone();
        choose_vault.connect_clicked(move |_| c.send(AppMsg::ToggleVaultSelector));
        let buttons = gtk::Box::new(gtk::Orientation::Vertical, 0);
        buttons.append(&add_vault);
        buttons.append(&choose_vault);
        no_vault.set_child(Some(&buttons));
        pages.add_named(&no_vault, Some(NO_VAULT));
        let failed = status("view-error", "This View Could Not Be Loaded");
        let reason = gtk::Label::builder()
            .name("view-error-reason")
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.0)
            .selectable(true)
            .css_classes(["caption"])
            .build();
        failed.set_child(Some(
            &gtk::Expander::builder().name("view-error-details").label("Details").child(&reason).build(),
        ));
        pages.add_named(&failed, Some(FAILED));

        root.append(&head.root);
        root.append(&temporary.root);
        root.append(&pages);

        let i = input.clone();
        let c = cx.clone();
        let news = cx.events.subscribe(move |news| match news {
            News::State(change) => i.emit(Msg::State(*change)),
            News::Service(AppEvent::IndexReady { vault }) if c.state.read().vault.as_ref() == Some(vault) => {
                i.emit(Msg::IndexReady);
            }
            News::Service(AppEvent::FromDaemon(Event::TemporaryChanged { vault, object, change }))
                if c.state.read().vault.as_ref() == Some(vault) =>
            {
                i.emit(Msg::Temporary { uuid: object.clone(), change: *change });
            }
            _ => {}
        });

        let mut model = Self {
            cx,
            input,
            head,
            temporary,
            list,
            shown,
            pages,
            failed,
            reason,
            empty,
            show_all,
            no_vault,
            add_vault,
            choose_vault,
            ready: false,
            objects: Vec::new(),
            layout: TreeLayout::default(),
            collapsed: Vec::new(),
            hidden: Vec::new(),
            view: None,
            view_error: None,
            view_collapsed: HashSet::new(),
            asked: 0,
            next_view: None,
            next_focus: None,
            open: None,
            working: false,
            waiting: VecDeque::new(),
            _news: news,
        };
        model.enter_vault();
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, _: ComponentSender<Self>, _: &gtk::Box) {
        match msg {
            Msg::App(msg) => self.request(msg),
            Msg::State(change) => self.state_changed(change),
            Msg::IndexReady => self.read_view(),
            Msg::OnScreen => self.focus_next(),
            Msg::Temporary { uuid, change } => self.temporary_changed(uuid, change),
            Msg::Remembered(result) => self.remembered(result),
            Msg::Activate(position) => {
                let row = self.shown.with_rows(|rows| rows.get(position as usize).cloned());
                match row {
                    Some(TreeRow::Folder(f)) => self.toggle(&f.path),
                    Some(TreeRow::Object(o)) if !o.missing => self.open_object(&o.uuid),
                    _ => {}
                }
            }
            Msg::Key(command) => self.key(command),
            Msg::Step { key, step } => self.change(Waiting::Step(key, step)),
            Msg::Drop { row, target } => self.change(Waiting::Drop(row, target)),
            Msg::RemoveNode(key) => self.change(Waiting::Remove(key)),
            Msg::ViewMade(uuid) => {
                self.next_view = Some((uuid, true));
                self.cx.send(AppMsg::ReloadLists);
                self.cx.send(AppMsg::ShowTree);
            }
            Msg::Show(object_type, on) => self.show_type(object_type, on),
            Msg::ShowAll => {
                self.hidden.clear();
                self.filter_changed();
            }
            Msg::Expand(path) => self.expand(path.as_deref()),
            Msg::FolderMoved { from, to, placed } => {
                self.set_collapsed(carry_collapsed(&self.collapsed, &from, &to));
                self.placed(placed);
            }
            Msg::Placed { result, moved } => self.order_changed(result, moved),
            Msg::ViewEdited { result, focus } => {
                self.working = false;
                match result {
                    Ok(view) => {
                        // An answer from before the edit must not undo it on screen.
                        self.asked += 1;
                        if self.list.has_focus() {
                            self.next_focus = focus;
                        }
                        self.view_error = None;
                        self.view = Some(view);
                        self.rebuild();
                    }
                    Err(e) => {
                        self.waiting.clear();
                        self.cx.failed("change the view", &e);
                        self.read_view();
                    }
                }
                self.next_change();
            }
            Msg::ViewRead { asked, uuid, result } => {
                if asked == self.asked && self.own_view().as_ref() == Some(&uuid) {
                    match result {
                        Ok(view) => (self.view, self.view_error) = (Some(view), None),
                        Err(e) => (self.view, self.view_error) = (None, Some(e.to_string())),
                    }
                    self.rebuild();
                }
            }
        }
    }
}

// ── The vault and the lists ─────────────────────────────────────────────────

impl Sidebar {
    fn enter_vault(&mut self) {
        self.ready = false;
        (self.objects, self.layout) = Default::default();
        self.collapsed.clear();
        self.hidden.clear();
        (self.view, self.view_error, self.next_view, self.next_focus, self.open) = Default::default();
        self.view_collapsed.clear();
        self.waiting.clear();
        self.working = false;
        self.asked += 1;
        self.temporary.show(&[], None);
        self.rebuild();
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        let input = self.input.clone();
        self.cx.ask(
            move |s| {
                let settings = s.ui_settings()?;
                Ok(Remembered {
                    collapsed: settings.collapsed_folders.get(&vault).cloned().unwrap_or_default(),
                    view: settings.active_views.get(&vault).cloned(),
                    hidden: s.tree_hidden_types(&vault)?,
                })
            },
            move |result| input.emit(Msg::Remembered(result)),
        );
    }

    fn remembered(&mut self, result: ServiceResult<Remembered>) {
        let remembered = result.unwrap_or_else(|e| {
            self.cx.failed("read the settings of the sidebar", &e);
            Remembered::default()
        });
        self.collapsed = remembered.collapsed;
        self.hidden = types_of(&remembered.hidden);
        self.ready = true;
        if remembered.view.is_some() {
            self.cx.state.update(Change::ActiveView, |s| s.active_view = remembered.view);
        }
        self.lists_changed();
        // The page may have been opened before the settings came.
        self.open = None;
        self.open_changed();
    }

    fn state_changed(&mut self, change: Change) {
        match change {
            Change::Vault => self.enter_vault(),
            Change::Vaults => self.show_page(),
            Change::Lists => self.lists_changed(),
            Change::Main => self.open_changed(),
            Change::ActiveView => {
                self.head.show_view(&self.cx);
                (self.view, self.view_error) = (None, None);
                self.view_collapsed.clear();
                self.waiting.clear();
                self.rebuild();
                self.read_view();
            }
            _ => {}
        }
    }

    fn lists_changed(&mut self) {
        let loaded = {
            let state = self.cx.state.read();
            if state.lists_loaded {
                self.objects = state.objects.clone();
                self.layout = state.layout.clone();
            }
            state.lists_loaded
        };
        if !loaded || !self.ready {
            return;
        }
        let kept = prune_collapsed(&self.collapsed, &self.objects, &self.layout);
        if kept != self.collapsed {
            self.set_collapsed(kept);
        }
        self.check_view();
        self.show_temporary();
        self.head.show_types(&self.objects, &self.hidden);
        self.head.show_view(&self.cx);
        self.rebuild();
        self.read_view();
    }

    /// Leave a view that is gone, enter one that was just made.
    fn check_view(&mut self) {
        let (next, gone) = {
            let state = self.cx.state.read();
            let has = |id: &str| state.views.iter().any(|v| v.uuid == id && !v.default);
            let next = self.next_view.take_if(|(id, _)| has(id));
            (next, state.active_view.as_deref().is_some_and(|id| !has(id)))
        };
        if let Some((view, name_it)) = next {
            self.set_view(Some(view.clone()));
            if name_it {
                dialogs::rename_view(&self.cx, &view);
            }
        } else if gone {
            self.set_view(None);
        }
    }

    fn show_temporary(&self) {
        let (objects, open) = {
            let state = self.cx.state.read();
            let open = state.open_uuid().filter(|_| state.overlay.is_none());
            (state.temporary.clone(), open.map(str::to_owned))
        };
        self.temporary.show(&objects, open.as_deref());
    }

    /// Build the rows again and show what differs.
    fn rebuild(&mut self) {
        let (tree, rows, view) = match (self.own_view(), &self.view) {
            (Some(uuid), Some(view)) => {
                let tree = build_view_tree(&view.nodes);
                let rows = visible_rows(&tree, &self.view_collapsed);
                (tree, rows, Some(OwnView { uuid, nodes: outline(&view.nodes) }))
            }
            // Until it is read there is nothing to show, but it is a view.
            (Some(uuid), None) => (Vec::new(), Vec::new(), Some(OwnView { uuid, nodes: Vec::new() })),
            (None, _) if self.ready => {
                let tree = build_page_tree(&self.objects, &self.layout, &self.hidden);
                let rows = visible_rows(&tree, &self.collapsed.iter().cloned().collect());
                (tree, rows, None)
            }
            (None, _) => Default::default(),
        };
        self.shown.set(tree, rows, view);
        self.shown.with_rows(|rows| self.list.set_rows(rows));
        self.show_page();
        self.focus_next();
    }

    /// Focus the row that waits for it. In a hidden sidebar GTK would give the
    /// focus elsewhere, so there it waits until the rows are on screen.
    fn focus_next(&mut self) {
        if !self.list.view.is_mapped() {
            return;
        }
        let there = self.next_focus.as_ref().and_then(|key| self.list.position(key));
        if let Some(position) = there {
            self.next_focus = None;
            if self.list.has_focus() {
                self.list.focus(position);
            } else {
                self.list.keep_focus(position);
            }
        }
    }

    fn show_page(&self) {
        let (no_vault, known, loaded) = {
            let state = self.cx.state.read();
            (state.vault.is_none(), !state.vaults.is_empty(), state.lists_loaded)
        };
        if no_vault {
            let (title, what) = match known {
                true => ("No Vault Open", "Choose a vault to see what is in it."),
                false => ("No Vault", "Add a vault to get started."),
            };
            self.no_vault.set_title(title);
            self.no_vault.set_description(Some(what));
            self.choose_vault.set_visible(known);
            self.add_vault.set_visible(!known);
        }
        let empty = self.shown.with_rows(<[TreeRow]>::is_empty);
        self.head.root.set_visible(!no_vault);
        self.failed.set_description(self.view_error.as_deref().map(text::view_problem));
        self.reason.set_label(self.view_error.as_deref().unwrap_or_default());
        if empty {
            let (title, why, hidden) = if self.own_view().is_some() {
                ("Nothing in This View", "Add to it from the menu of an object in All Notes.", false)
            } else if self.objects.iter().all(|o| o.object_type == ObjectType::View) {
                ("No Pages Yet", "", false)
            } else {
                ("Everything Is Hidden", "The filter above hides all types of objects in this vault.", true)
            };
            self.show_all.set_visible(hidden);
            self.empty.set_title(title);
            self.empty.set_description(Some(why).filter(|w| !w.is_empty()));
        }
        let waits = !loaded || !self.ready || (self.own_view().is_some() && self.view.is_none());
        self.pages.set_visible_child_name(match () {
            () if no_vault => NO_VAULT,
            () if self.view_error.is_some() => FAILED,
            () if waits => LOADING,
            () if empty => EMPTY,
            () => LIST,
        });
    }

    fn open_changed(&mut self) {
        let (open, folder, covered) = {
            let state = self.cx.state.read();
            let open = state.open_uuid().map(str::to_owned);
            // Only a note makes its folders open; a file or a memory was looked
            // for elsewhere.
            let note = open.as_ref().and_then(|u| state.objects.iter().find(|o| o.uuid == *u));
            let folder = note.filter(|o| o.object_type == ObjectType::Note).and_then(|o| o.virtual_path.clone());
            (open, folder, state.overlay.is_some())
        };
        // The trash and the history have a mark of their own: one at a time.
        let marked = open.as_deref().filter(|_| !covered);
        if open == self.open {
            self.list.set_active(marked);
            self.show_temporary();
            return;
        }
        self.open = open.clone();
        if self.ready && self.own_view().is_none() {
            self.expand(folder.as_deref());
        }
        self.show_temporary();
        if self.list.set_active(marked) {
            self.list.show_active();
        }
    }
}

/// The types a saved list names; a name of another version is ignored.
fn types_of(names: &[String]) -> Vec<ObjectType> {
    ObjectType::ALL.into_iter().filter(|t| names.iter().any(|n| *n == name_of(*t))).collect()
}

/// As `ui.toml` names a type.
fn name_of(object_type: ObjectType) -> String {
    format!("{object_type:?}")
}

// ── Collapsing, the filter, views ───────────────────────────────────────────

impl Sidebar {
    fn toggle(&mut self, path: &str) {
        let open = match self.own_view() {
            Some(_) => self.view_collapsed.contains(path),
            None => self.collapsed.iter().any(|p| p == path),
        };
        self.fold(path, !open);
    }

    fn fold(&mut self, path: &str, close: bool) {
        if self.own_view().is_some() {
            if close {
                self.view_collapsed.insert(path.to_owned());
            } else {
                self.view_collapsed.remove(path);
            }
        } else {
            let mut collapsed = self.collapsed.clone();
            collapsed.retain(|p| p != path);
            if close {
                collapsed.push(path.to_owned());
            }
            self.set_collapsed(collapsed);
        }
        self.rebuild();
    }

    fn set_collapsed(&mut self, collapsed: Vec<String>) {
        if collapsed == self.collapsed {
            return;
        }
        self.collapsed.clone_from(&collapsed);
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        self.save("remember the collapsed folders", move |s| s.set_collapsed_folders(&vault, collapsed));
    }

    fn save(
        &self,
        what: &'static str,
        work: impl FnOnce(&cerbo_services::Services) -> ServiceResult<()> + Send + 'static,
    ) {
        let cx = self.cx.clone();
        self.cx.write(work, move |result| {
            if let Err(e) = result {
                cx.failed(what, &e);
            }
        });
    }

    fn expand(&mut self, path: Option<&str>) {
        let open = reveal_path(&self.collapsed, path);
        if open != self.collapsed {
            self.set_collapsed(open);
            self.rebuild();
        }
    }

    fn show_type(&mut self, object_type: ObjectType, on: bool) {
        self.hidden.retain(|t| *t != object_type);
        if !on {
            self.hidden.push(object_type);
        }
        self.filter_changed();
    }

    /// Remember which types are hidden, and show the others.
    fn filter_changed(&mut self) {
        if let Some(vault) = self.cx.state.read().vault.clone() {
            let names = self.hidden.iter().map(|t| name_of(*t)).collect();
            self.save("remember the filter", move |s| s.set_tree_hidden_types(&vault, names));
        }
        self.head.show_types(&self.objects, &self.hidden);
        self.rebuild();
    }

    /// The view that is shown, when it is not the folder tree.
    fn own_view(&self) -> Option<String> {
        let state = self.cx.state.read();
        view_to_show(state.active_view.as_deref(), &state.views).map(str::to_owned)
    }

    fn set_view(&mut self, view: Option<String>) {
        let (vault, view) = {
            let state = self.cx.state.read();
            let view = view_to_show(view.as_deref(), &state.views).map(str::to_owned);
            if view == state.active_view {
                return;
            }
            (state.vault.clone(), view)
        };
        self.cx.state.update(Change::ActiveView, |s| s.active_view.clone_from(&view));
        if let Some(vault) = vault {
            self.save("remember the view", move |s| s.set_active_view(&vault, view.as_deref()));
        }
    }

    /// Read the shown view again, its queries too. The rows stay meanwhile.
    fn read_view(&mut self) {
        let vault = self.cx.state.read().vault.clone();
        let Some((vault, uuid)) = vault.zip(self.own_view()) else { return };
        self.asked += 1;
        let (asked, input, view) = (self.asked, self.input.clone(), uuid.clone());
        self.cx
            .ask(move |s| s.view_get(&vault, &view), move |result| input.emit(Msg::ViewRead { asked, uuid, result }));
    }
}

// ── Keys ────────────────────────────────────────────────────────────────────

impl Sidebar {
    fn key(&mut self, command: Command) {
        let focused = self.list.focused();
        let row = focused.as_ref().and_then(|k| self.shown.row(k));
        let key = match (command, row) {
            (Command::Tree(key), _) => key,
            (Command::Step(step), Some(_)) => return self.change(Waiting::Step(None, step)),
            (command, Some(row)) => return menus::run(&self.cx, &self.shown, &self.input, command, &row),
            _ => return,
        };
        let action = self.shown.with_rows(|rows| {
            let at = focused.and_then(|k| rows.iter().position(|r| r.key() == k));
            tree_key_action(rows, at, key)
        });
        match action {
            Some(TreeKeyAction::Focus(position)) => self.list.focus(position),
            Some(TreeKeyAction::Collapse(path)) => self.fold(&path, true),
            Some(TreeKeyAction::Expand(path)) => self.fold(&path, false),
            Some(TreeKeyAction::Toggle(path)) => self.toggle(&path),
            Some(TreeKeyAction::Open(uuid)) => {
                let missing = self.shown.with_rows(|rows| {
                    rows.iter().any(|r| matches!(r, TreeRow::Object(o) if o.uuid == uuid && o.missing))
                });
                if !missing {
                    self.open_object(&uuid);
                }
            }
            None => {}
        }
    }

    fn open_object(&self, uuid: &str) {
        self.cx.send(AppMsg::open(uuid));
        self.cx.send(AppMsg::CloseDrawers);
    }

    /// Open the object `by` rows further, round and round.
    fn step(&self, by: i32) {
        let next = {
            let state = self.cx.state.read();
            let inside = |uuid: &str| state.object(uuid).is_some_and(|o| Viewer::of(o).is_some());
            self.shown.with_rows(|rows| {
                let all = steppable(rows, inside);
                let at = state.open_uuid().and_then(|u| all.iter().position(|a| *a == u));
                let count = i32::try_from(all.len()).ok().filter(|n| *n > 0)?;
                let next = match at {
                    Some(at) => (at as i32 + by).rem_euclid(count),
                    None if by > 0 => 0,
                    None => count - 1,
                };
                all.get(next as usize).map(|u| (*u).to_owned())
            })
        };
        if let Some(uuid) = next {
            self.cx.send(AppMsg::open(uuid));
        }
    }
}

// ── Order ───────────────────────────────────────────────────────────────────

impl Sidebar {
    /// Changes of the order are made one by one, each on the tree the one before
    /// it left: a key held down moves the row again and again.
    fn change(&mut self, change: Waiting) {
        self.waiting.push_back(change);
        self.next_change();
    }

    fn next_change(&mut self) {
        while !self.working {
            let Some(change) = self.waiting.pop_front() else { return };
            let done = if self.shown.in_view() { self.edit_view(change) } else { self.edit_tree(change) };
            self.working = done.is_some();
        }
    }

    fn edit_tree(&mut self, change: Waiting) -> Option<()> {
        let placement = match change {
            Waiting::Step(key, step) => {
                let row = self.shown.row(&key.or_else(|| self.list.focused())?)?;
                self.shown.with_tree(|tree| move_by(tree, &row, step))?
            }
            Waiting::Drop(row, target) => {
                let item = row.item();
                match target {
                    Target::End => self.shown.with_tree(|tree| drop_at_root(tree, &item))?,
                    Target::Row { key, zone } => {
                        let target = self.shown.row(&key)?;
                        self.shown.with_tree(|tree| drop_placement(tree, &item, &target, zone))?
                    }
                }
            }
            Waiting::Remove(_) => return None,
        };
        let vault = self.cx.state.read().vault.clone()?;
        let (input, moved) = (self.input.clone(), placement.moved.clone());
        let (epoch, stamp) = (self.cx.epoch.clone(), self.cx.epoch.stamp());
        self.cx.write(
            move |s| changes::place(s, &vault, &placement),
            move |result| {
                if epoch.is_current(stamp) {
                    input.emit(Msg::Placed { result, moved });
                }
            },
        );
        Some(())
    }

    fn order_changed(&mut self, result: ServiceResult<Placed>, moved: Option<Move>) {
        self.working = false;
        match result {
            Ok(placed) => {
                let parent = match &moved {
                    Some(Move::Object { to, .. }) => to.clone(),
                    Some(Move::Folder { from, to }) => {
                        self.set_collapsed(carry_collapsed(&self.collapsed, from, to));
                        to.rsplit_once('/').map(|(parent, _)| parent.to_owned())
                    }
                    None => None,
                };
                self.set_collapsed(reveal_path(&self.collapsed, parent.as_deref()));
                self.placed(placed);
            }
            Err(e) => {
                self.waiting.clear();
                self.cx.failed("move it", &e);
                self.cx.send(AppMsg::ReloadLists);
            }
        }
        self.next_change();
    }

    fn placed(&mut self, placed: Placed) {
        if let Some(text) = changes::left_behind(&placed.failed) {
            self.cx.toast(Toast::new(text).stays());
        }
        (self.objects, self.layout) = (placed.objects, placed.layout);
        self.rebuild();
        self.cx.send(AppMsg::ReloadLists);
    }

    fn edit_view(&mut self, change: Waiting) -> Option<()> {
        let view = self.shown.view()?;
        let folder = |row: &TreeRow| matches!(row, TreeRow::Folder(_));
        let (edit, focus) = match change {
            Waiting::Step(key, step) => {
                let row = self.shown.row(&key.or_else(|| self.list.focused())?)?;
                if !self.shown.can_move(&row, step) {
                    return None;
                }
                let at = node_place(&row)?.to_vec();
                // Its key is its place, so the focus must follow it there.
                let mut then = at.clone();
                let last = then.last_mut()?;
                *last = if step == Step::Up { *last - 1 } else { *last + 1 };
                (ViewEdit::Step(at, step), Some(key_of_place(&then, folder(&row))))
            }
            Waiting::Remove(key) => (ViewEdit::Remove(node_place(&self.shown.row(&key)?)?.to_vec()), None),
            Waiting::Drop(row, target) => (ViewEdit::of_drop(&row, &target, |key| self.shown.row(key))?, None),
        };
        let vault = self.cx.state.read().vault.clone()?;
        let input = self.input.clone();
        let (epoch, stamp) = (self.cx.epoch.clone(), self.cx.epoch.stamp());
        self.cx.write(
            move |s| changes::edit_view(s, &vault, &view, &edit),
            move |result| {
                if epoch.is_current(stamp) {
                    input.emit(Msg::ViewEdited { result, focus });
                }
            },
        );
        Some(())
    }
}

// ── Requests ────────────────────────────────────────────────────────────────

impl Sidebar {
    fn request(&mut self, msg: AppMsg) {
        let cx = self.cx.clone();
        let open = || cx.state.read().open_uuid().map(str::to_owned);
        match msg {
            AppMsg::Reveal { uuid } => self.reveal(uuid),
            AppMsg::RevealFolder { path } => {
                self.set_view(None);
                cx.send(AppMsg::ShowTree);
                // The folder itself stays as it is; those around it open.
                let parent = path.rsplit_once('/').map(|(parent, _)| parent.to_owned());
                self.focus_later(format!("{path}/"), parent.as_deref());
            }
            AppMsg::Step(by) => self.step(by),
            AppMsg::NewNote { folder } => changes::new_note(&cx, folder, self.own_view()),
            AppMsg::NewObject { object_type: ObjectType::View, .. } => self.new_view(),
            AppMsg::NewObject { object_type: ObjectType::Note, folder } => {
                changes::new_note(&cx, folder, self.own_view());
            }
            AppMsg::NewObject { object_type, folder } => changes::new_object(&cx, object_type, folder),
            AppMsg::AskNewFolder { parent } => dialogs::new_folder(&cx, &self.input, &parent),
            AppMsg::AskRename { uuid } => {
                if let Some(uuid) = uuid.or_else(open) {
                    dialogs::rename(&cx, uuid);
                }
            }
            AppMsg::AskMove { uuid } => {
                if let Some(uuid) = uuid.or_else(open) {
                    dialogs::move_object(&cx, &self.input, uuid);
                }
            }
            AppMsg::Delete { uuid } => {
                let Some(uuid) = uuid.or_else(open) else { return };
                let temporary = cx.state.read().temporary.iter().any(|o| o.uuid == uuid);
                if temporary {
                    relm4::spawn_local(changes::discard_temporary(cx, uuid));
                } else {
                    relm4::spawn_local(changes::delete(cx, uuid));
                }
            }
            AppMsg::RestoreObject { uuid } => changes::restore(&cx, uuid),
            AppMsg::AskRenameFolder { path } => dialogs::rename_folder(&cx, &self.input, path),
            AppMsg::SetActiveView { view } => self.show_view(view),
            AppMsg::AskRenameView { view } => {
                if let Some(view) = view.or_else(|| self.own_view()) {
                    dialogs::rename_view(&cx, &view);
                }
            }
            AppMsg::DeleteView { view } => {
                if let Some(view) = view.or_else(|| self.own_view()) {
                    self.delete_view(view);
                }
            }
            AppMsg::AddToView { view, uuid } => changes::add_to_view(&cx, view, uuid),
            AppMsg::SaveTemporary { uuid } => {
                relm4::spawn_local(changes::save_temporary(cx, uuid));
            }
            AppMsg::AskDiscardTemporary { uuid } => {
                relm4::spawn_local(changes::discard_temporary(cx, uuid));
            }
            other => eprintln!("Error: the tree got a message of another area: {other:?}"),
        }
    }

    fn focus_later(&mut self, key: String, folder: Option<&str>) {
        self.expand(folder);
        self.next_focus = Some(key);
        // Shows where the focus went, also after a click.
        self.cx.window.set_focus_visible(true);
        self.rebuild();
    }

    fn reveal(&mut self, uuid: String) {
        self.cx.send(AppMsg::ShowTree);
        let in_view = self.shown.in_view().then(|| {
            self.shown.with_rows(|rows| {
                rows.iter().find(|r| matches!(r, TreeRow::Object(o) if o.uuid == uuid)).map(TreeRow::key)
            })
        });
        if let Some(Some(key)) = in_view {
            return self.focus_later(key, None);
        }
        let Some(object) = self.objects.iter().find(|o| o.uuid == uuid).cloned() else { return };
        self.set_view(None);
        if self.hidden.contains(&object.object_type) {
            let types = object.object_type.info().plural.to_lowercase();
            return self
                .cx
                .toast(format!("The filter of the sidebar hides {types}, so {} is not shown", quoted(&object.title)));
        }
        self.focus_later(uuid, object.virtual_path.as_deref());
    }

    fn show_view(&mut self, view: Option<String>) {
        let known = view.as_ref().is_none_or(|id| self.cx.state.read().views.iter().any(|v| v.uuid == *id));
        if known {
            self.set_view(view);
        } else {
            // One the lists do not have yet.
            self.next_view = view.map(|id| (id, false));
            self.cx.send(AppMsg::ReloadLists);
        }
        self.cx.send(AppMsg::ShowTree);
    }

    fn new_view(&mut self) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        let (cx, input) = (self.cx.clone(), self.input.clone());
        self.cx.write(
            move |s| s.object_create(&vault, ObjectType::View, "Untitled view", None),
            move |result| match result {
                Ok(uuid) => input.emit(Msg::ViewMade(uuid)),
                Err(e) => cx.failed("create the view", &e),
            },
        );
    }

    fn delete_view(&self, view: String) {
        let known = {
            let state = self.cx.state.read();
            let title = state.views.iter().find(|v| v.uuid == view && !v.default).map(|v| v.title.clone());
            state.vault.clone().zip(title)
        };
        let Some((vault, title)) = known else { return };
        let (cx, id) = (self.cx.clone(), view.clone());
        self.cx.write(
            move |s| s.view_delete(&vault, &id),
            move |result| match result {
                Ok(()) => {
                    // The sidebar goes back to all notes when the lists come.
                    cx.send(AppMsg::ReloadLists);
                    let undo = AppMsg::RestoreObject { uuid: view };
                    cx.toast(Toast::new(format!("Moved the view {} to the trash", quoted(&title))).undo(undo));
                }
                Err(e) => cx.failed("delete the view", &e),
            },
        );
    }

    /// An agent made, changed, or finished a temporary object. The app reads the
    /// lists again for all of these.
    fn temporary_changed(&self, uuid: String, change: TemporaryChange) {
        match change {
            TemporaryChange::Created => {
                self.cx.send(AppMsg::ReloadLists);
                self.cx.send(AppMsg::open(uuid));
            }
            TemporaryChange::Changed => {
                let (open, unsaved) = {
                    let state = self.cx.state.read();
                    (state.open_uuid() == Some(&uuid), state.unsaved)
                };
                if open && !unsaved {
                    self.cx.send(AppMsg::ReloadPage { uuid });
                }
            }
            TemporaryChange::Saved | TemporaryChange::Removed => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_filter_reads_what_it_saves() {
        let hidden = [ObjectType::Attachment, ObjectType::Memory];
        let names: Vec<String> = hidden.iter().map(|t| name_of(*t)).collect();
        assert_eq!(names, cerbo_core::ui_settings::DEFAULT_HIDDEN_TYPES);
        assert_eq!(types_of(&names).len(), 2);
        assert!(types_of(&["Product".into()]).is_empty());
    }
}
