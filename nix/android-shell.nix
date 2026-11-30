# `nix develop .#android`: everything `bun tauri android dev|build` needs.
#
# The Android SDK and NDK come from nixpkgs' androidenv (unfree, license
# accepted here, for this shell only). Gradle downloads its own plugins and
# Maven dependencies into ~/.gradle on the first build, so the APK is built
# from this shell, not with `nix build`.
{
  system,
  nixpkgs,
  rust-overlay,
  dev-deps,
}:
let
  pkgs = import nixpkgs {
    inherit system;
    overlays = [ rust-overlay.overlays.default ];
    config = {
      allowUnfree = true;
      android_sdk.accept_license = true;
    };
  };
  lib = pkgs.lib;

  ndkVersion = "27.3.13750724";
  # The version the Android Gradle plugin (gen/android) asks for: it cannot
  # install another into the read-only SDK.
  buildToolsVersion = "36.0.0";

  android = pkgs.androidenv.composeAndroidPackages {
    # src-tauri/gen/android compiles against SDK 36: androidenv installs 37
    # as `android-37.0`, which Gradle does not find for compileSdk = 37.
    platformVersions = [ "36" ];
    buildToolsVersions = [ buildToolsVersion ];
    includeNDK = true;
    ndkVersions = [ ndkVersion ];
    abiVersions = [ "arm64-v8a" ];
  };
  sdk = "${android.androidsdk}/libexec/android-sdk";

  # The nixpkgs rustc has no Android standard library; this one does.
  rust = pkgs.rust-bin.stable.latest.default.override {
    targets = [ "aarch64-linux-android" ];
    extensions = [ "rust-src" ];
  };

  # The Tauri CLI runs `rustup target add` for every Android target. The
  # toolchain above comes from Nix and has only aarch64, so this stand-in
  # accepts the call and warns about targets it does not have.
  rustup-shim = pkgs.writeShellScriptBin "rustup" ''
    if [ "$1 $2" = "target add" ]; then
      shift 2
      for t in "$@"; do
        [ -d "$(rustc --print sysroot)/lib/rustlib/$t" ] \
          || echo "rustup (nix shim): $t is not in this toolchain; add it in nix/android-shell.nix" >&2
      done
      exit 0
    fi
    echo "rustup (nix shim): only 'rustup target add' is supported; the toolchain comes from Nix" >&2
    exit 1
  '';
in
pkgs.mkShell {
  # The desktop shell's Rust tools are left out: `rust` replaces them.
  packages =
    lib.filter (p: !(builtins.elem (lib.getName p) [ "rustc" "cargo" "clippy" "rustfmt" ])) dev-deps
    ++ [
      rust
      rustup-shim
      android.androidsdk
      pkgs.jdk17
      pkgs.pkg-config
    ];
  # oxigraph's bundled RocksDB goes through bindgen, which needs libclang.
  nativeBuildInputs = [ pkgs.rustPlatform.bindgenHook ];

  env = {
    ANDROID_HOME = sdk;
    ANDROID_SDK_ROOT = sdk;
    NDK_HOME = "${sdk}/ndk/${ndkVersion}";
    ANDROID_NDK_ROOT = "${sdk}/ndk/${ndkVersion}";
    JAVA_HOME = pkgs.jdk17.home;
    # bindgenHook fills BINDGEN_EXTRA_CLANG_ARGS with the host's glibc headers,
    # which break RocksDB's bindings for Android. bindgen reads the
    # target-specific variable first: give it the NDK's sysroot instead.
    BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android = lib.concatStringsSep " " [
      "--target=aarch64-linux-android24"
      "--sysroot=${sdk}/ndk/${ndkVersion}/toolchains/llvm/prebuilt/linux-x86_64/sysroot"
    ];
    # Gradle's own aapt2 is a dynamically linked binary that does not run on
    # NixOS; use the one from the SDK.
    GRADLE_OPTS = "-Dorg.gradle.project.android.aapt2FromMavenOverride=${sdk}/build-tools/${buildToolsVersion}/aapt2";
  };

  shellHook = ''
    echo "Cerbo Android environment"
    echo "  rustc $(rustc --version)"
    echo "  NDK   $NDK_HOME"
  '';
}
