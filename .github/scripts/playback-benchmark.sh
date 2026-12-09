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
for iteration in 1 2; do
    "$baseline" player benchmark --project "$project" --frames 600 > "$work/baseline-$iteration.json"
    "$candidate" player benchmark --project "$project" --frames 600 > "$work/candidate-$iteration.json"
    jq '.result.passes[] | {pass,frames,steady_fps,p50_ns,p95_ns,counters:.profile.counters}' "$work/baseline-$iteration.json" "$work/candidate-$iteration.json"
done
