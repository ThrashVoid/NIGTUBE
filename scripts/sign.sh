#!/usr/bin/env bash
# Usage: scripts/sign.sh <file.exe>
# Authenticode-signs a Windows executable in place with osslsigncode, when a certificate is
# configured; otherwise does nothing (unsigned builds still work, Windows just warns).
#   SIGN_PFX       path to the code signing certificate (.pfx / .p12)
#   SIGN_PASSWORD  its password (keep it in the environment's secrets, never in the repo)
#   SIGN_TIMESTAMP timestamp server (default: http://timestamp.sectigo.com)
# Certificates kept on a hardware token or in a cloud signing service (Azure Trusted Signing,
# DigiCert KeyLocker, SSL.com eSigner) are signed with that service's own tool instead; set
# SIGN_COMMAND to it, with {} where the file goes.
set -euo pipefail
FILE="$1"
if [ -n "${SIGN_COMMAND:-}" ]; then
  eval "${SIGN_COMMAND//\{\}/\"$FILE\"}"
  exit 0
fi
[ -n "${SIGN_PFX:-}" ] || exit 0
command -v osslsigncode >/dev/null || { echo "osslsigncode is needed to sign (apt install osslsigncode)" >&2; exit 1; }
TMP="$FILE.signed"
osslsigncode sign -pkcs12 "$SIGN_PFX" ${SIGN_PASSWORD:+-pass "$SIGN_PASSWORD"} \
  -n "NIGTUBE" -i "https://nigtube.vercel.app" -h sha256 \
  -ts "${SIGN_TIMESTAMP:-http://timestamp.sectigo.com}" -in "$FILE" -out "$TMP"
mv "$TMP" "$FILE"
if osslsigncode verify -in "$FILE" >/dev/null 2>&1; then
  echo "signed $(basename "$FILE")"
else
  echo "signed $(basename "$FILE") (the certificate chain is not trusted on this machine)" >&2
fi
