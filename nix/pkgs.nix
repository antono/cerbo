{ pkgs, craneLib, tauri-deps, rev ? null, revDate ? null, revCount ? null }:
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

  # Settings every Rust build shares.
  common = {
    src = rustSrc;
    strictDeps = true;
    # The commit goes only on the final packages (rustPackage): in the
    # dependency build it would rebuild RocksDB on every commit.
    version = cargoVersion;
    # bindgenHook provides libclang for oxigraph's bundled RocksDB.
    nativeBuildInputs = [
      pkgs.pkg-config
      pkgs.rustPlatform.bindgenHook
    ];
    buildInputs = [
      pkgs.oniguruma
      pkgs.openssl
      pkgs.libgit2
      pkgs.libssh2
      pkgs.zlib
    ];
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
    # bindgen and RocksDB after its dependency build. The seed only makes C
    # output reproducible; bindgen generates no object code.
    preConfigure = ''
      BINDGEN_EXTRA_CLANG_ARGS=$(printf '%s' "$BINDGEN_EXTRA_CLANG_ARGS" | sed -E 's/ ?-frandom-seed=[^ ]*//g')
      export BINDGEN_EXTRA_CLANG_ARGS
    '';
  };

  # A package built from crates of the workspace. Its dependencies are built
  # first, in a derivation of their own that only Cargo.lock, the Cargo.toml
  # files and these settings change, so editing our own code no longer
  # recompiles every dependency (oxigraph's bundled RocksDB is most of that
  # time). The dependency build takes the package's own cargo arguments:
  # cargo picks dependency features per set of crates built, and any
  # difference would rebuild them (RocksDB with them).
  rustPackage = args:
    let
      a = common // args // {
        nativeBuildInputs = common.nativeBuildInputs ++ (args.nativeBuildInputs or [ ]);
        buildInputs = common.buildInputs ++ (args.buildInputs or [ ]);
      };
      cargoArtifacts = craneLib.buildDepsOnly (removeAttrs a [ "postInstall" "preFixup" "postFixup" "postPatch" "preCheck" "installCheckPhase" "doInstallCheck" "meta" ] // {
        pname = "${args.pname}-deps";
        cargoTestExtraArgs = "--no-run ${args.cargoTestExtraArgs or ""}";
        # `cargo check` would run the RocksDB build script a second time.
        cargoCheckCommand = "true";
      });
    in
    # Like the version, the commit goes only on the final package.
    craneLib.buildPackage (a // revEnv // { inherit cargoArtifacts version; });

  cerbo = rustPackage {
    pname = "cerbo";
    # Build only the CLI crate: without -p, cargo builds the whole workspace
    # and the install hook would copy the desktop binary in as well.
    cargoExtraArgs = "--locked -p cerbo";
    cargoTestExtraArgs = "-p cerbo-core";
    nativeBuildInputs = [
      pkgs.mandown
      pkgs.makeWrapper
    ];
    # Network-dependent tests are #[ignore]d; the rest run in the sandbox.
    doCheck = true;
    # Vault git tests read Cerbo's commits back with the git program, and the
    # LFS interop test clones and pushes with git-lfs (against an in-process
    # LFS server on 127.0.0.1, so no network).
    nativeCheckInputs = [ pkgs.git pkgs.git-lfs ];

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

  # The daemon: one process per user that owns every registered vault. Its
  # integration tests start real daemons on sockets in temporary directories,
  # which the build sandbox allows.
  cerboid = rustPackage {
    pname = "cerboid";
    cargoExtraArgs = "--locked -p cerboid";
    # The sandbox integration test runs real bwrap (checked: the Nix build
    # sandbox allows the nested user namespace). Where a builder does not, the
    # test skips itself with a message instead of failing.
    preCheck = ''
      export CERBO_BWRAP=${pkgs.bubblewrap}/bin/bwrap
    '';
    nativeBuildInputs = [ pkgs.makeWrapper ];
    doCheck = true;
    # The credentials test syncs with an in-process git smart-HTTP server on
    # 127.0.0.1, which answers with `git http-backend` (no network).
    nativeCheckInputs = [ pkgs.git ];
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

  cerbo-desktop = rustPackage {
    pname = "cerbo-desktop";
    # Build and test only the desktop crate; the CLI and core tests run in
    # the `cerbo` package above, which this one depends on.
    cargoExtraArgs = "--locked -p cerbo-desktop";
    nativeBuildInputs = [
      pkgs.wrapGAppsHook3
      pkgs.gobject-introspection
      pkgs.jq
      pkgs.desktop-file-utils
    ];
    buildInputs = tauri-deps ++ [ pkgs.gtk3 pkgs.gsettings-desktop-schemas pkgs.adwaita-icon-theme ];

    postPatch = ''
      # The cdylib in src-tauri/Cargo.toml is for Android: drop it here, or
      # the build would link a 230 MiB libcerbo_lib.so for nothing.
      sed -i 's/^crate-type = \["rlib", "cdylib"\]$/crate-type = ["rlib"]/' src-tauri/Cargo.toml
      grep -qx 'crate-type = \["rlib"\]' src-tauri/Cargo.toml

      # Nullify devUrl and point frontendDist to the built frontend in the Nix store
      jq '.build.devUrl = null | .build.frontendDist = "${cerbo-frontend}"' src-tauri/tauri.conf.json > src-tauri/tauri.conf.json.tmp
      mv src-tauri/tauri.conf.json.tmp src-tauri/tauri.conf.json
    '';

    # Ensure Tauri doesn't try to use a dev server
    TAURI_ENV_DEBUG = "false";

    # wrapGAppsHook3 already wraps the binary; add ONNX Runtime to that wrapper.
    preFixup = ''
      gappsWrapperArgs+=(--set-default ORT_DYLIB_PATH ${ortDylibPath})
    '';

    # wrapGAppsHook3's wrapper must carry the GTK data dirs and ONNX Runtime:
    # check the finished $out. installCheck runs after fixup.
    doInstallCheck = true;
    installCheckPhase = ''
      runHook preInstallCheck
      test -x $out/bin/cerbo-desktop
      grep -qa XDG_DATA_DIRS $out/bin/cerbo-desktop
      grep -qa ORT_DYLIB_PATH $out/bin/cerbo-desktop
      runHook postInstallCheck
    '';

    postInstall = ''
      # Install desktop file. Its basename and StartupWMClass must equal the
      # program name (Wayland app_id and X11 WM_CLASS are both "cerbo-desktop"),
      # otherwise shells cannot match running windows to this entry and icon.
      mkdir -p $out/share/applications
      cp src-tauri/cerbo-desktop.desktop $out/share/applications/
      desktop-file-validate $out/share/applications/cerbo-desktop.desktop
      # cerbo: links open in Cerbo (spec os-link-handler).
      grep -q '^MimeType=x-scheme-handler/cerbo;$' $out/share/applications/cerbo-desktop.desktop

      # Install icons
      mkdir -p $out/share/icons/hicolor/scalable/apps
      cp src-tauri/icons/logo.svg $out/share/icons/hicolor/scalable/apps/cerbo-desktop.svg

      # Install fixed-size icons
      for size in 32 64 128; do
        mkdir -p $out/share/icons/hicolor/''${size}x''${size}/apps
        cp src-tauri/icons/''${size}x''${size}.png $out/share/icons/hicolor/''${size}x''${size}/apps/cerbo-desktop.png
      done
      mkdir -p $out/share/icons/hicolor/256x256/apps $out/share/icons/hicolor/512x512/apps
      cp src-tauri/icons/128x128@2x.png $out/share/icons/hicolor/256x256/apps/cerbo-desktop.png
      cp src-tauri/icons/icon.png $out/share/icons/hicolor/512x512/apps/cerbo-desktop.png
    '';
  };
  # Not in nixpkgs. Bridges WebdriverIO to WebKitWebDriver for e2e tests.
  tauri-driver = pkgs.rustPlatform.buildRustPackage rec {
    pname = "tauri-driver";
    version = "2.1.0";
    src = pkgs.fetchCrate {
      inherit pname version;
      hash = "sha256-Ttik3t/IUnze3SHcpH9zPS1UwW9B/V70Wvel+eBHhOE=";
    };
    cargoHash = "sha256-x7cz2KLNLJRlPqahV/BwyYJcncfUyhIp6/gORhvudZI=";
  };
in
{
  inherit cerbo cerboid cerbo-frontend cerbo-desktop tauri-driver;
}
