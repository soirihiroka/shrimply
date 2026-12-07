#!/usr/bin/env bash
set -euo pipefail

output=$1
package=$2
: "${CODEC_RELEASE:?}" "${GITHUB_SHA:?}" "${GITHUB_SERVER_URL:?}" "${GITHUB_REPOSITORY:?}"

catalog="$output/$package.json"
hash=$(jq -er '.sha256 | select(test("^[a-f0-9]{64}$"))' "$catalog")
size=$(jq -er '.size | select(type == "number" and . > 0 and . <= 134217728)' "$catalog")
jq -e '.agreement | select(test("\\S") and (startswith("Internal build verification only.") | not))' \
    "$catalog" >/dev/null
archive="$output/$package-$hash.zip"
test "$(stat -c %s -- "$archive")" = "$size"
printf '%s  %s\n' "$hash" "$archive" | sha256sum --check --status
# The installer displays the same terms that ship in the archive.
jq -ej '.agreement' "$catalog" | cmp - <(unzip -p "$archive" END-USER-LICENSE.txt)

if ! release=$(gh release view "$CODEC_RELEASE" --json isDraft,assets); then
    gh release create "$CODEC_RELEASE" --target "$GITHUB_SHA" --draft --latest=false \
        --title "Shrimply Nonfree Codecs" \
        --notes "Optional codec downloads for Shrimply. Install through Settings → Integrations → Nonfree Codecs to review the applicable end-user agreement."
    release='{"isDraft":true,"assets":[]}'
fi

zip_asset=$(jq -c --arg name "${archive##*/}" '.assets[] | select(.name == $name)' <<< "$release")
if [[ -z "$zip_asset" ]]; then
    gh release upload "$CODEC_RELEASE" "$archive"
elif [[ $(jq -r '.state' <<< "$zip_asset") == starter ]]; then
    gh release upload "$CODEC_RELEASE" "$archive" --clobber
else
    jq -e --arg digest "sha256:$hash" '.state == "uploaded" and .digest == $digest' \
        <<< "$zip_asset" >/dev/null || { echo "Existing codec archive failed digest verification" >&2; exit 1; }
fi

current=$(jq -c --arg name "${catalog##*/}" '.assets[] | select(.name == $name)' <<< "$release")
catalog_hash=$(sha256sum "$catalog" | cut -d ' ' -f 1)
if [[ -z "$current" ]]; then
    gh release upload "$CODEC_RELEASE" "$catalog"
elif [[ $(jq -r '.digest' <<< "$current") != "sha256:$catalog_hash" ]]; then
    # Upload the replacement before moving the current catalog out of the way.
    pending="$output/$package-$catalog_hash.pending.json"
    cp -- "$catalog" "$pending"
    gh release upload "$CODEC_RELEASE" "$pending" --clobber
    pending_url=$(gh release view "$CODEC_RELEASE" --json assets |
        jq -er --arg name "${pending##*/}" --arg digest "sha256:$catalog_hash" \
            '.assets[] | select(.name == $name and .state == "uploaded" and .digest == $digest) | .apiUrl')
    current_url=$(jq -er '.apiUrl' <<< "$current")
    gh api --method PATCH "$current_url" -f "name=$package-${GITHUB_RUN_ID:?}-${GITHUB_RUN_ATTEMPT:?}.previous.json" >/dev/null
    if ! gh api --method PATCH "$pending_url" -f "name=${catalog##*/}" >/dev/null; then
        gh api --method PATCH "$current_url" -f "name=${catalog##*/}" >/dev/null
        exit 1
    fi
    gh api --method DELETE "$current_url"
fi

if [[ $(jq -r '.isDraft' <<< "$release") == true ]]; then
    gh release edit "$CODEC_RELEASE" --draft=false --latest=false
fi

release_url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/releases"
download_url="$release_url/download/$CODEC_RELEASE"
download=$(mktemp)
trap 'unlink "$download"' EXIT
verify_download() {
    local asset=$1 delay
    for delay in 1 2 4 8 0; do
        if curl --fail --silent --show-error --location --max-time 120 \
            --proto '=https' --proto-redir '=https' --output "$download" "$download_url/${asset##*/}" &&
            cmp --silent -- "$asset" "$download"; then
            return 0
        fi
        sleep "$delay"
    done
    echo "Public download failed verification: ${asset##*/}" >&2
    return 1
}
verify_download "$catalog"
verify_download "$archive"
printf '\nVerified the %s downloads in [Shrimply Nonfree Codecs](%s/tag/%s).\n' \
    "$package" "$release_url" "$CODEC_RELEASE" >> "${GITHUB_STEP_SUMMARY:-/dev/stdout}"
