#!/usr/bin/env bash
# Signs updates, so SkewPlay installs only builds made by whoever holds the key, even if the
# download site were taken over. Needs OpenSSL 3 (Git for Windows includes it).
#
#   scripts/sign-update.sh new-key <private-key-file>
#       Makes a key pair. The private key goes to the file: keep it off GitHub and back it up.
#       The public half goes to update-key.pub: commit it, and every build made from then on
#       accepts signed updates only. Losing the private key means those builds can never
#       update themselves again.
#   scripts/sign-update.sh sign <private-key-file> <latest.json>
#       Adds the signature to the manifest. Run it whenever the manifest changes.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
case "${1:-}" in
  new-key)
    [ $# = 2 ] || { echo "usage: $0 new-key <private-key-file>" >&2; exit 2; }
    [ ! -e "$2" ] || { echo "$2 already exists; not replacing it" >&2; exit 1; }
    (umask 077; openssl genpkey -algorithm ed25519 -out "$2")
    openssl pkey -in "$2" -pubout -outform DER | tail -c 32 | base64 > "${UPDATE_KEY_PUB:-$ROOT/update-key.pub}"
    echo "Private key: $2 (keep it safe and private). Public key: ${UPDATE_KEY_PUB:-$ROOT/update-key.pub} (commit it)." ;;
  sign)
    [ $# = 3 ] || { echo "usage: $0 sign <private-key-file> <latest.json>" >&2; exit 2; }
    MESSAGE="$(mktemp)"; trap 'rm -f "$MESSAGE"' EXIT
    python3 -c 'import json,sys; m=json.load(open(sys.argv[1],encoding="utf-8")); sys.stdout.buffer.write("nigtube-update\n{build}\n{url}\n{sha256}\n".format(**m).encode())' "$3" > "$MESSAGE"
    SIGNATURE="$(openssl pkeyutl -sign -rawin -inkey "$2" -in "$MESSAGE" | base64 | tr -d '\r\n')"
    python3 -c 'import json,sys; p=sys.argv[1]; m=json.load(open(p,encoding="utf-8")); m["signature"]=sys.argv[2]; open(p,"w",encoding="utf-8").write(json.dumps(m,indent=2,ensure_ascii=False)+"\n")' "$3" "$SIGNATURE"
    echo "Signed $3" ;;
  *) sed -n '2,13p' "$0"; exit 2 ;;
esac
