# `devenv --profile android shell`: everything `bun tauri android dev|build`
# needs, as a devenv module on top of the desktop shell (devenv.nix).
#
# The Android SDK and NDK come from nixpkgs' androidenv (unfree, license
# accepted here, for this shell only). Gradle downloads its own plugins and
# Maven dependencies into ~/.gradle on the first build, so the APK is built
# from this shell, not with `nix build`.
#
# `nixpkgs` and `rust-overlay` are source trees, at the revisions in flake.lock.
{
  system,
  nixpkgs,
  rust-overlay,
}:
let
  pkgs = import nixpkgs {
    inherit system;
    overlays = [ (import rust-overlay) ];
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
    targets = [
      "aarch64-linux-android"
      # For an emulator on a PC.
      "x86_64-linux-android"
    ];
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
{
  # Before the desktop shell's packages, so this Rust (with the Android
  # standard library) and the `rustup` stand-in are the ones on PATH.
  packages = lib.mkBefore [
    rust
    rustup-shim
    android.androidsdk
    pkgs.jdk17
    # Rune packs its APK without Gradle (cerbruno/android.sh).
    pkgs.kotlin
  ];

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

  enterShell = ''
    [ -t 1 ] && echo "  Android: NDK $NDK_HOME"
    true
  '';
}
