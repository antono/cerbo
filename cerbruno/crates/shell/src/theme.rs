//! The look of Cerbo, light and dark: the colours, sizes and corners of
//! `src/app.css`.

use rune::{Color, ColorScheme, HelpLook, Shadow, TextStyle};
use rune_kit::{
    ButtonMetrics, BySize, DialogMetrics, FieldMetrics, FocusRingMetrics, IconButtonLook,
    IconButtonMetrics, KeybindMetrics, Kit, KitExt, KitTheme, MenuMetrics, PaletteFocus,
    PaletteSeed, PopupRowMetrics, RadioLook, Radius, SwitchLook,
};

/// What the person chose, as `ui.toml` names it. Anything else follows the
/// system.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub(crate) fn from_setting(name: Option<&str>) -> Theme {
        match name {
            Some("light") => Theme::Light,
            Some("dark") => Theme::Dark,
            _ => Theme::System,
        }
    }

    pub(crate) fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Theme::System => system_dark,
            Theme::Light => false,
            Theme::Dark => true,
        }
    }

    pub(crate) fn scheme(self) -> ColorScheme {
        match self {
            Theme::System => ColorScheme::System,
            Theme::Light => ColorScheme::Light,
            Theme::Dark => ColorScheme::Dark,
        }
    }
}

/// One kit theme per choice: a fixed choice must not follow the system.
pub(crate) struct Themes {
    system: KitTheme,
    light: KitTheme,
    dark: KitTheme,
}

impl Themes {
    pub fn new() -> Themes {
        Themes {
            system: KitTheme::new(|env| kit(env.dark)),
            light: KitTheme::fixed(kit(false)),
            dark: KitTheme::fixed(kit(true)),
        }
    }

    pub fn get(&self, theme: Theme) -> &KitTheme {
        match theme {
            Theme::System => &self.system,
            Theme::Light => &self.light,
            Theme::Dark => &self.dark,
        }
    }
}

/// The colours the kit has no name for: `k.ext::<Colors>()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// Behind the toolbar and the side panels.
    pub sidebar: Color,
    /// Behind the text of a page.
    pub editor: Color,
    pub link: Color,
    /// Under the pointer, on a highlighted item and on a pressed toggle.
    pub accent: Color,
    pub accent_hover: Color,
    /// The fill of a button that deletes, and what is written on it.
    pub destructive: Color,
    pub on_destructive: Color,
    pub temporary: TemporaryColors,
    pub context: ContextColors,
}

/// A temporary object and its bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemporaryColors {
    pub bg: Color,
    pub bar: Color,
    pub border: Color,
    pub fg: Color,
}

/// The parts of the agent's context, one hue per kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContextColors {
    pub indigo: Color,
    pub violet: Color,
    pub sky: Color,
    pub emerald: Color,
    pub amber: Color,
    pub pink: Color,
    pub other: Color,
    pub filling: Color,
    pub filling_ink: Color,
}

impl KitExt for Colors {
    fn derive(kit: &Kit) -> Colors {
        colors(kit.dark)
    }
}

fn colors(dark: bool) -> Colors {
    let pick = |light: u32, in_dark: u32| Color::srgb(if dark { in_dark } else { light });
    Colors {
        sidebar: pick(0xf8fafc, 0x161b22),
        editor: pick(0xffffff, 0x000000),
        link: pick(0x2563eb, 0x93c5fd),
        accent: pick(0xf1f5f9, 0x1e2535),
        accent_hover: pick(0xe2e8f0, 0x252d3d),
        destructive: Color::srgb(0xef4444),
        on_destructive: Color::WHITE,
        temporary: TemporaryColors {
            bg: pick(0xfffbeb, 0x1a1508),
            bar: pick(0xfef3c7, 0x2b210a),
            border: pick(0xfcd34d, 0x713f12),
            fg: pick(0x92400e, 0xfcd34d),
        },
        context: ContextColors {
            indigo: pick(0x6366f1, 0x818cf8),
            violet: pick(0x8b5cf6, 0xa78bfa),
            sky: pick(0x0ea5e9, 0x38bdf8),
            emerald: pick(0x10b981, 0x34d399),
            amber: pick(0xd97706, 0xfbbf24),
            pink: pick(0xdb2777, 0xf472b6),
            other: pick(0x64748b, 0x94a3b8),
            filling: pick(0xd97706, 0xfbbf24),
            filling_ink: pick(0xb45309, 0xfbbf24),
        },
    }
}

/// How much of the primary colour the focus ring has.
const FOCUS: f32 = 0.35;

fn kit(dark: bool) -> Kit {
    let own = colors(dark);
    let pick = |light: u32, in_dark: u32| Color::srgb(if dark { in_dark } else { light });
    let bg = pick(0xffffff, 0x0f1117);
    let fg = pick(0x1a1a1a, 0xe8eaed);
    let primary = pick(0x3b82f6, 0x60a5fa);
    let primary_hover = pick(0x2563eb, 0x93c5fd);
    let on_primary = pick(0xffffff, 0x0f1117);
    let muted = pick(0x64748b, 0x94a3b8);
    let border = pick(0xe2e8f0, 0x2d3748);

    let seed = PaletteSeed {
        bg,
        fg,
        accent: primary,
    };
    let mut k = Kit::from_palette_focus(seed, PaletteFocus::Custom(primary.alpha(FOCUS)));
    let c = &mut k.c;
    c.layer_01 = bg;
    c.layer_02 = own.accent;
    c.layer_03 = own.accent_hover;
    c.surface_raised = bg;
    c.bg_button_neutral = bg;
    // Primary buttons: `Submit` and `Contrast` look the same.
    c.bg_contrast = primary;
    c.text_contrast = on_primary;
    c.icon_contrast = on_primary;
    c.contrast_hover = primary_hover;
    c.contrast_pressed = primary_hover;
    c.bg_icon_button_contrast = primary;
    c.submit_fg = on_primary;
    c.submit_icon = on_primary;
    c.submit_hover = primary_hover;
    c.submit_highlight = Color::TRANSPARENT;
    c.text_muted = muted;
    c.icon_muted = muted;
    c.text_faint = muted;
    c.icon_faint = muted;
    c.text_accent = own.link;
    c.border_muted = border;
    c.border_base = border;
    c.std_border = border;
    c.hover = own.accent;
    c.pressed = own.accent_hover;
    c.scrim = Color::BLACK.alpha(0.4);
    c.danger.fg = pick(0xdc2626, 0xf87171);
    c.danger.icon = c.danger.fg;
    // The knob of a switch, off and on, and the dot of a radio button.
    c.knob = pick(0xffffff, 0xe8eaed);
    c.knob_on = on_primary;

    k.elevation.button_neutral = vec![Shadow {
        spread: 1.0,
        color: border,
        inset: true,
        ..Shadow::default()
    }];
    k.elevation.button_contrast = Vec::new();
    k.elevation = k.elevation.with_input(vec![Shadow {
        spread: 1.0,
        color: border,
        inset: true,
        ..Shadow::default()
    }]);

    k.radius = Radius {
        xs: 3.0,
        sm: 4.0,
        md: 6.0,
        lg: 6.0,
        xl: 12.0,
    };
    k.ty.body = TextStyle::new(15.0, 400.0).lh(24.0);
    k.ty.body_medium = TextStyle::new(15.0, 500.0).lh(24.0);

    let button = |height, padding_x, icon| ButtonMetrics {
        height,
        padding_x,
        radius: 6.0,
        icon,
    };
    k.metrics.button = Some(BySize {
        mini: button(20.0, 6.0, 12.0),
        small: button(24.0, 8.0, 14.0),
        regular: button(32.0, 12.0, 16.0),
        large: button(36.0, 16.0, 16.0),
        extra_large: button(40.0, 18.0, 18.0),
    });
    let icon_button = |size, icon| IconButtonMetrics {
        size,
        radius: 6.0,
        icon,
    };
    k.metrics.icon_button = Some(BySize {
        mini: icon_button(20.0, 12.0),
        small: icon_button(24.0, 14.0),
        regular: icon_button(28.0, 16.0),
        large: icon_button(32.0, 16.0),
        extra_large: icon_button(40.0, 18.0),
    });
    k.metrics.icon_button_look = Some(IconButtonLook {
        active_fill: Some(own.accent),
        active_hover: Some(own.accent_hover),
        active_ink: Some(fg),
    });
    k.metrics.field = Some(FieldMetrics {
        height: 32.0,
        large_height: 36.0,
        padding_x: 10.0,
        radius: 6.0,
        focus_width: 2.0,
        focus_offset: 0.0,
    });
    k.metrics.switch_look = Some(SwitchLook::flat(&k));
    k.metrics.radio_look = Some(RadioLook::flat(&k));
    k.metrics.focus_ring = Some(FocusRingMetrics {
        width: 2.0,
        offset: 0.0,
    });
    k.metrics.dialog = Some(DialogMetrics {
        radius: 12.0,
        padding: 20.0,
        title: Some(TextStyle::new(16.0, 600.0).lh(24.0)),
        border_width: 1.0,
        border_color: Some(border),
        ..DialogMetrics::kit(&k)
    });
    k.metrics.menu = Some(MenuMetrics {
        padding: 4.0,
        border_width: 1.0,
        border_color: Some(border),
        ..MenuMetrics::kit(&k)
    });
    k.metrics.popup_row = Some(PopupRowMetrics {
        height: 32.0,
        radius: 4.0,
        selected_fill: Some(own.accent),
    });
    k.metrics.keybind = Some(KeybindMetrics {
        height: 18.0,
        fill: Some(own.accent),
        text_color: Some(muted),
        ..KeybindMetrics::kit(&k)
    });
    k.with_ext(own)
}

/// How the tooltips look.
pub(crate) fn help_look(k: &Kit) -> HelpLook {
    HelpLook::system(k.dark)
        .fill(k.c.text_base)
        .ink(k.c.bg_base)
        .ring(0.0, Color::TRANSPARENT)
        .radius(6.0)
        .padding(8.0, 4.0)
        .font(TextStyle::new(12.0, 400.0).lh(16.0))
        .delay(0.4)
        .skip_delay(0.3)
        .on_focus(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_in_both_themes() {
        for dark in [false, true] {
            let k = kit(dark);
            let own = k.ext::<Colors>();
            for bg in [k.c.bg_base, own.sidebar, own.editor] {
                for fg in [k.c.text_base, k.c.text_muted, own.link, k.c.danger.fg] {
                    assert!(fg.contrast(bg) >= 4.4, "dark: {dark}, {fg:?} on {bg:?}");
                }
            }
        }
    }

    #[test]
    fn a_theme_that_is_not_known_follows_the_system() {
        for name in [None, Some("system"), Some("137")] {
            assert_eq!(Theme::from_setting(name), Theme::System);
        }
        assert!(Theme::System.is_dark(true) && !Theme::System.is_dark(false));
        assert!(Theme::from_setting(Some("dark")).is_dark(false));
        assert!(!Theme::from_setting(Some("light")).is_dark(true));
    }
}
