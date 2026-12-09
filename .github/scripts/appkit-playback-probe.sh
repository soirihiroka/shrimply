set -euo pipefail
bin=$1
work=$2
mkdir -p "$work"
project="$work/Dual.shrimp"
for name in first second; do
    filter='testsrc2=s=1920x1080:r=60'
    if [[ "$name" == second ]]; then filter+=',hflip,hue=h=90'; fi
    "$bin/shrimply-ffmpeg" -hide_banner -loglevel error -f lavfi -i "$filter" -t 35 -c:v libx264 -preset ultrafast -g 60 -pix_fmt yuv420p "$work/$name.mp4"
done
"$bin/shrimply" project create --project "$project" --name 'Dual 1080p60' --fps '{"numerator":60,"denominator":1}' >/dev/null
files=$(jq -nc --arg first "$work/first.mp4" --arg second "$work/second.mp4" '[{source:$first},{source:$second}]')
address=$("$bin/shrimply" clips insert-files --project "$project" --files "$files" --frame 0 --collision new_track | jq -ce '.result.operations[0].presentations[] | select(.label=="second.mp4") | .address')
edit=$(jq -nc --argjson addr "$address" '{address:$addr,scale:{x:0.6,y:0.6},position:{x:1210,y:620}}')
"$bin/shrimply" clips transform --project "$project" --body "$edit" --dry-run >/dev/null
"$bin/shrimply" clips transform --project "$project" --body "$edit" >/dev/null
"$bin/shrimply" project save --project "$project" >/dev/null
"$bin/shrimply" project close --project "$project" >/dev/null
SHRIMPLY_EDITOR_CHILD=1 SHRIMPLY_MAC_PLAYBACK_PROBE=1 "$bin/shrimply" "$project" > "$work/appkit.log" 2>&1 &
editor=$!
trap 'kill -TERM "$editor" 2>/dev/null || true' EXIT
for attempt in {1..100}; do
    kill -0 "$editor" 2>/dev/null || break
    if grep '^UI_PLAYBACK_PROBE samples=' "$work/appkit.log"; then break; fi
    sleep 1
done
grep -E '^UI_PLAYBACK_PROBE samples=[1-9][0-9]+' "$work/appkit.log"
