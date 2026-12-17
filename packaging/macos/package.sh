#!/usr/bin/env bash
set -euo pipefail

source_binary="${1:-shrimply-nori}"
binary=shrimply
channel="${SHRIMPLY_RELEASE_CHANNEL:-tumbleweed}"
if [[ "${channel}" == "dev" ]]; then
  APP_NAME="Shrimply Dev"
  BUNDLE_ID="dev.shrimply.Shrimply.Dev"
  MACOS_ARCHIVE="dist/shrimply-dev-macos-arm64.zip"
else
  APP_NAME="Shrimply"
  BUNDLE_ID="dev.shrimply.Shrimply"
  MACOS_ARCHIVE="dist/shrimply-macos-arm64.zip"
fi
MACOS_APP="dist/${APP_NAME}.app"
STAGE_APP="dist/Shrimply.app"
rm -rf "${MACOS_APP}" "${STAGE_APP}"
contents="${STAGE_APP}/Contents"
mkdir -p "${contents}/Frameworks" "${contents}/MacOS" "${contents}/Resources/licenses"
install -m 755 "target/release/${source_binary}" "${contents}/MacOS/${binary}"
install -m 755 target/nonfree-codec/shrimply-red-worker "${contents}/MacOS/shrimply-red-worker"
install -m 755 target/nonfree-codec/shrimply-braw-worker "${contents}/MacOS/shrimply-braw-worker"
install -m 755 target/macos-ffmpeg/install/bin/ffmpeg "${contents}/MacOS/shrimply-ffmpeg"
uv run --no-project --python 3.13 python packaging/macos/info-plist.py \
  "${contents}/Info.plist" --build-number "${GITHUB_RUN_NUMBER}" \
  --app-name "${APP_NAME}" --bundle-id "${BUNDLE_ID}"
license() {
  install -m 644 "$1" "${contents}/Resources/licenses/$2"
  cmp "$1" "${contents}/Resources/licenses/$2"
}
license vendor/pocketsphinx/LICENSE PocketSphinx-code.txt
license vendor/pocketsphinx/MODEL-LICENSE PocketSphinx-model.txt
license vendor/rhubarb-lip-sync/LICENSE Rhubarb-Lip-Sync.txt
license vendor/vision/LICENSE OpenCV-Vision.txt
license vendor/rubberband/COPYING Rubber-Band.txt
license vendor/libvpx/LICENSE libvpx.txt
license vendor/libvpx/PATENTS libvpx-PATENTS.txt
license vendor/nonfree-codec/LICENSE Nonfree-Codec-Worker.txt
license core/crates/panko/src/css/LICENSE GTK-Pango-Color.txt
license core/crates/panko/src/css/NOTICE GTK-Pango-Color-NOTICE.txt
license core/crates/panko/src/perceptual/material-LICENSE Material-Color-Utilities.txt
license core/crates/panko/crates/panko-media/LICENSE-FunDSP FunDSP.txt
install -m 644 editor/crates/ika-icons/catalogs/*-LICENSE "${contents}/Resources/licenses/"
install -m 755 "$(command -v uv)" "${contents}/MacOS/uv"
python_project="editor/crates/media/visual/manim/manim-bridge/python"
bundled_project="${contents}/Resources/manim-worker"
mkdir -p "${bundled_project}"
rsync -a --exclude='.venv' --exclude='__pycache__' --exclude='*.pyc' --exclude='uv.lock' \
  "${python_project}/" "${bundled_project}/"
manim_revision="$(git -C external/manim rev-parse HEAD)"
sed "s|^manimgl = .*|manimgl = { url = \"https://github.com/3b1b/manim/archive/${manim_revision}.tar.gz\" }|" \
  "${python_project}/pyproject.toml" > "${bundled_project}/pyproject.toml"
uv lock --python 3.14 --project "${bundled_project}"

cp target/macos-icon/Assets.car target/macos-icon/Shrimply.icns "${contents}/Resources/"

bundle_log="${RUNNER_TEMP}/${binary}-dylibbundler.log"
if ! dylibbundler \
  --bundle-deps \
  --overwrite-dir \
  --fix-file "${contents}/MacOS/${binary}" \
  --fix-file "${contents}/MacOS/shrimply-ffmpeg" \
  --fix-file "${contents}/MacOS/uv" \
  --dest-dir "${contents}/Frameworks" \
  --install-path '@executable_path/../Frameworks/' \
  > "${bundle_log}" 2>&1; then
  tail -n 200 "${bundle_log}"
  exit 1
fi

find "${contents}/MacOS" "${contents}/Frameworks" -type f -print0 \
  | while IFS= read -r -d '' file; do
      otool -l "$file" \
        | awk '/cmd LC_RPATH/ { getline; getline; sub(/^[[:space:]]*path /, ""); sub(/ \(offset.*$/, ""); count[$0]++ } END { for (path in count) for (i = 1; i < count[path]; i++) print path }' \
        | while IFS= read -r duplicate; do
            install_name_tool -delete_rpath "${duplicate}" "$file" 2>> "${bundle_log}"
          done
    done
if [[ "${STAGE_APP}" != "${MACOS_APP}" ]]; then
  mv "${STAGE_APP}" "${MACOS_APP}"
  contents="${MACOS_APP}/Contents"
fi
xattr -cr "${MACOS_APP}"
codesign --force --deep --sign - "${MACOS_APP}"

plutil -lint "${contents}/Info.plist"
test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleName' "${contents}/Info.plist")" = "${APP_NAME}"
test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "${contents}/Info.plist")" = "${BUNDLE_ID}"
test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIconName' "${contents}/Info.plist")" = "Shrimply"
test -s "${contents}/Resources/Assets.car"
test -s "${contents}/Resources/Shrimply.icns"
codesign --verify --deep --strict "${MACOS_APP}"
test "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "${contents}/Info.plist")" = "${binary}"
test "$(lipo -archs "${contents}/MacOS/${binary}")" = "arm64"
test "$(lipo -archs "${contents}/MacOS/shrimply-red-worker")" = "arm64"
test "$(lipo -archs "${contents}/MacOS/shrimply-braw-worker")" = "arm64"
status=0
message=$("${contents}/MacOS/shrimply-red-worker" verify braw missing 2>&1) || status=$?
test "$status" = 1
printf '%s\n' "$message" | grep -F 'This worker cannot decode the requested codec'
env PATH=/usr/bin:/bin "${contents}/MacOS/${binary}" --version |
  grep -Ex "shrimply ${channel}-.+-\\(${GITHUB_SHA:0:7}\\)"
env PATH=/usr/bin:/bin "${contents}/MacOS/uv" --version
ffmpeg_version="$(env PATH=/usr/bin:/bin "${contents}/MacOS/shrimply-ffmpeg" -version)"
test "$(awk 'NR == 1 {print $3}' <<< "${ffmpeg_version}")" = "$(cat external/ffmpeg/RELEASE)"
test -s "${contents}/Resources/manim-worker/pyproject.toml"
test -s "${contents}/Resources/manim-worker/uv.lock"
test ! -d "${contents}/Resources/manim-worker/.venv"

dependencies="${RUNNER_TEMP}/macos-dependencies.txt"
find "${contents}/MacOS" "${contents}/Frameworks" -type f -print0 \
  | xargs -0 otool -L > "${dependencies}"
external_dependencies="$(awk '$1 ~ /^\// && $1 !~ /^\/System\/Library\// && $1 !~ /^\/usr\/lib\// { print $1 }' "${dependencies}")"
if [[ -n "${external_dependencies}" ]]; then
  echo "Application bundle retains external dependencies:" >&2
  echo "${external_dependencies}" >&2
  exit 1
fi

if "${contents}/MacOS/${binary}" "${RUNNER_TEMP}/missing.shrimp"; then
  echo "Launcher unexpectedly accepted a missing project" >&2
  exit 1
fi
if "${contents}/MacOS/${binary}" first.shrimp second.shrimp; then
  echo "Editor unexpectedly accepted multiple projects" >&2
  exit 1
fi

archive_name="$(basename "${MACOS_ARCHIVE}")"
ditto -c -k --sequesterRsrc --keepParent "${MACOS_APP}" "${MACOS_ARCHIVE}"
(
  cd "$(dirname "${MACOS_ARCHIVE}")"
  shasum -a 256 "${archive_name}" > "${archive_name}.sha256"
  shasum -a 256 --check "${archive_name}.sha256"
)

unpacked="${RUNNER_TEMP}/${binary}-macos-verify"
mkdir -p "${unpacked}"
ditto -x -k "${MACOS_ARCHIVE}" "${unpacked}"
codesign --verify --deep --strict --verbose=2 "${unpacked}/${APP_NAME}.app"
test -s "${MACOS_ARCHIVE}.sha256"
