#!/usr/bin/env bash
# Usage: scripts/render-previews.sh <outdir> [name ...]
# Renders the app's own OpenGL frame from JSON fixtures (no desktop capture, no audio).
# With names, only those previews are rendered (e.g. `home player`).
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: $0 <outdir> [name ...]" >&2; exit 2; }
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$(mkdir -p "$1" && cd "$1" && pwd)"; shift
ONLY=" $* "
cd "$ROOT"
cargo build
# Artwork: serve tests/fixtures/art over localhost (the app only loads http(s) images).
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
(cd "$ROOT/tests/fixtures" && exec python3 -m http.server "$PORT" --bind 127.0.0.1 >/dev/null 2>&1) &
SRV=$!
TMP="$(mktemp -d)"
trap 'kill $SRV 2>/dev/null; rm -rf "$TMP"' EXIT
for f in "$ROOT"/tests/fixtures/preview-*.json; do sed "s/__PORT__/$PORT/g" "$f" > "$TMP/$(basename "$f")"; done
# Hover variant: the pointer rests on the second Home card.
python3 -c 'import json,sys;d=json.load(open(sys.argv[1]));d["pointer"]=[700,330];json.dump(d,open(sys.argv[2],"w"))' "$TMP/preview-home.json" "$TMP/preview-hover.json"
# Interaction variants: a fixture may place the pointer and click once to open a menu.
variant() { # base out json-patch
  python3 -c 'import json,sys;d=json.load(open(sys.argv[1]));d.update(json.loads(sys.argv[3]));json.dump(d,open(sys.argv[2],"w"))' "$TMP/$1" "$TMP/$2" "$3"
}
variant preview-home.json preview-menu-account.json '{"click":[1094,36],"pointer":[1094,36]}'
variant preview-home.json preview-menu-card.json '{"click":[570,330],"secondary":true}'
variant preview-home.json preview-queue-hover.json '{"pointer":[1200,460]}'
variant preview-home.json preview-audio-select.json '{"click":[600,273]}'
variant preview-home.json preview-appearance.json '{"click":[1054,36]}' 
ROOM='[{"id":"me","name":"Maya","host":true,"how":"Hearing"},{"id":"b","name":"Arjun","host":false,"how":"Hearing"},{"id":"c","name":"Sofia","host":false,"how":"Loading"}]'
variant preview-home.json preview-together.json '{"together":{}}'
variant preview-home.json preview-together-wrong.json '{"together":{"typed":"2F7K-Q9MD","trouble":"Nobody is listening with this code right now. Ask your friend for a new one."}}'
variant preview-home.json preview-together-joining.json '{"together":{"people":[]}}'
variant preview-home.json preview-together-host.json "{\"together\":{\"people\":$ROOM}}"
variant preview-home.json preview-together-alone.json '{"together":{"people":[{"id":"me","name":"Maya","host":true,"how":"Hearing"}]}}'
variant preview-home.json preview-together-friend.json '{"together":{"lost":true,"rules":{"shared":false},"people":[{"id":"a","name":"Arjun","host":true,"how":"Hearing"},{"id":"me","name":"Maya","host":false,"how":"Hearing"},{"id":"c","name":"Sofia Lindqvist-Montgomery","host":false,"how":"Without"},{"id":"d","name":"Jonas","host":false,"how":"Away"}]}}'
variant preview-home.json preview-together-head.json "{\"together\":{\"open\":false,\"people\":$ROOM}}"
sleep 1
BIN="$ROOT/target/debug/skewplay"
FX="$TMP"
render() { # name fixture size [extra flags]
  local name=$1 fixture=$2 size=$3; shift 3
  [ "$ONLY" = "  " ] || [[ "$ONLY" == *" $name "* ]] || return 0
  rm -f "$OUT/$name.png"
  LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a -s "-screen 0 2000x1200x24" "$BIN" \
    --render-preview "$OUT/$name.png" --preview-size "$size" \
    --preview-fixture "$FX/$fixture" "$@" >/dev/null 2>&1 || true
  [ -s "$OUT/$name.png" ] && echo "wrote $OUT/$name.png" || { echo "FAILED $name" >&2; return 1; }
}
render home preview-home.json 1460x960
render home-clear preview-idle.json 1460x960 --preview-clearness 1
render home-compact preview-home.json 1040x700
render home-wide preview-home.json 1920x1080
render home-hover preview-hover.json 1460x960
render home-loading preview-loading.json 1460x960
render nothing-playing preview-idle.json 1460x960
render player preview-home.json 1460x960 --preview-full
render player-compact preview-home.json 1040x700 --preview-full
render lyrics preview-thread.json 1460x960 --preview-lyrics
render lyrics-compact preview-thread.json 1040x700 --preview-lyrics
render lyrics-floating preview-home.json 1460x960 --preview-lyrics --preview-floating-lyrics
render queue preview-home.json 1460x960 --preview-queue
render queue-hover preview-queue-hover.json 1460x960 --preview-queue
render menu-account preview-menu-account.json 1460x960
render menu-card preview-menu-card.json 1460x960
render audio-select preview-audio-select.json 1460x960 --preview-audio
render appearance preview-appearance.json 1460x960
python3 "$ROOT/scripts/preview-stats.py" "$TMP/listens" "$PORT"
render for-you preview-for-you.json 1460x960 --preview-stats "$TMP/listens"
render found preview-found.json 1460x960
render found-compact preview-found.json 1040x700
render found-mosaic preview-found.json 1460x960 --preview-mosaic
render search preview-search.json 1460x960
render search-results preview-search-results.json 1460x960
render audio preview-home.json 1460x960 --preview-audio
render collection preview-collection.json 1460x960
render transfer preview-transfer.json 1460x960
render releases preview-releases.json 1460x960
render smart preview-smart.json 1460x960
render song-info preview-song-info.json 1460x960
render downloads preview-downloads.json 1460x960
render home-disconnected preview-disconnected.json 1460x960
render connect preview-disconnected.json 1460x960 --connect-music
render together preview-together.json 1460x960
render together-wrong preview-together-wrong.json 1040x700
render together-joining preview-together-joining.json 1460x960 --preview-mosaic
render together-host preview-together-host.json 1460x960
render together-host-compact preview-together-host.json 1040x700
render together-alone preview-together-alone.json 1460x960 --preview-mosaic
render together-friend preview-together-friend.json 1460x960
render together-head preview-together-head.json 1460x960
render together-head-mosaic preview-together-head.json 1460x960 --preview-mosaic
