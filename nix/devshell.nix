{ pkgs, tauri-deps, dev-deps, tauri-driver }:
let
  gtk3 = pkgs.gtk3;
  gschema = pkgs.gsettings-desktop-schemas;
in
pkgs.mkShell {
  buildInputs = tauri-deps ++ dev-deps ++ [ gtk3 pkgs.gtk4 gschema pkgs.adwaita-icon-theme pkgs.glib pkgs.mandown ]
    # e2e: webkitgtk_4_1 (in tauri-deps) ships WebKitWebDriver matching the app.
    ++ [ tauri-driver pkgs.xvfb-run ]
    # The vault git CLI tests read Cerbo's commits back with the git program;
    # the LFS interop test also needs git-lfs.
    ++ [ pkgs.git pkgs.git-lfs ];
  # oxigraph builds its bundled RocksDB through bindgen, which needs libclang.
  nativeBuildInputs = [ pkgs.rustPlatform.bindgenHook ];

  shellHook = ''
    echo "Cerbo dev environment"
    echo "  rustc $(rustc --version)"
    echo "  bun   $(bun --version)"
    cargo tauri --version 2>/dev/null || echo "  cargo-tauri: available"
    echo "  mandown $(mandown --version 2>/dev/null || echo 'not installed')"

    # GTK file chooser requires gsettings-schemas path (per Tauri docs)
    export XDG_DATA_DIRS="${gschema}/share/gsettings-schemas/${gschema.name}:${gtk3}/share/gsettings-schemas/${gtk3.name}:$XDG_DATA_DIRS"
  '';

  env = {
    PKG_CONFIG_PATH = "${pkgs.openssl.dev}/lib/pkgconfig";
    WEBKIT_DISABLE_COMPOSITING_MODE = "1";
    WEBKIT_DISABLE_DMABUF_RENDERER = "1";
    GDK_BACKEND = "x11";
    # fastembed loads ONNX Runtime at run time (ort `load-dynamic`).
    ORT_DYLIB_PATH = "${pkgs.onnxruntime}/lib/libonnxruntime.so";
    # The agent sandbox (cerboid) and its integration test run bwrap from here.
    CERBO_BWRAP = "${pkgs.bubblewrap}/bin/bwrap";
    WEBKIT_WEBDRIVER = "${pkgs.webkitgtk_4_1}/bin/WebKitWebDriver";
  };
}