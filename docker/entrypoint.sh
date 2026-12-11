#!/bin/sh
set -eu
umask 077
: "${JMAP_URL:?Set JMAP_URL to the JMAP server origin, for example https://mail.example.com}"
mkdir -p "$CACHE_DIR" "$(dirname "$CERT_PATH")" "$(dirname "$KEY_PATH")"
if [ ! -s "$CERT_PATH" ] || [ ! -s "$KEY_PATH" ]; then
    # Local/default only. Install a certificate trusted by the mail clients before exposing the port.
    openssl req -x509 -newkey rsa:2048 -nodes -days 825 \
        -subj "/CN=${TLS_HOSTNAME:-localhost}" \
        -addext "subjectAltName=DNS:${TLS_HOSTNAME:-localhost}" \
        -keyout "$KEY_PATH" -out "$CERT_PATH" >/dev/null 2>&1
fi
exec stalwart-imap-proxy
