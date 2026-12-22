#!/usr/bin/env bash
# Builds Device as a Flatpak (spec 032) and writes a single-file bundle:
#   <out dir>/Device-<version>-linux-<arch>.flatpak
#
# Usage: tools/flatpak/build.sh <out dir>
# Needs: flatpak, flatpak-builder, python3 (with venv), git and network access (the runtime,
# SDK and Rust extension come from Flathub; crates and the engine's third-party code are
# downloaded before the offline build). Install the bundle with
#   flatpak install --user Device-<version>-linux-<arch>.flatpak
set -euo pipefail
out="${1:?usage: tools/flatpak/build.sh <out dir>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
here="$root/tools/flatpak"
app_id=io.github.devicedaw.Device
manifest="$here/$app_id.yml"
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")
arch="$(flatpak --default-arch)"
mkdir -p "$out" "$here/generated" "$here/.build"
out="$(cd "$out" && pwd)"

# The engine's third-party code must be at the commits engine/CMakeLists.txt pins.
for var in DSTUDIO_CLAP_TAG_COMMIT DSTUDIO_VST3SDK_TAG_COMMIT DSTUDIO_STRETCH_TAG_COMMIT \
  DSTUDIO_LINEAR_TAG_COMMIT DSTUDIO_DR_LIBS_COMMIT DSTUDIO_STB_COMMIT; do
  commit=$(sed -n "s/^set($var \([0-9a-f]\{40\}\))$/\1/p" "$root/engine/CMakeLists.txt")
  [ -n "$commit" ] || { echo "build.sh: no $var in engine/CMakeLists.txt" >&2; exit 1; }
  grep -q "commit: $commit" "$manifest" || {
    echo "build.sh: $var is $commit in engine/CMakeLists.txt, but $(basename "$manifest") builds another commit" >&2
    exit 1
  }
done

# Every crate in Cargo.lock as a Flatpak source, so cargo builds offline. The generator is
# flatpak-builder-tools' own, pinned by commit and checked by hash.
gen_commit=9d86d336a39b9af38b86f114b6ce5820fe260f91
gen_sha256=0a2db6be87d75910facef28ab46d4d6460802e8419ab850d0caa6a364d26b380
gen="$here/.build/flatpak-cargo-generator.py"
if ! echo "$gen_sha256  $gen" | sha256sum -c --status 2>/dev/null; then
  curl -fsSL -o "$gen" "https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/$gen_commit/cargo/flatpak-cargo-generator.py"
  echo "$gen_sha256  $gen" | sha256sum -c --status || { echo "build.sh: flatpak-cargo-generator.py hash mismatch" >&2; exit 1; }
fi
venv="$here/.build/venv"
if [ ! -x "$venv/bin/python" ]; then
  python3 -m venv "$venv"
  "$venv/bin/pip" install --quiet 'aiohttp>=3.9.5,<4' 'tomlkit>=0.13.3,<1' 'PyYAML>=6.0.2,<7'
fi
"$venv/bin/python" "$gen" "$root/Cargo.lock" -o "$here/generated/cargo-sources.json"

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --install-deps-from=flathub --force-clean --ccache \
  --state-dir="$here/.build/state" --repo="$here/.build/repo" \
  "$here/.build/app" "$manifest"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$here/.build/repo" "$out/Device-$version-linux-$arch.flatpak" "$app_id"
echo "$out/Device-$version-linux-$arch.flatpak"
