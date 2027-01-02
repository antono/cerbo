//! What the person is writing to the agent.

use std::ops::Range;

use cerbo_core::rpc::PageRef;
use cerbruno_shell::{Images, widgets};
use rune::TextEdit;

use crate::attachments::{Attachment, Loaded, Room};
use crate::message::{self, Piece};
use crate::queue::{Message, join};

#[derive(Default)]
pub struct Composer {
    /// Pages are pills in it, with their uuid as the id.
    pub edit: TextEdit,
    pub context: Vec<PageRef>,
    pub files: Vec<Attachment>,
    /// Why a file was not added.
    pub problem: Option<String>,
    /// The marked row of the list after `@`.
    pub mention_row: usize,
    /// The `@` whose list the person closed.
    pub mention_closed: Option<usize>,
    next_id: u64,
}

impl Composer {
    pub fn new() -> Composer {
        Composer {
            edit: TextEdit::new("").rich(),
            ..Composer::default()
        }
    }

    /// The text with the pages as links.
    pub fn text(&self) -> String {
        let mut text = String::new();
        let mut end = 0;
        for (at, uuid) in self.edit.pills() {
            text += &self.edit.text[end..at.start];
            text += &message::link(&self.edit.text[at.clone()], uuid);
            end = at.end;
        }
        text + &self.edit.text[end..]
    }

    pub fn is_blank(&self) -> bool {
        widgets::is_blank(&self.edit) && self.context.is_empty() && self.files.is_empty()
    }

    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The message as it is now. It stays here until [`Composer::sent`].
    pub fn message(&mut self) -> Message {
        Message {
            id: self.id(),
            text: self.text(),
            context: self.context.clone(),
            files: self.files.clone(),
        }
    }

    /// `message` is on its way. What came in the meantime stays.
    pub fn sent(&mut self, message: &Message) {
        if self.text() == message.text {
            self.fill("");
        }
        self.context.retain(|item| !message.context.contains(item));
        let gone = |file: &Attachment| message.files.iter().any(|f| f.id == file.id);
        self.files.retain(|file| !gone(file));
        self.problem = None;
    }

    /// Messages that waited come back into the field.
    pub fn take_back(&mut self, waited: Vec<Message>) {
        if waited.is_empty() {
            return;
        }
        let typed = self.message();
        let all = join(waited, typed);
        self.fill(&all.text);
        self.context = all.context;
        self.files = all.files;
    }

    fn fill(&mut self, text: &str) {
        self.edit.set_selection(0, self.edit.text.len());
        self.edit.insert("");
        for piece in message::pieces(text) {
            match piece {
                Piece::Text(text) => self.edit.insert(&text),
                Piece::Page { title, uuid } => self.edit.insert_pill(uuid, &title),
            }
        }
        self.mention_closed = None;
    }

    /// The `@word` the caret is in, unless its list was closed.
    pub fn mention(&self) -> Option<Range<usize>> {
        let (from, to) = self.edit.range();
        let at = (from == to).then(|| message::mention_at(&self.edit.text, to))??;
        let mut pills = self.edit.pills();
        let is_pill = pills.any(|(pill, _)| pill.start < at.end && at.start < pill.end);
        (!is_pill && self.mention_closed != Some(at.start)).then_some(at)
    }

    /// What the person looks for: the `@word` without its `@`, with the part
    /// that the keyboard of a phone has not finished.
    pub fn mentioned(&self, at: &Range<usize>) -> String {
        let unfinished = self.edit.preedit().map_or("", |(word, _)| word);
        format!("{}{unfinished}", &self.edit.text[at.start + 1..at.end])
    }

    /// The text changed: the list starts at its first row again, and a closed
    /// one stays closed only as long as its `@` is there.
    pub fn typed(&mut self) {
        self.mention_row = 0;
        let at = message::mention_at(&self.edit.text, self.edit.range().1);
        let start = at.map(|at| at.start);
        self.mention_closed = self.mention_closed.filter(|closed| start == Some(*closed));
    }

    /// Write the page in place of the `@word`.
    pub fn choose_page(&mut self, uuid: &str, title: &str) {
        if let Some(at) = self.mention() {
            self.edit.replace_with_pill(at, uuid, title);
            self.edit.insert(" ");
        }
    }

    pub fn add_files(&mut self, files: Vec<Loaded>, problem: Option<String>, images: &Images) {
        self.problem = problem;
        let mut room = Room::of(&self.files);
        for file in files {
            // Another file may have come while these were read.
            if let Err(why) = room.take(&file.name, file.bytes.len() as u64) {
                self.problem.get_or_insert(why);
                continue;
            }
            let is_picture = file.mime.starts_with("image/");
            let attachment = Attachment {
                id: self.id(),
                name: file.name,
                mime: file.mime,
                picture: is_picture.then(|| images.load(file.bytes.clone())),
                bytes: file.bytes,
            };
            self.files.push(attachment);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "00000000-0000-4000-8000-000000000137";

    fn typed(text: &str) -> Composer {
        let mut composer = Composer::new();
        composer.edit.insert(text);
        composer
    }

    #[test]
    fn a_chosen_page_is_a_link_in_the_message() {
        let mut composer = typed("compare @ven");
        assert_eq!(composer.mention(), Some(8..12));
        composer.choose_page(UUID, "Vendor [1]");
        assert_eq!(composer.edit.text, "compare Vendor [1] ");
        assert_eq!(composer.mention(), None);
        composer.edit.insert("now");
        let text = format!(r"compare [Vendor \[1\]](cerbo:///{UUID}) now");
        assert_eq!(composer.text(), text);
    }

    #[test]
    fn a_closed_list_stays_closed_for_its_at() {
        let mut composer = typed("@v");
        composer.mention_closed = Some(0);
        assert_eq!(composer.mention(), None);
        composer.edit.insert("en @");
        assert_eq!(composer.mention(), Some(5..6));
    }

    #[test]
    fn only_what_was_sent_goes() {
        let mut composer = typed("first");
        let item = |path: &str| PageRef {
            path: path.into(),
            ..PageRef::default()
        };
        composer.context.push(item("a"));
        let message = composer.message();
        composer.context.push(item("b"));
        composer.sent(&message);
        assert_eq!(composer.edit.text, "");
        assert_eq!(composer.context, [item("b")]);

        let message = composer.message();
        composer.edit.insert("more");
        composer.sent(&message);
        assert_eq!(composer.edit.text, "more");
    }

    #[test]
    fn messages_come_back_with_their_pages_as_pills() {
        let mut composer = typed("typed");
        let text = format!("see {}", message::link("Vendor", UUID));
        composer.take_back(vec![Message {
            text: text.clone(),
            ..Message::default()
        }]);
        assert_eq!(composer.edit.text, "see Vendor\n\ntyped");
        assert_eq!(composer.text(), text + "\n\ntyped");
        assert!(!composer.is_blank());
    }
}
