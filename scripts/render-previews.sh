#!/usr/bin/env bash
# Usage: scripts/render-previews.sh <outdir>
set -euo pipefail
[ $# -eq 1 ] || { echo "usage: $0 <outdir>" >&2; exit 2; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$(mkdir -p "$1" && cd "$1" && pwd)"
cd "$ROOT"
cargo build
# Artwork: serve tests/fixtures/art over localhost (the app only loads http(s) images).
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
(cd "$ROOT/tests/fixtures" && exec python3 -m http.server "$PORT" --bind 127.0.0.1 >/dev/null 2>&1) &
SRV=$!
TMP="$(mktemp -d)"
trap 'kill $SRV 2>/dev/null; rm -rf "$TMP"' EXIT
for f in preview-home preview-search; do sed "s/__PORT__/$PORT/g" "$ROOT/tests/fixtures/$f.json" > "$TMP/$f.json"; done
sleep 1
BIN="$ROOT/target/debug/nigtube"
FX="$TMP"
render() { # name fixture size [extra flags]
  local name=$1 fixture=$2 size=$3; shift 3
  LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s "-screen 0 1600x1100x24" "$BIN" \
    --render-preview "$OUT/$name.png" --preview-size "$size" \
    --preview-fixture "$FX/$fixture" "$@" 2>/dev/null || true
  [ -s "$OUT/$name.png" ] && echo "wrote $OUT/$name.png" || { echo "FAILED $name" >&2; return 1; }
}
render home preview-home.json 1460x960
render home-compact preview-home.json 1040x700
render player preview-home.json 1460x960 --preview-full
render search preview-search.json 1460x960
