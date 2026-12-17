#!/usr/bin/env bash
set -euo pipefail

: "${FLATPAK_REPO_DIR:?}"
: "${FLATPAK_PAGES_DIR:?}"
: "${FLATPAK_PAGES_URL:?}"
: "${FLATPAK_GPG_PRIVATE_KEY:?Missing Flatpak signing key}"
: "${GITHUB_SHA:?}"
: "${GITHUB_REPOSITORY:?}"

app_id="${FLATPAK_APP_ID:?}"
channel="${SHRIMPLY_RELEASE_CHANNEL:-$([[ "$app_id" == dev.shrimply.Shrimply.Dev ]] && echo dev || echo tumbleweed)}"
[[ "$channel" == tumbleweed || "$channel" == dev ]]
branch=master
arch=x86_64
runtime_repo=https://dl.flathub.org/repo/flathub.flatpakrepo
repo_url="${FLATPAK_PAGES_URL%/}/repo/"
public_key="$(dirname "$0")/shrimply.asc"
test -s "${public_key}" || { echo "Missing public signing key: ${public_key}" >&2; exit 1; }

export GNUPGHOME
GNUPGHOME="$(mktemp -d)"
trap 'gpgconf --kill gpg-agent; rm -r -- "${GNUPGHOME}"' EXIT
gpg --batch --import "${public_key}"
fingerprint="$(gpg --with-colons --show-keys "${public_key}" | awk -F: '$1 == "fpr" {print $10; exit}')"
test -n "${fingerprint}"
printf '%s\n' "${FLATPAK_GPG_PRIVATE_KEY}" | gpg --batch --import
unset FLATPAK_GPG_PRIVATE_KEY

rm -rf "$FLATPAK_REPO_DIR" "$FLATPAK_PAGES_DIR"
mkdir -p "$FLATPAK_REPO_DIR" "$FLATPAK_PAGES_DIR/repo" dist
ostree init --repo="$FLATPAK_REPO_DIR" --mode=archive-z2

preserved_app_id=""
preserved_commit=""
if [[ -n "${FLATPAK_PRESERVE_URL:-}" ]]; then
  other_app_id="$([[ "$app_id" == dev.shrimply.Shrimply ]] && echo dev.shrimply.Shrimply.Dev || echo dev.shrimply.Shrimply)"
  other_ref="app/${other_app_id}/${arch}/${branch}"
  summary_status="$(curl --silent --location --retry 5 --retry-all-errors --retry-delay 5 \
    --output /dev/null --write-out '%{http_code}' "${FLATPAK_PRESERVE_URL%/}/summary")"
  if [[ "$summary_status" == "200" ]]; then
    ostree --repo="$FLATPAK_REPO_DIR" remote add --gpg-import="${public_key}" live "${FLATPAK_PRESERVE_URL}"
    live_refs="$(ostree --repo="$FLATPAK_REPO_DIR" remote refs live)"
    if grep -Fxq "live:${other_ref}" <<< "${live_refs}"; then
      for attempt in 1 2 3 4 5; do
        if ostree --repo="$FLATPAK_REPO_DIR" pull --mirror --max-outstanding-fetcher-requests=2 --network-retries=10 live "${other_ref}"; then
          break
        fi
        test "$attempt" -lt 5
        sleep $((attempt * 5))
      done
      preserved_app_id="${other_app_id}"
      preserved_commit="$(ostree --repo="$FLATPAK_REPO_DIR" rev-parse "${other_ref}")"
    else
      echo "::notice::Other channel ref ${other_ref} is not yet published in ${FLATPAK_PRESERVE_URL}"
    fi
    ostree --repo="$FLATPAK_REPO_DIR" remote delete live
  elif [[ "$summary_status" == "404" ]]; then
    echo "::notice::No existing Flatpak repository at ${FLATPAK_PRESERVE_URL} (HTTP 404)"
  else
    echo "Failed to inspect existing Flatpak repository at ${FLATPAK_PRESERVE_URL} (HTTP ${summary_status})" >&2
    exit 1
  fi
fi

flatpak build-import-bundle --gpg-sign="$fingerprint" --no-update-summary \
  "$FLATPAK_REPO_DIR" unsigned/shrimply.flatpak
flatpak build-update-repo \
  --gpg-sign="${fingerprint}" \
  --gpg-import="${public_key}" \
  --title='Shrimply' \
  --comment='Shrimply Tumbleweed and Dev builds' \
  --homepage="${FLATPAK_PAGES_URL%/}/" \
  --default-branch="${branch}" \
  --generate-static-deltas --prune --prune-depth=0 \
  "${FLATPAK_REPO_DIR}"
ostree --repo="${FLATPAK_REPO_DIR}" fsck

# Copy regular files: Pages artifacts cannot contain filesystem links.
cp -rL "${FLATPAK_REPO_DIR}/." "${FLATPAK_PAGES_DIR}/repo/"
gpg --export "${fingerprint}" > "${FLATPAK_PAGES_DIR}/shrimply.gpg"
encoded_key="$(base64 --wrap=0 < "${FLATPAK_PAGES_DIR}/shrimply.gpg")"

cat > "${FLATPAK_PAGES_DIR}/shrimply.flatpakrepo" <<EOF
[Flatpak Repo]
Title=Shrimply
Comment=Shrimply Tumbleweed and Dev builds
Url=${repo_url}
Homepage=${FLATPAK_PAGES_URL%/}/
DefaultBranch=${branch}
GPGKey=${encoded_key}
EOF

verify_repo="$RUNNER_TEMP/flatpak-verify"
rm -rf "$verify_repo"
ostree init --repo="$verify_repo" --mode=archive-z2
bundle_prefix="$([[ "$channel" == dev ]] && echo shrimply-dev || echo shrimply)"
bundle="dist/${bundle_prefix}-${arch}.flatpak"
flatpak build-bundle --arch="$arch" --repo-url="$repo_url" \
  --gpg-keys="$FLATPAK_PAGES_DIR/shrimply.gpg" --runtime-repo="$runtime_repo" \
  "$FLATPAK_REPO_DIR" "$bundle" "$app_id" "$branch"
flatpak build-import-bundle "$verify_repo" "$bundle"
ref="app/$app_id/$arch/$branch"
commit=$(ostree --repo="$FLATPAK_REPO_DIR" rev-parse "$ref")
test "$(ostree --repo="$verify_repo" rev-parse "$ref")" = "$commit"
echo "commit=$commit" >> "$GITHUB_OUTPUT"
echo "preserved-app-id=$preserved_app_id" >> "$GITHUB_OUTPUT"
echo "preserved-commit=$preserved_commit" >> "$GITHUB_OUTPUT"

write_ref() {
  local path="$1" title="$2" id="$3"
  cat > "$path" <<EOF
[Flatpak Ref]
Title=${title}
Name=${id}
Branch=${branch}
Url=${repo_url}
SuggestRemoteName=shrimply
Homepage=${FLATPAK_PAGES_URL%/}/
RuntimeRepo=${runtime_repo}
IsRuntime=false
GPGKey=${encoded_key}
EOF
}

write_ref "$FLATPAK_PAGES_DIR/shrimply-tumbleweed.flatpakref" "Shrimply Tumbleweed" "dev.shrimply.Shrimply"
write_ref "$FLATPAK_PAGES_DIR/shrimply-dev.flatpakref" "Shrimply Dev" "dev.shrimply.Shrimply.Dev"

# Keep previously published installer URLs working.
for alias in shrimply-tumbleweed shrimply-dev shrimply-prerelease; do
  cp "$FLATPAK_PAGES_DIR/shrimply.flatpakrepo" "$FLATPAK_PAGES_DIR/${alias}.flatpakrepo"
done
for alias in shrimply shrimply-prerelease shrimply-nori; do
  cp "$FLATPAK_PAGES_DIR/shrimply-tumbleweed.flatpakref" "$FLATPAK_PAGES_DIR/${alias}.flatpakref"
done

cat > "${FLATPAK_PAGES_DIR}/index.html" <<EOF
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Shrimply Flatpak</title>
<h1>Shrimply Flatpak</h1>
<p>Tumbleweed (rolling builds from <code>main</code>) and Dev (active development builds from <code>dev</code>) for x86_64 Linux.
Both channels use separate application IDs and can be installed side by side.
Use a compatible AMD, Intel, or NVIDIA GPU with Vulkan 1.3 and OpenGL drivers.</p>
<h2>Shrimply Tumbleweed</h2>
<p><a href="shrimply-tumbleweed.flatpakref">Install Shrimply Tumbleweed</a> ·
<a href="shrimply.flatpakrepo">Add Flatpak repository</a> ·
<a href="https://github.com/${GITHUB_REPOSITORY}/releases">Download bundles</a></p>
<pre>flatpak install --user ${FLATPAK_PAGES_URL%/}/shrimply-tumbleweed.flatpakref</pre>
<h2>Shrimply Dev</h2>
<p><a href="shrimply-dev.flatpakref">Install Shrimply Dev</a></p>
<pre>flatpak install --user ${FLATPAK_PAGES_URL%/}/shrimply-dev.flatpakref</pre>
<p>Latest publish (${channel}): <a href="https://github.com/${GITHUB_REPOSITORY}/commit/${GITHUB_SHA}">${GITHUB_SHA}</a></p>
</html>
EOF
