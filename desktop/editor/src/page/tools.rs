//! The row of formatting buttons above the text.

use crate::text::format::{insert_link, toggle_lines, toggle_wrap};
use crate::view::Editor;
use adw::prelude::*;
use cerbo_ui::icons;
use cerbo_ui::widgets::icon_button;

pub fn toolbar(view: &Editor) -> gtk::ScrolledWindow {
    let row = gtk::Box::builder().spacing(3).build();
    row.add_css_class("editor-tools");
    let tools = [
        ("bold", icons::BOLD, "Bold (Ctrl+B)"),
        ("italic", icons::ITALIC, "Italic (Ctrl+I)"),
        ("strike", icons::STRIKE, "Strikethrough"),
        ("code", icons::CODE, "Inline Code"),
        ("link", icons::LINK, "Link"),
        ("bullet", icons::LIST, "Bulleted List"),
        ("quote", icons::QUOTE, "Quote"),
    ];
    for (name, icon, tooltip) in tools {
        let button = icon_button(&format!("page-editor-{name}"), icon, tooltip);
        button.add_css_class("flat");
        // The text keeps the focus and its selection.
        button.set_focus_on_click(false);
        button.set_can_focus(false);
        let view = view.clone();
        button.connect_clicked(move |_| {
            let doc = view.doc();
            if !doc.exact {
                return;
            }
            let (text, sel) = (doc.text(), doc.selection());
            view.apply(&match name {
                "bold" => toggle_wrap(&text, sel, "**"),
                "italic" => toggle_wrap(&text, sel, "*"),
                "strike" => toggle_wrap(&text, sel, "~~"),
                "code" => toggle_wrap(&text, sel, "`"),
                "link" => insert_link(&text, sel),
                "bullet" => toggle_lines(&text, sel, "- "),
                _ => toggle_lines(&text, sel, "> "),
            });
            view.text_view().grab_focus();
        });
        row.append(&button);
    }
    let bar = gtk::ScrolledWindow::builder()
        .name("page-format-toolbar")
        .hscrollbar_policy(gtk::PolicyType::External)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&row)
        .build();
    bar.update_property(&[gtk::accessible::Property::Label("Formatting")]);
    bar
}
