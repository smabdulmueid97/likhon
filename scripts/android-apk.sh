#!/usr/bin/env bash
# Sign and check a Likhon apk in CI.
# Usage:
#   android-apk.sh sign <unsigned.apk> <out.apk>
#   android-apk.sh check <apk> <expected-abi> [max-mib]
# Signing mode comes from LIKHON_SIGN_MODE, release or debug.
# Tag builds set release and fail when any keystore secret is
# missing. Manual and emulator builds set debug and use a
# throwaway debug key generated on the runner, even when release
# secrets exist. A debug signed apk is a test build only. It is
# never called release signed. Passwords reach apksigner through
# environment variables, never through command line arguments.
set -euo pipefail

sign_mode="${LIKHON_SIGN_MODE:-debug}"
if [ "${1:-}" = "sign" ]; then
  case "$sign_mode" in
    release)
      missing=""
      for name in ANDROID_KEYSTORE_BASE64 ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD; do
        if [ -z "${!name:-}" ]; then missing="$missing $name"; fi
      done
      if [ -n "$missing" ]; then
        echo "::error::Release signing needs every keystore secret. Missing:$missing"
        exit 1
      fi
      ;;
    debug) ;;
    *)
      echo "::error::LIKHON_SIGN_MODE must be release or debug, got: $sign_mode"
      exit 1
      ;;
  esac
fi

sdk_root="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Android/Sdk}}"
build_tools=$(ls -d "$sdk_root"/build-tools/* 2>/dev/null | sort -V | tail -1)
if [ -z "$build_tools" ]; then
  echo "::error::Android build-tools not found under $sdk_root"
  exit 1
fi
apksigner="$build_tools/apksigner"
zipalign="$build_tools/zipalign"

sign_apk() {
  local unsigned="$1" out="$2"
  local aligned="$RUNNER_TEMP/likhon-aligned.apk"
  "$zipalign" -f -p 4 "$unsigned" "$aligned"
  if [ "$sign_mode" = "release" ]; then
    echo "SIGNING STATE: RELEASE SIGNED with the keystore from GitHub secrets"
    trap 'rm -f "$RUNNER_TEMP/likhon.keystore"' EXIT
    printf '%s' "$ANDROID_KEYSTORE_BASE64" | base64 -d > "$RUNNER_TEMP/likhon.keystore"
    "$apksigner" sign \
      --ks "$RUNNER_TEMP/likhon.keystore" \
      --ks-pass env:ANDROID_KEYSTORE_PASSWORD \
      --ks-key-alias "$ANDROID_KEY_ALIAS" \
      --key-pass env:ANDROID_KEY_PASSWORD \
      --out "$out" "$aligned"
    rm -f "$RUNNER_TEMP/likhon.keystore"
    trap - EXIT
    state="release signed"
  else
    echo "::warning::SIGNING STATE: DEBUG SIGNED. This manual or test build is signed with a throwaway debug key. Test build only, not a store or update signing key."
    local debug_ks="$RUNNER_TEMP/likhon-debug.keystore"
    if [ ! -f "$debug_ks" ]; then
      keytool -genkeypair -v \
        -keystore "$debug_ks" \
        -storepass android -keypass android \
        -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=Android Debug,O=Android,C=US" >/dev/null
    fi
    LIKHON_DEBUG_PASS=android "$apksigner" sign \
      --ks "$debug_ks" \
      --ks-pass env:LIKHON_DEBUG_PASS \
      --ks-key-alias androiddebugkey \
      --key-pass env:LIKHON_DEBUG_PASS \
      --out "$out" "$aligned"
    state="debug signed, test build only"
  fi
  rm -f "$aligned"
  if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
    echo "Android apk \`$out\`: $state" >> "$GITHUB_STEP_SUMMARY"
  fi
  ls -lh "$out"
}

check_apk() {
  local apk="$1" expected_abi="$2" max_mib="${3:-0}"
  echo "apksigner verify: $apk"
  verify_out=$("$apksigner" verify --verbose --print-certs "$apk")
  printf '%s\n' "$verify_out"
  cert_line=$(printf '%s\n' "$verify_out" | grep -i 'certificate SHA-256 digest' | head -1 || true)
  if [ -n "$cert_line" ]; then
    echo "Signing certificate: $cert_line"
    if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
      echo "Android apk \`$apk\` $cert_line" >> "$GITHUB_STEP_SUMMARY"
    fi
  fi
  "$zipalign" -c -p 4 "$apk"
  python3 - "$apk" "$expected_abi" "$max_mib" <<'PY'
import os, sys, zipfile
apk, expected_abi, max_mib = sys.argv[1], sys.argv[2], float(sys.argv[3])
size = os.path.getsize(apk)
print(f"APK total: {size} bytes ({size / 1048576:.2f} MiB), expected ABI {expected_abi}")
with zipfile.ZipFile(apk) as z:
    infos = [i for i in z.infolist() if not i.is_dir()]
    print("Largest apk parts, compressed then uncompressed bytes:")
    for i in sorted(infos, key=lambda x: x.compress_size, reverse=True)[:30]:
        print(f"  {i.compress_size:>10} {i.file_size:>10}  {i.filename}")
    abis = sorted({p.split('/')[1] for p in (i.filename for i in infos)
                   if p.startswith('lib/') and len(p.split('/')) > 2})
    print(f"Native ABIs inside apk: {abis}")
    if abis != [expected_abi]:
        sys.exit(f"::error::Expected only {expected_abi} native libs, found {abis}")
    assets = [i for i in infos if i.filename.startswith('assets/')]
    print(f"Assets inside apk: {len(assets)}")
    for i in assets:
        print(f"  {i.compress_size:>10} {i.file_size:>10}  {i.filename}")
    stray = [i.filename for i in infos if i.filename != 'DebugProbesKt.bin' and i.filename.lower().endswith(
        ('.gguf', '.bin', '.onnx', '.pt', '.pth', '.safetensors',
         '.so.dbg', '.debug', '.keystore', '.jks'))]
    if stray:
        sys.exit(f"::error::Stray model, debug or key files inside apk: {stray}")
    big_assets = [i.filename for i in assets if i.file_size > 1048576]
    if big_assets:
        sys.exit(f"::error::Assets over 1 MiB in placeholder apk: {big_assets}")
if max_mib and size >= max_mib * 1048576:
    sys.exit(f"::error::Apk is {size / 1048576:.2f} MiB, target is under {max_mib:g} MiB")
print("APK check passed")
PY
}

case "${1:-}" in
  sign) sign_apk "$2" "$3" ;;
  check) check_apk "$2" "$3" "${4:-0}" ;;
  *) echo "usage: $0 sign <in> <out> | check <apk> <abi> [max-mib]" >&2; exit 2 ;;
esac
