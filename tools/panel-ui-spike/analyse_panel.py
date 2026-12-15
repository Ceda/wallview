import json
import os
import statistics
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from analyse_sheet import read_log, report, stats

VBLANK_MS = 1000 / 60
BURST_GAP_NS = 40_000_000
SETTLE_NS = 20_000_000
MARGIN_NS = 30_000_000
MIN_STILL_NS = 150_000_000
OPEN_EDGE = 480


def read_lines(path):
    try:
        with open(path) as handle:
            return [line.split() for line in handle if line.strip()]
    except FileNotFoundError:
        return []


def clock_offset(directory):
    offsets = []
    for name in ("clock-before", "clock-after"):
        for fields in read_lines(os.path.join(directory, name)):
            if len(fields) == 3 and fields[0] == "clock":
                offsets.append(float(fields[2]) - float(fields[1]))
    return statistics.median(offsets) if offsets else None, (max(offsets) - min(offsets) if offsets else None)


def read_page(directory, offset, begin, end):
    events = {"r": [], "e": [], "b": [], "g": [], "v": [], "h": [], "x": []}
    for fields in read_lines(os.path.join(directory, "page.log")):
        if fields[0] in events and len(fields) >= 2:
            when = int((float(fields[1]) / 1000 + offset) * 1e9)
            if begin <= when <= end:
                events[fields[0]].append((when, fields[2:]))
    return events


def read_flips(directory):
    flips = []
    for fields in read_lines(os.path.join(directory, "flip.log")):
        if fields[0] == "flip" and len(fields) >= 2:
            seconds, micros = fields[1].split(".")
            flips.append(int(seconds) * 1_000_000_000 + int(micros) * 1000)
    return flips


def commits_and_presented(sheet):
    commits = {}
    presented = {}
    order = []
    for ns, event, rest in sheet:
        if event == "commit" and len(rest) >= 6:
            serial = int(rest[0])
            commits[serial] = {"serial": serial, "at": ns, "edge": int(rest[1]), "level": int(rest[4]), "cage": int(rest[5])}
            order.append(serial)
        elif event == "presented" and len(rest) >= 3:
            presented[int(rest[0])] = (int(rest[1]), int(rest[2]))
    for serial in order:
        if serial in presented:
            commits[serial]["presented"], commits[serial]["sequence"] = presented[serial]
    return [commits[serial] for serial in order]


def bursts(commits):
    groups = []
    for commit in commits:
        if groups and commit["at"] - groups[-1][-1]["at"] <= BURST_GAP_NS:
            groups[-1].append(commit)
        else:
            groups.append([commit])
    return groups


def kind_of(previous, commit):
    if previous["edge"] == OPEN_EDGE and commit["edge"] == OPEN_EDGE:
        return "slider"
    if commit["edge"] > previous["edge"]:
        return "pull"
    if commit["edge"] < previous["edge"]:
        return "close"
    return "other"


def frame_metrics(commits):
    result = {kind: {"latency": [], "gap": [], "cage": [], "skipped": 0, "frames": 0} for kind in ("pull", "close", "slider")}
    for group in bursts(commits):
        for previous, commit in zip(group, group[1:]):
            kind = kind_of(previous, commit)
            if kind not in result:
                continue
            entry = result[kind]
            entry["frames"] += 1
            if commit["cage"] and previous["cage"]:
                entry["cage"].append((commit["cage"] - previous["cage"]) / 1e6)
            if "presented" in commit:
                entry["latency"].append((commit["presented"] - commit["at"]) / 1e6)
                if "presented" in previous:
                    gap = commit["sequence"] - previous["sequence"]
                    entry["gap"].append(gap)
                    entry["skipped"] += max(0, gap - 1)
    out = {}
    for kind, entry in result.items():
        if entry["frames"]:
            out[kind] = {
                "frames": entry["frames"],
                "commit_to_presented_ms": stats(entry["latency"]),
                "cage_cpu_ms_per_commit": stats(entry["cage"]),
                "skipped_vblanks": entry["skipped"],
                "max_gap_vblanks": max(entry["gap"]) if entry["gap"] else None,
            }
    return out


def touch_downs(sheet):
    return [ns for ns, event, _ in sheet if event == "touch-down"]


def still_windows(commits, sheet):
    downs = touch_downs(sheet)
    windows = []
    for index, commit in enumerate(commits):
        if commit["edge"] != OPEN_EDGE or "presented" not in commit:
            continue
        following = [other["at"] for other in commits[index + 1:] if other["at"] > commit["at"]][:1]
        later_downs = [down for down in downs if down > commit["at"]][:1]
        end = min(following + later_downs) if following + later_downs else None
        if end is None:
            continue
        start = commit["presented"] + SETTLE_NS
        if end - start >= MIN_STILL_NS:
            windows.append((start, end))
    return windows


def closing_events(commits):
    events = []
    for previous, commit in zip(commits, commits[1:]):
        if previous["edge"] == OPEN_EDGE and commit["edge"] < OPEN_EDGE and "presented" in commit:
            events.append(commit["presented"])
    return events


def within(times, start, end):
    return [t for t in times if start <= t < end]


def occlusion(windows, rafs, flips):
    rows = []
    for start, end in windows:
        rows.append(
            {
                "seconds": round((end - start) / 1e9, 2),
                "raf": len(within(rafs, start + MARGIN_NS, end - MARGIN_NS)),
                "raf_in_margin": len(within(rafs, start, start + MARGIN_NS)) + len(within(rafs, end - MARGIN_NS, end)),
                "flips": len(within(flips, start, end)),
            }
        )
    return {
        "windows": len(rows),
        "seconds": round(sum(row["seconds"] for row in rows), 1),
        "raf_total": sum(row["raf"] for row in rows),
        "raf_in_margin_total": sum(row["raf_in_margin"] for row in rows),
        "flips_total": sum(row["flips"] for row in rows),
        "windows_with_raf": sum(1 for row in rows if row["raf"]),
        "windows_with_flips": sum(1 for row in rows if row["flips"]),
        "worst": sorted(rows, key=lambda row: (row["raf"], row["flips"]), reverse=True)[:3],
    }


def fresh_frame(uncover, rafs, flips):
    to_raf = []
    to_flip = []
    for at in uncover:
        later = [t for t in rafs if t >= at - 5_000_000][:1]
        if not later:
            continue
        to_raf.append((later[0] - at) / 1e6)
        after = [t for t in flips if t >= later[0]][:1]
        if after:
            to_flip.append((after[0] - at) / 1e6)
    return {"first_raf_after_uncover_ms": stats(to_raf), "first_flip_after_that_raf_ms": stats(to_flip)}


def focus(page):
    samples = [rest[0] for _, rest in page["h"] if rest]
    return {
        "samples": len(samples),
        "has_focus_false_samples": samples.count("0"),
        "blur_events": len(page["b"]),
        "focus_events": len(page["g"]),
        "visibility_changes": [rest[0] for _, rest in page["v"]],
    }


def touches_to_browser(page):
    kinds = {}
    for _, rest in page["e"]:
        kinds[rest[0]] = kinds.get(rest[0], 0) + 1
    return {"events": sum(kinds.values()), "by_type": kinds}


def drm_errors(directory):
    counts = []
    for name in ("drm-before", "drm-after"):
        fields = read_lines(os.path.join(directory, name))
        counts.append(int(fields[0][0]) if fields else None)
    return counts


def flip_summary(directory):
    try:
        with open(os.path.join(directory, "flipmon.json")) as handle:
            return json.loads(handle.read())
    except (FileNotFoundError, ValueError):
        return None


def panel_report(directory, trace):
    sheet = read_log(os.path.join(directory, "sheet.log"))
    replay = read_log(os.path.join(directory, "replay.log"))
    commits = commits_and_presented(sheet)
    offset, spread = clock_offset(directory)
    span = (sheet[0][0], sheet[-1][0]) if sheet else (0, 0)
    page = read_page(directory, offset if offset is not None else 0, *span)
    rafs = [t for t, _ in page["r"]]
    flips = read_flips(directory)
    out = {
        "directory": os.path.basename(os.path.abspath(directory)),
        "clock_offset_spread_s": spread,
        "frame_metrics": frame_metrics(commits),
        "occlusion": occlusion(still_windows(commits, sheet), rafs, flips),
        "fresh_frame_at_close": fresh_frame(closing_events(commits), rafs, flips),
        "focus": focus(page),
        "touches_to_browser": touches_to_browser(page),
        "raf_total": len(rafs),
        "flipmon": flip_summary(directory),
        "drm_errors_before_after": drm_errors(directory),
        "frame_timeouts": sum(1 for _, event, _ in sheet if event == "frame-timeout"),
        "discarded": sum(1 for _, event, _ in sheet if event == "discarded"),
        "touch_cancels": sum(1 for _, event, _ in sheet if event == "touch-cancel"),
    }
    if trace:
        swipes = report(trace, os.path.join(directory, "sheet.log"), os.path.join(directory, "replay.log"))
        out["swipes"] = swipes.get("swipes")
        out["pull_started_after_ms"] = swipes.get("pull_started_after_ms")
        out["first_contact_y"] = swipes.get("first_contact_y")
        notes = [rest[0] for _, event, rest in sheet if event == "note" and rest]
        out["notes"] = {name: notes.count(name) for name in sorted(set(notes))}
    return out


def main(arguments):
    if len(arguments) not in (1, 2):
        sys.exit("usage: analyse_panel.py <block directory> [trace]")
    print(json.dumps(panel_report(arguments[0], arguments[1] if len(arguments) > 1 else None), indent=1))


if __name__ == "__main__":
    main(sys.argv[1:])
