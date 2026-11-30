#!/usr/bin/env bash
set -euo pipefail

command=$1
kind=$2
key=$3
fallback=${4:-}
case "$kind" in
    native) paths=(cache checksums downloads git) ;;
    sources) paths=(ccache/cargo-home/registry/cache ccache/cargo-home/registry/index ccache/cargo-home/git/db) ;;
    target) paths=(ccache/cargo-target) ;;
    *) echo "Unknown Flatpak cache kind: $kind" >&2; exit 2 ;;
esac

releases="repos/$GITHUB_REPOSITORY/releases"
tag=flatpak-build-cache
name="$kind-$key.tar.zst"
release=$(gh api --paginate --method GET "$releases" -f per_page=100 \
    --jq ".[] | select(.draft and .tag_name == \"$tag\") | .id")
if [[ -z "$release" && "$command" == save ]]; then
    release=$(gh api "$releases" -f tag_name="$tag" -f target_commitish="$GITHUB_SHA" \
        -f name='Flatpak build cache' -F draft=true --jq .id)
fi

assets='[]'
if [[ -n "$release" ]]; then
    assets=$(gh api --paginate --slurp "$releases/$release/assets" | jq 'add // []')
fi
id=$(jq -r --arg name "$name" '.[] | select(.name == $name and .state == "uploaded") | .id' <<< "$assets")

case "$command" in
    restore)
        if [[ -n "$id" ]]; then
            echo 'exact=true' >> "$GITHUB_OUTPUT"
        elif [[ -n "$fallback" ]]; then
            id=$(jq -r --arg prefix "$kind-$fallback" \
                '[.[] | select(.state == "uploaded" and (.name | startswith($prefix)))] | max_by(.id).id // empty' <<< "$assets")
        fi
        if [[ -z "$id" ]]; then
            echo "No Flatpak $kind cache for $key"
            exit 0
        fi
        archive=$(mktemp "$RUNNER_TEMP/flatpak-cache.XXXXXX")
        trap 'rm -f -- "$archive"' EXIT
        curl --fail --silent --show-error --location --retry 3 \
            -H "Authorization: Bearer $GH_TOKEN" -H 'Accept: application/octet-stream' \
            "$GITHUB_API_URL/$releases/assets/$id" --output "$archive"
        read -r asset_name digest < <(jq -r --argjson id "$id" \
            '.[] | select(.id == $id) | [.name, .digest] | @tsv' <<< "$assets")
        [[ "$digest" == sha256:* ]]
        printf '%s  %s\n' "${digest#sha256:}" "$archive" | sha256sum --check --status
        mkdir -p "$FLATPAK_STATE_DIR"
        tar --zstd --extract --file "$archive" --directory "$FLATPAK_STATE_DIR"
        echo "Restored $asset_name ($(stat -c %s "$archive") bytes)"
        ;;
    save)
        [[ -z "$id" ]] || exit 0
        for path in "${paths[@]}"; do
            mkdir -p "$FLATPAK_STATE_DIR/$path"
        done
        archive=$(mktemp "$RUNNER_TEMP/flatpak-cache.XXXXXX")
        trap 'rm -f -- "$archive"' EXIT
        tar -I 'zstd -T0' --create --file "$archive" --directory "$FLATPAK_STATE_DIR" "${paths[@]}"
        bytes=$(stat -c %s "$archive")
        if (( bytes >= 2 * 1024 * 1024 * 1024 )); then
            echo "Flatpak $kind cache is $bytes bytes, above GitHub's release asset limit" >&2
            exit 1
        fi
        # GitHub can leave an empty starter asset when an upload fails.
        while read -r starter; do
            gh api --method DELETE "$releases/assets/$starter"
        done < <(jq -r --arg name "$name" '.[] | select(.name == $name and .state == "starter") | .id' <<< "$assets")
        curl --fail-with-body --silent --show-error \
            -H "Authorization: Bearer $GH_TOKEN" -H 'Content-Type: application/octet-stream' \
            --data-binary "@$archive" "https://uploads.github.com/$releases/$release/assets?name=$name" \
            | jq -er '.id' >/dev/null
        echo "Saved $name ($bytes bytes)"

        # Keep the previous snapshot in case a runner SDK or lockfile update is rolled back.
        while read -r older; do
            gh api --method DELETE "$releases/assets/$older"
        done < <(jq -r --arg name "$name" --arg prefix "$kind-" \
            '[.[] | select(.state == "uploaded" and .name != $name and (.name | startswith($prefix)))] | sort_by(.id) | reverse | .[1:][] | .id' <<< "$assets")
        ;;
    *) echo "Unknown Flatpak cache command: $command" >&2; exit 2 ;;
esac
