import argparse
import json
import subprocess
import time
from pathlib import Path

OLLAMA = "http://localhost:11434/api/chat"
HERE = Path(__file__).parent
INTEGER = {"type": "integer"}
STRING = {"type": "string"}


def tool(name, description, properties):
    return {
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": {
                "type": "object",
                "additionalProperties": False,
                "required": list(properties),
                "properties": properties,
            },
        },
    }


TOOLS = [
    tool("set_plan", "Records the narrative plan before editing.", {"hook": STRING, "body": STRING, "call_to_action": STRING}),
    tool(
        "add_clip",
        "Appends a piece of the source video to the end of the main track. Times are milliseconds in the source.",
        {"ref": {**STRING, "description": "New short unique name, such as c1."}, "source_in_ms": INTEGER, "source_out_ms": INTEGER},
    ),
    tool("remove_clip", "Removes a clip from the main track.", {"ref": STRING}),
    tool("add_title", "Shows a title over a clip already added.", {"clip_ref": STRING, "text": STRING}),
    tool("set_caption_style", "Sets the caption style for the whole video.", {"style": {**STRING, "enum": ["block", "karaoke", "word"]}}),
    tool("finish_draft", "Validates and closes the draft. Call it last.", {"summary": STRING}),
]
SYSTEM = (
    "You are the editing engine of a video editor. Build a short video from one source recording by calling tools. "
    "Choose transcript segments that serve the brief; cut on segment boundaries; leave out mistakes, small talk and "
    "anything the brief excludes. The first clip must hook the viewer. Respect the target duration, which is the sum "
    "of the clip durations. Write titles in Spanish. Call set_plan first, then add_clip for every clip in order, then "
    "optional titles, set_caption_style once, and finish_draft last. Reply with tool calls only."
)


def timed(case):
    cursor, result = 1200, []
    for take in range(1, 100):
        if cursor >= 285_000:
            break
        script = [(-take, f"Vale, toma {take}, cuando quieras.")] + list(enumerate(case["segments"]))
        for index, text in script:
            length = 900 + 330 * len(text.split())
            result.append({"index": index, "start": cursor, "end": cursor + length, "text": text})
            cursor += length + 700
    return result


class Draft:
    def __init__(self, case, segments):
        self.case, self.segments = case, segments
        self.clips, self.titles = {}, []
        self.finished = False

    def apply(self, name, arguments):
        if name == "set_plan" or name == "set_caption_style":
            return "ok"
        if name == "add_clip":
            return self.add_clip(arguments)
        if name == "remove_clip":
            if self.clips.pop(arguments["ref"], None) is None:
                raise ValueError(f"unknown ref {arguments['ref']}")
            return f"ok, total duration {self.duration():.1f}s"
        if name == "add_title":
            if arguments.get("clip_ref") not in self.clips:
                raise ValueError(f"unknown clip_ref {arguments.get('clip_ref')}")
            self.titles.append(arguments["text"])
            return "ok"
        if name == "finish_draft":
            low, high = self.case["target_s"]
            duration = self.duration()
            if not low <= duration <= high:
                raise ValueError(f"duration is {duration:.1f}s, it must be between {low}s and {high}s; use add_clip or remove_clip, then finish_draft again")
            self.finished = True
            return "ok"
        raise ValueError(f"unknown tool {name}")

    def add_clip(self, arguments):
        start, end = arguments["source_in_ms"], arguments["source_out_ms"]
        if not isinstance(start, int) or not isinstance(end, int):
            raise ValueError("times must be integers")
        limit = self.segments[-1]["end"]
        if not 0 <= start < end <= limit:
            raise ValueError(f"range must satisfy 0 <= in < out <= {limit}")
        if end == start or end - start < 400:
            raise ValueError("clip shorter than 400 ms")
        self.clips[arguments["ref"]] = (start, end)
        return f"ok, total duration {self.duration():.1f}s"

    def duration(self):
        return sum(end - start for start, end in self.clips.values()) / 1000

    def quality(self):
        used, clean = [], 0
        for start, end in self.clips.values():
            covered = [s["index"] for s in self.segments if min(end, s["end"]) - max(start, s["start"]) > 0.6 * (s["end"] - s["start"])]
            used.extend(covered)
            edges = [s["start"] for s in self.segments], [s["end"] for s in self.segments]
            clean += min(abs(start - e) for e in edges[0]) <= 400 and min(abs(end - e) for e in edges[1]) <= 400
        checks = {
            "must": all(index in used for index in self.case["must"]),
            "avoid": not any(index in used for index in self.case["avoid"]) and not any(index < 0 for index in used),
            "clean_cuts": clean == len(self.clips),
            "no_repeats": len(used) == len(set(used)),
        }
        if self.case.get("ordered"):
            checks["order"] = used == sorted(used)
        if "max_clip_s" in self.case:
            checks["short_clips"] = all((end - start) / 1000 <= self.case["max_clip_s"] for start, end in self.clips.values())
        return checks, used


def chat(model, messages, think, deadline):
    body = {
        "model": model,
        "messages": messages,
        "tools": TOOLS,
        "stream": False,
        "think": think,
        "keep_alive": "5m",
        "options": {"num_ctx": 16384, "temperature": 0.3, "seed": 7},
    }
    remaining = max(1, int(deadline - time.monotonic()))
    result = subprocess.run(
        ["curl.exe", "-s", "-m", str(remaining), OLLAMA, "-d", "@-"],
        input=json.dumps(body).encode(),
        capture_output=True,
        check=False,
    )
    if result.returncode:
        raise TimeoutError(f"curl exit {result.returncode}")
    return json.loads(result.stdout)


def run_case(model, case, think, limit):
    segments = timed(case)
    draft = Draft(case, segments)
    low, high = case["target_s"]
    transcript = "\n".join(f"[{s['start']}-{s['end']}] {s['text']}" for s in segments)
    messages = [
        {"role": "system", "content": SYSTEM},
        {"role": "user", "content": f"Brief: {case['brief']}\nTarget duration: {low}-{high} seconds. Format 9:16.\n\nTranscript with [start-end] in ms:\n{transcript}"},
    ]
    started = time.monotonic()
    record = {"model": model, "case": case["id"], "rounds": 0, "errors": []}
    corrections = 0
    try:
        while not draft.finished and corrections <= 2 and record["rounds"] < 80:
            reply = chat(model, messages, think, started + limit)
            if "error" in reply:
                raise RuntimeError(reply["error"])
            record["rounds"] += 1
            message = reply["message"]
            messages.append(message)
            failed = False
            calls = message.get("tool_calls") or []
            for call in calls:
                function = call["function"]
                try:
                    outcome = draft.apply(function["name"], function["arguments"])
                except (ValueError, KeyError, TypeError) as error:
                    outcome, failed = f"error: {error}", True
                    record["errors"].append(f"{function['name']}: {error}")
                messages.append({"role": "tool", "tool_name": function["name"], "content": outcome})
            if not calls:
                failed = True
                record["errors"].append("no tool calls")
                messages.append({"role": "user", "content": "The draft is not finished. Continue with tool calls and end with finish_draft."})
            corrections += failed
    except (TimeoutError, RuntimeError, json.JSONDecodeError) as error:
        record["errors"].append(str(error))
    checks, used = draft.quality()
    record |= {
        "valid": draft.finished,
        "seconds": round(time.monotonic() - started, 1),
        "duration": round(draft.duration(), 1),
        "checks": checks,
        "used": used,
        "clips": list(draft.clips.values()),
        "titles": draft.titles,
    }
    return record


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("model")
    parser.add_argument("--think", action="store_true")
    parser.add_argument("--limit", type=int, default=90)
    parser.add_argument("--cases", default="")
    arguments = parser.parse_args()
    cases = json.loads((HERE / "cases.json").read_text())
    wanted = set(filter(None, arguments.cases.split(",")))
    out = HERE / "out"
    out.mkdir(exist_ok=True)
    label = arguments.model.replace(":", "_").replace("/", "_") + ("_think" if arguments.think else "")
    warm = time.monotonic()
    chat(arguments.model, [{"role": "user", "content": "hi"}], False, warm + 120)
    print(f"{label} loaded in {time.monotonic() - warm:.0f}s", flush=True)
    records = []
    for case in cases:
        if wanted and case["id"] not in wanted:
            continue
        record = run_case(arguments.model, case, arguments.think, arguments.limit)
        records.append(record)
        failed = [name for name, passed in record["checks"].items() if not passed]
        print(f"  {record['case']:12} valid={record['valid']} {record['seconds']:5.1f}s rounds={record['rounds']} dur={record['duration']} used={record['used']} failed={failed} errors={record['errors'][:3]}", flush=True)
    (out / f"{label}.json").write_text(json.dumps(records, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
