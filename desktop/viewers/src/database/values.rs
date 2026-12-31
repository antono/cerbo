//! How a stored cell is shown and how a typed one is stored. The rules of the
//! types are core's; here is only what a person reads and writes.

use super::around::Around;
use cerbo_core::database::{Column, Database, expected_value, page_link_uuid};
use cerbo_ui::widgets::DateValue;
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use regex::Regex;
use std::sync::LazyLock;

// ── Duration ───────────────────────────────────────────────────────────────

static DURATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^P(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d+)?)S)?)?$")
        .expect("a pattern")
});
static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+):([0-5]\d)$").expect("a pattern"));

/// Years, months, weeks, days, hours, minutes and seconds, as written.
fn duration_parts(iso: &str) -> Option<[Option<&str>; 7]> {
    let found = DURATION.captures(iso).filter(|_| iso != "P" && !iso.ends_with('T'))?;
    Some(std::array::from_fn(|i| found.get(i + 1).map(|m| m.as_str())))
}

/// `PT2H30M` is "2 h 30 min". Anything else comes back as it is.
pub fn duration_words(iso: &str) -> String {
    let Some(parts) = duration_parts(iso) else { return iso.into() };
    let units = ["y", "mo", "w", "d", "h", "min", "s"];
    let words = parts.iter().zip(units).filter_map(|(n, unit)| Some(format!("{} {unit}", (*n)?)));
    words.collect::<Vec<_>>().join(" ")
}

/// What the editor starts with: `2:30` for whole hours and minutes.
pub fn duration_input(iso: &str) -> String {
    let Some([None, None, None, None, hours, minutes, seconds]) = duration_parts(iso) else { return iso.into() };
    let number = |text: Option<&str>| text.and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
    if number(seconds) != 0.0 || (hours.is_none() && minutes.is_none()) {
        return iso.into();
    }
    format!("{}:{:02}", number(hours), number(minutes))
}

/// `2:30` becomes `PT2H30M`; ISO 8601 is kept.
pub fn duration_stored(text: &str) -> String {
    let text = text.trim();
    let Some(clock) = CLOCK.captures(text) else {
        return if text.starts_with(['p', 'P']) { text.to_uppercase() } else { text.into() };
    };
    let part = |i: usize, unit: &str| {
        let digits = clock[i].trim_start_matches('0');
        if digits.is_empty() { String::new() } else { format!("{digits}{unit}") }
    };
    match (part(1, "H"), part(2, "M")) {
        (h, m) if h.is_empty() && m.is_empty() => "PT0S".into(),
        (h, m) => format!("PT{h}{m}"),
    }
}

// ── Date and time ──────────────────────────────────────────────────────────

static DATETIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2})(?::\d{2}(?:\.\d+)?)?(Z|[+-]\d{2}:\d{2})?$").expect("a pattern")
});

/// Seconds are optional in a cell, chrono wants them.
fn moment(value: &str) -> Option<DateTime<Local>> {
    let parse = |text: &str| DateTime::parse_from_rfc3339(text).ok();
    let found = DATETIME.captures(value)?;
    let zone = found.get(3)?.as_str();
    let with_seconds = format!("{}T{}:00{zone}", &found[1], &found[2]);
    parse(value).or_else(|| parse(&with_seconds)).map(|at| at.with_timezone(&Local))
}

/// A stored date and time as the person's clock shows it: `2026-12-18 09:30`.
/// One without an offset is taken as it is.
pub fn datetime_display(value: &str) -> String {
    let Some(found) = DATETIME.captures(value) else { return value.into() };
    if found.get(3).is_none() {
        return format!("{} {}", &found[1], &found[2]);
    }
    moment(value).map_or_else(|| value.into(), |at| at.format("%Y-%m-%d %H:%M").to_string())
}

/// What a typed or picked date and time is stored as: the original when it
/// says the same (its seconds and offset are kept), with the person's offset
/// when the original had one, else as picked.
pub fn datetime_stored(text: &str, original: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    if !original.is_empty() && datetime_display(original) == text {
        return original.into();
    }
    let Some(picked) = DateValue::parse(text).filter(|v| v.time.is_some()) else { return text.into() };
    let picked = picked.to_string().replace(' ', "T");
    let had_offset = DATETIME.captures(original).is_some_and(|c| c.get(3).is_some());
    let offset = || {
        let at = NaiveDateTime::parse_from_str(&picked, "%Y-%m-%dT%H:%M").ok()?;
        Some(Local.from_local_datetime(&at).earliest()?.format("%:z").to_string())
    };
    match had_offset.then(offset).flatten() {
        Some(offset) => picked + &offset,
        None => picked,
    }
}

// ── Numbers with a unit ────────────────────────────────────────────────────

/// `137 EUR` is `137`.
pub fn strip_unit(text: &str, unit: Option<&str>) -> String {
    let text = text.trim();
    let Some(unit) = unit.filter(|u| !u.is_empty()) else { return text.into() };
    let start = text.len().checked_sub(unit.len()).filter(|at| text.is_char_boundary(*at));
    let rest = start.filter(|at| text[*at..].to_lowercase() == unit.to_lowercase()).map(|at| text[..at].trim());
    rest.filter(|r| !r.is_empty()).unwrap_or(text).into()
}

pub fn with_unit(value: &str, unit: Option<&str>) -> String {
    match unit {
        Some(unit) if !unit.is_empty() && !value.is_empty() => format!("{value} {unit}"),
        _ => value.into(),
    }
}

// ── The editor ─────────────────────────────────────────────────────────────

/// The text a cell's editor starts with.
pub fn editor_text(column: &Column, stored: &str) -> String {
    match column.column_type.as_str() {
        "duration" => duration_input(stored),
        "datetime" => datetime_display(stored),
        _ => stored.into(),
    }
}

/// What a typed text is stored as; `original` is the cell as it was.
pub fn stored_value(column: &Column, text: &str, original: &str) -> String {
    match column.column_type.as_str() {
        "number" => strip_unit(text, column.unit.as_deref()),
        "duration" => duration_stored(text),
        "datetime" => datetime_stored(text, original),
        "date" | "url" | "email" => text.trim().into(),
        _ => text.into(),
    }
}

/// What a valid address opens.
pub fn link_of(column_type: &str, value: &str) -> Option<String> {
    match column_type {
        _ if value.is_empty() => None,
        "url" => Some(value.into()),
        "email" => Some(format!("mailto:{value}")),
        _ => None,
    }
}

// ── The cell ───────────────────────────────────────────────────────────────

/// The column types in the order they are offered, and their names.
pub const TYPES: [(&str, &str); 12] = [
    ("string", "Text"),
    ("number", "Number"),
    ("bool", "Yes or No"),
    ("date", "Date"),
    ("datetime", "Date and Time"),
    ("duration", "Duration"),
    ("url", "Web Address"),
    ("email", "Email"),
    ("enum", "Choice"),
    ("ref", "Row of a Table"),
    ("page", "Page"),
    ("file", "File"),
];

pub fn type_label(column: &Column) -> String {
    let name = TYPES.iter().find(|(id, _)| *id == column.column_type).map_or(column.column_type.as_str(), |t| t.1);
    let name = match &column.references {
        Some(table) if column.column_type == "ref" => format!("→ {table}"),
        _ => name.into(),
    };
    if column.multiple { format!("{name}, several") } else { name }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CellView {
    pub text: String,
    /// The value does not fit the column's type.
    pub invalid: bool,
    /// Its row, page or attachment is not there any more.
    pub missing: bool,
    /// The page a click opens.
    pub page: Option<String>,
    /// The address a click opens.
    pub href: Option<String>,
    /// The page is not of the column's class. It can still be saved.
    pub not_of_class: bool,
    /// The values of a cell that holds several.
    pub items: Vec<CellView>,
}

const EMPTY_ROW: &str = "(empty row)";

/// What stands for a row elsewhere: its first value that is not empty.
fn label_of(row: &[String]) -> &str {
    row.iter().find(|v| !v.is_empty()).map_or(EMPTY_ROW, |v| v)
}

pub fn row_label<'a>(data: &'a Database, table: &str, id: &str) -> Option<&'a str> {
    let table = data.tables.iter().find(|t| t.name == table)?;
    let row = table.ids.iter().position(|i| i == id)?;
    Some(label_of(&table.rows[row]))
}

pub fn cell_view(column: &Column, value: &str, data: &Database, around: &Around) -> CellView {
    let plain = |text: String| CellView { text, ..CellView::default() };
    if value.is_empty() {
        return CellView::default();
    }
    if !column.fits(value) {
        return CellView { invalid: true, ..plain(value.into()) };
    }
    if column.multiple {
        let items: Vec<_> = column.values(value).into_iter().map(|v| one(column, v, data, around)).collect();
        return CellView {
            text: items.iter().map(|i| i.text.as_str()).collect::<Vec<_>>().join(", "),
            missing: items.iter().any(|i| i.missing),
            not_of_class: items.iter().any(|i| i.not_of_class),
            items,
            ..CellView::default()
        };
    }
    one(column, value, data, around)
}

/// How one value of a column is shown, also of one that holds several.
pub fn one(column: &Column, value: &str, data: &Database, around: &Around) -> CellView {
    let plain = |text: String| CellView { text, ..CellView::default() };
    let missing = || CellView { missing: true, ..plain(value.into()) };
    match column.column_type.as_str() {
        "ref" => {
            let label = column.references.as_deref().and_then(|table| row_label(data, table, value));
            label.map_or_else(missing, |label| plain(label.into()))
        }
        "page" => {
            let page = page_link_uuid(value).and_then(|uuid| around.pages.iter().find(|p| p.0 == uuid));
            let Some((uuid, title)) = page else { return missing() };
            let class = column.class.as_deref();
            CellView {
                page: Some(uuid.clone()),
                not_of_class: class.is_some_and(|class| around.in_class(class, uuid) == Some(false)),
                ..plain(title.clone())
            }
        }
        "file" => {
            let file = page_link_uuid(value).and_then(|uuid| around.files.iter().find(|f| f.0 == uuid));
            file.map_or_else(missing, |(uuid, title)| CellView { page: Some(uuid.clone()), ..plain(title.clone()) })
        }
        "number" => plain(with_unit(value, column.unit.as_deref())),
        "datetime" => plain(datetime_display(value)),
        "duration" => plain(duration_words(value)),
        other => CellView { href: link_of(other, value), ..plain(value.into()) },
    }
}

/// What is wrong with a marked cell.
pub fn cell_note(column: &Column, view: &CellView) -> Option<String> {
    if view.invalid {
        return Some(format!("Does not fit: expected {}", expected_value(&column.column_type)));
    }
    if view.missing {
        let what = match column.column_type.as_str() {
            "page" => "Page",
            "file" => "Attachment",
            _ => "Row",
        };
        return Some(format!("{what} not found"));
    }
    view.not_of_class.then(|| format!("Not a {}", column.class.as_deref().unwrap_or("member of the class")))
}

/// Why a value cannot be saved: its form, or what it names is not there.
pub fn refusal(column: &Column, value: &str, data: &Database, around: &Around) -> Option<String> {
    let view = cell_view(column, value, data, around);
    let wrong = view.invalid || view.missing;
    wrong.then(|| format!("{}: expected {}", column.name, expected_value(&column.column_type)))
}

/// The rows of a table to choose from, id and label.
pub fn ref_options(data: &Database, table: Option<&str>) -> Vec<(String, String)> {
    let Some(table) = data.tables.iter().find(|t| Some(t.name.as_str()) == table) else { return Vec::new() };
    table.ids.iter().zip(&table.rows).map(|(id, row)| (id.clone(), label_of(row).to_owned())).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::database::around::ClassPages;
    use serde_json::{Value, json};

    pub fn column(name: &str, kind: &str, more: Value) -> Column {
        let mut all = json!({ "name": name, "type": kind });
        all.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        serde_json::from_value(all).unwrap()
    }

    pub fn plain(name: &str, kind: &str) -> Column {
        column(name, kind, json!({}))
    }

    const PAGE: &str = "b7000137-0000-4000-8000-000000000001";
    const ATTACHMENT: &str = "b7000137-0000-4000-8000-000000000002";

    fn table(name: &str, columns: Vec<Column>, rows: &[(&str, &[&str])]) -> cerbo_core::database::Table {
        cerbo_core::database::Table {
            name: name.into(),
            class: None,
            extra: Default::default(),
            columns,
            ids: rows.iter().map(|r| r.0.into()).collect(),
            rows: rows.iter().map(|r| r.1.iter().map(|v| (*v).into()).collect()).collect(),
        }
    }

    pub fn library() -> Database {
        let books = vec![plain("title", "string"), author(), plain("notes", "page")];
        Database {
            uuid: "db".into(),
            title: "Library".into(),
            tables: vec![
                table("books", books, &[("b1", &["Dune", "a1", ""])]),
                table("authors", vec![plain("Name", "string")], &[("a1", &["Ursula"]), ("a2", &[""])]),
            ],
            warnings: vec![],
        }
    }

    fn author() -> Column {
        column("author", "ref", json!({ "ref": "authors" }))
    }

    fn around() -> Around {
        let mut around = Around {
            pages: vec![(PAGE.into(), "Reading".into())],
            files: vec![(ATTACHMENT.into(), "case.jpg".into())],
            ..Around::default()
        };
        around.classes.insert("hw:GPU".into(), ClassPages { uuids: vec![], filtered: true, note: None });
        around
    }

    fn show(column: &Column, value: &str) -> CellView {
        cell_view(column, value, &library(), &around())
    }

    #[test]
    fn durations_are_words_and_typed_as_a_clock() {
        for (iso, words) in [
            ("PT2H30M", "2 h 30 min"),
            ("P1DT12H", "1 d 12 h"),
            ("P1Y2M10D", "1 y 2 mo 10 d"),
            ("PT45S", "45 s"),
            ("nonsense", "nonsense"),
        ] {
            assert_eq!(duration_words(iso), words);
        }
        for (typed, stored) in [
            ("2:30", "PT2H30M"),
            ("0:45", "PT45M"),
            ("137:00", "PT137H"),
            ("0:00", "PT0S"),
            (" pt1h ", "PT1H"),
            ("2:75", "2:75"),
            ("2 hours", "2 hours"),
        ] {
            assert_eq!(duration_stored(typed), stored);
        }
        for (iso, input) in
            [("PT2H30M", "2:30"), ("PT45M", "0:45"), ("PT2H", "2:00"), ("P1DT12H", "P1DT12H"), ("PT0S", "PT0S")]
        {
            assert_eq!(duration_input(iso), input);
        }
    }

    #[test]
    fn a_date_and_time_is_shown_in_local_time_and_keeps_its_offset() {
        assert_eq!(datetime_display("2026-12-18T09:30"), "2026-12-18 09:30");
        assert_eq!(datetime_display("2026-12-18T09:30:15"), "2026-12-18 09:30");
        assert_eq!(datetime_display("soon"), "soon");
        let original = "2026-12-18T09:30:00+01:00";
        let local = DateTime::parse_from_rfc3339(original).unwrap().with_timezone(&Local);
        assert_eq!(datetime_display(original), local.format("%Y-%m-%d %H:%M").to_string());
        assert_eq!(datetime_display("2026-12-18T09:30+01:00"), datetime_display(original));

        assert_eq!(datetime_stored(&datetime_display(original), original), original);
        let changed = datetime_stored("2026-12-19 10:00", original);
        assert!(Regex::new(r"^2026-12-19T10:00[+-]\d{2}:\d{2}$").unwrap().is_match(&changed), "{changed}");
        assert_eq!(datetime_stored("2026-12-19T10:00", ""), "2026-12-19T10:00");
        assert_eq!(datetime_stored("2026-12-19 10:00", "2026-12-18T09:30"), "2026-12-19T10:00");
        assert_eq!(datetime_stored("", original), "");
        assert_eq!(datetime_stored("soon", ""), "soon");
    }

    #[test]
    fn a_unit_is_shown_and_not_stored() {
        for (typed, stored) in [
            ("137 EUR", "137"),
            ("137EUR", "137"),
            ("137 eur", "137"),
            ("137", "137"),
            ("EUR", "EUR"),
            ("137 USD", "137 USD"),
        ] {
            assert_eq!(strip_unit(typed, Some("EUR")), stored);
        }
        assert_eq!(strip_unit(" 137 ", None), "137");
        assert_eq!(strip_unit("137 €", Some("€")), "137");
        assert_eq!((with_unit("24", Some("GiB")), with_unit("", Some("GiB"))), ("24 GiB".into(), String::new()));
        assert_eq!(with_unit("24", None), "24");
    }

    #[test]
    fn the_editor_goes_through_the_type() {
        let number = column("n", "number", json!({ "unit": "GiB" }));
        assert_eq!(stored_value(&number, "24 GiB", ""), "24");
        assert_eq!(stored_value(&plain("d", "duration"), "2:30", ""), "PT2H30M");
        assert_eq!(stored_value(&plain("s", "string"), " as typed ", ""), " as typed ");
        assert_eq!(editor_text(&plain("d", "duration"), "PT2H30M"), "2:30");
        assert_eq!(editor_text(&plain("s", "string"), "text"), "text");
    }

    #[test]
    fn addresses_open() {
        assert_eq!(show(&plain("site", "url"), "https://example.org").href.as_deref(), Some("https://example.org"));
        assert_eq!(show(&plain("mail", "email"), "a@b.org").href.as_deref(), Some("mailto:a@b.org"));
        assert_eq!((link_of("string", "x"), link_of("url", "")), (None, None));
    }

    #[test]
    fn a_ref_shows_its_row() {
        assert_eq!(show(&author(), "a1"), CellView { text: "Ursula".into(), ..CellView::default() });
        assert_eq!(show(&author(), "a2").text, "(empty row)");
        let gone = show(&author(), "a9");
        assert!(gone.missing);
        assert_eq!(cell_note(&author(), &gone).as_deref(), Some("Row not found"));
        assert_eq!(row_label(&library(), "nope", "a1"), None);
        let options = ref_options(&library(), Some("authors"));
        assert_eq!(options, [("a1".into(), "Ursula".into()), ("a2".into(), "(empty row)".into())]);
        assert!(ref_options(&library(), None).is_empty());
    }

    #[test]
    fn a_page_and_a_file_show_their_title() {
        let notes = plain("notes", "page");
        let view = show(&notes, &format!("cerbo:///{PAGE}"));
        assert_eq!((view.text.as_str(), view.page.as_deref()), ("Reading", Some(PAGE)));
        assert!(show(&notes, "cerbo:///b7000137-0000-4000-8000-000000000099").missing);
        let photo = plain("photo", "file");
        assert_eq!(show(&photo, &format!("cerbo:///{ATTACHMENT}")).text, "case.jpg");
        let gone = show(&photo, &format!("cerbo:///{PAGE}"));
        assert_eq!(cell_note(&photo, &gone).as_deref(), Some("Attachment not found"));
    }

    #[test]
    fn what_does_not_fit_is_marked_and_refused() {
        let pages = plain("pages", "number");
        let view = show(&pages, "many");
        assert!(view.invalid);
        let expected = "expected a number, such as 137 or -1.5e3";
        assert_eq!(cell_note(&pages, &view), Some(format!("Does not fit: {expected}")));
        let refused = |column: &Column, value: &str| refusal(column, value, &library(), &around());
        assert_eq!(refused(&pages, "many"), Some(format!("pages: {expected}")));
        assert_eq!(refused(&pages, ""), None);
        assert!(refused(&author(), "a9").unwrap().contains("a row of the referenced table"));
    }

    #[test]
    fn several_values_are_shown_one_by_one() {
        let tags =
            column("Tags", "enum", json!({ "multiple": true, "options": [{ "value": "gpu" }, { "value": "linux" }] }));
        let view = show(&tags, "gpu\nlinux");
        assert_eq!((view.text.as_str(), view.items.len(), view.invalid), ("gpu, linux", 2, false));
        assert!(show(&tags, "gpu\ngpu").invalid);
        assert!(refusal(&tags, "windows", &library(), &around()).is_some());
        assert_eq!(type_label(&tags), "Choice, several");
        assert_eq!(type_label(&author()), "→ authors");
    }

    #[test]
    fn a_page_of_another_class_is_marked_but_saved() {
        let gpu = column("GPU", "page", json!({ "class": "hw:GPU" }));
        let value = format!("cerbo:///{PAGE}");
        let view = show(&gpu, &value);
        assert!(view.not_of_class);
        assert_eq!(cell_note(&gpu, &view).as_deref(), Some("Not a hw:GPU"));
        assert_eq!(refusal(&gpu, &value, &library(), &around()), None);
        let unknown = column("GPU", "page", json!({ "class": "hw:CPU" }));
        assert!(!show(&unknown, &value).not_of_class);
    }
}
