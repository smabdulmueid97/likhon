#!/bin/sh
# Download the Whisper tiny model for CI and local test runs.
# The model is never committed to git and never bundled in the
# app. First run download inside the app arrives in a later
# ticket and must check the same SHA256 before use.
set -eu
dest="${1:-/tmp/ggml-tiny.bin}"
url="https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin"
sha="be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21"
if [ -f "$dest" ] && echo "$sha  $dest" | sha256sum -c - >/dev/null 2>&1; then
  echo "model already present and checksum ok: $dest"
  exit 0
fi
curl -fL "$url" -o "$dest.tmp"
echo "$sha  $dest.tmp" | sha256sum -c -
mv "$dest.tmp" "$dest"
echo "model ready: $dest"
