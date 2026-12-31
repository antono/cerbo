//! The ontology in the main area: reading it, the tree, the schema, the card.

use super::card::{CardEvent, CardView};
use super::dialogs::{self, Saving};
use super::graph::Graph;
use super::model::{LARGE, Schema, Usage, busiest_class, card_of, schema_of};
use super::tree::{Tree, TreeEvent};
use crate::database::write;
use crate::header::Header;
use adw::prelude::*;
use cerbo_core::ontology::OntologyData;
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, Change, News, Subscription, Viewer, WidthClass, icons};
use gtk::{glib, pango};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const TREE: &str = "tree";
const SCHEMA: &str = "schema";

pub struct OntologyView {
    me: Weak<Self>,
    cx: AreaCx,
    root: gtk::Box,
    header: Header,
    tools: Tools,
    about: About,
    stack: gtk::Stack,
    failure: adw::StatusPage,
    /// The tree and the schema.
    pages: gtk::Stack,
    search: gtk::SearchEntry,
    tree: Rc<Tree>,
    split: adw::NavigationSplitView,
    graph: Graph,
    scope: gtk::Button,
    sheet: adw::BottomSheet,
    side: gtk::Box,
    card: CardView,
    /// Where the one card can be.
    places: Places,
    /// The vault and the ontology on screen.
    open: RefCell<Option<(String, String)>>,
    data: RefCell<Option<OntologyData>>,
    usage: RefCell<Usage>,
    selected: RefCell<Option<String>>,
    /// Selected as soon as the vocabulary has it: the class just added.
    awaited: RefCell<Option<String>>,
    /// Without room beside the tree the card covers it, once it is asked for.
    card_open: Cell<bool>,
    /// The schema shows all of a large vocabulary.
    all: Cell<bool>,
    schema: RefCell<Schema>,
    /// The widgets change by themselves, not by the person.
    placing: Cell<bool>,
    news: RefCell<Option<Subscription>>,
}

struct Tools {
    views: adw::ToggleGroup,
    add: gtk::Button,
    labels: Vec<gtk::Label>,
}

/// The lines under the title.
struct About {
    root: gtk::Box,
    prefix: gtk::Label,
    meta: gtk::Label,
    description: gtk::Label,
    warning: adw::Banner,
}

struct Places {
    beside_tree: adw::Bin,
    beside_graph: adw::Bin,
    in_sheet: adw::Bin,
}

fn say(label: &gtk::Label, text: Option<&str>) {
    label.set_label(text.unwrap_or(""));
    label.set_visible(text.is_some_and(|t| !t.is_empty()));
}

fn count(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Of the card beside the graph.
const CARD_WIDTH: i32 = 300;

impl Tools {
    fn new(header: &Header) -> Self {
        let views = adw::ToggleGroup::builder().name("ontology-views").valign(gtk::Align::Center).build();
        views.upcast_ref::<gtk::Widget>().update_property(&[gtk::accessible::Property::Label("View")]);
        let mut labels = Vec::new();
        for (id, icon, title) in [(TREE, icons::LIST, "Tree"), (SCHEMA, icons::CANVAS, "Schema")] {
            let content = gtk::Box::builder().name(format!("ontology-view-{id}")).spacing(6).build();
            content.set_halign(gtk::Align::Center);
            content.append(&gtk::Image::from_icon_name(icon));
            let label = gtk::Label::new(Some(title));
            content.append(&label);
            labels.push(label);
            let toggle = adw::Toggle::builder().name(id).child(&content).build();
            toggle.set_tooltip(title);
            views.add(toggle);
        }
        views.set_active_name(Some(TREE));
        let add = icon_button("ontology-add-type", icons::ADD, "Add a Class to This Ontology");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        content.append(&gtk::Image::from_icon_name(icons::ADD));
        let label = gtk::Label::new(Some("Add Type"));
        content.append(&label);
        labels.push(label);
        add.set_child(Some(&content));
        header.tools().append(&add);
        header.tools().append(&views);
        Self { views, add, labels }
    }
}

impl About {
    fn new() -> Self {
        let line = |name: &str| {
            let label = gtk::Label::builder().name(name).xalign(0.0).wrap(true).visible(false).build();
            label.set_wrap_mode(pango::WrapMode::WordChar);
            label.add_css_class("dimmed");
            label
        };
        let (prefix, meta, description) =
            (line("ontology-prefix"), line("ontology-meta"), line("ontology-description"));
        prefix.add_css_class("monospace");
        // An address is one line, whole in its tooltip.
        prefix.set_wrap(false);
        prefix.set_ellipsize(pango::EllipsizeMode::Middle);
        // A long description must not push the vocabulary off the screen.
        description.set_lines(2);
        description.set_ellipsize(pango::EllipsizeMode::End);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("ontology-about");
        root.append(&meta);
        root.append(&prefix);
        root.append(&description);
        let warning = adw::Banner::builder().name("ontology-warning").use_markup(false).build();
        Self { root, prefix, meta, description, warning }
    }

    fn show(&self, data: Option<&OntologyData>) {
        let Some(data) = data else {
            [&self.prefix, &self.meta, &self.description].into_iter().for_each(|label| say(label, None));
            return self.warning.set_revealed(false);
        };
        let v = &data.vocabulary;
        let mut meta =
            vec![count(v.classes.len(), "class", "classes"), count(v.properties.len(), "property", "properties")];
        meta.extend(data.source.as_deref().filter(|s| !s.is_empty()).map(|source| format!("from {source}")));
        say(&self.meta, Some(&meta.join(" · ")));
        let namespace = data.namespace.as_deref().unwrap_or("");
        let prefix = data.prefix.as_deref().map(|p| format!("{p}: {namespace}"));
        say(&self.prefix, prefix.as_deref());
        self.prefix.set_tooltip_text(prefix.as_deref());
        say(&self.description, v.description.as_deref());
        self.description.set_tooltip_text(v.description.as_deref());
        if let Some(warning) = &data.warning {
            self.warning.set_title(&format!("This ontology has no readable vocabulary. {warning}"));
        }
        self.warning.set_revealed(data.warning.is_some());
    }
}

/// The buttons over the schema.
fn zoom_buttons(graph: &Graph) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.set_widget_name("ontology-zoom");
    root.add_css_class("osd");
    root.add_css_class("canvas-zoom");
    root.set_halign(gtk::Align::End);
    root.set_valign(gtk::Align::End);
    root.set_margin_end(12);
    root.set_margin_bottom(12);
    let on = |button: gtk::Button, run: fn(&Graph)| {
        let graph = graph.downgrade();
        button.connect_clicked(move |_| graph.upgrade().iter().for_each(run));
        root.append(&button);
    };
    on(icon_button("ontology-zoom-out", icons::ZOOM_OUT, "Zoom Out"), |g| g.zoom_by(1.0 / 1.2));
    on(icon_button("ontology-zoom-in", icons::ZOOM_IN, "Zoom In"), |g| g.zoom_by(1.2));
    on(icon_button("ontology-zoom-fit", icons::ZOOM_FIT, "Fit the Schema into View"), Graph::fit);
    root
}

impl OntologyView {
    pub fn new(cx: &AreaCx) -> Rc<Self> {
        let view = Rc::new_cyclic(|me: &Weak<Self>| {
            let header = Header::new(cx, icons::ONTOLOGY);
            let tools = Tools::new(&header);
            let about = About::new();

            // The tree and, beside or over it, the card.
            let search = gtk::SearchEntry::builder()
                .name("ontology-search")
                .placeholder_text("Search Classes and Properties")
                .search_delay(0)
                .build();
            let heard = me.clone();
            let tree = Tree::new(move |event| {
                let Some(me) = heard.upgrade() else { return };
                match event {
                    TreeEvent::Selected(iri) => me.choose(&iri, false),
                    TreeEvent::Opened(iri) => me.choose(&iri, true),
                }
            });
            let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
            list.add_css_class("ontology-list");
            list.append(&search);
            list.append(tree.widget());
            let places =
                Places { beside_tree: adw::Bin::new(), beside_graph: adw::Bin::new(), in_sheet: adw::Bin::new() };
            let split = adw::NavigationSplitView::builder()
                .sidebar(&adw::NavigationPage::new(&list, "Classes"))
                .content(&adw::NavigationPage::new(&places.beside_tree, "Selected Term"))
                .min_sidebar_width(260.0)
                .max_sidebar_width(480.0)
                .sidebar_width_fraction(0.5)
                .build();

            // The schema with the card beside it or in a sheet over it.
            let heard = me.clone();
            let graph = Graph::new(move |iri| {
                if let Some(me) = heard.upgrade() {
                    // The graph does not move under the pointer.
                    me.select(iri, true);
                }
            });
            let scope = gtk::Button::builder()
                .name("ontology-schema-scope")
                .halign(gtk::Align::Start)
                .margin_start(12)
                .margin_top(6)
                .margin_bottom(6)
                .visible(false)
                .build();
            let over = gtk::Overlay::builder().name("ontology-schema").child(&graph).hexpand(true).build();
            over.add_overlay(&zoom_buttons(&graph));
            let side = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            side.append(&gtk::Separator::new(gtk::Orientation::Vertical));
            places.beside_graph.set_width_request(CARD_WIDTH);
            // Long names wrap in the card instead of taking the graph's room.
            let held = adw::Clamp::builder()
                .maximum_size(CARD_WIDTH)
                .tightening_threshold(CARD_WIDTH)
                .child(&places.beside_graph)
                .build();
            held.set_hexpand(false);
            side.append(&held);
            side.set_hexpand(false);
            // The button has a row of its own: over the graph it covers classes.
            let schema = gtk::Box::new(gtk::Orientation::Vertical, 0);
            schema.append(&scope);
            schema.append(&over);
            let beside = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            beside.append(&schema);
            beside.append(&side);
            let sheet = adw::BottomSheet::builder()
                .content(&beside)
                .sheet(&places.in_sheet)
                .modal(false)
                .full_width(true)
                .build();

            let pages = gtk::Stack::builder().vexpand(true).build();
            pages.add_named(&split, Some(TREE));
            pages.add_named(&sheet, Some(SCHEMA));
            let failure = adw::StatusPage::builder().name("ontology-failure").icon_name(icons::ERROR).build();
            failure.set_title("Could Not Open the Ontology");
            let shown = gtk::Box::new(gtk::Orientation::Vertical, 0);
            shown.append(&about.root);
            shown.append(&about.warning);
            shown.append(&pages);
            let stack = gtk::Stack::new();
            stack.add_named(&adw::Spinner::new(), Some("loading"));
            stack.add_named(&shown, Some("ontology"));
            stack.add_named(&failure, Some("failure"));

            let heard = me.clone();
            let card = CardView::new(move |event| {
                let Some(me) = heard.upgrade() else { return };
                match event {
                    CardEvent::Term(iri) => me.choose(&iri, true),
                    CardEvent::Page(uuid) => me.cx.send(AppMsg::open(uuid)),
                    CardEvent::Closed => me.close_card(),
                }
            });
            let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
            root.set_widget_name("ontology-viewer");
            root.append(header.widget());
            root.append(&stack);
            Self {
                me: me.clone(),
                cx: cx.clone(),
                root,
                header,
                tools,
                about,
                stack,
                failure,
                pages,
                search,
                tree,
                split,
                graph,
                scope,
                sheet,
                side,
                card,
                places,
                open: RefCell::default(),
                data: RefCell::default(),
                usage: RefCell::default(),
                selected: RefCell::default(),
                awaited: RefCell::default(),
                card_open: Cell::new(false),
                all: Cell::new(false),
                schema: RefCell::default(),
                placing: Cell::new(false),
                news: RefCell::default(),
            }
        });
        view.listen();
        view
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.root
    }

    fn listen(&self) {
        let me = self.me.clone();
        let news = self.cx.events.subscribe(move |news| {
            let Some(me) = me.upgrade() else { return };
            match news {
                News::State(Change::Main | Change::Vault) => me.follow(),
                News::State(Change::Layout) => me.place_card(),
                News::State(Change::Lists) => me.read(false),
                News::State(Change::Theme) => me.graph.queue_draw(),
                News::State(Change::Zoom) => {
                    // After the new font size has reached the widgets.
                    let graph = me.graph.downgrade();
                    glib::idle_add_local_once(move || graph.upgrade().iter().for_each(Graph::measure_again));
                }
                _ => {}
            }
        });
        self.news.replace(Some(news));
        let on = |run: fn(&Self)| {
            let me = self.me.clone();
            move || me.upgrade().iter().for_each(|me| run(me))
        };
        let run = on(Self::show_page);
        self.tools.views.connect_active_notify(move |_| run());
        let run = on(Self::add_type);
        self.tools.add.connect_clicked(move |_| run());
        let run = on(Self::change_scope);
        self.scope.connect_clicked(move |_| run());
        let run = on(|me| me.tree.search(&me.search.text()));
        self.search.connect_search_changed(move |_| run());
        let run = on(|me| me.search.set_text(""));
        self.search.connect_stop_search(move |_| run());
        // Swiped or dragged away.
        let run = on(|me| {
            if !me.placing.get() && me.split.is_collapsed() && !me.split.shows_content() {
                me.card_open.set(false);
            }
        });
        self.split.connect_show_content_notify(move |_| run());
        let run = on(|me| {
            if !me.placing.get() && !me.sheet.is_open() {
                me.card_open.set(false);
            }
        });
        self.sheet.connect_open_notify(move |_| run());
        self.show_card();
        self.place_card();
    }

    // ── What is open ───────────────────────────────────────────────────────

    fn follow(&self) {
        let (vault, shown) = {
            let state = self.cx.state.read();
            (state.vault.clone(), state.shown.clone().filter(|s| s.viewer == Some(Viewer::Ontology)))
        };
        let now = vault.zip(shown.as_ref().map(|s| s.uuid.clone()));
        if *self.open.borrow() == now {
            return;
        }
        self.open.replace(now.clone());
        self.data.replace(None);
        self.usage.replace(Usage::new());
        self.selected.replace(None);
        self.awaited.replace(None);
        self.card_open.set(false);
        self.all.set(false);
        self.schema.replace(Schema::default());
        self.graph.show(Schema::default(), false);
        self.graph.select(None);
        self.about.show(None);
        self.search.set_text("");
        self.tools.add.set_visible(false);
        self.tools.views.set_active_name(Some(TREE));
        self.show_card();
        self.place_card();
        let (Some((vault, uuid)), Some(shown)) = (now, shown) else { return };
        let title = self.cx.state.read().title(&uuid).unwrap_or_default().to_owned();
        self.header.show(&vault, &uuid, &title, shown.edit_title);
        self.stack.set_visible_child_name("loading");
        self.read(true);
    }

    fn is_open(&self, asked: &(String, String)) -> bool {
        self.open.borrow().as_ref() == Some(asked)
    }

    /// Read the vocabulary, then which pages use it, which takes longer.
    fn read(&self, first: bool) {
        let Some(asked) = self.open.borrow().clone() else { return };
        let (vault, uuid) = asked.clone();
        let me = self.me.clone();
        self.cx.ask(
            move |s| s.ontology_read(&vault, &uuid),
            move |answer| {
                let Some(me) = me.upgrade().filter(|me| me.is_open(&asked)) else { return };
                match answer {
                    Ok(data) => {
                        me.show(data);
                        me.read_usage(asked);
                    }
                    // What is on screen stays when it cannot be read again.
                    Err(e) if first => {
                        me.failure.set_description(Some(&glib::markup_escape_text(&e.to_string())));
                        me.stack.set_visible_child_name("failure");
                    }
                    Err(_) => {}
                }
            },
        );
    }

    fn read_usage(&self, asked: (String, String)) {
        let (vault, uuid) = asked.clone();
        let me = self.me.clone();
        self.cx.ask(
            move |s| s.ontology_usage(&vault, &uuid),
            move |answer| {
                // Without an index there are no counts; the vocabulary stands.
                let (Some(me), Ok(usage)) = (me.upgrade().filter(|me| me.is_open(&asked)), answer) else { return };
                if *me.usage.borrow() != usage {
                    me.usage.replace(usage.clone());
                    me.tree.set_usage(usage);
                    me.show_card();
                }
            },
        );
    }

    fn show(&self, data: OntologyData) {
        let first = self.data.borrow().is_none();
        self.stack.set_visible_child_name("ontology");
        if self.data.borrow().as_ref() == Some(&data) {
            return;
        }
        self.about.show(Some(&data));
        self.tools.add.set_visible(data.vault_owned);
        self.tree.show(&data, first);
        let known = |iri: &String| card_of(&data, iri, &Usage::new()).is_some();
        let lost = self.selected.borrow().as_ref().is_some_and(|iri| !known(iri));
        let added = self.awaited.borrow().clone().filter(known);
        if lost {
            self.selected.replace(None);
            self.tree.select(None);
            self.graph.select(None);
        }
        self.data.replace(Some(data));
        self.show_card();
        self.show_schema(first);
        if let Some(added) = added {
            self.awaited.replace(None);
            self.search.set_text("");
            self.choose(&added, true);
        }
        self.place_card();
    }

    // ── What is selected ───────────────────────────────────────────────────

    /// Select a term from anywhere but the graph, which then brings it into
    /// view.
    fn choose(&self, iri: &str, opens: bool) {
        if self.select(iri, opens) {
            self.graph.reveal(iri);
        }
    }

    /// Select a term everywhere; `false` if it was selected. With `opens` its
    /// card is also shown where it covers the tree or the graph.
    fn select(&self, iri: &str, opens: bool) -> bool {
        let same = self.selected.borrow().as_deref() == Some(iri);
        if opens {
            self.card_open.set(true);
        }
        if !same {
            self.selected.replace(Some(iri.to_owned()));
            self.show_card();
            self.graph.select(Some(iri));
            // Around another class there are other classes.
            self.show_schema(true);
        }
        self.tree.select(Some(iri));
        self.place_card();
        !same
    }

    fn show_card(&self) {
        let (data, selected) = (self.data.borrow(), self.selected.borrow());
        let card = data.as_ref().zip(selected.as_deref()).and_then(|(d, iri)| card_of(d, iri, &self.usage.borrow()));
        let state = self.cx.state.read();
        self.card.show(card.as_ref(), |uuid| state.title(uuid).map(str::to_owned));
    }

    fn close_card(&self) {
        self.card_open.set(false);
        self.place_card();
    }

    /// Beside the tree or the graph, or over it on a narrow window.
    fn place_card(&self) {
        let narrow = self.cx.state.read().width == WidthClass::Narrow;
        let schema = self.is_schema();
        let places = &self.places;
        let place = match (schema, narrow) {
            (false, _) => &places.beside_tree,
            (true, false) => &places.beside_graph,
            (true, true) => &places.in_sheet,
        };
        self.placing.set(true);
        if place.child().is_none() {
            for place in [&places.beside_tree, &places.beside_graph, &places.in_sheet] {
                place.set_child(None::<&gtk::Widget>);
            }
            place.set_child(Some(self.card.widget()));
        }
        self.side.set_visible(!narrow);
        self.card.set_leaves(narrow && !schema, narrow && schema);
        self.tools.labels.iter().for_each(|label| label.set_visible(!narrow));
        let covers = narrow && self.card_open.get() && self.selected.borrow().is_some();
        self.split.set_collapsed(narrow);
        self.split.set_show_content(covers && !schema);
        self.sheet.set_open(covers && schema);
        self.placing.set(false);
    }

    // ── The schema ─────────────────────────────────────────────────────────

    fn is_schema(&self) -> bool {
        self.tools.views.active_name().is_some_and(|name| name == SCHEMA)
    }

    /// The tree or the schema, as the switch says.
    fn show_page(&self) {
        let schema = self.is_schema();
        self.pages.set_visible_child_name(if schema { SCHEMA } else { TREE });
        if !schema {
            self.card_open.set(false);
            return self.place_card();
        }
        let start = {
            let (data, selected) = (self.data.borrow(), self.selected.borrow());
            data.as_ref().filter(|d| d.vocabulary.classes.len() > LARGE && selected.is_none()).and_then(busiest_class)
        };
        match start {
            // The neighbourhood is of a class: say of which.
            Some(iri) => self.choose(&iri, false),
            None => self.show_schema(true),
        }
        self.place_card();
    }

    /// Bring the graph up to date while it is on screen; with `fit` a changed
    /// schema is shown as a whole.
    fn show_schema(&self, fit: bool) {
        let data = self.data.borrow();
        let Some(data) = data.as_ref().filter(|_| self.is_schema()) else { return };
        let classes = data.vocabulary.classes.len();
        self.scope.set_visible(classes > LARGE);
        let label =
            if self.all.get() { "Show Neighbourhood".to_owned() } else { format!("Show All {classes} Classes") };
        self.scope.set_label(&label);
        let schema = schema_of(data, self.selected.borrow().as_deref(), self.all.get());
        if *self.schema.borrow() != schema {
            let fit = fit || self.schema.borrow().nodes.is_empty();
            self.schema.replace(schema.clone());
            self.graph.show(schema, fit);
        }
    }

    fn change_scope(&self) {
        self.all.set(!self.all.get());
        self.show_schema(true);
    }

    // ── A new class ────────────────────────────────────────────────────────

    fn add_type(&self) {
        let data = self.data.borrow();
        let (Some(data), Some((vault, uuid))) = (data.as_ref(), self.open.borrow().clone()) else { return };
        let (me, cx) = (self.me.clone(), self.cx.clone());
        let selected = self.selected.borrow().clone();
        dialogs::add_type(&self.cx, data, selected.as_deref(), move |new| -> Saving {
            let (me, cx, vault, uuid) = (me.clone(), cx.clone(), vault.clone(), uuid.clone());
            Box::pin(async move {
                let asked = (vault.clone(), uuid.clone());
                let iri = write(&cx, move |s| s.ontology_add_type(&vault, &uuid, &new)).await?;
                if let Some(me) = me.upgrade().filter(|me| me.is_open(&asked)) {
                    me.awaited.replace(Some(iri));
                    me.read(false);
                }
                Ok(())
            })
        });
    }
}
