#!/usr/bin/env bash
set -euo pipefail

[[ "$#" -gt 0 ]] || { echo "Release assets are required" >&2; exit 1; }

channel="${SHRIMPLY_RELEASE_CHANNEL:-}"
if [[ -z "${channel}" ]]; then
  case "${GITHUB_REF_NAME:-}" in
    main) channel=tumbleweed ;;
    dev) channel=dev ;;
    *) echo "SHRIMPLY_RELEASE_CHANNEL must be set to tumbleweed or dev" >&2; exit 1 ;;
  esac
fi

short_sha="${GITHUB_SHA:0:12}"
release_date="$(TZ=UTC git show -s --format=%cd --date='format-local:%Y-%m-%d %H:%M:%S UTC' "${GITHUB_SHA}")"
version="$(python3 -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb"))["workspace"]["package"]["version"])' "${GITHUB_WORKSPACE}/Cargo.toml")"

case "${channel}" in
  tumbleweed)
    branch=main
    label="Shrimply Tumbleweed"
    tag="${channel}-${version}"
    title="${label} ${version}"
    prefix="shrimply"
    winget_id="Soirihiroka.Shrimply.Tumbleweed"
    macos_app="Shrimply.app"
    flatpak_ref="shrimply-tumbleweed.flatpakref"
    docs_url="https://shrimply.pages.dev"
    release_flags=(--latest)
    ;;
  dev)
    branch=dev
    label="Shrimply Dev"
    timestamp="$(TZ=UTC git show -s --format=%cd --date=format-local:%Y%m%dT%H%M%SZ "${GITHUB_SHA}")"
    tag="${channel}-${timestamp}-${version}-${short_sha}"
    title="${label} ${release_date} (${short_sha})"
    prefix="shrimply-dev"
    winget_id="Soirihiroka.Shrimply.Dev"
    macos_app="Shrimply Dev.app"
    flatpak_ref="shrimply-dev.flatpakref"
    docs_url="https://dev.shrimply.pages.dev"
    release_flags=(--prerelease --latest=false)
    ;;
  *)
    echo "Unsupported release channel: ${channel}" >&2
    exit 1
    ;;
esac

release_api="repos/${GITHUB_REPOSITORY}/releases/tags/${tag}"
if ! gh api "${release_api}" >/dev/null 2>&1; then
  latest="$(gh api "repos/${GITHUB_REPOSITORY}/git/ref/heads/${branch}" --jq '.object.sha')"
  if [[ "${GITHUB_SHA}" != "${latest}" ]]; then
    echo "::notice::Using published build artifacts for superseded commit ${GITHUB_SHA}"
    exit 0
  fi
  release_notes="${RUNNER_TEMP}/release-notes.md"
  {
    if [[ "${channel}" == "tumbleweed" ]]; then
      python3 "${GITHUB_WORKSPACE}/.github/scripts/release-notes.py" for-commit "${GITHUB_SHA}"
      printf '\n---\n\n'
    fi
    cat <<EOF
Automated ${label} build of commit [\`${short_sha}\`](${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}/commit/${GITHUB_SHA}), committed ${release_date}.

Platform assets are added as their builds finish. GitHub displays the SHA-256 checksum beside each download.

- **Windows x86-64:** [Install with WinGet](https://github.com/soirihiroka/shrimply-winget#install) (\`${winget_id}\`). To run this build directly, extract \`${prefix}-windows-x86_64.zip\` and run \`${prefix}.exe\`.
- **macOS:** Unzip \`${prefix}-macos-arm64.zip\` (Apple Silicon) or \`${prefix}-macos-x86_64.zip\` (Intel) and move \`${macos_app}\` to Applications. It is ad-hoc signed.
- **Android ARM64:** Unzip \`${prefix}-android-arm64.zip\` and install the enclosed APK or [use Obtainium](${docs_url}/docs/editor/android).
- **Linux Flatpak:** [Install ${label} with updates](https://soirihiroka.github.io/shrimply/${flatpak_ref}) or download the bundle and run \`flatpak install --user ./${prefix}-x86_64.flatpak\`.
EOF
  } > "${release_notes}"
  existing="$(git ls-remote "${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}" "refs/tags/${tag}" | cut -f1)"
  [[ -z "${existing}" || "${existing}" == "${GITHUB_SHA}" ]]
  if ! gh release create "${tag}" \
    --target "${GITHUB_SHA}" \
    --title "${title}" \
    --notes-file "${release_notes}" \
    "${release_flags[@]}"; then
    gh api "${release_api}" >/dev/null
  fi
fi

test "$(gh api "repos/${GITHUB_REPOSITORY}/commits/${tag}" --jq .sha)" = "${GITHUB_SHA}"
assets="$(gh release view "${tag}" --json assets --jq '.assets[].name')"
existing_assets="$(mktemp -d "${RUNNER_TEMP}/existing-release.XXXXXX")"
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
