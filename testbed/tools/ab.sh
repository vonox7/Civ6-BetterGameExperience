#!/bin/bash
# ab.sh <out> <save> <turns> <n> variant... ; variant = name:dylibdir:cfgline,cfgline ; interleaved
out=$1; save=$2; turns=$3; n=$4; shift 4
T="$HOME/Library/Application Support/BetterGameExperience/testbed"
CFG="$T/c/bge/rollover_proxy.cfg"
cd "$(dirname "$0")/../.."
for v in "$@"; do IFS=: read name dir lines <<<"$v"  # What is compared, first of all.
 echo "# $name = builds/$dir ($(head -1 "$T/builds/$dir/VERSION" 2>/dev/null || cat "$T/builds/$dir/NOTE" 2>/dev/null || echo "no VERSION file")) $lines" >> "$out"
done
for i in $(seq $n); do for v in "$@"; do
 IFS=: read name dir lines <<<"$v"
 for try in 1 2 3; do
  printf 'maj_auto=off\njob_queue=on\n' > "$CFG"; echo "$lines" | tr , '\n' >> "$CFG"
  o=$(CIV_NOTE="$name: $lines" python3 testbed/civ.py bench $save $turns "$T/builds/$dir" 2>&1)
  echo "$name load=$(sysctl -n vm.loadavg|cut -d' ' -f2) $(echo "$o" | grep -E '^turn|state|result|run:|fail' | sed -E 's/^turn ([0-9]+): /\1:/' | tr '\n' ' ')" >> "$out"
  echo "$o" | grep -q "result: ok" && break
  python3 testbed/civ.py stop c > /dev/null  # A run that failed leaves its game open.
 done
done; done
echo DONE >> "$out"
