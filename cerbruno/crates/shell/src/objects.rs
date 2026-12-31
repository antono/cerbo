//! The index of the open vault: every feature resolves links and names here.

use std::collections::HashMap;

use cerbo_core::object::{ObjectEntry, ObjectType};
use cerbruno_backend::ObjectList;
use rune::Icon;

use crate::icons;

#[derive(Default)]
pub struct Objects {
    all: Vec<ObjectEntry>,
    /// The entries of `all` from here on are temporary.
    temporary: usize,
    by_uuid: HashMap<String, usize>,
    by_title: HashMap<String, Vec<usize>>,
}

impl Objects {
    pub(crate) fn new(list: ObjectList) -> Objects {
        let temporary = list.vault.len();
        let mut all = list.vault;
        all.extend(list.temporary);
        let mut by_title: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, entry) in all.iter().enumerate() {
            by_title
                .entry(entry.title.to_lowercase())
                .or_default()
                .push(i);
        }
        Objects {
            by_uuid: (0..all.len()).map(|i| (all[i].uuid.clone(), i)).collect(),
            all,
            temporary,
            by_title,
        }
    }

    /// Sorted by title, the temporary ones last.
    pub fn iter(&self) -> impl Iterator<Item = &ObjectEntry> {
        self.all.iter()
    }

    pub fn entry(&self, uuid: &str) -> Option<&ObjectEntry> {
        self.by_uuid.get(uuid).map(|&i| &self.all[i])
    }

    /// Every object with this title, whatever its letter case.
    pub fn by_title(&self, title: &str) -> Vec<&ObjectEntry> {
        self.by_title
            .get(&title.to_lowercase())
            .into_iter()
            .flatten()
            .map(|&i| &self.all[i])
            .collect()
    }

    pub fn icon(&self, uuid: &str) -> &'static Icon {
        icons::of(self.entry(uuid).map_or(ObjectType::Note, |e| e.object_type))
    }

    /// The title to show for the object.
    pub fn label(&self, uuid: &str) -> &str {
        match self.entry(uuid) {
            Some(entry) if !entry.title.is_empty() => &entry.title,
            Some(_) => "Untitled",
            None => "Missing object",
        }
    }

    pub fn is_temporary(&self, uuid: &str) -> bool {
        self.by_uuid.get(uuid).is_some_and(|&i| i >= self.temporary)
    }
}
