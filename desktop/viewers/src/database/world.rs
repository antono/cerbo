//! The vault around the open database, read for its cells and changed by them.

use super::around::{Around, ClassPages, Vocabulary, classes_of, vocabulary_of};
use cerbo_core::database::Database;
use cerbo_core::object::ObjectType;
use cerbo_services::{ServiceError, ServiceResult, Services};
use cerbo_ui::AreaCx;
use cerbo_ui::pick::{Pick, What};
use gtk::glib;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How often a class is asked for again while the index is busy.
pub const TRIES: usize = 5;

pub struct World {
    pub cx: AreaCx,
    pub vault: String,
    /// The database: a file added from a cell comes into its folder.
    pub database: String,
    around: RefCell<Rc<Around>>,
    /// The pages or their classes are known better now.
    changed: Box<dyn Fn()>,
    /// The lists of values that are open now: they follow as well.
    lists: RefCell<Vec<Weak<dyn Fn()>>>,
}

/// Change something in order with all other changes, and wait for it.
pub async fn write<T: Send + 'static>(
    cx: &AreaCx,
    work: impl FnOnce(&Services) -> ServiceResult<T> + Send + 'static,
) -> Result<T, String> {
    let (answer, answered) = relm4::channel();
    cx.write(work, move |result| answer.emit(result));
    match answered.recv().await {
        Some(result) => result.map_err(|e: ServiceError| e.to_string()),
        None => Err("The program is ending.".into()),
    }
}

impl World {
    pub fn new(cx: &AreaCx, vault: &str, database: &str, changed: impl Fn() + 'static) -> Rc<Self> {
        let me = Rc::new(Self {
            cx: cx.clone(),
            vault: vault.into(),
            database: database.into(),
            around: RefCell::default(),
            changed: Box::new(changed),
            lists: RefCell::default(),
        });
        me.read_lists();
        me
    }

    pub fn around(&self) -> Rc<Around> {
        self.around.borrow().clone()
    }

    fn change(&self, change: impl FnOnce(&mut Around)) {
        let mut around = (*self.around()).clone();
        change(&mut around);
        self.around.replace(Rc::new(around));
        (self.changed)();
        self.tell_lists();
    }

    /// Call `renew` when the pages or their classes change, as long as the
    /// caller keeps it.
    pub fn follow(&self, renew: &Rc<dyn Fn()>) {
        self.lists.borrow_mut().push(Rc::downgrade(renew));
    }

    fn tell_lists(&self) {
        self.lists.borrow_mut().retain(|list| list.strong_count() > 0);
        let open: Vec<Rc<dyn Fn()>> = self.lists.borrow().iter().filter_map(|list| list.upgrade()).collect();
        open.iter().for_each(|renew| renew());
    }

    /// Titles of pages and attachments from the app's lists.
    pub fn read_lists(&self) {
        let state = self.cx.state.read();
        let named = |only: &dyn Fn(&cerbo_core::object::ObjectEntry) -> bool| {
            state.objects.iter().filter(|o| only(o)).map(|o| (o.uuid.clone(), o.title.clone())).collect::<Vec<_>>()
        };
        let mut around = (*self.around()).clone();
        around.pages = named(&|o| o.has_page);
        around.files = named(&|o| o.object_type == ObjectType::Attachment);
        drop(state);
        self.around.replace(Rc::new(around));
        self.tell_lists();
    }

    /// Ask which pages are of the classes that columns are narrowed to.
    pub fn read_classes(self: &Rc<Self>, data: &Database) {
        classes_of(data).into_iter().for_each(|class| self.read_class(class, TRIES));
    }

    pub fn read_class(self: &Rc<Self>, class: String, tries: usize) {
        let me = self.clone();
        relm4::spawn_local(async move {
            for left in (0..=tries).rev() {
                let (vault, name) = (me.vault.clone(), class.clone());
                let answer = me.cx.wait(move |s| s.pages_of_class(&vault, &name)).await;
                let pages = match answer {
                    Ok(found) => ClassPages {
                        uuids: found.pages.into_iter().map(|p| p.uuid).collect(),
                        filtered: found.filtered,
                        note: found.note,
                    },
                    Err(e) => ClassPages { note: Some(e.to_string()), ..ClassPages::default() },
                };
                let known = pages.filtered;
                let before = me.around().classes.get(&class).cloned();
                // A busy index takes back what is known only at the last try.
                let counts = known || left == 0 || !before.as_ref().is_some_and(|b| b.filtered);
                if counts && before.as_ref() != Some(&pages) {
                    me.change(|around| drop(around.classes.insert(class.clone(), pages)));
                }
                // Another vault may be open by now; then nobody waits for it.
                if known || left == 0 || me.cx.state.read().open_uuid() != Some(me.database.as_str()) {
                    return;
                }
                glib::timeout_future(Duration::from_secs(1)).await;
            }
        });
    }

    /// Make a page of a class; answers its cell value.
    pub async fn create_page(self: &Rc<Self>, title: String, class: String) -> Result<String, String> {
        let (vault, name, of) = (self.vault.clone(), title.clone(), class.clone());
        let uuid = write(&self.cx, move |s| s.page_create_of_class(&vault, &name, &of, None)).await?;
        self.change(|around| {
            around.pages.push((uuid.clone(), title));
            around.classes.entry(class.clone()).or_default().uuids.push(uuid.clone());
        });
        self.read_class(class, TRIES);
        Ok(format!("cerbo:///{uuid}"))
    }

    /// Ask for a file and add it as an attachment; answers its cell value, or
    /// none when the person chose none.
    pub async fn add_file(self: &Rc<Self>) -> Result<Option<String>, String> {
        let Some(path) = self.cx.pick(Pick::new(What::File, "Add a File")).await.into_iter().next() else {
            return Ok(None);
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (vault, database) = (self.vault.clone(), self.database.clone());
        let uuid = write(&self.cx, move |s| s.attachment_add(&vault, Some(&database), &path)).await?;
        self.change(|around| around.files.push((uuid.clone(), name)));
        Ok(Some(format!("cerbo:///{uuid}")))
    }

    /// The classes and properties of every ontology of the vault. One that
    /// cannot be read is left out.
    pub async fn vocabulary(&self) -> Vocabulary {
        let ontologies: Vec<String> = {
            let state = self.cx.state.read();
            state.objects.iter().filter(|o| o.object_type == ObjectType::Ontology).map(|o| o.uuid.clone()).collect()
        };
        let vault = self.vault.clone();
        let read = self.cx.wait(move |s| {
            let read: Vec<_> = ontologies.iter().filter_map(|uuid| s.ontology_read(&vault, uuid).ok()).collect();
            Ok::<_, ServiceError>(vocabulary_of(&read))
        });
        read.await.unwrap_or_default()
    }
}
