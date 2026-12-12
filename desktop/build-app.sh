#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
unset NO_COLOR
(cd web && trunk --skip-version-check build --release --locked)
cargo build --locked --features desktop --bin mac-deck-app

destination="$PWD/target/bundle/CueGrid.app"
mkdir -p "$(dirname "$destination")"
stage=$(mktemp -d "$(dirname "$destination")/.cuegrid-build.XXXXXX")
bundle="$stage/CueGrid.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources/web"
install -m 755 target/debug/mac-deck-app "$bundle/Contents/MacOS/mac-deck-app"
install -m 644 desktop/Info.plist "$bundle/Contents/Info.plist"
for asset in web/dist/*; do
    install -m 644 "$asset" "$bundle/Contents/Resources/web/"
done
install -m 644 icons/AppIcon.icns "$bundle/Contents/Resources/AppIcon.icns"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
if [ -d "$destination" ]; then
    mv "$destination" "$stage/previous.app"
fi
if ! mv "$bundle" "$destination"; then
    if [ -d "$stage/previous.app" ]; then
        mv "$stage/previous.app" "$destination"
    fi
    exit 1
fi
printf '%s\n' "$destination"
