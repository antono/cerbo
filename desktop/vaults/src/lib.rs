//! Vaults (which there are, how one is opened, added, moved and removed) and
//! their git: status, commits, sync, history and conflicts.

mod button;
mod clone;
mod forms;
mod git;
mod import;
mod info;
mod names;
mod new_vault;
mod opening;
mod remote_url;
mod selector;
mod unfinished;
mod vaults;

use cerbo_ui::{Area, AreaCx, AreaId, Slot};

/// Build the area's widgets. The app calls it once, at start.
pub fn launch(cx: AreaCx) -> Area {
    let git = git::launch(&cx);
    let vaults = vaults::Vaults::new(&cx);
    let inbox = {
        let (git, vaults) = (git.clone(), vaults.clone());
        move |msg| {
            if let Some(msg) = git.handle(msg) {
                vaults.handle(msg);
            }
        }
    };
    let area = Area::new(AreaId::Vaults, inbox)
        .part(Slot::SidebarTitle, &button::build(&cx))
        .part(Slot::Banner, vaults.unfinished());
    git.parts(area)
}
