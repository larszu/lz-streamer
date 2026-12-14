# Source from macos.sh. Only a complete credential set enables distribution signing.
sign_app=(--sign -)
sign_worker=(--sign -)
sign_pkg=()
if [[ -n "${MAC_CERTIFICATES_P12:-}" ]]; then
  : "${MAC_P12_PASSWORD:?}" "${MAC_APP_IDENTITY:?}" "${MAC_INSTALLER_IDENTITY:?}"
  : "${APPLE_API_P8:?}" "${APPLE_API_KEY_ID:?}" "${APPLE_API_ISSUER:?}"
  umask 077
  signing_dir=$(mktemp -d)
  keychain="$signing_dir/build.keychain-db"
  cleanup_signing() {
    security delete-keychain "$keychain" >/dev/null 2>&1 || true
    rm -f "$signing_dir/certs.p12" "$signing_dir/key.p8"
    rmdir "$signing_dir" || true
  }
  trap cleanup_signing EXIT
  printf '%s' "$MAC_CERTIFICATES_P12" | base64 -D > "$signing_dir/certs.p12"
  printf '%s' "$APPLE_API_P8" | base64 -D > "$signing_dir/key.p8"
  password=$(openssl rand -hex 32)
  security create-keychain -p "$password" "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$signing_dir/certs.p12" -k "$keychain" -P "$MAC_P12_PASSWORD" -T /usr/bin/codesign -T /usr/bin/pkgbuild
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
  unset password MAC_P12_PASSWORD MAC_CERTIFICATES_P12 APPLE_API_P8
  sign_app=(--options runtime --timestamp --keychain "$keychain" --sign "$MAC_APP_IDENTITY")
  sign_worker=("${sign_app[@]}" --entitlements packaging/gstreamer.entitlements)
  sign_pkg=(--sign "$MAC_INSTALLER_IDENTITY" --keychain "$keychain" --timestamp)
fi
notarize() {
  xcrun notarytool submit "$1" --key "$signing_dir/key.p8" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER" --wait
  xcrun stapler staple "$2"
  xcrun stapler validate "$2"
}
