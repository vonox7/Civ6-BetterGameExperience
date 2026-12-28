"""Runs a command (a build, tests) while no measured run is on, and keeps those out meanwhile: quiet_run.py <command...>
The lock is the one of civ.quiet; the games of others are left alone."""
import fcntl, os, subprocess, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ
with open(civ.BED / "measuring.lock", "a") as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    lock.truncate(0); lock.write(f"{os.getpid()} {' '.join(sys.argv[1:])[:80]}"); lock.flush()
    sys.exit(subprocess.run(sys.argv[1:]).returncode)
