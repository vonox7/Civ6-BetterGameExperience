#!/bin/bash
# late_speed_runs.sh [first|series]     STARTS GAME C, one run after the other (about 1.5 minutes each); each waits for the lock
#   first   2 runs of late_t136: control and event_limit with event_diag, to see that slow_log works, that scenery keeps its time
#           (evdiag turn: scenery_ms next to moves_ms) and what the final state is
#   limit   only the second of the two
#   series  16 runs: 4 variants, 2 saves, 2 rounds in turn. Then: slow_sum.py -late-
#   steps   6 runs: nothing on, background_saves, background_saves and event_limit, 2 rounds in turn (BUILD=speed-1 or later)
# whole8 is the version that the user played (the whole frame 8 times faster), the others speed up units only.
cd "$(dirname "$0")/../.." || exit 1
B=background_saves=on,quick_updates=on,parallel_saves=off,turn_log=on NEW=${BUILD:-late-3}
export CIV_OFFLINE=${CIV_OFFLINE:-1}  # Works with and without Steam's login.
run() { python3 -u testbed/tools/human_turns.py "$1" 6 "$3,$B" "$4" "late-$2" || exit 1; }
case ${1:-first} in
steps)
    B=slow_log=350
    for round in 1 2; do
        run late_t136 none background_saves=off,event_limit=0 $NEW
        run late_t136 saves background_saves=on,event_limit=0 $NEW
        run late_t136 saves-limit background_saves=on,event_limit=350 $NEW
    done;;
limit)   run late_t136 limit-d event_limit=350,event_diag=on,slow_log=350 $NEW;;
first)
    run late_t136 control-d event_limit=0,event_diag=on,slow_log=350 $NEW
    run late_t136 limit-d event_limit=350,event_diag=on,slow_log=350 $NEW;;
series)
    for round in 1 2; do for save in late_t136 late_t121; do
        run $save control event_speed=1,slow_log=350 $NEW
        run $save limit event_limit=350,slow_log=350 $NEW
        run $save units8 event_speed=8,slow_log=350 $NEW
        run $save whole8 event_speed=8 early-ai-1
    done; done;;
esac
