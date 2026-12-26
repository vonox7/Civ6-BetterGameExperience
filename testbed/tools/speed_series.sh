#!/bin/bash
# speed_series.sh [name, ab2 by default] : STARTS GAME C. Trial, check of the hooks, series, report; stops at the first step that fails.
# Is parallel_saves, quick_updates or event_speed=8, each alone, faster on multi_t76? A new name for every attempt: nothing is overwritten.
# Writes perf/<name>_trial.txt, <name>.txt, <name>_report.txt and <name>_power.txt (power, load, busy processes) in the data folder.
# ab.sh tries only a failed load again; a crash or a stuck game ends everything.
set -u
name=${1:-ab2}; save=multi_t76; build=perf-v2
T="$HOME/Library/Application Support/BetterGameExperience/testbed"
CFG="$T/c/bge/rollover_proxy.cfg"
out="$T/perf/$name"
START_BATTERY=50 STOP_BATTERY=25
cd "$(dirname "$0")/../.." || exit 1
unset CIV_BBG CIV_PROFILE CIV_INSERT CIV_MISSING_MODS CIV_TURN_LIMIT

refuse() { echo "Not started: $*" >&2; exit 2; }
# Empty if the power is fine. $1: lowest battery in percent, only counts without the mains.
power_problem() {
    local mode batt percent
    mode=$(pmset -g | awk '$1 == "powermode" || $1 == "lowpowermode" {print $2}')
    batt=$(pmset -g batt)
    percent=$(grep -oE '[0-9]+%' <<<"$batt" | head -1)
    if [[ -z $mode ]]; then echo "power mode unknown"
    elif grep -qx 1 <<<"$mode"; then echo "low power mode is on"
    elif grep -q "'AC Power'" <<<"$batt"; then :
    elif [[ -z $percent ]]; then echo "battery level unknown"
    elif (( ${percent%\%} < $1 )); then echo "battery at $percent, below $1%"
    fi
}
config() { if [[ -f $CFG ]]; then cksum < "$CFG"; else echo absent; fi; }

[[ $name =~ ^[A-Za-z0-9_-]+$ ]] || refuse "bad name $name"
for f in "$out.txt" "${out}_trial.txt" "${out}_report.txt" "${out}_power.txt"; do [[ ! -e $f ]] || refuse "$f exists, choose another name"; done
[[ ! -e $CFG.ab ]] || refuse "$CFG.ab is left from an interrupted series"
[[ $(head -1 "$T/builds/$build/VERSION" 2>/dev/null) == "perf-v2, source 0a54f43"* ]] || refuse "builds/$build is not the build checked"
[[ -f "$T/saves/$save.Civ6Save" ]] || refuse "no save $save"
# Exit 1 of pgrep: none found. Anything else is no proof.
pgrep Civ6 >/dev/null; [[ $? == 1 ]] || refuse "a game is running (or pgrep failed)"
pgrep -f '[Pp]ython.*civ\.py' >/dev/null; [[ $? == 1 ]] || refuse "another civ.py is running (or pgrep failed)"
problem=$(power_problem $START_BATTERY); [[ -z $problem ]] || refuse "$problem"

mkdir -p "$T/perf"
{ date; pmset -g; pmset -g therm; pmset -g batt; uptime; ps -Aro %cpu,pid,comm | head -8; } > "${out}_power.txt" 2>&1
before=$(config)
job=
finish() {
    local status=$?
    trap '' HUP INT TERM
    if [[ -n $job ]]; then kill -TERM "$job" 2>/dev/null; wait "$job"; fi
    python3 testbed/civ.py stop c >/dev/null || { echo "Could not stop game c" >&2; status=1; }
    [[ $(config) == "$before" ]] || { echo "Config of game c differs from before: $CFG" >&2; status=1; }
    { date; pmset -g batt; uptime; } >> "${out}_power.txt" 2>&1
    echo "Finished with exit code $status"
    exit "$status"
}
trap finish EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
# For the time of this script only: a display that goes to sleep changes how the game draws.
caffeinate -di -w $$ >/dev/null 2>&1 &

series() {  # ab.sh, ended cleanly when the power gets bad
    local problem= nap
    bash testbed/tools/ab.sh "$@" & job=$!
    while kill -0 "$job" 2>/dev/null; do
        echo "$(date +%T) $(pmset -g batt | tr '\n' ' ') $(sysctl -n vm.loadavg)" >> "${out}_power.txt"
        problem=$(power_problem $STOP_BATTERY)
        if [[ -n $problem ]]; then echo "Stopping: $problem" >&2; exit 3; fi
        sleep "${SPEED_POLL:-20}" & nap=$!
        wait "$nap"
    done
    wait "$job"; local status=$?
    job=
    return "$status"
}

echo "Trial: all three options on, then all off"
series "${out}_trial.txt" $save 2 1 "all:$build:event_speed=8" "off:$build:parallel_saves=off,quick_updates=off" || { echo "Trial failed" >&2; exit 1; }
# Different end states do not end the trial: they are a result, not a missing hook.
trial=$(python3 testbed/tools/ab_report.py "${out}_trial.txt" $save 2 1 2>&1)
echo "$trial" | tee "${out}_report.txt"
for v in all off; do
    grep -q "^$v: valid 1/1," <<<"$trial" || { echo "Trial: switches or archive of '$v' not confirmed" >&2; exit 1; }
done

echo "Series"
series "$out.txt" $save 5 3 "off:$build:parallel_saves=off,quick_updates=off" "saves:$build:quick_updates=off" \
    "quick:$build:parallel_saves=off" "speed8:$build:parallel_saves=off,quick_updates=off,event_speed=8"
status=$?
echo "--- series" >> "${out}_report.txt"
python3 testbed/tools/ab_report.py "$out.txt" $save 5 3 2>&1 | tee -a "${out}_report.txt"
(( PIPESTATUS[0] == 0 && status == 0 )) || exit 1
