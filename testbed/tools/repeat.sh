#!/bin/bash
# repeat.sh <label> <n> [dylib folder]: n runs of `bench multi_t107` in game d, and how many other games ran beside each.
cd "$(dirname "$0")/../.." || exit
bed=~/Library/Application\ Support/BetterGameExperience/testbed
for i in $(seq "$2"); do
  echo "=== $1 $i $(date +%T)"; out=$(mktemp); most=0
  CIV_NOTE="${CIV_NOTE:-$1}" CIV_BENCH=d python3 testbed/civ.py bench multi_t107 "${T:-5}" "${@:3}" > "$out" 2>&1 & run=$!
  while kill -0 $run 2>/dev/null; do
    mine=$(cat "$bed/d/pid" 2>/dev/null)
    if [ -n "$mine" ] && ps -p "$mine" > /dev/null; then
      n=$(pgrep -x Civ6_Exe_Child | grep -vc "^$mine$"); [ "$n" -gt $most ] && most=$n
    fi; sleep 3
  done
  tail -8 "$out"; echo "other games beside it, at most: $most"
done
