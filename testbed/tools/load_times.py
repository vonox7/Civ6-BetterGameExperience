#!/usr/bin/env python3
"""load_times.py <build folder> <profile|tick0|sleep20|both|pauses> [save]: where a start and two loads spend their time.

One start of game c, alone on the Mac: the main menu, a load of `save` (default late_t136, single player) from the menu and the
same load again from within the game. The loading screen is left alone until the post-load is done, as with a person who waits.

  profile   nothing changed, recorded by sampler.c: <run>/boot, load and reload are each a folder for turnprofile.py
            (`threads`, then `tree WinMain`; its "ms/turn" is the whole phase)
  tick0     LoadGameTickIntervalInMS 0 instead of 16: what the pause between the post-load steps costs
  sleep20   the main thread's sleep of 500 ms while loading becomes 20 ms (load_waits.c)
  both      the last two together
  pauses    for a build with mac-loading-pauses: whole loads with pause_chargement and pause_fin_chargement on and off, each
            combination in two starts, in the order 1 2 3 4 4 3 2 1; ends with the medians

Prints the whole time and the phases of both loads; everything is kept in runs/<time>-loads-<mode>/. NOT RUN YET (written 2026-12-28).
"""
import os
import re
import shutil
import signal
import statistics
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ  # noqa: E402

TICK = re.compile(r"(?m)^(LoadGameTickIntervalInMS) .*$")
PHASE = re.compile(r"\]\s*,?\s*(CONFIGURE_CONTENT|GAMECORE_\w+|GameViewState::StartupGame|PostLoadTime)(?: took|:) ([\d.]+) seconds")
LOAD = """{leave}Network.LoadGame({{Name = 'testbed', Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER,
    IsAutosave = false, IsQuicksave = false, Directory = SaveDirectories.DEFAULT}}, ServerType.SERVER_TYPE_NONE)"""


def tick(p, value):
    """The game writes the file again when it exits: changed only while it is closed."""
    options = p.user / "AppOptions.txt"
    text, n = TICK.subn(rf"\g<1> {value}", options.read_text())
    assert n == 1, f"{options}: {n} lines LoadGameTickIntervalInMS"
    options.write_text(text)


def settings(p, **values):
    """Sets lines of rollover_proxy.cfg while the game is closed. Answers the old text."""
    cfg = p.bge / "rollover_proxy.cfg"
    old = cfg.read_text()
    kept = [line for line in old.splitlines() if line.split("=")[0].strip() not in values]
    cfg.write_text("\n".join(kept + [f"{k}={v}" for k, v in values.items()]) + "\n")
    return old


def record(p, on, folder=None, began=None):
    """Starts the sampler, or stops it and keeps the profile of the phase that began at `began`."""
    if on:
        os.kill(p.pid(), signal.SIGUSR2)
        return
    written = p.home / "profile.bin"
    written.unlink(missing_ok=True)
    ended = time.monotonic()
    os.kill(p.pid(), signal.SIGUSR2)
    if civ.wait(written.exists, 60):
        folder.mkdir()
        shutil.move(written, folder / "profile.bin")
        (folder / "turns.txt").write_text(f"0 {began:.4f}\n1 {ended:.4f}\n")


def loads(p):
    """Text of each finished load in the game's log."""
    log = p.logs / "LoadGameViewState.log"
    text = log.read_text(errors="replace") if log.exists() else ""
    return [part for part in text.split("LoadGameViewState::Begin()")[1:] if "PostLoadTime:" in part]


def load(p, name, run, profile):
    count = len(loads(p))
    if profile:
        record(p, True)
    shown = "not ContextPtr:IsHidden() and not Controls.ActivateButton:IsHidden()"
    for attempt in range(4):
        began = time.monotonic()
        p.lua("InGame" if name == "reload" else "MainMenu", LOAD.format(leave="Network.LeaveGame() " if name == "reload" else ""))
        # Right after the logon a load from the menu may be refused ("One or more Mods has not been purchased"): back at once, no fault of the build.
        time.sleep(3)
        if name == "reload" or p.ask("LoadScreen", "ContextPtr:IsHidden()") != "true": break
        print("the menu refused the load, once more", flush=True)
        time.sleep(5)
    # The button "Continue Game" comes when the post-load is done. The log has it too, but the game writes that line to the disk only later.
    done = civ.wait(lambda: not p.pid() or p.ask("LoadScreen", shown) == "true", 90, 0.03)
    seconds = time.monotonic() - began
    if not done or not p.pid():
        raise SystemExit(f"failed: {name}, {'not loaded after 90 s' if p.pid() else 'the game is gone'}")
    if profile:
        record(p, False, run / name, began)
    civ.need(civ.wait(p.turn, 60, 0.5), f"{p.name}: in game")
    p.lua("LoadScreen", "if not ContextPtr:IsHidden() then OnActivateButtonClicked() end")
    civ.need(civ.wait(lambda: len(loads(p)) > count, 30), f"{p.name}: the log of the load")
    time.sleep(5)
    phases = PHASE.findall(loads(p)[-1])
    print(f"{name}: {seconds:.2f} s until the button;", ", ".join(f"{k} {v}" for k, v in phases), flush=True)
    return {"whole": seconds, **{k: float(v) for k, v in phases}}


def pauses(build, save="late_t136"):
    combinations = [(a, b) for a in ("off", "on") for b in ("off", "on")]
    times, p = {}, civ.C
    for sleep, end in combinations + combinations[::-1]:
        print(f"--- pause_chargement={sleep} pause_fin_chargement={end}", flush=True)
        p.stop()
        old = settings(p, pause_chargement=sleep, pause_fin_chargement=end)
        try:
            for name, found in main(build, "plain", save).items():
                times.setdefault((name, sleep, end), []).append(found)
            log = (p.bge / "RolloverProxy.log").read_text(errors="replace")
            print(*[line for line in log.splitlines() if "load: " in line], sep="\n", flush=True)
            assert ("sleep(s) of 500 ms shortened" in log) == (sleep == "on"), "pause_chargement did not take effect"
            assert ("without pause in" in log) == (end == "on"), "pause_fin_chargement did not take effect"
        finally:
            p.stop()
            (p.bge / "rollover_proxy.cfg").write_text(old)
    print("\nmedian seconds of", len(times[("load", "on", "on")]), "starts")
    for (name, sleep, end), runs in sorted(times.items()):
        keys = [k for k in runs[0] if all(k in r for r in runs)]
        print(f"{name:7} sleep shortened {sleep:3} end without pause {end:3}", *(f"{k} {statistics.median(r[k] for r in runs):.2f}" for k in keys), sep="  ")


def main(build, mode, save="late_t136"):
    if mode == "pauses": return pauses(build, save)
    assert mode in ("plain", "profile", "tick0", "sleep20", "both"), __doc__
    build, p, profile = Path(build).resolve(), civ.C, mode == "profile"
    os.environ.pop("CIV_PROFILE", None)
    if profile:
        os.environ["CIV_PROFILE"] = "1"
    civ.quiet([p])  # Waits until no other run measures.
    p.stop()
    # In every mode: it also writes down each sleep, which gives the grid of the waits.
    os.environ["CIV_INSERT"] = str(civ.build("load_waits", "load_waits.c"))
    if os.environ.get("CIV_PROBE"):  # file_names: see file_names.c
        os.environ["CIV_INSERT"] += f":{civ.build(os.environ['CIV_PROBE'], os.environ['CIV_PROBE'] + '.c')}"
    os.environ.pop("CIV_LOAD_SLEEP_MS", None)
    if mode in ("sleep20", "both"):
        os.environ["CIV_LOAD_SLEEP_MS"] = "20"
    began, run, found = time.time(), civ.new_run(f"loads-{mode}"), {}
    try:
        civ.build_shim(), civ.steam(), civ.keep_preference()
        p.setup()
        tick(p, 0 if mode in ("tick0", "both") else 16)
        (p.logs / "LoadGameViewState.log").unlink(missing_ok=True)  # The game empties it only at its first load.
        started = time.monotonic()
        p.start(build)
        if profile:  # Not before BGE's log is there: until the sampler is loaded, the signal would end the game.
            civ.need(civ.wait((p.bge / "RolloverProxy.log").exists, 20, 0.02), "BGE loaded")
            time.sleep(0.2)
            record(p, True)
        civ.need(civ.wait(lambda: p.ask("MainMenu", "UI.IsInFrontEnd() and not ContextPtr:IsHidden()") == "true", 90, 0.1), "main menu")
        print(f"menu: {time.monotonic() - started:.2f} s", flush=True)
        if profile:
            record(p, False, run / "boot", started)
        civ.need(civ.wait(p.ready, 60), "logged on")
        live = p.logs / "FiraxisLive.log"  # A load in the second of this answer is refused, and `ready` gives up on it after 5 s.
        civ.wait(lambda: live.exists() and "OnGetGrantedEntitlements" in live.read_text(errors="replace"), 20)
        time.sleep(3)
        civ.take_save(save, p.saves("Single"))
        for name in ("load", "reload"):
            found[name] = load(p, name, run, profile)
    finally:
        p.stop()
        tick(p, 16)
        (run / "turns.csv").write_text("turn,rollover_s\n")
        (run / "result").write_text(("ok" if len(found) == 2 else "failed") + "".join(f", {k} {v['whole']:.2f} s" for k, v in found.items()) + "\n")
        civ.archive(run, [p], began, p.dylibs())
        civ.restore_preference()
        print(run)
    return found


if __name__ == "__main__":
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__)
    main(*sys.argv[1:])
