{ pkgs }:
{
  tauri-deps = with pkgs; [
    pkg-config
    dbus
    openssl
    glib
    gtk3
    dconf
    gsettings-desktop-schemas
    adwaita-icon-theme
    cairo
    gdk-pixbuf
    librsvg
    webkitgtk_4_1
    libsoup_3
    xdg-utils
    gobject-introspection
    glib-networking
  ];
  # The native desktop (change `port-desktop-to-relm4`): GTK 4, apart from the
  # GTK 3 list above, because one process cannot load both.
  gtk4-deps = with pkgs; [
    gtk4
    libadwaita
    gtksourceview5
    # PDF pages (feature `pdf` of the native desktop).
    poppler
    # AVIF images (feature `avif-native` of the `image` crate).
    dav1d
    graphene
    at-spi2-core
    # Views made of HTML and JavaScript (web-views/).
    webkitgtk_6_0
    libsoup_3
  ];
  dev-deps = with pkgs; [
    bun
    cargo-tauri
    rustc
    cargo
    clippy
    rustfmt
    rust-analyzer
  ];
}
