//! Making objects. They get a name like "Untitled" at once and can then be
//! renamed; only a folder asks first.

use cerbo_core::object::{self, ObjectType};
use cerbruno_shell::{Event, How, Mode, Shell, Target};
use rune::Tx;

use crate::dialogs;
use crate::moves;
use crate::state::{self, Tree};
use crate::{views, writes};

/// An object that was just made and waits for its name.
#[derive(Default)]
pub struct Fresh {
    /// Its title is edited once it is open.
    open: Option<String>,
    /// What was asked for last, and where. Asked for again while it is still
    /// being made, it is the same one.
    asked: Option<(ObjectType, Option<String>)>,
    /// A view: the dialog for its name opens once it is in the list.
    view: Option<String>,
}

fn title(kind: ObjectType) -> String {
    match kind {
        ObjectType::Note => "Untitled".to_owned(),
        kind => format!("Untitled {}", kind.label().to_lowercase()),
    }
}

pub fn object(s: &mut Shell, kind: ObjectType, folder: Option<String>, tx: &mut Tx) {
    s.close_dialogs(tx);
    let folder = folder.filter(|f| !f.is_empty());
    let view = s.get::<Tree>().shown_view().map(|v| v.uuid.clone());
    let view = view.filter(|_| kind == ObjectType::Note);
    let mode = if kind == ObjectType::Note {
        Mode::Write
    } else {
        s.mode()
    };
    // What is typed from now on is for the new object, not for the open page.
    let typed = mode == Mode::Write && kind != ObjectType::View;
    let asked = Some((kind, folder.clone()));
    if typed && s.awaits_new_object() && s.get::<Fresh>().asked == asked {
        return;
    }
    s.get_mut::<Fresh>().asked = asked;
    // The rows of the view are old until it has the note.
    s.get_mut::<Tree>().busy |= view.is_some();
    let hold = typed.then(|| s.hold_typing(tx));
    writes::write(
        s,
        move |vault| {
            let ctx = vault.ctx();
            // A new view has no queries that would have to be tried.
            let run = |_: &str| Ok(Vec::new());
            let uuid = object::object_create_typed(&ctx, kind, &title(kind), folder, &run)?;
            let add = |nodes: Vec<_>| Ok(views::appended(&nodes, &uuid));
            let added = view.map_or(Ok(()), |view| moves::change_view(&ctx, &view, add));
            Ok((uuid, added))
        },
        move |s, made, tx| {
            let _hold = hold;
            let (uuid, added) = match made {
                Ok(made) => made,
                Err(e) => {
                    s.get_mut::<Fresh>().asked = None;
                    return s.fail("Could not create it", e);
                }
            };
            if kind == ObjectType::View {
                s.get_mut::<Fresh>().view = Some(uuid.clone());
                return state::show_view(s, Some(uuid), tx);
            }
            if let Err(e) = added {
                s.fail("Could not change the view", e);
            }
            s.get_mut::<Fresh>().open = Some(uuid.clone());
            s.open_in(Target::object(uuid), How::Push, mode, tx);
        },
    );
}

/// The new object is open: its title is next.
pub fn opened(s: &mut Shell, target: &Target, tx: &mut Tx) {
    s.get_mut::<Fresh>().asked = None;
    let fresh = s.get_mut::<Fresh>().open.take();
    if fresh.is_some() && target.uuid() == fresh.as_deref() {
        s.emit(Event::EditTitle, tx);
    }
}

pub fn listed(s: &mut Shell, tx: &mut Tx) {
    let Some(uuid) = s.get::<Fresh>().view.clone() else {
        return;
    };
    if s.objects().entry(&uuid).is_some() {
        s.get_mut::<Fresh>().view = None;
        dialogs::rename_object(s, &uuid, tx);
    }
}
