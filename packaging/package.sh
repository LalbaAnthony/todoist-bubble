#!/usr/bin/env bash
# Builds the release packages and their SHA256SUMS into /dist (docs/specs.md, section 7.5).
# Run by the package stage of Dockerfile.prod, from /app, with the release binaries in /build/bin.

set -euo pipefail

readonly BIN=/build/bin
readonly DIST=/dist
readonly WORK=/build/package
readonly ICON_SVG=crates/app/assets/todoist-bubble.svg
# cargo-deb reads the Linux binary and the icons from the target folder (crates/app/Cargo.toml).
readonly TARGET=/build/target
readonly DOCS=(LICENSE-MIT LICENSE-APACHE README.md)

# The workspace version, from the manifest alone.
version=$(cargo metadata --no-deps --format-version 1 --offline |
    grep -o '"name":"todoist-bubble","version":"[^"]*"' |
    cut -d '"' -f 8)
if [[ -z "${version}" ]]; then
    echo "cannot read the workspace version" >&2
    exit 1
fi
readonly version
readonly WINDOWS_NAME="bubble-for-todoist-${version}-windows-x86_64"
readonly LINUX_NAME="bubble-for-todoist-${version}-linux-x86_64"
echo "==> Packages of version ${version}"

mkdir -p "${DIST}" "${WORK}/icons"

echo "==> Icons"
for size in 16 24 32 48 64 128 256; do
    rsvg-convert --width "${size}" --height "${size}" --output "${WORK}/icons/${size}.png" "${ICON_SVG}"
done
# The installer's icon; the 256 px image stays PNG-compressed.
icotool --create --output "${WORK}/todoist-bubble.ico" \
    "${WORK}/icons/16.png" "${WORK}/icons/24.png" "${WORK}/icons/32.png" "${WORK}/icons/48.png" \
    --raw="${WORK}/icons/256.png"

echo "==> Windows archive"
mkdir -p "${WORK}/${WINDOWS_NAME}"
cp "${BIN}/todoist-bubble.exe" "${DOCS[@]}" "${WORK}/${WINDOWS_NAME}/"
(cd "${WORK}" && zip -r -X -q "${DIST}/${WINDOWS_NAME}.zip" "${WINDOWS_NAME}")

echo "==> Windows installer"
# The installer's version resource takes four numbers: the pre-release part is dropped.
numeric_version="${version%%[-+]*}.0"
makensis -INPUTCHARSET UTF8 -V2 \
    "-DVERSION=${version}" \
    "-DVERSION_NUMERIC=${numeric_version}" \
    "-DSOURCE=${WORK}/${WINDOWS_NAME}" \
    "-DICON=${WORK}/todoist-bubble.ico" \
    "-DOUTFILE=${DIST}/${WINDOWS_NAME}-setup.exe" \
    packaging/windows/installer.nsi

echo "==> Linux archive"
mkdir -p "${WORK}/${LINUX_NAME}"
install -m 0755 "${BIN}/todoist-bubble" "${WORK}/${LINUX_NAME}/"
install -m 0644 packaging/linux/todoist-bubble.desktop "${ICON_SVG}" "${DOCS[@]}" "${WORK}/${LINUX_NAME}/"
install -m 0644 "${WORK}/icons/256.png" "${WORK}/${LINUX_NAME}/todoist-bubble.png"
tar --create --gzip --owner=0 --group=0 --directory "${WORK}" \
    --file "${DIST}/${LINUX_NAME}.tar.gz" "${LINUX_NAME}"

echo "==> Debian package"
mkdir -p "${TARGET}/release/icons"
install -m 0755 "${BIN}/todoist-bubble" "${TARGET}/release/"
for size in 16 24 32 48 64 128 256; do
    install -m 0644 "${WORK}/icons/${size}.png" "${TARGET}/release/icons/${size}x${size}.png"
done
# The file is named after the SemVer version; inside, cargo-deb writes a pre-release as
# Debian sorts it (0.1.0~rc.1).
CARGO_TARGET_DIR="${TARGET}" cargo deb --package todoist-bubble --no-build --no-strip --locked --offline \
    --output "${DIST}/todoist-bubble_${version}_amd64.deb"

echo "==> Checksums"
cd "${DIST}"
packages=(*)
sha256sum -- "${packages[@]}" >SHA256SUMS
cat SHA256SUMS
