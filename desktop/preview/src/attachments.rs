//! The files that belong to the open page. It reads them also while it is
//! hidden, for the number on its tab.

use crate::outline::empty_label;
use adw::prelude::*;
use cerbo_core::object::AttachmentInfo;
use cerbo_services::{AppEvent, ServiceResult};
use cerbo_ui::widgets::icon_button;
use cerbo_ui::{AppMsg, AreaCx, Change, News, Question, Subscription, Viewer, icons, markdown_link};
use relm4::{Component, ComponentParts, ComponentSender};

const NOT_DOWNLOADED: &str = "Its bytes are still on the LFS server; the next sync downloads it";

pub struct Attachments {
    cx: AreaCx,
    pages: gtk::Stack,
    list: gtk::ListBox,
    /// The page the list is of.
    page: Option<String>,
    shown: Vec<AttachmentInfo>,
    /// The newest question: an older answer is dropped.
    asked: u64,
    _news: Subscription,
}

#[derive(Debug)]
pub enum Msg {
    /// Another object is open, maybe.
    Main,
    Load,
    Loaded(u64, ServiceResult<Vec<AttachmentInfo>>),
    CopyLink(usize),
    Open(String),
    /// Uuid and title.
    Delete(String, String),
    Deleted(String, ServiceResult<()>),
}

impl Component for Attachments {
    type Init = AreaCx;
    type Input = Msg;
    type Output = ();
    type CommandOutput = ();
    type Root = adw::Bin;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::Bin::builder().name("attachments-panel").vexpand(true).build()
    }

    fn init(cx: AreaCx, root: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        let list = gtk::ListBox::builder()
            .css_classes(["boxed-list"])
            .selection_mode(gtk::SelectionMode::None)
            .valign(gtk::Align::Start)
            .build();
        for set in [gtk::ListBox::set_margin_top, gtk::ListBox::set_margin_bottom] {
            set(&list, 12);
        }
        list.set_margin_start(12);
        list.set_margin_end(12);
        list.update_property(&[gtk::accessible::Property::Label("Attachments")]);
        let input = sender.input_sender().clone();
        list.connect_row_activated(move |_, row| input.emit(Msg::CopyLink(row.index() as usize)));
        let scroller = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).build();
        let pages = gtk::Stack::new();
        pages.add_named(&empty_label("attachments-empty", "No attachments for this page."), Some("empty"));
        pages.add_named(&empty_label("attachments-loading", "Loading…"), Some("loading"));
        pages.add_named(&scroller, Some("list"));
        root.set_child(Some(&pages));

        let input = sender.input_sender().clone();
        let news = cx.events.subscribe(move |news| match news {
            News::State(Change::Main) => input.emit(Msg::Main),
            // The last one also comes when the bytes of a file were downloaded.
            News::State(Change::Lists)
            | News::Service(
                AppEvent::ObjectFileChanged { .. } | AppEvent::FromDaemon(cerbo_core::rpc::Event::PageChanged { .. }),
            ) => input.emit(Msg::Load),
            _ => {}
        });
        let model = Attachments { cx, pages, list, page: None, shown: Vec::new(), asked: 0, _news: news };
        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, msg: Msg, sender: ComponentSender<Self>, _: &Self::Root) {
        match msg {
            Msg::Main => {
                let page = self.cx.state.read().page().map(str::to_owned);
                if page != self.page {
                    self.page = page;
                    self.show(Vec::new(), &sender);
                    self.pages.set_visible_child_name("loading");
                    self.load(&sender);
                }
            }
            Msg::Load => self.load(&sender),
            Msg::Loaded(number, _) if number != self.asked => {}
            Msg::Loaded(_, Ok(all)) => self.show(all, &sender),
            Msg::Loaded(_, Err(e)) => {
                self.cx.failed("list the attachments", &e);
                self.show(Vec::new(), &sender);
            }
            Msg::CopyLink(index) => {
                let Some(file) = self.shown.get(index) else { return };
                let picture = Viewer::of_file(&file.title) == Some(Viewer::Image)
                    || file.mime_type.as_ref().is_some_and(|m| m.starts_with("image/"));
                self.cx.window.clipboard().set_text(&markdown_link(&file.title, &file.uuid, picture));
                self.cx.toast("Link Copied");
            }
            Msg::Open(uuid) => {
                let Some(vault) = self.cx.state.read().vault.clone() else { return };
                let cx = self.cx.clone();
                self.cx.ask(
                    move |s| s.attachment_open(&vault, &uuid),
                    move |r| {
                        if let Err(e) = r {
                            cx.failed("open the file", &e);
                        }
                    },
                );
            }
            Msg::Delete(uuid, title) => self.delete(uuid, title, sender),
            Msg::Deleted(uuid, result) => {
                match result {
                    Ok(()) => self.cx.send(AppMsg::ReloadLists),
                    Err(e) => self.cx.failed("delete the attachment", &e),
                }
                self.set_busy(&uuid, false);
                self.load(&sender);
            }
        }
    }
}

impl Attachments {
    fn load(&mut self, sender: &ComponentSender<Self>) {
        self.asked += 1;
        let (Some(page), Some(vault)) = (self.page.clone(), self.cx.state.read().vault.clone()) else { return };
        let (number, input) = (self.asked, sender.input_sender().clone());
        self.cx.ask(move |s| s.attachment_list(&vault, &page), move |r| input.emit(Msg::Loaded(number, r)));
    }

    fn show(&mut self, all: Vec<AttachmentInfo>, sender: &ComponentSender<Self>) {
        self.pages.set_visible_child_name(if all.is_empty() { "empty" } else { "list" });
        let key = |a: &AttachmentInfo| (a.uuid.clone(), a.title.clone(), a.not_downloaded);
        // The rows stay when nothing changed, and with them the focus.
        if !all.iter().map(key).eq(self.shown.iter().map(key)) {
            self.list.remove_all();
            all.iter().for_each(|file| self.list.append(&file_row(file, sender)));
        }
        self.shown = all;
        let count = self.shown.len();
        if self.cx.state.read().attachment_count != count {
            self.cx.state.update(Change::Attachments, |s| s.attachment_count = count);
        }
    }

    fn delete(&self, uuid: String, title: String, sender: ComponentSender<Self>) {
        let Some(vault) = self.cx.state.read().vault.clone() else { return };
        let question = Question::new("delete-attachment", "Delete Attachment?", "_Delete")
            .destructive()
            .body(format!("“{title}” will be moved to the vault trash. Links to it in pages stay and stop working."));
        let (cx, row) = (self.cx.clone(), self.row(&uuid));
        relm4::spawn_local(async move {
            if !cx.dialogs.ask(question).await {
                return;
            }
            if let Some(row) = row {
                row.set_sensitive(false);
                row.set_subtitle("Deleting…");
            }
            let id = uuid.clone();
            cx.write(
                move |s| s.attachment_delete(&vault, &id),
                move |r| sender.input_sender().emit(Msg::Deleted(uuid, r)),
            );
        });
    }

    fn row(&self, uuid: &str) -> Option<adw::ActionRow> {
        let index = self.shown.iter().position(|a| a.uuid == uuid)?;
        self.list.row_at_index(index as i32).and_downcast()
    }

    fn set_busy(&self, uuid: &str, busy: bool) {
        if let Some(row) = self.row(uuid) {
            row.set_sensitive(!busy);
            row.set_subtitle("");
        }
    }
}

fn file_row(file: &AttachmentInfo, sender: &ComponentSender<Attachments>) -> adw::ActionRow {
    let icon = match Viewer::of_file(&file.title) {
        Some(Viewer::Image) => icons::PICTURE,
        Some(Viewer::Pdf) => icons::PDF,
        _ => icons::ATTACHMENT,
    };
    let row = adw::ActionRow::builder()
        .name("attachment-item")
        .use_markup(false)
        .title(&file.title)
        .title_lines(2)
        .activatable(true)
        .tooltip_text("Click to copy markdown link")
        .build();
    row.add_prefix(&gtk::Image::from_icon_name(icon));
    let open = icon_button("attachment-open", icons::OPEN_OUTSIDE, "Open With System Default App");
    let delete = icon_button("attachment-delete", icons::DELETE, "Delete Attachment");
    if file.not_downloaded {
        let tag =
            gtk::Label::builder().name("attachment-tag").label("not downloaded").tooltip_text(NOT_DOWNLOADED).build();
        tag.set_css_classes(&["dimmed", "caption"]);
        row.add_suffix(&tag);
        open.set_sensitive(false);
        open.set_tooltip_text(Some("Not downloaded yet: sync to download it"));
    }
    let (input, uuid) = (sender.input_sender().clone(), file.uuid.clone());
    open.connect_clicked(move |_| input.emit(Msg::Open(uuid.clone())));
    let (input, uuid, title) = (sender.input_sender().clone(), file.uuid.clone(), file.title.clone());
    delete.connect_clicked(move |_| input.emit(Msg::Delete(uuid.clone(), title.clone())));
    for button in [&open, &delete] {
        button.set_valign(gtk::Align::Center);
        row.add_suffix(button);
    }
    row
}
