{ pkgs, craneLib, tauri-deps, gtk4-deps, rev ? null, revDate ? null, revCount ? null }:
let
  lib = pkgs.lib;

  # The release version lives in cli/Cargo.toml (scripts/version.py set, run
  # by the release workflow, bumps it). A build between releases carries
  # semver build metadata: commits since the release, the commit, and "dirty"
  # for uncommitted changes: 0.1.0+137.g03f65c3, 0.1.0+137.g03f65c3.dirty.
  # The count needs the flake's revCount, which a `github:` input and a dirty
  # tree lack: such a build is 0.1.0+g03f65c3. On the release commit itself
  # it is 0.1.0.
  cargoToml = lib.importTOML ../cli/Cargo.toml;
  cargoVersion = cargoToml.package.version;
  releaseRevCount = cargoToml.package.metadata.cerbo.release-rev-count or null;
  dirty = rev != null && lib.hasSuffix "-dirty" rev;
  shortRev = if rev == null then null else lib.removeSuffix "-dirty" rev;
  since = if revCount != null && releaseRevCount != null then revCount - releaseRevCount else null;
  buildMeta =
    lib.optional (since != null) (toString since)
    ++ lib.optional (shortRev != null) "g${shortRev}"
    ++ lib.optional dirty "dirty";
  version =
    if rev == null || (since == 0 && !dirty) then cargoVersion
    else "${cargoVersion}+${lib.concatStringsSep "." buildMeta}";

  # The version, the commit and its date for `cerbo --version` and the
  # desktop's About dialog (build-support/version.rs reads them; the build
  # sandbox has no .git to ask). The date is RFC 3339 from the flake's
  # YYYYMMDDHHMMSS.
  revEnv =
    lib.optionalAttrs (rev != null) { CERBO_GIT_REV = rev; CERBO_VERSION = version; }
    // lib.optionalAttrs (revDate != null) {
      CERBO_GIT_DATE =
        let d = n: l: builtins.substring n l revDate;
        in "${d 0 4}-${d 4 2}-${d 6 2}T${d 8 2}:${d 10 2}:${d 12 2}Z";
    };

  # fastembed loads ONNX Runtime at run time (ort `load-dynamic`); the binaries
  # find it through this variable unless the user sets their own.
  ortDylibPath = "${pkgs.onnxruntime}/lib/libonnxruntime.so";

  # Only what cargo reads. Edits to the frontend, docs, specs or e2e leave the
  # Rust packages' source, and so the packages, unchanged.
  rustSrc = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../core
      ../cli
      ../cerboid
      ../src-tauri
      # The native desktop: members of the same workspace, so cargo needs
      # them for every package.
      ../desktop
      ../build-support
      # A cerboid test (mcp::guide) checks these against the guides it generates.
      cerboMcpSkills
      # A cli test (docs_fixtures) checks the fixture vault and the CLI skill
      # guide follow the flat vault layout.
      ../test-vault.cerbo
      ../.agents/skills/cerbo-cli/SKILL.md
    ];
  };

  cerboMcpSkills = lib.fileset.unions (map (name: ../.agents/skills + "/${name}/SKILL.md") (
    lib.filter (lib.hasPrefix "cerbo-mcp-") (lib.attrNames (builtins.readDir ../.agents/skills))
  ));

  # Settings every Rust build shares. The build inputs are the union of what
  # the three packages need, so their cargo environments match the one shared
  # dependency build below: otherwise Cargo would recompile the same -sys
  # crates in each package.
  common = {
    src = rustSrc;
    strictDeps = true;
    # The commit goes only on the final packages (rustPackage): in the
    # dependency build it would rebuild every dependency on every commit.
    version = cargoVersion;
    # bindgenHook provides libclang for oxigraph's RocksDB bindings.
    nativeBuildInputs = [
      pkgs.pkg-config
      pkgs.rustPlatform.bindgenHook
      pkgs.mandown
      pkgs.makeWrapper
      pkgs.wrapGAppsHook3
      pkgs.gobject-introspection
      pkgs.jq
      pkgs.desktop-file-utils
    ];
    buildInputs = [
      pkgs.oniguruma
      pkgs.openssl
      pkgs.libgit2
      pkgs.libssh2
      # oxigraph links it through pkg-config (core/Cargo.toml).
      pkgs.rocksdb
      pkgs.zlib
    ]
    ++ tauri-deps
    ++ [
      pkgs.gtk3
      pkgs.gsettings-desktop-schemas
      pkgs.adwaita-icon-theme
    ];
    # Tauri's build script checks this; keep it in the shared environment.
    TAURI_ENV_DEBUG = "false";
    # Link the system oniguruma instead of onig_sys's bundled copy (nixpkgs'
    # cargo hook sets this for buildRustPackage; crane does not).
    RUSTONIG_SYSTEM_LIBONIG = "1";
    # git2 vendors OpenSSL and libgit2 (core/Cargo.toml) so the same build
    # works on Android. Here nixpkgs has them already built: compiling them
    # from source in every dependency build cost minutes natively and hours
    # on aarch64 under qemu-user. The variables override the vendored
    # features; the Android build does not go through this file.
    # libgit2-sys accepts only libgit2 1.9.7..1.10.0.
    OPENSSL_NO_VENDOR = "1";
    LIBGIT2_NO_VENDOR = "1";
    # libssh2-sys (feature `ssh`) builds its bundled copy unless told to ask
    # pkg-config; libz-sys finds zlib through pkg-config on its own.
    LIBSSH2_SYS_USE_PKG_CONFIG = "1";
    # bindgenHook copies NIX_CFLAGS_COMPILE into BINDGEN_EXTRA_CLANG_ARGS, and
    # that holds `-frandom-seed=<hash of this derivation>`. bindgen's build
    # script reruns when the variable changes, so the package would rebuild
    # bindgen and oxigraph after its dependency build. The seed only makes C
    # output reproducible; bindgen generates no object code.
    preConfigure = ''
      BINDGEN_EXTRA_CLANG_ARGS=$(printf '%s' "$BINDGEN_EXTRA_CLANG_ARGS" | sed -E 's/ ?-frandom-seed=[^ ]*//g')
      export BINDGEN_EXTRA_CLANG_ARGS
    '';
  };

  # The desktop package patches its Tauri config for the frontend it embeds.
  desktopPatch = frontend: ''
    # The cdylib in src-tauri/Cargo.toml is for Android: drop it here, or
    # the build would link a 230 MiB libcerbo_lib.so for nothing.
    sed -i 's/^crate-type = \["rlib", "cdylib"\]$/crate-type = ["rlib"]/' src-tauri/Cargo.toml
    grep -qx 'crate-type = \["rlib"\]' src-tauri/Cargo.toml

    # Nullify devUrl and point frontendDist at the built frontend.
    jq '.build.devUrl = null | .build.frontendDist = "${frontend}"' src-tauri/tauri.conf.json > src-tauri/tauri.conf.json.tmp
    mv src-tauri/tauri.conf.json.tmp src-tauri/tauri.conf.json
  '';

  # Build the dependencies of all three Rust packages once, into one target
  # directory. Each package's cargo invocation has its own feature set, so
  # the three exact commands are run here; the final packages then find their
  # matching dependency artifacts already built and only compile their own
  # crates. This avoids compiling zbus, tokenizers, fastembed and the rest
  # two or three times. The dummy source of buildDepsOnly does not run
  # `postPatch`: no Tauri config or frontend is needed to build the
  # dependencies, and the frontend stays out of this derivation.
  cargoArtifacts = craneLib.buildDepsOnly (common // {
    pname = "cerbo-workspace";
    # `cargo check` would compile the dependencies a second time.
    cargoCheckCommand = "true";
    buildPhaseCargoCommand = ''
      cargoWithProfile build --locked -p cerbo
      cargoWithProfile build --locked -p cerboid
      cargoWithProfile build --locked -p cerbo-tauri
    '';
    checkPhaseCargoCommand = ''
      cargoWithProfile test --locked -p cerbo --no-run -p cerbo-core
      cargoWithProfile test --locked -p cerboid --no-run
      cargoWithProfile test --locked -p cerbo-tauri --no-run
    '';
    # The dummy workspace crates are not products: without removing their
    # binaries, the final packages would inherit a do-nothing `cerboid` next
    # to `cerbo` and tests that look for it would try to start it.
    postBuild = ''
      rm -f target/release/cerbo target/release/cerboid target/release/cerbo-fake-agent target/release/cerbo-tauri target/release/libcerbo_lib.so
    '';
    postCheck = ''
      rm -f target/release/cerbo target/release/cerboid target/release/cerbo-fake-agent target/release/cerbo-tauri target/release/libcerbo_lib.so
    '';
    doCheck = true;
  });

  # A package built from crates of the workspace, reusing the shared
  # dependency artifacts. It does not run the Rust tests: they are flake
  # checks (`rustTests` below), so installing Cerbo does not compile the
  # crates a second time for them.
  rustPackage = args:
    let
      a = common // args // {
        nativeBuildInputs = common.nativeBuildInputs ++ (args.nativeBuildInputs or [ ]);
        buildInputs = common.buildInputs ++ (args.buildInputs or [ ]);
      };
    in
    # Like the version, the commit goes only on the final package.
    craneLib.buildPackage (a // revEnv // { inherit cargoArtifacts version; doCheck = false; });

  # `cargo test` of workspace crates as a derivation of its own, on the same
  # dependency artifacts. Without the commit: the tests run again only when
  # the Rust source or the build settings change.
  rustTests = args: craneLib.cargoTest (common // args // {
    inherit cargoArtifacts;
    doInstallCargoArtifacts = false;
  });

  # Network-dependent tests are #[ignore]d; the rest run in the sandbox.
  tests = {
    cerbo-tests = rustTests {
      pname = "cerbo";
      cargoExtraArgs = "--locked -p cerbo";
      cargoTestExtraArgs = "-p cerbo-core";
      # Vault git tests read Cerbo's commits back with the git program, and the
      # LFS interop test clones and pushes with git-lfs (against an in-process
      # LFS server on 127.0.0.1, so no network).
      nativeCheckInputs = [ pkgs.git pkgs.git-lfs ];
    };

    # The integration tests start real daemons on sockets in temporary
    # directories, which the build sandbox allows.
    cerboid-tests = rustTests {
      pname = "cerboid";
      cargoExtraArgs = "--locked -p cerboid";
      # The sandbox integration test runs real bwrap (checked: the Nix build
      # sandbox allows the nested user namespace). Where a builder does not, the
      # test skips itself with a message instead of failing.
      preCheck = ''
        export CERBO_BWRAP=${pkgs.bubblewrap}/bin/bwrap
      '';
      # The credentials test syncs with an in-process git smart-HTTP server on
      # 127.0.0.1, which answers with `git http-backend` (no network).
      nativeCheckInputs = [ pkgs.git ];
    };

    cerbo-tauri-tests = rustTests {
      pname = "cerbo-tauri";
      cargoExtraArgs = "--locked -p cerbo-tauri";
      postPatch = desktopPatch cerbo-frontend;
    };
  };

  cerbo = rustPackage {
    pname = "cerbo";
    # Build only the CLI crate: without -p, cargo builds the whole workspace
    # and the install hook would copy the desktop binary in as well.
    cargoExtraArgs = "--locked -p cerbo";
    # All build inputs live in `common`; do not auto-wrap the CLI like a GTK app.
    dontWrapGApps = true;

    # Install man page generated by build.rs from cli/man/cerbo.md via mandown.
    # Cargo puts build-script output under target/<triple>/release when a target
    # is set and target/release when it is not, so look in both.
    postInstall = ''
      mkdir -p $out/share/man/man1
      manPage=
      for dir in target/*/release/build/cerbo-*/out target/release/build/cerbo-*/out; do
        if [ -f "$dir/cerbo.1" ]; then
          manPage="$dir/cerbo.1"
          break
        fi
      done
      if [ -z "$manPage" ]; then
        echo "ERROR: cerbo.1 not found in build output (mandown should be available)" >&2
        exit 1
      fi
      cp "$manPage" $out/share/man/man1/

      # The scripted agent of the tests is not part of the product.
      rm -f $out/bin/cerbo-fake-agent

      wrapProgram $out/bin/cerbo --set-default ORT_DYLIB_PATH ${ortDylibPath}
    '';
  };

  # The daemon: one process per user that owns every registered vault.
  cerboid = rustPackage {
    pname = "cerboid";
    cargoExtraArgs = "--locked -p cerboid";
    # All build inputs live in `common`; do not auto-wrap the daemon like a GTK app.
    dontWrapGApps = true;
    meta.mainProgram = "cerboid";

    # Agents run in a bubblewrap sandbox (design D8): the daemon takes bwrap
    # from CERBO_BWRAP, never from PATH, and starts the agents' `cerbo mcp` from
    # CERBO_BIN. A user's own value of either wins (--set-default).
    postInstall = ''
      # The scripted agent is a test tool, not part of the product.
      rm -f $out/bin/fake-acp-agent
      wrapProgram $out/bin/cerboid \
        --set-default ORT_DYLIB_PATH ${ortDylibPath} \
        --set-default CERBO_BWRAP ${pkgs.bubblewrap}/bin/bwrap \
        --set-default CERBO_BIN ${cerbo}/bin/cerbo
    '';
  };

  # The repository without the Rust crates and the files no build reads, so a
  # Rust-only edit does not rebuild the frontend.
  frontendSrc = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.difference ../. (lib.fileset.unions [
      ../core
      ../cli
      ../cerboid
      ../src-tauri
      ../desktop
      ../cerbruno
      ../Cargo.toml
      ../Cargo.lock
      ../docs
      ../openspec
      ../e2e
      ../test-vault.cerbo
      ../nix
      ../flake.nix
      ../flake.lock
    ]);
  };

  cerbo-frontend = pkgs.stdenv.mkDerivation {
    pname = "cerbo-frontend";
    # Without the commit: a Rust-only commit must not rebuild the frontend.
    version = cargoVersion;
    src = frontendSrc;
    nativeBuildInputs = [
      pkgs.bun
      pkgs.bun2nix.hook
    ];
    bunDeps = pkgs.bun2nix.fetchBunDeps {
      bunNix = ./bun.nix;
      src = frontendSrc;
    };
    buildPhase = ''
      bun install --no-save
      bun run build
    '';
    installPhase = ''
      mkdir -p $out
      cp -r build/* $out
    '';
  };

  # The pages that `cerbo-gtk` shows in WebKit (`web-views/`).
  cerbo-web-views = cerbo-frontend.overrideAttrs {
    pname = "cerbo-web-views";
    buildPhase = ''
      bun install --no-save
      bunx --bun svelte-kit sync
      bun run build:web-views
    '';
    installPhase = ''
      cp -r build-web-views $out
    '';
  };

  cerbo-tauri = rustPackage {
    pname = "cerbo-tauri";
    # Build only the desktop crate.
    cargoExtraArgs = "--locked -p cerbo-tauri";
    postPatch = desktopPatch cerbo-frontend;

    # wrapGAppsHook3 already wraps the binary; add ONNX Runtime to that wrapper.
    preFixup = ''
      gappsWrapperArgs+=(--set-default ORT_DYLIB_PATH ${ortDylibPath})
    '';

    # wrapGAppsHook3's wrapper must carry the GTK data dirs and ONNX Runtime:
    # check the finished $out. installCheck runs after fixup.
    doInstallCheck = true;
    installCheckPhase = ''
      runHook preInstallCheck
      # Every desktop says the version of the package.
      test "$(HOME=$TMPDIR $out/bin/cerbo-tauri --version)" = "cerbo-tauri ${version}"
      grep -qa XDG_DATA_DIRS $out/bin/cerbo-tauri
      grep -qa ORT_DYLIB_PATH $out/bin/cerbo-tauri
      runHook postInstallCheck
    '';

    postInstall = ''
      # Install desktop file. Its basename and StartupWMClass must equal the
      # program name (Wayland app_id and X11 WM_CLASS are both "cerbo-tauri"),
      # otherwise shells cannot match running windows to this entry and icon.
      mkdir -p $out/share/applications
      cp src-tauri/cerbo-tauri.desktop $out/share/applications/
      desktop-file-validate $out/share/applications/cerbo-tauri.desktop
      # cerbo: links open in Cerbo (spec os-link-handler).
      grep -q '^MimeType=x-scheme-handler/cerbo;$' $out/share/applications/cerbo-tauri.desktop

      # Install icons
      mkdir -p $out/share/icons/hicolor/scalable/apps
      cp src-tauri/icons/logo.svg $out/share/icons/hicolor/scalable/apps/cerbo-tauri.svg

      # Install fixed-size icons
      for size in 32 64 128; do
        mkdir -p $out/share/icons/hicolor/''${size}x''${size}/apps
        cp src-tauri/icons/''${size}x''${size}.png $out/share/icons/hicolor/''${size}x''${size}/apps/cerbo-tauri.png
      done
      mkdir -p $out/share/icons/hicolor/256x256/apps $out/share/icons/hicolor/512x512/apps
      cp src-tauri/icons/128x128@2x.png $out/share/icons/hicolor/256x256/apps/cerbo-tauri.png
      cp src-tauri/icons/icon.png $out/share/icons/hicolor/512x512/apps/cerbo-tauri.png
    '';
  };

  # The native desktop (desktop/README.md): GTK 4 and libadwaita instead of
  # GTK 3, so it has its own inputs and dependency build. Without
  # the feature `test-driver`: the package has no test socket.
  gtkCommon = removeAttrs common [ "TAURI_ENV_DEBUG" ] // {
    pname = "cerbo-gtk";
    cargoExtraArgs = "--locked -p cerbo-gtk";
    doCheck = false;
    nativeBuildInputs = [
      pkgs.pkg-config
      pkgs.rustPlatform.bindgenHook
      pkgs.makeWrapper
      pkgs.wrapGAppsHook4
      pkgs.glib # glib-compile-resources
      pkgs.desktop-file-utils
    ];
    buildInputs = [
      pkgs.oniguruma
      pkgs.openssl
      pkgs.libgit2
      pkgs.libssh2
      pkgs.rocksdb
      pkgs.zlib
      pkgs.librsvg
      pkgs.gsettings-desktop-schemas
      pkgs.adwaita-icon-theme
    ]
    ++ gtk4-deps;
  };

  cerbo-gtk = craneLib.buildPackage (gtkCommon // revEnv // {
    inherit version;
    cargoArtifacts = craneLib.buildDepsOnly (gtkCommon // { cargoCheckCommand = "true"; });
    meta.mainProgram = "cerbo-gtk";

    postInstall = ''
      install -Dm644 desktop/app/data/info.antono.cerbo.gtk.desktop -t $out/share/applications
      desktop-file-validate $out/share/applications/info.antono.cerbo.gtk.desktop
      # cerbo: links can open in this desktop too (spec os-link-handler).
      grep -q '^MimeType=x-scheme-handler/cerbo;$' $out/share/applications/info.antono.cerbo.gtk.desktop
      grep -q '^Exec=cerbo-gtk %u$' $out/share/applications/info.antono.cerbo.gtk.desktop
      install -Dm644 src-tauri/icons/logo.svg $out/share/icons/hicolor/scalable/apps/info.antono.cerbo.gtk.svg
      mkdir -p $out/share/cerbo-gtk
      cp -r --no-preserve=mode ${cerbo-web-views} $out/share/cerbo-gtk/web-views
    '';

    preFixup = ''
      gappsWrapperArgs+=(--set-default ORT_DYLIB_PATH ${ortDylibPath})
    '';

    doInstallCheck = true;
    installCheckPhase = ''
      runHook preInstallCheck
      grep -qa ORT_DYLIB_PATH $out/bin/cerbo-gtk
      HOME=$TMPDIR $out/bin/cerbo-gtk --info
      test "$(HOME=$TMPDIR $out/bin/cerbo-gtk --version)" = "cerbo-gtk ${version}"
      test -f $out/share/cerbo-gtk/web-views/canvas/index.html
      ! grep -qa CERBO_TEST_DRIVER $out/bin/.cerbo-gtk-wrapped
      runHook postInstallCheck
    '';
  });

  # The experimental native desktop on Rune (cerbruno/README.md). It is a Cargo
  # workspace of its own, with its own lock file, and uses `core` by path.
  cerbrunoSrc = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      (lib.fileset.difference ../cerbruno (lib.fileset.maybeMissing ../cerbruno/target))
      ../core
      # Only for Android, but cargo reads its manifest.
      ../cerboid
      # Both belong to the main workspace, whose manifest cargo reads.
      ../Cargo.toml
      # The logo in the window.
      ../src/favicon.svg
    ];
  };

  # Rune loads these at run time instead of linking them.
  cerbrunoLibraries = lib.makeLibraryPath [
    pkgs.fontconfig
    pkgs.libxkbcommon
    pkgs.vulkan-loader
    pkgs.wayland
    pkgs.libx11
    pkgs.libxcb
  ];

  # Its tests need a daemon, a display and cargo-nextest: they run in the dev
  # shell and not here.
  cerbo-rune = craneLib.buildPackage (removeAttrs common [ "TAURI_ENV_DEBUG" ] // revEnv // {
    pname = "cerbo-rune";
    inherit version;
    src = cerbrunoSrc;
    cargoLock = ../cerbruno/Cargo.lock;
    cargoToml = ../cerbruno/Cargo.toml;
    cargoExtraArgs = "--locked -p cerbruno";
    # The unpacked source is the repository; cargo runs in `cerbruno`.
    postUnpack = ''
      cd $sourceRoot/cerbruno
      sourceRoot="."
    '';
    # The dummy sources of a dependency build do not cover a path outside the
    # workspace (`core`), so everything is built in one step.
    cargoArtifacts = null;
    doCheck = false;
    nativeBuildInputs = [
      pkgs.pkg-config
      pkgs.rustPlatform.bindgenHook
      pkgs.makeWrapper
      pkgs.desktop-file-utils
    ];
    buildInputs = [
      pkgs.oniguruma
      pkgs.openssl
      pkgs.libgit2
      pkgs.libssh2
      pkgs.rocksdb
      pkgs.zlib
      pkgs.fontconfig
      pkgs.libxkbcommon
      pkgs.wayland
      pkgs.libx11
      pkgs.libxcb
    ];
    meta.mainProgram = "cerbo-rune";

    # The name of the desktop file is the app id of the window.
    postInstall = ''
      install -Dm644 data/cerbo-rune.desktop -t $out/share/applications
      desktop-file-validate $out/share/applications/cerbo-rune.desktop
      # cerbo: links can open in this desktop too (spec os-link-handler).
      grep -q '^MimeType=x-scheme-handler/cerbo;$' $out/share/applications/cerbo-rune.desktop
      grep -q '^Exec=cerbo-rune %u$' $out/share/applications/cerbo-rune.desktop
      install -Dm644 ../src/favicon.svg $out/share/icons/hicolor/scalable/apps/cerbo-rune.svg
      wrapProgram $out/bin/cerbo-rune \
        --prefix LD_LIBRARY_PATH : ${cerbrunoLibraries} \
        --set-default ORT_DYLIB_PATH ${ortDylibPath}
    '';

    doInstallCheck = true;
    installCheckPhase = ''
      runHook preInstallCheck
      test "$(HOME=$TMPDIR $out/bin/cerbo-rune --version)" = "cerbo-rune ${version}"
      runHook postInstallCheck
    '';
  });

  tauri-driver = import ./tauri-driver.nix { inherit pkgs; };
in
{
  inherit cerbo cerboid cerbo-frontend cerbo-tauri cerbo-gtk cerbo-rune tauri-driver tests;
}
