use super::{Action, ActionRegistry, Scope};

/// The sections of the shortcuts dialog, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HelpGroup {
    General,
    Navigation,
    Sidebar,
    Preview,
    Editor,
    /// Canvas, database and other viewers.
    Viewers,
}

impl HelpGroup {
    const ALL: [HelpGroup; 6] = [
        HelpGroup::General,
        HelpGroup::Navigation,
        HelpGroup::Sidebar,
        HelpGroup::Preview,
        HelpGroup::Editor,
        HelpGroup::Viewers,
    ];

    fn title(self) -> &'static str {
        match self {
            HelpGroup::General => "General",
            HelpGroup::Navigation => "Navigation",
            HelpGroup::Sidebar => "Sidebar",
            HelpGroup::Preview => "Preview",
            HelpGroup::Editor => "Write Mode",
            HelpGroup::Viewers => "Viewers",
        }
    }

    fn of(action: &Action) -> Self {
        match action.hotkey.as_ref().map(|k| k.scope) {
            _ if action.id.starts_with("nav.") || action.id.starts_with("panel.") => HelpGroup::Navigation,
            Some(Scope::Preview) => HelpGroup::Preview,
            _ => HelpGroup::General,
        }
    }
}

pub(super) struct Row {
    group: HelpGroup,
    accel: String,
    text: String,
}

impl ActionRegistry {
    /// List keys that a widget handles itself, like the arrows in the tree.
    /// `accel` in GTK's spelling, several separated by spaces: `"Down j"`.
    /// Actions with a hotkey are listed by themselves.
    pub fn contribute_help(&self, group: HelpGroup, accel: &str, text: &str) {
        self.help.borrow_mut().push(Row { group, accel: accel.into(), text: text.into() });
    }

    fn help_rows(&self, group: HelpGroup) -> Vec<(String, String)> {
        let actions = self.all();
        let of_actions = actions.iter().filter(|a| HelpGroup::of(a) == group).filter_map(|a| {
            let accels: Vec<String> = a.hotkeys().map(|k| k.accel()).collect();
            (!accels.is_empty()).then(|| (accels.join(" "), a.help.unwrap_or(a.id).to_owned()))
        });
        let own = self.help.borrow();
        of_actions.chain(own.iter().filter(|r| r.group == group).map(|r| (r.accel.clone(), r.text.clone()))).collect()
    }

    /// The dialog with every key of the app; the shell presents it.
    pub fn shortcuts_dialog(&self) -> adw::ShortcutsDialog {
        let dialog = adw::ShortcutsDialog::new();
        for group in HelpGroup::ALL {
            let rows = self.help_rows(group);
            if rows.is_empty() {
                continue;
            }
            let section = adw::ShortcutsSection::new(Some(group.title()));
            for (accel, text) in rows {
                section.add(adw::ShortcutsItem::new(&text, &accel));
            }
            dialog.add(section);
        }
        dialog
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hotkey_is_listed_with_a_text() {
        let reg = ActionRegistry::standard();
        for action in reg.all().iter().filter(|a| a.hotkey.is_some()) {
            assert!(action.help.is_some(), "{} has a hotkey and no help text", action.id);
        }
        reg.contribute_help(HelpGroup::Sidebar, "Down j", "Next row");
        assert_eq!(reg.help_rows(HelpGroup::Sidebar), [("Down j".to_owned(), "Next row".to_owned())]);
        let rows = reg.help_rows(HelpGroup::Navigation);
        assert!(rows.contains(&("<Control>backslash F9".into(), "Show or hide the sidebar".into())), "{rows:?}");
    }
}
