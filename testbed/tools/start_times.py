#!/usr/bin/env python3
"""start_times.py <build folder> [default starts] [starts with the logos]: seconds from the start of the game to the main menu.

For `sauter_logos` (10 starts with BGE's default, 3 with `off`). Game f, alone on the Mac, one start after the other;
the starts with the logos are spread between the others. The other settings are those of game f.
A start without a menu after LIMIT seconds counts as stuck. Results and a picture of every menu: runs/<time>-starts/.
"""
import re
import shutil
import statistics
import sys
import time
from datetime import datetime
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ  # noqa: E402

LIMIT = 120
KEY = re.compile(r"(?m)^\s*sauter_logos=.*\n?")


def order(on, off):
    """`off` starts spread evenly between `on` starts: ["on", "on", "off", ...]."""
    marks = [((i + 0.5) / on, "on") for i in range(on)] + [((i + 0.5) / off, "off") for i in range(off)]
    return [name for _, name in sorted(marks)]


def one(p, build, folder, number, mode):
    began = time.monotonic()
    p.start(build)
    visible = civ.wait(lambda: not p.pid() or p.ask("MainMenu", "UI.IsInFrontEnd() and not ContextPtr:IsHidden()") == "true", LIMIT, 0.1)
    seconds = time.monotonic() - began
    alive = bool(p.pid())
    outcome = "menu" if visible and alive else "STUCK" if alive else "CRASHED"
    time.sleep(3)  # The picture shows whether it really was the menu.
    if alive:
        try:
            shutil.copy(p.shot(), folder / f"{number:02}-{mode}.png")
        except (SystemExit, OSError) as e:
            print(f"  no picture: {e}")
    log = p.bge / "RolloverProxy.log"
    lines = [l for l in log.read_text(errors="replace").splitlines() if "logos :" in l] if log.exists() else []
    if log.exists():
        shutil.copy(log, folder / f"{number:02}-{mode}.log")
    # The log must agree with the mode, or the start measured something else.
    detour = any("détournée" in l for l in lines)
    if detour != (mode == "on"):
        outcome += ", WRONG MODE"
    p.stop()
    return seconds, outcome


def main(build, on=10, off=3):
    build = Path(build).resolve()
    assert (build / "libBGE_Chargeur.dylib").exists(), f"no build in {build}"
    p = next(p for p in civ.EVERY if p.name == "f")
    civ.build_shim()
    civ.steam()
    civ.quiet([p])  # Waits until no other run measures.
    p.stop()
    p.setup()
    cfg = p.bge / "rollover_proxy.cfg"
    kept = cfg.read_text()
    folder = civ.BED / "runs" / f"{datetime.now():%m%d-%H%M%S}-starts"
    folder.mkdir(parents=True)
    civ.keep_preference()
    times = {"on": [], "off": []}
    bad = 0
    try:
        warm = one(p, build, folder, 0, "on") if not KEY.search(kept) else None
        print(f" 0 default, not counted (files not read yet): {warm}", flush=True)
        for number, mode in enumerate(order(on, off), 1):
            text = KEY.sub("", kept)
            if text and not text.endswith("\n"):
                text += "\n"
            cfg.write_text(text + ("sauter_logos=off\n" if mode == "off" else ""))
            seconds, outcome = one(p, build, folder, number, mode)
            line = f"{number:2} {'default' if mode == 'on' else 'logos  '} {seconds:6.1f} s {outcome}"
            print(line, flush=True)
            with open(folder / "times.txt", "a") as out:
                out.write(line + "\n")
            if outcome == "menu":
                times[mode].append(seconds)
            else:
                bad += 1
    finally:
        p.stop()
        cfg.write_text(kept)
        civ.restore_preference()
        civ.loud()
    summary = [f"build {build.name}"]
    for mode, name, wanted in (("on", "default", on), ("off", "with logos", off)):
        t = times[mode]
        if t:
            summary.append(f"{name}: {len(t)} of {wanted} reached the menu, median {statistics.median(t):.1f} s, {min(t):.1f} to {max(t):.1f} s")
        else:
            summary.append(f"{name}: 0 of {wanted} reached the menu")
    if times["on"] and times["off"]:
        summary.append(f"saved: {statistics.median(times['off']) - statistics.median(times['on']):.1f} s")
    with open(folder / "times.txt", "a") as out:
        out.write("\n".join(summary) + "\n")
    print("\n".join(summary), f"\n{folder}")
    return bad


if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    sys.exit(1 if main(sys.argv[1], *map(int, sys.argv[2:4])) else 0)
