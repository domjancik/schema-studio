#!/usr/bin/env bash
set -euo pipefail
case "$PLATFORM" in
  windows-x64) suffix=.exe ;;
  linux-x64|macos-arm64) suffix='' ;;
  *) echo 'Unsupported platform' >&2; exit 1 ;;
esac
mkdir dist
mkdir Schema-Studio
bin="Schema-Studio/Schema-Studio$suffix"
cp "target/release/atelier$suffix" "$bin"
chmod +x "$bin"
cp README.md assets/*-license.txt Schema-Studio/
printf 'Schéma Studio %s\nCommit %s\nPlatform %s\nEngine %s\n' "$GITHUB_REF_NAME" "$GITHUB_SHA" "$PLATFORM" \
  "$(node -p "require('./engine.lock.json').revision")" > Schema-Studio/BUILD.txt
if [[ "$PLATFORM" == macos-arm64 ]]; then
  codesign --force --sign - "$bin"
  codesign --verify "$bin"
fi
# Run from an empty directory so a local save can never enter the archive.
mkdir smoke
tick=$(cd smoke && "../$bin" --headless | tr -d '\r' | tail -n 1)
echo "Last engine tick: $tick"
[[ "$tick" =~ ^[1-9][0-9]*$ ]]
if [[ "$PLATFORM" == windows-x64 ]]; then
  pwsh -NoProfile -Command 'Compress-Archive -Path Schema-Studio -DestinationPath dist/Schema-Studio-windows-x64.zip -ErrorAction Stop'
else
  tar -czf "dist/Schema-Studio-$PLATFORM.tar.gz" Schema-Studio
fi
