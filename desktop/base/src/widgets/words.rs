//! What a word is, for the ranking and the word diff.

/// Whether `c` belongs to a word. `char::is_alphanumeric` leaves out signs that
/// stand inside words of Indian scripts, which would cut Hindi words apart.
pub(super) fn is_word(c: char) -> bool {
    let danda = matches!(c, '\u{0964}' | '\u{0965}');
    c.is_alphanumeric() || c == '_' || (('\u{0900}'..='\u{0DFF}').contains(&c) && !danda) || is_accent(c)
}

/// Signs that decomposing splits off a letter: the dots of `ü`, the bow of `й`.
pub(super) fn is_accent(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

/// Chinese and Japanese write no spaces, so there each character is a word.
pub(super) fn stands_alone(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}')
}
