#!/usr/bin/env bash
set -euo pipefail

: "${FLATPAK_REPO_DIR:?}"
: "${FLATPAK_PAGES_DIR:?}"
: "${FLATPAK_PAGES_URL:?}"
: "${FLATPAK_GPG_PRIVATE_KEY:?Missing Flatpak signing key}"
: "${GITHUB_SHA:?}"
: "${GITHUB_REPOSITORY:?}"

declare -A apps=([gtk]=dev.shrimply.Shrimply [nori]=dev.shrimply.Shrimply.Nori)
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

mkdir -p "$FLATPAK_REPO_DIR" "$FLATPAK_PAGES_DIR/repo" dist
ostree init --repo="$FLATPAK_REPO_DIR" --mode=archive-z2
for variant in "${!apps[@]}"; do
  flatpak build-import-bundle --gpg-sign="$fingerprint" --no-update-summary \
    "$FLATPAK_REPO_DIR" "unsigned/$variant.flatpak"
done
flatpak build-update-repo \
  --gpg-sign="${fingerprint}" \
  --gpg-import="${public_key}" \
  --title='Shrimply Dev' \
  --comment='Pre-alpha GTK and Nori builds from main' \
  --homepage="${FLATPAK_PAGES_URL%/}/" \
  --default-branch="${branch}" \
  --generate-static-deltas --prune --prune-depth=0 \
  "${FLATPAK_REPO_DIR}"
ostree --repo="${FLATPAK_REPO_DIR}" fsck

# Copy regular files: Pages artifacts cannot contain filesystem links.
cp -rL "${FLATPAK_REPO_DIR}/." "${FLATPAK_PAGES_DIR}/repo/"
gpg --export "${fingerprint}" > "${FLATPAK_PAGES_DIR}/shrimply.gpg"
encoded_key="$(base64 --wrap=0 < "${FLATPAK_PAGES_DIR}/shrimply.gpg")"

cat > "${FLATPAK_PAGES_DIR}/shrimply-dev.flatpakrepo" <<EOF
[Flatpak Repo]
Title=Shrimply Dev
Comment=Pre-alpha GTK and Nori builds from main
Url=${repo_url}
Homepage=${FLATPAK_PAGES_URL%/}/
DefaultBranch=${branch}
GPGKey=${encoded_key}
EOF

verify_repo="$RUNNER_TEMP/flatpak-verify"
ostree init --repo="$verify_repo" --mode=archive-z2
commits=()
for variant in "${!apps[@]}"; do
  app_id="${apps[$variant]}"
  bundle="dist/shrimply-$variant-$arch.flatpak"
  flatpak build-bundle --arch="$arch" --repo-url="$repo_url" \
    --gpg-keys="$FLATPAK_PAGES_DIR/shrimply.gpg" --runtime-repo="$runtime_repo" \
    "$FLATPAK_REPO_DIR" "$bundle" "$app_id" "$branch"
  flatpak build-import-bundle "$verify_repo" "$bundle"
  ref="$app_id/$arch/$branch"
  commit=$(ostree --repo="$FLATPAK_REPO_DIR" rev-parse "app/$ref")
  test "$(ostree --repo="$verify_repo" rev-parse "app/$ref")" = "$commit"
  commits+=("$ref=$commit")

  if [[ $variant == gtk ]]; then
    channel=dev
    title="Shrimply Dev"
  else
    channel=nori
    title="Shrimply Nori Dev"
  fi
  cat > "$FLATPAK_PAGES_DIR/shrimply-$channel.flatpakref" <<EOF
[Flatpak Ref]
Title=${title}
Name=${app_id}
Branch=${branch}
Url=${repo_url}
SuggestRemoteName=shrimply-prerelease
Homepage=${FLATPAK_PAGES_URL%/}/
RuntimeRepo=${runtime_repo}
IsRuntime=false
GPGKey=${encoded_key}
EOF
done
echo "commits=${commits[*]}" >> "$GITHUB_OUTPUT"

for extension in flatpakref flatpakrepo; do
  cp "${FLATPAK_PAGES_DIR}/shrimply-dev.${extension}" \
    "${FLATPAK_PAGES_DIR}/shrimply-prerelease.${extension}"
done

cat > "${FLATPAK_PAGES_DIR}/index.html" <<EOF
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Shrimply Dev</title>
<h1>Shrimply Dev</h1>
<p>Pre-alpha GTK and Nori builds for x86_64 Linux, updated from main.
Use a compatible AMD, Intel, or NVIDIA GPU with Vulkan 1.3 and OpenGL drivers.</p>
<p><a href="shrimply-dev.flatpakref">Install Shrimply GTK</a> ·
<a href="shrimply-nori.flatpakref">Install Shrimply Nori</a> ·
<a href="shrimply-dev.flatpakrepo">Add Flatpak repository</a> ·
<a href="https://github.com/${GITHUB_REPOSITORY}/releases">Download bundles</a></p>
<pre>flatpak install --user ${FLATPAK_PAGES_URL%/}/shrimply-dev.flatpakref
flatpak install --user ${FLATPAK_PAGES_URL%/}/shrimply-nori.flatpakref</pre>
<p>Source: <a href="https://github.com/${GITHUB_REPOSITORY}/commit/${GITHUB_SHA}">${GITHUB_SHA}</a></p>
</html>
EOF
