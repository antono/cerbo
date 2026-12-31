//! Writing a page without ever losing a text: neither what was typed, nor
//! what another program wrote meanwhile.

use cerbo_services::{ServiceResult, Services};

/// What to write, and what is known about the page.
#[derive(Debug, Clone)]
pub struct Job {
    pub vault: String,
    pub uuid: String,
    pub text: String,
    /// What the file must still hold; `None` replaces whatever it holds.
    pub base: Option<String>,
    /// The first heading of level 1, when it is not the title yet.
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The file holds this now. `trouble`: why the title is still another one.
    Stored { text: String, renamed: bool, trouble: Option<String> },
    /// Another program wrote this into the file; nothing was saved.
    Changed { disk: String },
}

pub fn run(services: &Services, job: &Job) -> ServiceResult<Outcome> {
    let (vault, uuid) = (&job.vault, &job.uuid);
    if let Some(base) = &job.base {
        let disk = services.page_read(vault, uuid)?;
        if disk != *base && disk != job.text {
            return Ok(Outcome::Changed { disk });
        }
    }
    let mut text = services.page_write(vault, uuid, &job.text)?;
    let Some(title) = &job.title else { return Ok(Outcome::Stored { text, renamed: false, trouble: None }) };
    // The text is in the file already, so this is no failed save: that would
    // take the text for another program's later.
    if let Err(e) = services.object_rename(vault, uuid, title) {
        return Ok(Outcome::Stored { text, renamed: false, trouble: Some(e.message) });
    }
    // Renaming writes the first line anew, without spaces at its end.
    if services.page_read(vault, uuid)? != text {
        text = services.page_write(vault, uuid, &text)?;
    }
    Ok(Outcome::Stored { text, renamed: true, trouble: None })
}

/// The title that `text` gives its page: the first heading of level 1 written
/// with `# `, as it is written. A comment in code is none.
pub fn heading(text: &str, headings: &[cerbo_ui_markdown::Heading]) -> Option<String> {
    headings
        .iter()
        .filter(|h| h.level == 1 && !h.nested)
        .find_map(|h| text.get(h.range.clone())?.trim_start().strip_prefix("# "))
        .map(|t| t.lines().next().unwrap_or("").trim().to_owned())
        .filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(text: &str) -> Option<String> {
        heading(text, &cerbo_ui_markdown::parse(text, true).headings)
    }

    #[test]
    fn the_first_real_heading_names_the_page() {
        assert_eq!(title("# Trip to *Rome* 137 \n\n# Other\n").as_deref(), Some("Trip to *Rome* 137"));
        assert_eq!(title("```sh\n# a comment\n```\n\n# Real\n").as_deref(), Some("Real"));
        assert_eq!(title("```sh\n# only a comment\n```\n"), None);
        assert_eq!(title("## Two\n\ntext\n"), None);
        assert_eq!(title("# \n\n"), None);
        assert_eq!(title("intro\n\n# Later\n").as_deref(), Some("Later"));
    }
}
