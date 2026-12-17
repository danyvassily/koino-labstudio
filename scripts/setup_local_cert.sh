#!/bin/zsh
set -euo pipefail

CERT_NAME="${KOINO_SIGN_IDENTITY:-KOINO Labstudio Local}"

if security find-identity -v -p codesigning | grep -Fq "\"$CERT_NAME\""; then
  echo "CERT_ALREADY_EXISTS: '$CERT_NAME' is already installed in your login keychain."
  exit 0
fi

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/koino-cert.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

cat > "$TMP_DIR/cert.cfg" <<EOF
[req]
distinguished_name = req_distinguished_name
x509_extensions = v3_codesign
prompt = no

[req_distinguished_name]
CN = $CERT_NAME
O = KOINO labstudio Open Source

[v3_codesign]
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
basicConstraints = critical, CA:false
subjectKeyIdentifier = hash
EOF

openssl req -x509 -newkey rsa:2048 -nodes \
  -keyout "$TMP_DIR/key.pem" \
  -out "$TMP_DIR/cert.pem" \
  -days 3650 \
  -config "$TMP_DIR/cert.cfg" >/dev/null 2>&1

openssl pkcs12 -export -legacy \
  -out "$TMP_DIR/cert.p12" \
  -inkey "$TMP_DIR/key.pem" \
  -in "$TMP_DIR/cert.pem" \
  -passout pass:koino-local >/dev/null 2>&1

KEYCHAIN="${HOME}/Library/Keychains/login.keychain-db"
security import "$TMP_DIR/cert.p12" -k "$KEYCHAIN" -P "koino-local" -T /usr/bin/codesign
echo "Certificate '$CERT_NAME' imported. Trusting for Code Signing in login keychain..."
security add-trusted-cert -d -r trustRoot -p codeSign -k "$KEYCHAIN" "$TMP_DIR/cert.pem" || true

echo ""
echo "DONE! Re-run ./scripts/build.sh — macOS will now remember this app's signing identity across rebuilds."
