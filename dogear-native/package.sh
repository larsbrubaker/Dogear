#!/bin/bash
# Package both compiled slices and the same verified book pack as the site.
set -euo pipefail
cd "$(dirname "$0")"
out=${CARGO_TARGET_DIR:-target}
version=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
tmp=$(mktemp -d "$out/bundle.XXXXXXXX")
app="$tmp/Dog Ear.app"
res="$app/Contents/Resources"
mkdir -p "$app/Contents/MacOS" "$res/books" "$tmp/DogEar.iconset"
lipo -create "$out"/{aarch64,x86_64}-apple-darwin/release/dogear -output "$app/Contents/MacOS/dogear"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [ "$scale" = 2 ]; then suffix="@2x"; fi
        pixels=$((size * scale))
        sips -z "$pixels" "$pixels" ../web/public/icon-512.png --out "$tmp/DogEar.iconset/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$tmp/DogEar.iconset" -o "$res/DogEar.icns"
cp -R ../web/public/brand ../web/public/dog.png "$res/"
cp ../web/public/books/books.json "$res/books/"
for book in ../web/public/books/*/; do
    folder="$res/books/$(basename "$book")"
    mkdir -p "$folder"
    cp "$book"{cover.jpg,chapters.json,text.txt} "$folder/"
done
test -s "$res/books/the-adventures-of-sherlock-holmes/text.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>NSMicrophoneUsageDescription</key><string>Dictate text into Dog Ear with the keyboard microphone. Speech is processed on this Mac.</string>
<key>CFBundleName</key><string>Dog Ear</string>
<key>CFBundleExecutable</key><string>dogear</string>
<key>CFBundleIconFile</key><string>DogEar</string>
<key>CFBundleIdentifier</key><string>com.larsbrubaker.dogear</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSApplicationCategoryType</key><string>public.app-category.books</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --norsrc --keepParent "$app" "$out/DogEar-$version-macos-universal.zip"
echo "$app"
