#!/bin/bash
# ab.sh <new result file> <save> <turns> <n> variant... ; variant = name:dylibdir:cfgline,cfgline ; interleaved
set -eu
if (( $# < 6 )) || ! [[ $3 =~ ^[1-9][0-9]*$ && $4 =~ ^[1-9][0-9]*$ ]]; then
    echo "Expected a new result file, save, turns, repetitions and at least two variants" >&2
    exit 2
fi
out=$1; save=$2; turns=$3; n=$4; shift 4
T="$HOME/Library/Application Support/BetterGameExperience/testbed"
CFG="$T/c/bge/rollover_proxy.cfg"
work="$CFG.ab"
export CIV_BENCH=c
# Never append a new series to earlier timings. Open once, before changing directory.
set -C
exec 3>"$out"
set +C
cd "$(dirname "$0")/../.."
mkdir -p "$(dirname "$CFG")"
mkdir "$work" || { echo "Check for another series or an interrupted run in $work" >&2; exit 1; }
driver=
started=false
cleanup() {
    local status=$?
    trap "" HUP INT TERM
    if [[ -n $driver ]]; then
        kill -TERM "$driver" 2>/dev/null || true
        wait "$driver" || true
    fi
    if $started; then python3 testbed/civ.py stop c >/dev/null || status=1; fi
    if [[ -e "$work/original" || -L "$work/original" ]]; then
        mv -f "$work/original" "$CFG"
    elif [[ -e "$work/absent" ]]; then
        rm -f "$CFG" "$work/absent"
    fi
    rm -f "$work/log"
    rmdir "$work"
    if (( status == 0 )); then echo DONE >&3; else echo INCOMPLETE >&3; fi
    exit "$status"
}
trap cleanup EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
if [[ -f $CFG || -L $CFG ]]; then mv "$CFG" "$work/original"; else touch "$work/absent"; fi

for v in "$@"; do
    IFS=: read -r name dir lines <<<"$v"
    version=$(head -1 "$T/builds/$dir/VERSION" 2>/dev/null || cat "$T/builds/$dir/NOTE" 2>/dev/null || echo "no VERSION file")
    echo "# $name = builds/$dir ($version) $lines" >&3
done
for ((i=1; i<=n; i++)); do
    for v in "$@"; do
        IFS=: read -r name dir lines <<<"$v"
        for try in 1 2 3; do
            printf 'maj_auto=off\njob_queue=on\n%s\n' "${lines//,/$'\n'}" > "$CFG"
            started=true
            CIV_NOTE="$name: $lines" python3 testbed/civ.py bench "$save" "$turns" "$T/builds/$dir" > "$work/log" 2>&1 &
            driver=$!
            status=0
            wait "$driver" || status=$?
            driver=
            summary=$(grep -E '^(turn |state:|result:|run:|failed:)' "$work/log" | sed -E 's/^turn ([0-9]+): /\1:/' | tr '\n' ' ')
            echo "$name load=$(sysctl -n vm.loadavg | cut -d' ' -f2) $summary exit=$status" >&3
            if (( status == 0 )) && grep -q "^result: ok, $turns turns," "$work/log" &&
                grep -Eq '^state: [0-9a-f]{12}$' "$work/log" && grep -q '^run: ' "$work/log"; then
                break
            fi
            tail -8 "$work/log" >&2
            python3 testbed/civ.py stop c >/dev/null
            # Only a load that failed is worth another start. A crash or a stuck game ends the series: it has to be understood first.
            if ! grep -q '^result: LOAD FAILED' "$work/log" || (( try == 3 )); then
                echo "Series ended by $name, round $i" >&2
                exit 1
            fi
        done
    done
done
