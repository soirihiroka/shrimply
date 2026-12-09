set -eEuo pipefail
trap 'echo "Playback benchmark failed at $BASH_COMMAND" >&2' ERR
baseline="$1"
candidate="$2"
work="$3"
fixtures="$PWD/.github/scripts/render-audit"
ffmpeg="$(dirname "$candidate")/shrimply-ffmpeg"
mkdir -p "$work"
cp "$fixtures/"*.shrimp "$work/"
cd "$work"

while IFS=$'\t' read -r name path; do
    case "$path" in media/imported/*) ;; *) exit 1 ;; esac
    mkdir -p "$(dirname "$path")"
    case "$name" in
        first.mp4) source='testsrc2=s=1920x1080:r=60' ;;
        second.mp4) source='testsrc2=s=1920x1080:r=60,hflip,hue=h=90' ;;
        detail.jpg) "$ffmpeg" -nostdin -loglevel error -f lavfi -i 'testsrc2=s=3840x2160' -frames:v 1 -update 1 "$path"; continue ;;
        translucent.png) "$ffmpeg" -nostdin -loglevel error -f lavfi -i 'color=green@0.4:s=1920x1080,format=rgba' -frames:v 1 -update 1 "$path"; continue ;;
        stereo.m4a) "$ffmpeg" -nostdin -loglevel error -f lavfi -i 'sine=f=440:r=48000' -t 12 -ac 2 -c:a aac "$path"; continue ;;
        *) exit 1 ;;
    esac
    "$ffmpeg" -nostdin -loglevel error -f lavfi -i "$source" -t 12 -c:v libx264 -preset ultrafast -profile:v high -g 60 -pix_fmt yuv420p "$path"
done < "$fixtures/assets.tsv"

for scene in Static Animated; do
    for pass in 1 2 3; do
        if (( pass % 2 )); then order=(baseline candidate); else order=(candidate baseline); fi
        for variant in "${order[@]}"; do
            "${!variant}" player benchmark --project "$work/$scene.shrimp" --frames 600 > "$scene-$variant-$pass.json"
            jq -c --arg scene "$scene" --arg variant "$variant" '.result.passes[] | {scene:$scene,variant:$variant,pass,frames,p95_ns,p95_delivery_interval_ns}' "$scene-$variant-$pass.json"
        done
    done
done
