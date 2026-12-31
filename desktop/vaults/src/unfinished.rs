//! The bar about a move of a vault that was cut short.

use adw::prelude::*;
use cerbo_core::vault_move::Progress;
use cerbo_ui::{AppMsg, AreaCx};

#[derive(Clone)]
pub struct Unfinished(adw::Banner);

fn text(name: &str, pending: &Progress, problem: Option<&str>) -> String {
    let problem = problem.map(|p| format!(" It failed: {p}")).unwrap_or_default();
    format!("The move of “{name}” from {} to {} was cut short.{problem}", pending.from.display(), pending.to.display())
}

impl Unfinished {
    pub fn new(cx: &AreaCx) -> Self {
        let banner = adw::Banner::builder().name("move-pending").button_label("_Finish Move").use_markup(false).build();
        let app = cx.clone();
        banner.connect_button_clicked(move |_| app.send(AppMsg::FinishMove));
        Self(banner)
    }

    pub fn widget(&self) -> &adw::Banner {
        &self.0
    }

    pub fn show(&self, name: &str, pending: &Progress, problem: Option<&str>) {
        self.0.set_title(&text(name, pending, problem));
        self.0.set_tooltip_text(Some(&format!("Or run cerbo vault move {}", pending.id)));
        self.0.set_button_label(Some("_Finish Move"));
        self.0.set_revealed(true);
    }

    /// Say that the move goes on; the button is away meanwhile.
    pub fn moving(&self, name: &str) {
        self.0.set_title(&format!("Moving “{name}”…"));
        self.0.set_button_label(None);
    }

    pub fn hide(&self) {
        self.0.set_revealed(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cerbo_core::vault_move::State;

    #[test]
    fn says_which_move_and_why_it_failed() {
        let pending =
            Progress { id: "137".into(), from: "/a/Notes".into(), to: "/b/notes.cerbo".into(), state: State::Copied };
        assert_eq!(text("Notes", &pending, None), "The move of “Notes” from /a/Notes to /b/notes.cerbo was cut short.");
        assert!(text("Notes", &pending, Some("the disk is full")).ends_with("It failed: the disk is full"));
    }
}
