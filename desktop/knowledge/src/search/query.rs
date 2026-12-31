//! The search field's text: its first character chooses what is searched.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Titles of all objects.
    Objects,
    /// The text of pages, after a `?`.
    Text,
    /// The app's actions, after a `>`.
    Commands,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Objects, Mode::Text, Mode::Commands];

    pub fn of(query: &str) -> Self {
        match query.chars().next() {
            Some('>') => Mode::Commands,
            Some('?') => Mode::Text,
            _ => Mode::Objects,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Mode::Objects => "objects",
            Mode::Text => "text",
            Mode::Commands => "commands",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Objects => "Objects",
            Mode::Text => "Text",
            Mode::Commands => "Commands",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Mode::Objects => "Search pages, databases, files…",
            Mode::Text => "Search the text of pages…",
            Mode::Commands => "Run a command…",
        }
    }

    /// The field's name for assistive technology.
    pub fn field_name(self) -> &'static str {
        match self {
            Mode::Objects => "Search objects",
            Mode::Text => "Search text",
            Mode::Commands => "Search commands",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Mode::Objects => "",
            Mode::Text => "?",
            Mode::Commands => ">",
        }
    }
}

/// What is searched for: the text without the prefix, trimmed.
pub fn term(query: &str) -> &str {
    query.strip_prefix(Mode::of(query).prefix()).unwrap_or(query).trim()
}

/// The text after another mode was chosen: what was typed stays.
pub fn with_mode(query: &str, mode: Mode) -> String {
    let text = match Mode::of(query) {
        Mode::Objects => query,
        now => query.strip_prefix(now.prefix()).unwrap_or(query).trim_start(),
    };
    format!("{}{text}", mode.prefix())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_says_what_it_searches() {
        for (mode, placeholder, name) in [
            (Mode::Objects, "Search pages, databases, files…", "Search objects"),
            (Mode::Text, "Search the text of pages…", "Search text"),
            (Mode::Commands, "Run a command…", "Search commands"),
        ] {
            assert_eq!((mode.placeholder(), mode.field_name()), (placeholder, name));
        }
    }

    #[test]
    fn the_first_character_is_the_mode() {
        for (query, mode) in [
            ("", Mode::Objects),
            ("boiler", Mode::Objects),
            ("a?", Mode::Objects),
            (">", Mode::Commands),
            (">theme", Mode::Commands),
            ("?", Mode::Text),
            ("?boiler", Mode::Text),
        ] {
            assert_eq!(Mode::of(query), mode, "{query}");
        }
    }

    #[test]
    fn the_term_has_no_prefix_and_keeps_its_case() {
        assert_eq!(term(">  SPARQL "), "SPARQL");
        assert_eq!(term("?  Boiler service "), "Boiler service");
        assert_eq!(term(">"), "");
        assert_eq!(term(" 137 "), "137");
    }

    #[test]
    fn switching_changes_only_the_prefix() {
        for (query, mode, expected) in [
            ("theme", Mode::Commands, ">theme"),
            ("> theme", Mode::Objects, "theme"),
            (">", Mode::Objects, ""),
            (">137", Mode::Commands, ">137"),
            ("137", Mode::Objects, "137"),
            ("boiler", Mode::Text, "?boiler"),
            ("?boiler", Mode::Objects, "boiler"),
            ("?boiler", Mode::Commands, ">boiler"),
            (">theme", Mode::Text, "?theme"),
            ("?137", Mode::Text, "?137"),
        ] {
            assert_eq!(with_mode(query, mode), expected, "{query}");
        }
    }
}
