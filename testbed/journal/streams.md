# Journal: leads from streams

## Now (2026-12-26, 22:40)

- Interrupted on purpose, first pass only. Automatic subtitles of 36 videos (153 h by their length), 2026-10-30 to 12-26, mostly @TryndaCiv livestreams (the
  user wrote "TryndraCiv"), 6 from @WideWang. Searched by keyword; **only the windows below were read**. Live chat: a few files, not read. Twitch: not looked at.
- **Nothing here is reproduced or compared with BBG/BGE fixes yet.** Automatic subtitles mishear, so watch the clip before building on a quote.
- **The user decided on 2026-12-27 not to watch the clips** (too much context); the congress is reproduced with own matches instead. Earlier plan: watch leads 1 to 3 (screens of the players, BGE's message, turn, versions), then read the congress code for differences between machines.
  Then search `reload` and `crash` in the streams with many hits: Nxh6AUbRMM0 (12-12), Hbytgobejpo (11-27), zmQkxlIZjZo (12-04), BoYk2ouA00g (12-23).
  Also `ends`: streams are sometimes cut when the game crashes.

Data: `BetterGameExperience/testbed/streams/raw` (untrusted, not in git). Tool, with the commands in its head: `python3 -I testbed/tools/stream_search.py <raw> hits congress`.

## Leads, most useful first

| # | when | what is said | guess, not verified |
|---|---|---|---|
| 1 | 2026-12-05, [7:59:28](https://www.youtube.com/watch?v=UOyXK9cW-6s&t=28768s) | "this Congress ... this desync", shortly after "Everyone already got their generals". Then players cannot end or play their turn, an eliminated civ is still shown as in the game, somebody loads. Turn 87 is named a few minutes later | **closest to the user's bug** (players see different congresses). Nobody says here that the resolutions differed |
| 2 | same match, from [7:39:23](https://www.youtube.com/watch?v=UOyXK9cW-6s&t=27563s), again [7:43:38](https://www.youtube.com/watch?v=UOyXK9cW-6s&t=27818s), [7:51:52](https://www.youtube.com/watch?v=UOyXK9cW-6s&t=28312s) | "everyone is desyncing"; "I can't end my turn"; "no automatic reload before ..." | repeated desyncs in one match, before the congress quote: the congress may be a result, not the cause. BGE is in use |
| 3 | 2026-12-20, [7:16:31](https://www.youtube.com/watch?v=QF50Oq560Wk&t=26191s) | next turn by space bar at the moment the turn ended: the congress "wants to reopen ... all the time", the player cannot do anything | a loop of the congress screen, a race between ending the turn and opening it. Perhaps easy to provoke |
| 4 | 2026-12-18, [7:22:31](https://www.youtube.com/watch?v=li4Hx8XFhDU&t=26551s) and [8:22:26](https://www.youtube.com/watch?v=li4Hx8XFhDU&t=30146s); 12-17, [7:14:31](https://www.youtube.com/watch?v=drJQk3kjOCY&t=26071s) | "We all desync one turn"; after BGE's resync the turn timer is gone ("infinite turns") | the missing timer is a wish or bug for BGE, named in two matches |
| 5 | 2026-12-17, [6:34:29](https://www.youtube.com/watch?v=drJQk3kjOCY&t=23669s) | "pretty sure we don't load or we will desync again" | a desync after loading, as our camp bug |
| 6 | 2026-12-09, [2:33:17](https://www.youtube.com/watch?v=CPgMy8OZPNs&t=9197s) | crash or freeze right after swapping something | what was swapped (policy, tile?) is not clear |
| 7 | 2026-11-27, [5:51:01](https://www.youtube.com/watch?v=Hbytgobejpo&t=21061s) | one player quitting "chain crashed everyone"; BGE's reload of everyone "seems to work really well" | a crash when somebody leaves |

BBG 7.6.0 beta was reviewed on 2026-12-22 (r7AIKV8uCNs) and played from then on. Our tests use 7.5.1: check its changes before working on a lead.
