//! A date, or a date and time: chosen in a calendar or typed.

use crate::icons;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

/// A day, with or without a time, as the person's clock shows it. Reads and
/// writes `2026-12-30` and `2026-12-30 13:37`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateValue {
    pub year: i32,
    /// 1 to 12.
    pub month: i32,
    pub day: i32,
    /// Hours and minutes.
    pub time: Option<(i32, i32)>,
}

impl fmt::Display for DateValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)?;
        self.time.map_or(Ok(()), |(hour, minute)| write!(f, " {hour:02}:{minute:02}"))
    }
}

impl DateValue {
    /// A blank or a `T` may stand before the time. `None` for a day that does
    /// not exist and for anything after the minutes.
    pub fn parse(text: &str) -> Option<Self> {
        let number = |text: &str, digits: std::ops::RangeInclusive<usize>| {
            let plain = digits.contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
            plain.then(|| text.parse::<i32>().ok()).flatten()
        };
        let (day, time) = match text.trim().split_once([' ', 'T']) {
            Some((day, time)) => (day, Some(time)),
            None => (text.trim(), None),
        };
        let mut parts = day.split('-');
        let mut part = |digits| number(parts.next()?, digits);
        let (year, month, day) = (part(4..=4)?, part(1..=2)?, part(1..=2)?);
        if parts.next().is_some() {
            return None;
        }
        let time = match time {
            Some(time) => {
                let (hour, minute) = time.trim().split_once(':')?;
                Some((number(hour, 1..=2)?, number(minute, 2..=2)?))
            }
            None => None,
        };
        Self { year, month, day, time }.checked()
    }

    fn checked(self) -> Option<Self> {
        let (hour, minute) = self.time.unwrap_or_default();
        let exists = glib::DateTime::from_utc(self.year, self.month, self.day, hour, minute, 0.0).is_ok();
        exists.then_some(self)
    }

    pub fn now(with_time: bool) -> Self {
        let now = glib::DateTime::now_local().or_else(|_| glib::DateTime::now_utc()).expect("the clock");
        Self {
            year: now.year(),
            month: now.month(),
            day: now.day_of_month(),
            time: with_time.then(|| (now.hour(), now.minute())),
        }
    }
}

type Handler = Rc<dyn Fn(Option<DateValue>)>;

/// A calendar, with hours and minutes below when a time is wanted, and buttons
/// for now and for no date. Put it in a popover. Named `name`; its parts are
/// `<name>-calendar`, `-hour`, `-minute`, `-now` and `-clear`.
#[derive(Clone)]
pub struct DatePicker(Rc<PickerInner>);

struct PickerInner {
    root: gtk::Box,
    calendar: gtk::Calendar,
    time: Option<(gtk::SpinButton, gtk::SpinButton)>,
    /// The widgets are being set from outside.
    setting: Cell<bool>,
    changed: RefCell<Option<Handler>>,
}

fn spin(name: String, label: &str, most: f64) -> gtk::SpinButton {
    let spin = gtk::SpinButton::with_range(0.0, most, 1.0);
    spin.set_widget_name(&name);
    spin.set_orientation(gtk::Orientation::Vertical);
    spin.set_wrap(true);
    spin.set_numeric(true);
    spin.set_width_chars(2);
    spin.set_max_width_chars(2);
    spin.add_css_class("numeric");
    spin.set_tooltip_text(Some(label));
    spin.update_property(&[gtk::accessible::Property::Label(label)]);
    spin.connect_output(|spin| {
        spin.set_text(&format!("{:02}", spin.value_as_int()));
        glib::Propagation::Stop
    });
    spin
}

impl DatePicker {
    pub fn new(name: &str, with_time: bool) -> Self {
        let calendar = gtk::Calendar::builder().name(format!("{name}-calendar")).build();
        calendar.update_property(&[gtk::accessible::Property::Label("Date")]);
        let root = gtk::Box::builder().name(name).orientation(gtk::Orientation::Vertical).spacing(12).build();
        root.append(&calendar);
        let time = with_time.then(|| {
            let hour = spin(format!("{name}-hour"), "Hour", 23.0);
            let minute = spin(format!("{name}-minute"), "Minute", 59.0);
            let row = gtk::Box::builder().spacing(6).halign(gtk::Align::Center).build();
            let colon = gtk::Label::new(Some(":"));
            colon.add_css_class("heading");
            row.append(&hour);
            row.append(&colon);
            row.append(&minute);
            root.append(&row);
            (hour, minute)
        });
        let buttons = gtk::Box::builder().spacing(6).homogeneous(true).build();
        let clear = gtk::Button::builder().name(format!("{name}-clear")).label("Clear").build();
        let now =
            gtk::Button::builder().name(format!("{name}-now")).label(if with_time { "Now" } else { "Today" }).build();
        buttons.append(&clear);
        buttons.append(&now);
        root.append(&buttons);

        let me =
            Self(Rc::new(PickerInner { root, calendar, time, setting: Cell::new(false), changed: RefCell::default() }));
        let weak = Rc::downgrade(&me.0);
        me.0.calendar.connect_day_selected(move |_| {
            if let Some(me) = weak.upgrade() {
                me.report();
            }
        });
        for spin in me.0.time.iter().flat_map(|(hour, minute)| [hour, minute]) {
            let weak = Rc::downgrade(&me.0);
            spin.connect_value_changed(move |_| {
                if let Some(me) = weak.upgrade() {
                    me.report();
                }
            });
        }
        let weak = Rc::downgrade(&me.0);
        now.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.set(DateValue::now(me.time.is_some()));
                me.report();
            }
        });
        let weak = Rc::downgrade(&me.0);
        clear.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.tell(None);
            }
        });
        me.set_value(None);
        me
    }

    pub fn widget(&self) -> &gtk::Widget {
        self.0.root.upcast_ref()
    }

    /// Show a value without calling the handler; none shows today.
    pub fn set_value(&self, value: Option<DateValue>) {
        let with_time = self.0.time.is_some();
        self.0.set(value.unwrap_or_else(|| DateValue::now(with_time)));
    }

    /// Called with each choice of the person; none is "Clear".
    pub fn on_change(&self, f: impl Fn(Option<DateValue>) + 'static) {
        self.0.changed.replace(Some(Rc::new(f)));
    }

    /// A popover with this picker. Its parent is a menu button, or a widget
    /// that takes care of it.
    pub fn popover(&self) -> gtk::Popover {
        let margin = 6;
        for set in [
            gtk::Box::set_margin_top,
            gtk::Box::set_margin_bottom,
            gtk::Box::set_margin_start,
            gtk::Box::set_margin_end,
        ] {
            set(&self.0.root, margin);
        }
        gtk::Popover::builder().child(&self.0.root).build()
    }
}

impl PickerInner {
    fn set(&self, value: DateValue) {
        let Ok(day) = glib::DateTime::from_utc(value.year, value.month, value.day, 0, 0, 0.0) else { return };
        self.setting.set(true);
        self.calendar.set_date(&day);
        if let Some((hour, minute)) = &self.time {
            let (h, m) = value.time.unwrap_or_default();
            hour.set_value(h.into());
            minute.set_value(m.into());
        }
        self.setting.set(false);
    }

    fn report(&self) {
        if self.setting.get() {
            return;
        }
        let day = self.calendar.date();
        self.tell(Some(DateValue {
            year: day.year(),
            month: day.month(),
            day: day.day_of_month(),
            time: self.time.as_ref().map(|(h, m)| (h.value_as_int(), m.value_as_int())),
        }));
    }

    fn tell(&self, value: Option<DateValue>) {
        let handler = self.changed.borrow().clone();
        if let Some(handler) = handler {
            handler(value);
        }
    }
}

/// An `AdwEntryRow` for a date, typed or chosen from a [`DatePicker`] behind a
/// button at its end. Named `name`, the button `<name>-choose`, the picker
/// `<name>-picker`.
#[derive(Clone)]
pub struct DateRow {
    row: adw::EntryRow,
    with_time: bool,
}

impl DateRow {
    pub fn new(name: &str, title: &str, with_time: bool) -> Self {
        let row = adw::EntryRow::builder().name(name).title(title).build();
        let picker = DatePicker::new(&format!("{name}-picker"), with_time);
        let popover = picker.popover();
        let button = gtk::MenuButton::builder()
            .name(format!("{name}-choose"))
            .icon_name(icons::CALENDAR)
            .tooltip_text("Choose a Date")
            .valign(gtk::Align::Center)
            .popover(&popover)
            .build();
        button.add_css_class("flat");
        button.update_property(&[gtk::accessible::Property::Label("Choose a Date")]);
        row.add_suffix(&button);
        let me = Self { row, with_time };
        let (r, p) = (me.row.downgrade(), picker.clone());
        popover.connect_show(move |_| {
            if let Some(row) = r.upgrade() {
                p.set_value(DateValue::parse(&row.text()));
            }
        });
        let r = me.row.downgrade();
        picker.on_change(move |value| {
            if let Some(row) = r.upgrade() {
                row.set_text(&value.map(|v| v.to_string()).unwrap_or_default());
            }
        });
        me
    }

    pub fn row(&self) -> &adw::EntryRow {
        &self.row
    }

    /// `Ok(None)` for an empty row, the text when it is no date.
    pub fn value(&self) -> Result<Option<DateValue>, String> {
        let text = self.row.text();
        if text.trim().is_empty() {
            return Ok(None);
        }
        DateValue::parse(&text).filter(|v| v.time.is_some() == self.with_time).map(Some).ok_or_else(|| text.into())
    }

    pub fn set_value(&self, value: Option<DateValue>) {
        self.row.set_text(&value.map(|v| v.to_string()).unwrap_or_default());
    }
}

/// What to say about a text that should be a date, for `Form::entry`.
pub fn date_problem(text: &str, with_time: bool) -> Option<String> {
    let good = text.trim().is_empty() || DateValue::parse(text).is_some_and(|v| v.time.is_some() == with_time);
    let form = if with_time { "2026-12-30 13:37" } else { "2026-12-30" };
    (!good).then(|| format!("Write the date like this: {form}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes() {
        for text in ["2026-12-30", "2026-12-30 13:37", "2024-02-29", "0137-01-01 00:00"] {
            assert_eq!(DateValue::parse(text).unwrap().to_string(), text);
        }
        assert_eq!(DateValue::parse(" 2026-1-2T9:05 ").unwrap().to_string(), "2026-01-02 09:05");
    }

    #[test]
    fn refuses_what_is_no_date() {
        for text in [
            "",
            "2026",
            "2026-02-29",
            "2026-13-01",
            "2026-12-30 24:00",
            "2026-12-30 13:37:00",
            "2026-12-30-1",
            "+026-1-1",
            "30.12.2026",
            "2026-12-30 1337",
        ] {
            assert_eq!(DateValue::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_problem_names_the_right_form() {
        assert_eq!(date_problem("", true), None);
        assert_eq!(date_problem("2026-12-30", false), None);
        assert!(date_problem("2026-12-30", true).unwrap().contains("13:37"));
    }
}
