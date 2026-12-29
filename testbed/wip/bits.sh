# From the root of the worktree, with S=<folder for the logs>: bits.sh "main-cfcf793 bits-fix" 89. b comes back with the build bits-none (MAC_SANS_ESSAI = 0).
T="$HOME/Library/Application Support/BetterGameExperience/testbed"
for b in $1; do
timeout 480 python3 -u testbed/tools/congress.py $2 save=cong3_t81 seats=3 seed=33 go=1 blind=1 build=$b then=bits-none cfg=sync_notes=debug do=reboot@82 > $S/bits-$b.log 2>&1
echo "=== $b"; grep -hE "^result|random numbers|DESYNC|loaded again|STUCK" $S/bits-$b.log | cut -c1-200
for g in a b d; do echo "- $g"; grep -hE "POL bits (left|verdict lowered|lowered)|bits des correctifs|load: POL bits|reload: turn|[1-9][0-9]* archives repaired" "$T/$g/bge/RolloverProxy.log" | sed -E 's/7656119[0-9]+/ID/g' | cut -c1-230 | tail -14; done
python3 testbed/wip/diffs.py $(grep -h "^run:" $S/bits-$b.log | sed 's|.*/||') | cut -c1-300
done
