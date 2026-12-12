#!/usr/bin/env bash
# Usage: scripts/build-installer.sh <tools-dir> [out.exe]
# Builds NIGTUBE-Setup.exe from the Windows release build:
#   NIGTUBE.exe (target/x86_64-pc-windows-gnu/release), WebView2Loader.dll,
#   the yt-dlp tools folder, and Microsoft's WebView2 Runtime bootstrapper
#   (installed only on PCs that don't have WebView2 yet).
# Needs makensis (apt install nsis). Build the exe first:
#   cargo build --release --target x86_64-pc-windows-gnu
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: $0 <tools-dir> [out.exe]" >&2; exit 2; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS="$(cd "$1" && pwd)"
OUT="$(realpath -m "${2:-$ROOT/dist/NIGTUBE-Setup.exe}")"
REL="$ROOT/target/x86_64-pc-windows-gnu/release"
[ -s "$REL/nigtube.exe" ] || { echo "missing $REL/nigtube.exe" >&2; exit 1; }
[ -s "$TOOLS/yt-dlp.exe" ] || { echo "missing $TOOLS/yt-dlp.exe" >&2; exit 1; }
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$REL/nigtube.exe" "$STAGE/NIGTUBE.exe"
# Code signing (optional): see scripts/sign.sh. Signs the app, the uninstaller and the installer.
SIGN="$ROOT/scripts/sign.sh"
"$SIGN" "$STAGE/NIGTUBE.exe"
LOADER="$(find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -path '*webview2-com-sys-*/x64/WebView2Loader.dll' | sort | tail -1)"
cp "$LOADER" "$STAGE/WebView2Loader.dll"
cp "$(ls -t "$REL"/build/nigtube-*/out/nigtube.ico | head -1)" "$STAGE/nigtube.ico"
cp -r "$TOOLS" "$STAGE/tools"
curl -fsSL -o "$STAGE/MicrosoftEdgeWebview2Setup.exe" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
mkdir -p "$(dirname "$OUT")"
makensis -V2 -DSTAGE="$STAGE" -DVERSION="$VERSION" -DOUTFILE="$OUT" -DSIGN="$SIGN" "$ROOT/installer/nigtube.nsi"
ls -la "$OUT"
