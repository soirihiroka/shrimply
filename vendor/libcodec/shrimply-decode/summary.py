"""Print measurements from bench.py. Times use nearest-rank p95 and median p50."""

import csv
import math
import statistics
import sys
from collections import defaultdict
from pathlib import Path


def summarize(path):
    samples = defaultdict(lambda: defaultdict(list))
    with path.open() as file:
        for row in csv.DictReader(file):
            key = (row["height"], row["runtime"], row["threads"], row["decoder"])
            samples[key][row["test"]].append(row)
    for (height, runtime, threads, mode), data in samples.items():
        (verified,) = data["verified"]
        assert verified["round_or_workers"] == threads
        plays = [
            int(r["frames"]) * 1_000_000 / int(r["us_or_upload_bytes"])
            for r in data["play"]
        ]
        seeks = sorted(int(r["us_or_upload_bytes"]) / 1000 for r in data["seek"])
        cold = [int(r["us_or_upload_bytes"]) / 1000 for r in data["cold_seek"]]
        cache = data["cache"]
        if cache:
            assert len(cold) == len(seeks)
            assert len(cache) == len(plays)
        gesture = []
        for label in ["checkpoint", "scrub"]:
            steps = data[label]
            gesture.extend(
                [
                    sum(int(r["frames"]) for r in steps) if steps else "",
                    sum(int(r["us_or_upload_bytes"]) for r in steps) / 1000
                    if steps
                    else "",
                ]
            )
        deadlines = []
        if data["ready"]:
            (start,) = data["preroll"]
            ready = data["ready"]
            assert len(ready) == int(verified["frames"])
            slack = [
                (int(r["target_or_digest"]) - int(r["us_or_upload_bytes"])) / 1000
                for r in ready
            ]
            deadlines = [
                start["frames"],
                int(start["us_or_upload_bytes"]) / 1000,
                len(slack),
                sum(t < 0 for t in slack),
                min(slack),
            ]
        if plays and seeks:
            yield [
                path.stem,
                height,
                runtime,
                threads,
                mode,
                len(plays),
                round(statistics.median(plays), 2),
                round(min(plays), 2),
                round(max(plays), 2),
                len(seeks),
                round(statistics.median(seeks), 4),
                seeks[math.ceil(len(seeks) * 0.95) - 1],
                data["tail"][0]["frames"] if data["tail"] else "",
                int(data["tail"][0]["us_or_upload_bytes"]) / 1000
                if data["tail"]
                else "",
                int(verified["us_or_upload_bytes"]) // int(verified["frames"]),
                verified["target_or_digest"],
                cache[0]["frames"] if cache else "",
                cache[0]["us_or_upload_bytes"] if cache else "",
                cache[0]["target_or_digest"] if cache else "",
                round(statistics.median(cold), 4) if cold else "",
                int(data["cold_tail"][0]["us_or_upload_bytes"]) / 1000 if cache else "",
                *gesture,
                *(deadlines or [""] * 5),
                int(data["setup"][0]["us_or_upload_bytes"]) / 1000
                if data["setup"]
                else "",
            ]


if __name__ == "__main__":
    output = csv.writer(sys.stdout, lineterminator="\n")
    output.writerow(
        [
            "fixture",
            "height",
            "runtime",
            "threads",
            "decoder",
            "runs",
            "fps_median",
            "fps_min",
            "fps_max",
            "seeks",
            "seek_p50_ms",
            "seek_p95_ms",
            "tail_frames",
            "tail_ms",
            "validation_upload_bytes_per_frame",
            "digest",
            "checkpoints",
            "checkpoint_bytes",
            "stride",
            "cold_p50_ms",
            "cold_tail_ms",
            "checkpoint_only_frames",
            "checkpoint_only_ms",
            "scrub_frames",
            "scrub_ms",
            "preroll_frames",
            "preroll_ms",
            "paced_frames",
            "late_frames",
            "minimum_slack_ms",
            "browser_setup_ms",
        ]
    )
    for arg in sys.argv[1:]:
        output.writerows(summarize(Path(arg)))
