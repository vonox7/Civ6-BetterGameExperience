# finish.sh <number...> : matches of the finish line, one after the other, in this order
S=/private/tmp/claude-501/s/887550249401/scratchpad
L=$(sed -n "/^done <<.L.$/,/^L$/p" "$0" | grep "^f")
for i in "$@"; do read -r n seats until rest <<< "$(grep "^f$i " <<< "$L")"
 echo "$(date +%H:%M) start $n $seats $until $rest" >> $S/finish.txt
 bash $S/cross.sh $n $seats $until build=fl1 twice=1 seconds=4500 $rest < /dev/null > $S/$n.sum 2>&1
 echo "$(date +%H:%M) $n: $(grep -E '^result|random numbers|^checks|^failed|STUCK|DESYNC' $S/$n.sum | cut -c1-140 | tr '\n' ';')" >> $S/finish.txt
done <<'L'
f1 a,b 111 save=aipang_t60 do=rejoin@70+trade@80+reboot@90
f2 w,a 111 save=aicont_t60 do=rejoin@75+trade@85+rejoin@100
f3 a,w 131 save=aiseas_t80 do=rejoin@95+conquer@100+trade@110
f4 w,a,b 151 save=aiseas_t100 do=rejoin@103+trade@110+rejoin@130
f5 a,b 55 noai=1 map=MAPSIZE_TINY mapseed=501 do=rejoin@20+trade@30+reboot@40
f6 w,a 55 map=MAPSIZE_TINY mapseed=502 do=rejoin@25+trade@35
f7 a,w,b 55 map=MAPSIZE_SMALL mapseed=503 do=rejoin@30+trade@40
f8 a,b 131 save=aihigh_t80 do=rejoin@90+conquer@95+raze@100+reboot@115
f9 a,w 111 save=aiprim_t60 do=rejoin@70+trade@80+conquer@90
f10 w,a,b 111 save=aihigh_t60 do=trade@65+rejoin@80+conquer@90
f11 a,b,d 151 save=aiprim_t100 do=rejoin@110+trade@115+reboot@125
f12 w,b 171 save=aipang_t120 do=rejoin@130+conquer@140+trade@150
f13 a,w 55 noai=1 map=MAPSIZE_TINY mapseed=504 do=rejoin@15+trade@25+rejoin@45
f14 w,a 131 save=aipang_t80 do=conquer@85+raze@90+rejoin@100
f15 a,b 151 save=aicont_t100 do=rejoin@105+conquer@110+rejoin@130
f16 a,w,b 151 save=aihigh_t100 do=rejoin@110+trade@120
f17 a,b,d 55 map=MAPSIZE_SMALL mapseed=505 do=rejoin@20+rejoin@40
f18 w,a 131 save=aiprim_t80 do=rejoin@85+conquer@95+trade@105
f19 a,w 151 save=ai10_t100 do=rejoin@110+trade@125
f20 a,b 201 save=ai10_t150 do=rejoin@160+conquer@170
L
echo "$(date +%H:%M) ALL DONE" >> $S/finish.txt
