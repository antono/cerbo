//! Own CSS, for what no libadwaita style class does. Rules in
//! `openspec/changes/port-desktop-to-relm4/hig.md`: libadwaita variables, no
//! literal colours, `rem` for sizes. `desktop/hig-check.sh` checks it.

/// Add an area's style sheet, once, from its `launch`. Classes begin with the
/// area's name: `.tree-row`. `@media (prefers-contrast: more)` and
/// `(prefers-color-scheme: dark)` follow the style manager.
pub fn add(css: &str) {
    let provider = gtk::CssProvider::new();
    // GTK tells its own style sheets about these, but not those of an app.
    let style = adw::StyleManager::default();
    let follow = {
        let provider = provider.clone();
        move |style: &adw::StyleManager| {
            use gtk::{InterfaceColorScheme as Scheme, InterfaceContrast as Contrast};
            provider.set_prefers_contrast(if style.is_high_contrast() {
                Contrast::More
            } else {
                Contrast::NoPreference
            });
            provider.set_prefers_color_scheme(if style.is_dark() { Scheme::Dark } else { Scheme::Light });
        }
    };
    follow(&style);
    style.connect_high_contrast_notify(follow.clone());
    style.connect_dark_notify(follow);
    provider.load_from_string(css);
    let display = gtk::gdk::Display::default().expect("a display");
    gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
}
