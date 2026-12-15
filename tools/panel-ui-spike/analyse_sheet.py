import json
import math
import statistics
import sys

VBLANK_MS = 1000 / 60


def read_log(path):
    rows = []
    try:
        with open(path) as handle:
            for line in handle:
                parts = line.split()
                if len(parts) >= 2 and parts[0].isdigit():
                    rows.append((int(parts[0]), parts[1], parts[2:]))
    except FileNotFoundError:
        pass
    return rows


def read_trace(path):
    swipes = []
    with open(path) as handle:
        for line in handle:
            if line.startswith("# swipe"):
                parts = line.split()
                fields = dict(item.split("=") for item in parts[4:] if "=" in item)
                swipes.append({"n": int(parts[2]), "kind": parts[3], "y0": int(fields.get("y0", "0")), "expect": fields.get("expect", "none"), "downs": 0})
            elif swipes and len(line.split()) == 5 and line.split()[2] == "d":
                swipes[-1]["downs"] += 1
    return swipes


def percentile(values, share):
    values = sorted(values)
    return values[min(len(values) - 1, math.ceil(share * len(values)) - 1)] if values else None


def stats(values):
    if not values:
        return None
    return {"n": len(values), "median": round(statistics.median(values), 2), "p95": round(percentile(values, 0.95), 2), "max": round(max(values), 2)}


NOTE_FOR = {"pull": "pull-started", "close": "closingstarted", "catch": "caught", "slider": "sliderstarted"}


def swipe_outcomes(swipes, replay, sheet):
    downs = [ns for ns, event, rest in replay if event == "replay" and rest[:1] == ["down"]]
    starts = []
    index = 0
    for swipe in swipes:
        starts.append(downs[index] if index < len(downs) else None)
        index += swipe["downs"]
    results = []
    for number, swipe in enumerate(swipes):
        begin = starts[number]
        if begin is None:
            results.append({**swipe, "result": "not replayed"})
            continue
        later = [start for start in starts[number + 1:] if start]
        end = later[0] if later else float("inf")
        notes = [(ns, rest) for ns, event, rest in sheet if event == "note" and begin <= ns < end]
        names = [rest[0].split("(")[0] for _, rest in notes]
        touched = any(begin <= ns < end and event == "touch-down" for ns, event, _ in sheet)
        pulled = "pull-started" in names
        wanted = NOTE_FOR.get(swipe["expect"])
        if swipe["expect"] == "none":
            result = "ok" if not any(name in names for name in ("pull-started", "closingstarted", "caught", "sliderstarted")) else "false positive"
        else:
            result = "ok" if wanted in names else ("miss" if touched or swipe["expect"] == "pull" else "no touch")
        after = next((float(rest[1]) for _, rest in notes if rest[0] == "pull-started"), None)
        results.append({**swipe, "result": result, "pulled": pulled, "touched": touched, "after_ms": after})
    return results


def frames(sheet):
    commits = {}
    presented = {}
    discarded = 0
    callbacks = 0
    order = []
    for ns, event, rest in sheet:
        if event == "commit" and len(rest) >= 6:
            serial = int(rest[0])
            commits[serial] = {"at": ns, "edge": int(rest[1]), "attached": int(rest[3]), "cage": int(rest[5])}
            order.append(serial)
        elif event == "presented" and len(rest) >= 3:
            presented[int(rest[0])] = (int(rest[1]), int(rest[2]))
        elif event == "discarded":
            discarded += 1
        elif event == "frame":
            callbacks += 1
    latency = []
    cpu = {"pull": [], "close": [], "slider": [], "other": []}
    gaps = []
    previous = None
    last_edge = 0
    last_cage = None
    for serial in order:
        commit = commits[serial]
        if serial in presented:
            latency.append((presented[serial][0] - commit["at"]) / 1e6)
            if previous is not None:
                gaps.append(presented[serial][1] - previous[1])
            previous = presented[serial]
        if last_cage and commit["cage"]:
            kind = "slider" if commit["edge"] == 480 and last_edge == 480 else "pull" if commit["edge"] > last_edge else "close" if commit["edge"] < last_edge else "other"
            cpu[kind].append((commit["cage"] - last_cage) / 1e6)
        last_edge = commit["edge"]
        last_cage = commit["cage"] or last_cage
    return {
        "commits": len(order),
        "presented": len(presented),
        "discarded": discarded,
        "frame_callbacks": callbacks,
        "commit_to_presented_ms": stats(latency),
        "presented_sequence_gaps": {"total": len(gaps), "skipped_vblanks": sum(max(0, gap - 1) for gap in gaps), "max_gap": max(gaps) if gaps else None},
        "cage_cpu_ms_per_interval": {kind: stats(values) for kind, values in cpu.items() if values},
    }


def report(trace_path, sheet_path, replay_path):
    sheet = read_log(sheet_path)
    replay = read_log(replay_path) if replay_path else []
    out = {"frames": frames(sheet)}
    if trace_path:
        outcomes = swipe_outcomes(read_trace(trace_path), replay, sheet)
        summary = {}
        for expect in sorted({outcome["expect"] for outcome in outcomes}):
            group = [outcome for outcome in outcomes if outcome["expect"] == expect]
            summary[expect] = {"n": len(group), "ok": sum(1 for outcome in group if outcome["result"] == "ok"), "bad": [{key: outcome[key] for key in ("n", "kind", "y0", "result")} for outcome in group if outcome["result"] != "ok"][:12]}
        pulls = [outcome for outcome in outcomes if outcome["expect"] == "pull" and outcome.get("after_ms") is not None]
        out["swipes"] = summary
        out["pull_started_after_ms"] = stats([outcome["after_ms"] for outcome in pulls])
        out["first_contact_y"] = stats([outcome["y0"] for outcome in outcomes if outcome["expect"] == "pull" and outcome.get("pulled")])
    return out


def selftest():
    import os
    import tempfile

    with tempfile.TemporaryDirectory() as directory:
        trace = os.path.join(directory, "trace")
        sheet = os.path.join(directory, "sheet")
        replay = os.path.join(directory, "replay")
        with open(trace, "w") as handle:
            handle.write("# swipe 1 pull y0=3 expect=pull\n0.0 0 d 10 3\n8.0 0 u 10 90\n# swipe 2 scroll y0=40 expect=none\n100.0 0 d 10 40\n108.0 0 u 10 200\n")
        with open(replay, "w") as handle:
            handle.write("1000000000 replay down 0 10 3 late 5\n2000000000 replay down 0 10 40 late 5\n")
        with open(sheet, "w") as handle:
            handle.write(
                "1000000100 touch-down 1 10.0 3.0\n1000010000 note pull-started 12.5\n"
                "1000020000 commit 1 100 1 0 5 1000000\n1000030000 presented 1 1000036000 10\n"
                "1000040000 commit 2 200 1 0 6 3000000\n1000050000 presented 2 1000070000 12\n"
                "1000060000 frame 2 3000000\n1000070000 discarded 3\n"
            )
        result = report(trace, sheet, replay)
    assert result["swipes"]["pull"] == {"n": 1, "ok": 1, "bad": []}
    assert result["swipes"]["none"]["ok"] == 1
    assert result["pull_started_after_ms"]["max"] == 12.5
    assert result["frames"]["presented_sequence_gaps"] == {"total": 1, "skipped_vblanks": 1, "max_gap": 2}
    assert result["frames"]["cage_cpu_ms_per_interval"]["pull"]["max"] == 2.0
    assert result["frames"]["discarded"] == 1
    print("selftest ok")


if __name__ == "__main__":
    if sys.argv[1:] == ["--selftest"]:
        selftest()
    else:
        arguments = sys.argv[1:]
        if len(arguments) < 1:
            sys.exit("usage: analyse_sheet.py sheet.log [replay.log trace] | --selftest")
        print(json.dumps(report(arguments[2] if len(arguments) > 2 else None, arguments[0], arguments[1] if len(arguments) > 1 else None), indent=1))
