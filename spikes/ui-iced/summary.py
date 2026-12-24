import json
import sys
from pathlib import Path

for path in sorted(Path(sys.argv[1]).glob("a?.json")):
    data = json.loads(path.read_text())
    interval, sync, seek = data["frame_intervals_ms"], data["sync_offset_abs_ms"], data["seek_recovery_ms"]
    print(
        f"{path.stem} ui p50={interval['p50']:.1f} p95={interval['p95']:.1f} p99={interval['p99']:.1f} max={interval['max']:.0f}"
        f" | canvas p95={data['canvas_draw_ms']['p95']:.2f} | compose p95={data['compose_ms']['p95']:.1f}"
        f" | sync p95={sync['p95']:.1f} max={sync['max']:.0f} mean={data['sync_offset_mean_ms']:.1f}"
        f" | drop={data['video_dropped_percent']:.2f}% of {data['video_expected']}"
        f" | layers {data['layer_misses']}/{data['layer_frames']} | seek n={seek['count']} p95={seek['p95']:.0f} max={seek['max']:.0f}"
    )
