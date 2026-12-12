#!/usr/bin/env bash
set -euo pipefail

[[ "$#" -gt 0 ]] || { echo "Release assets are required" >&2; exit 1; }

short_sha="${GITHUB_SHA:0:12}"
timestamp="$(TZ=UTC git show -s --format=%cd --date=format-local:%Y%m%dT%H%M%SZ "${GITHUB_SHA}")"
release_date="$(TZ=UTC git show -s --format=%cd --date='format-local:%Y-%m-%d %H:%M:%S UTC' "${GITHUB_SHA}")"
version="$(python3 -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["workspace"]["package"]["version"])' "${GITHUB_WORKSPACE}/Cargo.toml")"
tag="dev-${timestamp}-${version}-${short_sha}"
release_notes="${RUNNER_TEMP}/prerelease.md"
cat > "${release_notes}" <<EOF
Automated build of commit [\`${short_sha}\`](${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/commit/${GITHUB_SHA}), committed ${release_date}.

Platform assets are added as their builds finish. GitHub displays the SHA-256 checksum beside each download.

- **Windows x86-64:** [Install with WinGet](https://github.com/soirihiroka/shrimply-winget#install) for rolling Dev updates. To run this build, extract \`shrimply-windows-x86_64.zip\` and run \`shrimply.exe\`.
- **macOS Apple Silicon:** Unzip \`shrimply-macos-arm64.zip\` and move \`Shrimply.app\` to Applications. The app is ad-hoc signed; approve its first launch in System Settings > Privacy & Security if macOS blocks it.
- **Android ARM64:** Unzip \`shrimply-android-arm64.zip\` and install \`shrimply-android-arm64.apk\`, or [install with Obtainium](https://shrimply.pages.dev/docs/editor/android).
- **Linux Flatpak:** [Install Nori or GTK with updates](https://soirihiroka.github.io/shrimply/) or download the corresponding bundle and run \`flatpak install --user ./shrimply-nori-x86_64.flatpak\` for Nori or \`flatpak install --user ./shrimply-gtk-x86_64.flatpak\` for GTK.
EOF

release_api="repos/${GITHUB_REPOSITORY}/releases/tags/${tag}"
if ! gh api "${release_api}" >/dev/null 2>&1; then
  latest="$(gh api "repos/${GITHUB_REPOSITORY}/git/ref/heads/main" --jq '.object.sha')"
  if [[ "${GITHUB_SHA}" != "${latest}" ]]; then
    echo "::notice::Using published build artifacts for superseded commit ${GITHUB_SHA}"
    exit 0
  fi
  existing="$(git ls-remote "${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}" "refs/tags/${tag}" | cut -f1)"
  [[ -z "${existing}" || "${existing}" == "${GITHUB_SHA}" ]]
  if ! gh release create "${tag}" \
    --target "${GITHUB_SHA}" \
    --title "Shrimply Dev ${release_date} (${short_sha})" \
    --notes-file "${release_notes}" \
    --prerelease --latest=false; then
    gh api "${release_api}" >/dev/null
  fi
fi

test "$(gh api "repos/${GITHUB_REPOSITORY}/commits/${tag}" --jq .sha)" = "${GITHUB_SHA}"
assets="$(gh release view "${tag}" --json assets --jq '.assets[].name')"
existing_assets="$(mktemp -d "${RUNNER_TEMP}/existing-prerelease.XXXXXX")"
trap 'rm -rf "${existing_assets}"' EXIT
for asset in "$@"; do
  name="$(basename "${asset}")"
  if grep -Fxq -- "${name}" <<< "${assets}"; then
    gh release download "${tag}" --dir "${existing_assets}" --pattern "${name}"
    cmp "${asset}" "${existing_assets}/${name}"
  else
    gh release upload "${tag}" "${asset}"
  fi
done
