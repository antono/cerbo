#!/usr/bin/env bash
# Builds cerbo-rune as an APK, in the Android shell of this repository:
#
#   devenv --profile android shell -- cerbruno/android.sh            release, arm64
#   devenv --profile android shell -- cerbruno/android.sh --debug    debuggable
#
# Further arguments go to `rune android build` (`--help` lists them), such as
# `--abi x86_64`. Without a key of your own the APK is signed with a debug key
# made in `target/android`. An update installs only over an app signed with the
# same key, so sign what you give away with a key you keep, named by
# RUNE_ANDROID_KEYSTORE, RUNE_ANDROID_KEY_ALIAS and RUNE_ANDROID_STORE_PASS.
set -euo pipefail
cd "$(dirname "$0")"

: "${ANDROID_HOME:?run this in the Android shell: devenv --profile android shell}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
target="${CARGO_TARGET_DIR:-$PWD/target}"
staged="$target/android/package"

mode=(--release)
debuggable=false
abi=(--abi arm64-v8a)
args=()
for arg in "$@"; do
  case "$arg" in
    --debug) mode=() debuggable=true ;;
    --abi | --abi=*) abi=(); args+=("$arg") ;;
    *) args+=("$arg") ;;
  esac
done

# Rune names the C compiler of the NDK only, and RocksDB is C++.
clang="$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CXX_aarch64_linux_android="$clang/aarch64-linux-android26-clang++"
export CXX_x86_64_linux_android="$clang/x86_64-linux-android26-clang++"

# Rune's own packer, at the revision the app is built with.
rev=$(sed -n 's/^rune = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
tools="$target/rune-cli/$rev"
if [ ! -x "$tools/bin/rune" ]; then
  cargo install --locked --git https://github.com/anomalyco/rune --rev "$rev" \
    --root "$tools" --target-dir "$target/rune-cli/build" rune-cli
fi

# The manifest with the version of the workspace, and the icon of the other
# Android app.
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
IFS=. read -r major minor patch <<<"$version"
icons=../src-tauri/gen/android/app/src/main/res
rm -rf "$staged"
mkdir -p "$staged/res/values"
sed -e "s/android:versionCode=\"1\"/android:versionCode=\"$((major * 1000000 + minor * 1000 + patch))\"/" \
  -e "s/android:versionName=\"0.0.0\"/android:versionName=\"$version\"/" \
  -e "s/<application$/<application\n        android:debuggable=\"$debuggable\"/" \
  crates/android/AndroidManifest.xml >"$staged/AndroidManifest.xml"
cp -r "$icons"/mipmap-* "$staged/res/"
cp "$icons/values/ic_launcher_background.xml" "$staged/res/values/"

# The C++ library RocksDB needs is not part of Android.
for abi_triple in arm64-v8a:aarch64-linux-android x86_64:x86_64-linux-android; do
  mkdir -p "$staged/libs/${abi_triple%%:*}"
  cp "$clang/../sysroot/usr/lib/${abi_triple#*:}/libc++_shared.so" "$staged/libs/${abi_triple%%:*}/"
done

# The dexer is older than kotlinc and says so for every class. What it
# complains about is for Kotlin reflection, which nothing here uses.
quiet() {
  grep --line-buffered -vE 'malformed kotlin\.Metadata|otlin metadata|^com\.android\.tools\.r8\.|^\s+at ' || true
}

"$tools/bin/rune" android build --manifest-path crates/android/Cargo.toml \
  --package cerbo-rune-android "${mode[@]}" "${abi[@]}" \
  --android-manifest "$staged/AndroidManifest.xml" --res "$staged/res" \
  --jni-libs "$staged/libs" \
  --target-dir "$target" --out-dir "$target/android" "${args[@]}" 2> >(quiet >&2)
