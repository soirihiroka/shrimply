set -euo pipefail
baseline="$1"
candidate="$2"
work="$3"
mkdir -p "$work"
project="$work/Dual.shrimp"
ffmpeg="$(dirname "$candidate")/shrimply-ffmpeg"
"$ffmpeg" -hide_banner -loglevel error -f lavfi -i 'testsrc2=s=1920x1080:r=60' -t 12 -c:v libx264 -preset ultrafast -profile:v high -g 60 -pix_fmt yuv420p "$work/first.mp4"
"$ffmpeg" -hide_banner -loglevel error -f lavfi -i 'testsrc2=s=1920x1080:r=60,hflip,hue=h=90' -t 12 -c:v libx264 -preset ultrafast -profile:v high -g 60 -pix_fmt yuv420p "$work/second.mp4"
"$baseline" project create --project "$project" --name 'Dual 1080p60' --fps '{"numerator":60,"denominator":1}' >/dev/null
files=$(jq -nc --arg first "$work/first.mp4" --arg second "$work/second.mp4" '[{source:$first},{source:$second}]')
address=$("$baseline" clips insert-files --project "$project" --files "$files" --frame 0 --collision new_track | jq -c '.result.operations[0].presentations[] | select(.label == "second.mp4") | .address')
edit=$(jq -nc --argjson addr "$address" '{address:$addr,scale:{x:0.6,y:0.6},position:{x:1210,y:620}}')
"$baseline" clips transform --project "$project" --body "$edit" --dry-run >/dev/null
"$baseline" clips transform --project "$project" --body "$edit" >/dev/null
"$baseline" project save --project "$project" >/dev/null
"$baseline" project close --project "$project" >/dev/null
for iteration in 1 2 3; do
    if (( iteration % 2 )); then variants=(baseline candidate); else variants=(candidate baseline); fi
    for variant in "${variants[@]}"; do
        "${!variant}" player benchmark --project "$project" --frames 600 > "$work/$variant-$iteration.json"
        jq -c --arg variant "$variant" '.result.passes[] | {
            variant:$variant,pass,frames,p95_ns,p95_delivery_interval_ns,
            hardware:.profile.counters["Video decode / Hardware frames for preview"]
        }' "$work/$variant-$iteration.json"
    done
done

"$ffmpeg" -hide_banner -loglevel error -f lavfi -i 'testsrc2=s=1920x1080' -frames:v 1 -update 1 "$work/base.jpg"
"$ffmpeg" -hide_banner -loglevel error -f lavfi -i 'testsrc2=s=3840x2160,hflip,hue=h=90' -frames:v 1 -update 1 "$work/detail.jpg"
"$ffmpeg" -hide_banner -loglevel error -f lavfi -i 'color=green@0.4:s=1920x1080,format=rgba,drawbox=x=960:y=540:w=960:h=540:c=red:t=fill:replace=1' -frames:v 1 -update 1 "$work/translucent.png"

for content in stills mixed complex; do
    mkdir -p "$work/$content"
    project="$work/$content/Preview.shrimp"
    "$baseline" project create --project "$project" --name "1080p $content" --fps '{"numerator":60,"denominator":1}' >/dev/null
    insert() {
        local source=$1 start=$2 payload
        payload=$(jq -nc --arg source "$source" '[{source:$source}]')
        "$baseline" clips insert-files --project "$project" --files "$payload" --frame "$start" --collision new_track |
            jq -ce '.result.operations[0].presentations[] | select(.address.kind == "video") | .address'
    }
    edit() {
        "$baseline" clips "$1" --project "$project" --body "$2" --dry-run >/dev/null
        "$baseline" clips "$1" --project "$project" --body "$2" >/dev/null
    }
    if [[ "$content" == stills ]]; then source="$work/base.jpg"; else source="$work/first.mp4"; fi
    first_still=$(insert "$source" 0)
    edit trim "$(jq -nc --argjson address "$first_still" '{address:$address,end_frame:600}')"
    if [[ "$content" == complex ]]; then
        second_video=$(insert "$work/second.mp4" 0)
        edit trim "$(jq -nc --argjson address "$second_video" '{address:$address,end_frame:600}')"
        edit transform "$(jq -nc --argjson address "$second_video" '{address:$address,scale:{x:0.6,y:0.6},position:{x:1210,y:620}}')"
    fi
    second_still=$(insert "$work/detail.jpg" 120)
    edit trim "$(jq -nc --argjson address "$second_still" '{address:$address,end_frame:475}')"
    alpha_still=$(insert "$work/translucent.png" 240)
    edit trim "$(jq -nc --argjson address "$alpha_still" '{address:$address,end_frame:555}')"
    edit transform "$(jq -nc --argjson address "$second_still" '{address:$address,scale:{x:0.31,y:0.31},rotation_degrees:8,position:{x:1200,y:570}}')"
    edit transform "$(jq -nc --argjson address "$alpha_still" '{address:$address,scale:{x:0.52,y:0.52},position:{x:1100,y:480}}')"
    "$baseline" project save --project "$project" >/dev/null
    "$baseline" project close --project "$project" >/dev/null
    "$baseline" player benchmark --project "$project" --frames 570 > "$work/$content-baseline.json"
    "$candidate" player benchmark --project "$project" --frames 570 > "$work/$content-candidate.json"
    jq -c --arg content "$content" '.result.passes[] | {content:$content,pass,frames,p95_ns,p95_delivery_interval_ns}' "$work/$content-baseline.json" "$work/$content-candidate.json"
done
