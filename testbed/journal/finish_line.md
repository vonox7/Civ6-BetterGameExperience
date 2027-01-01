# Finish line: 20 long matches and the turn time

Rules: README, goal 8. One row per match of 50 turns or more with the build `finish-line`.

## Turn time, all fixes against BGE main

**Passed on the Mac: not slower.** Match of two Macs on one machine, AIs in the other seats, builds `main18` (BGE `main`, 0.18.0) and `fl1` (`finish-line`, 5095cfa) in turn, 3 matches each, 9 turns a match, 1 January, 19:30 to 20:18.
From "End of Game Turn" to "Player 0 set TurnActive 1" in the host's network log (whole seconds, so differences below about 0.3 s mean nothing).

| save | BGE `main` | all fixes | turns |
|---|---|---|---|
| `aipang`, turn 100, 6 majors | 2.2 s | 2.0 s | 28 and 27 |
| `ai10`, turn 180, 10 majors | 5.3 s | 4.9 s | 27 and 27 |

Not measured: Windows, more than two people, turns right after a return.

## Matches

| no. | run | host, others | start | turns | returns | result |
|---|---|---|---|---|---|---|

Order and options (`congress.py <until> twice=1 go=1 ...`, `CIV_SEATS` = seats, host first, w = the PC):

```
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
```
