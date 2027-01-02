# The development shell: `devenv shell`, or direnv (`.envrc`).
#
#   devenv shell                      the desktop shell
#   devenv shell -- <command>         one command in it
#   devenv --profile android shell    building the app for Android phones
#
# Every checkout (the main one and each git worktree) gets its own ports for
# the dev server and the e2e WebDriver: see scripts/dev-ports.sh.
{ pkgs, lib, ... }:
let
  # The inputs the flake is locked to, so there is one lock to update.
  lock = lib.importJSON ./flake.lock;
  locked =
    name:
    let
      l = lock.nodes.${lock.nodes.root.inputs.${name}}.locked;
    in
    builtins.fetchTarball {
      url = "https://github.com/${l.owner}/${l.repo}/archive/${l.rev}.tar.gz";
      sha256 = l.narHash;
    };
  system = pkgs.stdenv.hostPlatform.system;
  nixpkgs = locked "nixpkgs";
  fpkgs = import nixpkgs { inherit system; };

  inherit (import ./nix/deps.nix { pkgs = fpkgs; }) tauri-deps gtk4-deps dev-deps;
  tauri-driver = import ./nix/tauri-driver.nix { pkgs = fpkgs; };
  gtk3 = fpkgs.gtk3;
  gtk4 = fpkgs.gtk4;
  gschema = fpkgs.gsettings-desktop-schemas;
in
{
  packages =
    tauri-deps
    ++ gtk4-deps
    ++ dev-deps
    ++ [ gtk3 gschema fpkgs.adwaita-icon-theme fpkgs.glib fpkgs.mandown ]
    # e2e: webkitgtk_4_1 (in tauri-deps) ships WebKitWebDriver matching the app.
    # xclip puts files on the suite's own X clipboard for the paste tests.
    ++ [ tauri-driver fpkgs.xvfb-run fpkgs.xclip ]
    # The GTK 4 e2e harness starts Xvfb itself, one per test.
    ++ [ fpkgs.xvfb ]
    # The vault git CLI tests read Cerbo's commits back with the git program;
    # the LFS interop test also needs git-lfs.
    ++ [ fpkgs.git fpkgs.git-lfs ]
    # SSH remote tests (change `add-ssh-remotes`) start a throwaway sshd.
    ++ [ fpkgs.openssh ]
    # cerbruno's tests: every test in a process of its own, because the folders
    # of Cerbo are chosen by environment variables.
    # Its smoke tests ask the virtual display about the window with xprop.
    ++ [ fpkgs.cargo-nextest fpkgs.xprop ]
    # scripts/dev-ports.sh takes its port slot under `flock`.
    ++ [ fpkgs.util-linux ]
    # oxigraph links this RocksDB (core/Cargo.toml) and makes its bindings with
    # bindgen, which needs libclang.
    ++ [ fpkgs.rocksdb fpkgs.rustPlatform.bindgenHook ];

  env = {
    PKG_CONFIG_PATH = "${fpkgs.openssl.dev}/lib/pkgconfig";
    # fastembed loads ONNX Runtime at run time (ort `load-dynamic`).
    ORT_DYLIB_PATH = "${fpkgs.onnxruntime}/lib/libonnxruntime.so";
    # The agent sandbox (cerboid) and its integration test run bwrap from here.
    CERBO_BWRAP = "${fpkgs.bubblewrap}/bin/bwrap";
    WEBKIT_WEBDRIVER = "${fpkgs.webkitgtk_4_1}/bin/WebKitWebDriver";
    # The Tauri CLI from npm links liblzma since 2.13; scripts/tauri.sh puts it on
    # the library path of that program.
    CERBO_TAURI_CLI_LIBRARY_PATH = lib.makeLibraryPath [ fpkgs.xz ];
    # What cerbruno's toolkit loads at run time; cerbruno/run.sh puts it on the
    # library path of that program alone.
    CERBRUNO_LIBRARY_PATH = lib.makeLibraryPath [
      fpkgs.fontconfig
      fpkgs.libxkbcommon
      fpkgs.vulkan-loader
      fpkgs.wayland
      fpkgs.libx11
      fpkgs.libxcb
    ];
    # Vulkan on the processor, for cerbruno's smoke tests and snapshots where
    # there is no graphics card: set VK_DRIVER_FILES to it for that program.
    CERBRUNO_SOFTWARE_VULKAN = "${fpkgs.mesa}/share/vulkan/icd.d/lvp_icd.${pkgs.stdenv.hostPlatform.parsed.cpu.name}.json";
  };

  enterShell = ''
    # GTK file chooser requires gsettings-schemas path (per Tauri docs)
    export XDG_DATA_DIRS="${gschema}/share/gsettings-schemas/${gschema.name}:${gtk3}/share/gsettings-schemas/${gtk3.name}:${gtk4}/share/gsettings-schemas/${gtk4.name}:$XDG_DATA_DIRS"

    # This checkout's own ports (CERBO_DEV_PORT, CERBO_E2E_DRIVER_PORT, ...).
    . "$DEVENV_ROOT/scripts/dev-ports.sh"

    if [ -t 1 ]; then
      echo "Cerbo dev environment (port slot $CERBO_PORT_SLOT)"
      echo "  $(rustc --version), bun $(bun --version)"
      echo "  dev server :$CERBO_DEV_PORT, e2e WebDriver :$CERBO_E2E_DRIVER_PORT/:$CERBO_E2E_NATIVE_PORT, catalog :$CERBO_CATALOG_PORT"
    fi
  '';

  profiles.android.module = import ./nix/android-shell.nix {
    inherit system nixpkgs;
    rust-overlay = locked "rust-overlay";
  };
}
