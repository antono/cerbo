//! "Add Selection to Chat Context", "Comment…" and "Add Page to Chat Context" in
//! the menu of a note's text, in the editor and in the preview.

use super::comment::quote_of;
use adw::prelude::*;
use cerbo_core::rpc::PageRef;
use cerbo_ui::{AppMsg, AreaCx, MainView, TextSource};
use gtk::gio;

/// The actions behind [`cerbo_ui::chat_menu`].
pub struct TextMenu {
    cx: AreaCx,
    quote: gio::SimpleAction,
    comment: gio::SimpleAction,
    page: gio::SimpleAction,
}

/// The note whose text is shown, if any.
fn shown_page(cx: &AreaCx) -> Option<PageRef> {
    let s = cx.state.read();
    if !matches!(s.main_view(), MainView::Editor | MainView::Preview) {
        return None;
    }
    let uuid = s.page()?;
    Some(PageRef { path: uuid.into(), title: s.title(uuid).unwrap_or_default().into(), ..Default::default() })
}

impl TextMenu {
    pub fn new(cx: &AreaCx) -> Self {
        let action = |name: &str, run: Box<dyn Fn()>| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(move |_, _| run());
            cx.window.add_action(&action);
            action
        };
        let send = |msg: AppMsg| -> Box<dyn Fn()> {
            let cx = cx.clone();
            Box::new(move || cx.send(msg.clone()))
        };
        let quote = action("chat-quote", send(AppMsg::QuoteSelection));
        let comment = action("chat-comment", send(AppMsg::CommentSelection));
        let of = cx.clone();
        let page = action(
            "chat-page",
            Box::new(move || {
                if let Some(page) = shown_page(&of) {
                    of.send(AppMsg::AddToChat(page));
                }
            }),
        );
        let me = Self { cx: cx.clone(), quote, comment, page };
        me.refresh();
        me
    }

    /// The selection or what the main area shows changed.
    pub fn refresh(&self) {
        let selection = self.cx.selections.current();
        let quotable = selection.as_ref().and_then(quote_of).is_some();
        self.quote.set_enabled(quotable);
        self.comment.set_enabled(quotable);
        self.page.set_enabled(shown_page(&self.cx).is_some());
        // The source of a selection says where its text is: a text view that has
        // no entries of its own gets these.
        if let Some(selection) = selection.filter(|s| matches!(s.source, TextSource::Object { .. }))
            && let Some(view) = selection.anchor.downcast_ref::<gtk::TextView>()
            && view.extra_menu().is_none()
        {
            view.set_extra_menu(Some(&cerbo_ui::chat_menu()));
        }
    }
}
