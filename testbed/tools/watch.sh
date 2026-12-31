#!/bin/bash
# watch.sh <log> <part of the command line> [seconds, 110] [silent seconds, 90]: waits for a run, but returns at once when it ended, failed or writes nothing more.
# A finished turn counts as writing (turns.csv of the newest run).
T="$HOME/Library/Application Support/BetterGameExperience/testbed"
log=$1; what=$2; end=$((SECONDS + ${3:-110})); quiet=${4:-90}; why="still running"
while [ $SECONDS -lt $end ]; do
    if ! pgrep -f "$what" | grep -vqx $$; then why="ENDED"; break; fi
    if grep -qE "^Traceback|^failed|STUCK|DESYNC" "$log"; then why="PROBLEM"; break; fi
    run="$T/runs/$(ls -t "$T/runs" | head -1)"
    last=$(stat -f %m "$log" "$run/turns.csv" 2>/dev/null | sort -n | tail -1)
    if [ $(($(date +%s) - last)) -gt $quiet ]; then why="SILENT for more than $quiet s: look at the games"; break; fi
    sleep 3
done
echo "$why"; tail -n 1 "$run/turns.csv" 2>/dev/null; tail -n 6 "$log" | cut -c1-400
