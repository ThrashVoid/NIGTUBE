#!/usr/bin/env bash
# Usage: scripts/build-installer.sh <tools-dir> [out.exe]
# Builds SkewPlay-Setup.exe from the Windows release build:
#   SkewPlay.exe (target/x86_64-pc-windows-gnu/release), WebView2Loader.dll,
#   the yt-dlp tools folder, and Microsoft's WebView2 Runtime bootstrapper
#   (installed only on PCs that don't have WebView2 yet).
# With WEBVIEW2_SETUP set to a copy of that bootstrapper, it isn't downloaded.
# Needs makensis (apt install nsis). Build the exe first:
#   SKEWPLAY_BUILD=2026.12.21 cargo build --release --target x86_64-pc-windows-gnu
# SKEWPLAY_BUILD is the build number the in-app updater compares with latest.json
# on the download site; publish both together (see site/download/latest.json).
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: $0 <tools-dir> [out.exe]" >&2; exit 2; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS="$(cd "$1" && pwd)"
OUT="$(realpath -m "${2:-$ROOT/dist/SkewPlay-Setup.exe}")"
REL="$ROOT/target/x86_64-pc-windows-gnu/release"
[ -s "$REL/skewplay.exe" ] || { echo "missing $REL/skewplay.exe" >&2; exit 1; }
[ -s "$TOOLS/yt-dlp.exe" ] || { echo "missing $TOOLS/yt-dlp.exe" >&2; exit 1; }
# Some Rust and linker versions together make an exe that crashes at start, on real Windows only.
python3 "$ROOT/scripts/check-exe.py" "$REL/skewplay.exe"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$REL/skewplay.exe" "$STAGE/SkewPlay.exe"
LOADER="$(find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -path '*webview2-com-sys-*/x64/WebView2Loader.dll' | sort | tail -1)"
cp "$LOADER" "$STAGE/WebView2Loader.dll"
# Cargo has kept build output under build/<name>-<hash>/ and build/<name>/<hash>/.
cp "$(find "$REL/build/" -path '*skewplay*/out/skewplay.ico' -printf '%T@ %p\n' | sort -n | tail -1 | cut -d' ' -f2-)" "$STAGE/skewplay.ico"
cp -r "$TOOLS" "$STAGE/tools"
if [ -n "${WEBVIEW2_SETUP:-}" ]; then cp "$WEBVIEW2_SETUP" "$STAGE/MicrosoftEdgeWebview2Setup.exe"
else curl -fsSL -o "$STAGE/MicrosoftEdgeWebview2Setup.exe" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"; fi
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
mkdir -p "$(dirname "$OUT")"
makensis -V2 -DSTAGE="$STAGE" -DVERSION="$VERSION" -DOUTFILE="$OUT" "$ROOT/installer/skewplay.nsi"
ls -la "$OUT"
