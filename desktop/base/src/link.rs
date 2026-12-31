/// A Markdown link to an object, as Cerbo writes it into pages:
/// `[Berlin](cerbo:///<uuid>)`; with `picture`, `![…](…)`.
pub fn markdown_link(title: &str, uuid: &str, picture: bool) -> String {
    let mut text = String::with_capacity(title.len());
    for c in title.chars() {
        if matches!(c, '\\' | '[' | ']') {
            text.push('\\');
        }
        text.push(c);
    }
    format!("{}[{text}]({})", if picture { "!" } else { "" }, cerbo_core::uri::local(uuid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_in_a_title_are_escaped() {
        assert_eq!(markdown_link("a [137] b.txt", "u", false), r"[a \[137\] b.txt](cerbo:///u)");
        assert_eq!(markdown_link("photo.png", "u", true), "![photo.png](cerbo:///u)");
    }
}
