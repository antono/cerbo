//! The Attachments tab: the files the open page uses.

use std::sync::Arc;

use cerbo_core::object::{self, AttachmentInfo};
use cerbruno_shell::{
    Badge, BadgeKind, Colors, Confirm, Event, Flush, Lane, Shell, Tab, Toast, icons, message,
    widgets,
};
use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{IconButton, IconButtonVariant, Kit, KitCx};

use crate::syntax::extension;

pub const TAB: Tab = Tab {
    id: "attachments",
    title: "Attachments",
    icon: &icons::PAPERCLIP,
    order: 1,
    badge,
    view,
};

#[derive(Default)]
pub struct Attachments {
    page: Option<String>,
    /// `None` until they were read.
    all: Option<Vec<AttachmentInfo>>,
}

/// The attachments that go to the trash.
#[derive(Default)]
pub struct Deletes {
    /// Until git is done with the files.
    waiting: Vec<String>,
    /// Each one that runs has a copy.
    running: Arc<()>,
}

fn badge(s: &Shell) -> Option<Badge> {
    let count = s.facts().attachments;
    let s = if count == 1 { "" } else { "s" };
    (count > 0).then(|| Badge {
        kind: BadgeKind::Count(count),
        label: format!("{count} attachment{s}"),
    })
}

pub fn on_event(s: &mut Shell, event: &Event) {
    match event {
        Event::Opened(target) => {
            let page = target.uuid().filter(|_| s.doc_for(target).is_some());
            let page = page.map(str::to_owned);
            if s.get::<Attachments>().page != page {
                s.facts_mut().attachments = 0;
                s.insert(Attachments { page, all: None });
            }
            read(s);
        }
        Event::DocSaved(_) | Event::ObjectsChanged | Event::FilesChanged(_) => read(s),
        Event::VaultClosing => s.insert(Attachments::default()),
        _ => {}
    }
}

fn read(s: &mut Shell) {
    let Some(page) = s.get::<Attachments>().page.clone() else {
        return;
    };
    s.spawn_vault(
        Lane::Files,
        move |_, vault| (object::attachment_infos(&vault.ctx_for(&page), &page), page),
        |s, (found, page), _| {
            if s.get::<Attachments>().page.as_ref() != Some(&page) {
                return;
            }
            match found {
                Ok(all) => {
                    s.facts_mut().attachments = all.len();
                    s.get_mut::<Attachments>().all = Some(all);
                }
                // A page that was just deleted has none.
                Err(_) if s.objects().entry(&page).is_none() => {}
                Err(e) => s.fail("Could not read the attachments", e),
            }
        },
    );
}

/// How a page shows the attachment `name`, or links to it.
fn reference(name: &str, uuid: &str) -> String {
    let label = name
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    let is_shown = extension(name)
        .is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"].contains(&e.as_str()));
    let mark = if is_shown { "!" } else { "" };
    format!("{mark}[{label}](cerbo:///{uuid})")
}

fn view(s: &Shell, cx: &mut Cx<Shell>, _: &mut Vec<El>) -> El {
    let k = cx.kit();
    match &s.get::<Attachments>().all {
        None => message(&k, "Loading...", ""),
        Some(all) if all.is_empty() => message(&k, "No attachments for this page.", ""),
        Some(all) => col()
            .w_full()
            .padding(8.0)
            .gap(4.0)
            .role("list")
            .label("Attachments")
            .children(all.iter().map(|a| line(a, &k))),
    }
}

fn line(attachment: &AttachmentInfo, k: &Kit) -> El {
    let AttachmentInfo {
        uuid,
        title,
        not_downloaded,
        ..
    } = attachment.clone();
    let markdown = reference(&title, &uuid);
    let name = row()
        .key(format!("read-attachment-{uuid}"))
        .role("button")
        .label(title.clone())
        .help("Click to copy markdown link")
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .min_h(widgets::target(k, 0.0))
        .gap(8.0)
        .center_y()
        .child(icon(&icons::FILE, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(
            text(title.clone())
                .font(k.ty.text_small)
                .color(k.c.text_base)
                .truncate(),
        )
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            tx.copy(markdown.clone());
            s.toast(Toast {
                title: "Markdown link copied".into(),
                ..Toast::default()
            });
        });
    let missing = not_downloaded.then(|| {
        text("not downloaded")
            .font(k.ty.small)
            .color(k.c.text_muted)
            .help("Its bytes are still on the LFS server; the next sync downloads it")
            .nowrap()
    });
    let button = |mark, label: &str| {
        IconButton::new(mark)
            .variant(IconButtonVariant::Ghost)
            .label(label)
            .help(label)
    };
    let to_open = uuid.clone();
    let open = match not_downloaded {
        true => button(
            &icons::EXTERNAL_LINK,
            "Not downloaded yet: sync to download it",
        )
        .disabled(true),
        false => button(&icons::EXTERNAL_LINK, "Open with system default app")
            .on_press(move |s: &mut Shell| s.open_outside(to_open.clone())),
    };
    let delete = button(&icons::TRASH2, "Delete attachment")
        .on_press(move |s: &mut Shell, tx: &mut Tx| ask_delete(s, &uuid, &title, tx));
    row()
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(4.0)
        .center_y()
        .radius(k.radius.sm)
        .hover_fill(k.ext::<Colors>().accent)
        .child(name)
        .children(missing)
        .child(open.build(k))
        .child(delete.build(k))
}

fn ask_delete(s: &mut Shell, uuid: &str, title: &str, tx: &mut Tx) {
    s.close_dialogs(tx);
    let ask = Confirm {
        title: "Delete attachment?".into(),
        text: format!(
            "\"{title}\" will be moved to the vault trash. Links to it in pages stay and stop working."
        ),
        yes: "Delete".into(),
        danger: true,
    };
    let uuid = uuid.to_owned();
    s.confirm(ask, move |s, _| delete(s, uuid));
}

fn delete(s: &mut Shell, uuid: String) {
    s.get_mut::<Deletes>().waiting.push(uuid);
    delete_waiting(s);
}

pub fn delete_waiting(s: &mut Shell) {
    if s.saves_held() {
        return;
    }
    let deletes = s.get_mut::<Deletes>();
    let running = deletes.running.clone();
    for uuid in std::mem::take(&mut deletes.waiting) {
        let running = running.clone();
        s.spawn_vault(
            Lane::Files,
            move |_, vault| object::attachment_delete(&vault.ctx(), &uuid),
            move |s, deleted, tx| {
                drop(running);
                match deleted {
                    Ok(()) => {
                        s.reload_objects();
                        s.written(tx);
                    }
                    Err(e) => s.fail("Could not delete the attachment", e),
                }
            },
        );
    }
}

pub fn flush(s: &mut Shell, _: &mut Tx) -> Flush {
    delete_waiting(s);
    let deletes = s.get::<Deletes>();
    if deletes.waiting.is_empty() && Arc::strong_count(&deletes.running) == 1 {
        Flush::Clean
    } else {
        Flush::Saving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_shown_and_other_files_linked() {
        assert_eq!(
            reference("a [1].PNG", "137"),
            "![a \\[1\\].PNG](cerbo:///137)"
        );
        assert_eq!(reference("paper.pdf", "137"), "[paper.pdf](cerbo:///137)");
        assert_eq!(reference(".png", "137"), "[.png](cerbo:///137)");
    }
}
