use std::cell::Cell;
use std::rc::Rc;

const LEVELS: [f64; 11] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0];

/// The next larger level; the largest stays.
pub fn zoom_in(zoom: f64) -> f64 {
    LEVELS.into_iter().find(|l| *l > zoom + 0.001).unwrap_or(LEVELS[LEVELS.len() - 1])
}

/// The next smaller level; the smallest stays.
pub fn zoom_out(zoom: f64) -> f64 {
    LEVELS.into_iter().rev().find(|l| *l < zoom - 0.001).unwrap_or(LEVELS[0])
}

/// The zoom of the whole interface. It scales `gtk-xft-dpi`, and with it all
/// text, `pt`, `em`, `rem` and `sp`, but not `px`; icons and check marks, which
/// libadwaita gives in `px`, are scaled by a style sheet here. Own drawing multiplies its
/// lengths with [`Self::zoom`] and draws again on `Change::Zoom`.
#[derive(Clone)]
pub struct Scale(Rc<Inner>);

struct Inner {
    zoom: Cell<f64>,
    /// The system's `gtk-xft-dpi`.
    base: i32,
    icons: gtk::CssProvider,
}

/// "110%", as menus and Preferences show it.
pub fn percent(zoom: f64) -> String {
    format!("{}%", (zoom * 100.0).round())
}

/// What libadwaita gives in pixels, at this zoom.
fn icon_css(zoom: f64) -> String {
    let px = |size: f64| (size * zoom).round();
    if zoom == 1.0 {
        return String::new();
    }
    let (normal, large, mark) = (px(16.0), px(32.0), px(14.0));
    format!(
        ":root, .normal-icons {{ -gtk-icon-size: {normal}px; }}\n\
         .large-icons {{ -gtk-icon-size: {large}px; }}\n\
         check, radio, popover.menu check, popover.menu radio {{ -gtk-icon-size: {mark}px; }}\n"
    )
}

impl Scale {
    /// After GTK started and before anything else changes the setting.
    pub fn new() -> Self {
        let dpi = gtk::Settings::default().map_or(-1, |s| s.gtk_xft_dpi());
        let icons = gtk::CssProvider::new();
        if let Some(display) = gtk::gdk::Display::default() {
            let priority = gtk::STYLE_PROVIDER_PRIORITY_APPLICATION;
            gtk::style_context_add_provider_for_display(&display, &icons, priority);
        }
        // -1 is "not set", which means 96 dpi, in 1024ths.
        let base = if dpi > 0 { dpi } else { 96 * 1024 };
        Self(Rc::new(Inner { zoom: Cell::new(1.0), base, icons }))
    }

    /// 1.0 is 100%.
    pub fn zoom(&self) -> f64 {
        self.0.zoom.get()
    }

    /// The shell only; the others send `AppMsg::SetZoom`. Answers the zoom
    /// that was set: junk becomes 1, the rest is kept within the levels.
    pub fn set_zoom(&self, zoom: f64) -> f64 {
        let zoom = if zoom.is_finite() && zoom > 0.0 { zoom.clamp(LEVELS[0], LEVELS[LEVELS.len() - 1]) } else { 1.0 };
        if self.0.zoom.replace(zoom) != zoom {
            self.0.icons.load_from_string(&icon_css(zoom));
        }
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_xft_dpi((self.0.base as f64 * zoom).round() as i32);
        }
        zoom
    }
}

impl Default for Scale {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_follow_the_zoom() {
        assert_eq!(icon_css(1.0), "");
        assert!(icon_css(1.5).starts_with(":root, .normal-icons { -gtk-icon-size: 24px; }\n.large-icons"));
        assert_eq!(percent(zoom_in(1.1)), "125%");
    }

    #[test]
    fn steps_go_to_the_next_level_and_stop_at_the_ends() {
        assert_eq!((zoom_in(1.0), zoom_out(1.0)), (1.1, 0.9));
        assert_eq!((zoom_in(1.3), zoom_out(1.3)), (1.5, 1.25));
        assert_eq!((zoom_in(2.0), zoom_out(0.5)), (2.0, 0.5));
    }
}
