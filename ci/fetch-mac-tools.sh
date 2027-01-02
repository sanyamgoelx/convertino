#!/bin/bash
# Puts ImageMagick, Poppler and Ghostscript for Mac in place, taken from a
# Convertino release that already ships them.
#
# Why not build them every time: Homebrew has no ready-made Intel Mac packages
# any more, so ci/bundle-mac-tools.sh takes over an hour there, and GitHub no
# longer has macOS 14 machines, so a fresh Apple silicon set would need macOS 15.
# The set in 0.2.12 was made by that same script and still runs on macOS 14.
#
#   ci/fetch-mac-tools.sh [output folder]   (default: src-tauri/mac-tools)
#
# To ship newer converters: make a set with ci/bundle-mac-tools.sh, release it,
# then point FROM and the two checksums at that release.
set -euo pipefail

OUT="${1:-src-tauri/mac-tools}"
FROM="v0.2.12"
case "$(uname -m)" in
  arm64)  FILE=Convertino_aarch64.app.tar.gz; SUM=9738730deceb2397019c745af8b66f2b51793fce3b770e455852580323f9f6ad ;;
  x86_64) FILE=Convertino_x64.app.tar.gz;     SUM=8df73aa19b54980031fd4b82d6b52c8ac804dc63399fb20c45734999455c520a ;;
  *) echo "::error::No Mac converters for $(uname -m)"; exit 1 ;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 5 --retry-delay 5 --connect-timeout 20 --max-time 600 -o "$tmp/$FILE" \
  "https://github.com/sanyamgoelx/convertino/releases/download/$FROM/$FILE"
echo "$SUM  $tmp/$FILE" | shasum -a 256 -c -
tar -xzf "$tmp/$FILE" -C "$tmp"

rm -rf "$OUT"
mkdir -p "$OUT"
cp -R "$tmp/Convertino.app/Contents/Resources/tools/." "$OUT/"
for t in imagemagick poppler ghostscript; do
  [ -f "$OUT/$t/.bundled" ] || { echo "::error::$t is missing from $FROM"; exit 1; }
done
du -sh "$OUT"/*
echo "Mac converters from $FROM ready in $OUT"
