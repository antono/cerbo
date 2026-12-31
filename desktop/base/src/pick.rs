//! Files and folders chosen by the person, with `GtkFileDialog`.

use crate::AreaCx;
use gtk::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Folder,
    File,
    Files,
    /// A place for a new file, with this name offered.
    Save {
        name: String,
    },
}

/// `title` is a verb phrase in Header Capitalization: "Add Vault".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub what: What,
    pub title: String,
    /// Where the dialog starts; the system decides without it.
    pub start: Option<PathBuf>,
    /// A name and file suffixes, `("Pictures", ["png", "jpg"])`.
    pub filter: Option<(String, Vec<String>)>,
}

impl Pick {
    pub fn new(what: What, title: impl Into<String>) -> Self {
        Self { what, title: title.into(), start: None, filter: None }
    }

    pub fn start(mut self, folder: impl Into<PathBuf>) -> Self {
        self.start = Some(folder.into());
        self
    }

    pub fn filter(mut self, name: &str, suffixes: &[&str]) -> Self {
        self.filter = Some((name.into(), suffixes.iter().map(|s| (*s).into()).collect()));
        self
    }
}

type Answer = Box<dyn Fn(&Pick) -> Vec<PathBuf>>;

thread_local! {
    static ANSWER: RefCell<Option<Answer>> = const { RefCell::new(None) };
}

/// Answer every pick with `answer` instead of a dialog. Only the test driver
/// calls it: no test can work the system's file dialog.
pub fn answer_with(answer: impl Fn(&Pick) -> Vec<PathBuf> + 'static) {
    ANSWER.set(Some(Box::new(answer)));
}

impl AreaCx {
    /// Let the person choose. Empty when they cancelled; more than one path
    /// only for [`What::Files`]. An error of the dialog becomes a toast.
    pub async fn pick(&self, pick: Pick) -> Vec<PathBuf> {
        let answered = ANSWER.with_borrow(|a| a.as_ref().map(|a| a(&pick)));
        if let Some(paths) = answered {
            return paths;
        }
        let dialog = gtk::FileDialog::builder().title(&pick.title).modal(true).build();
        if let Some(start) = &pick.start {
            dialog.set_initial_folder(Some(&gio::File::for_path(start)));
        }
        if let Some((name, suffixes)) = &pick.filter {
            let filter = gtk::FileFilter::new();
            filter.set_name(Some(name));
            suffixes.iter().for_each(|s| filter.add_suffix(s));
            dialog.set_filters(Some(&gio::ListStore::from_iter([filter])));
        }
        let window = Some(&self.window);
        let one = |r: Result<gio::File, glib::Error>| r.map(|f| f.path().into_iter().collect());
        let result: Result<Vec<PathBuf>, glib::Error> = match &pick.what {
            What::Folder => one(dialog.select_folder_future(window).await),
            What::File => one(dialog.open_future(window).await),
            What::Save { name } => {
                dialog.set_initial_name(Some(name));
                one(dialog.save_future(window).await)
            }
            What::Files => dialog
                .open_multiple_future(window)
                .await
                .map(|files| files.iter::<gio::File>().flatten().filter_map(|f| f.path()).collect()),
        };
        match result {
            Ok(paths) => paths,
            Err(e) if e.matches(gtk::DialogError::Dismissed) || e.matches(gtk::DialogError::Cancelled) => Vec::new(),
            Err(e) => {
                self.toast(format!("Could not open the file dialog: {}", e.message()));
                Vec::new()
            }
        }
    }
}
