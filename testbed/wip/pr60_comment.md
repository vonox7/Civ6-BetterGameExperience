I played this on a real Mac (M4 Pro, 3 players and 3 AIs from turn 81, BBG with BetterBalancedGame/BetterBalancedGame#690). Very nice work: everything installs, no crash, and most of it works at the first try.

| tested | result |
|---|---|
| trade, one player restarts and comes back | in sync, random numbers equal. A check without a difference takes 57 bytes instead of about 107,000, one repair 8,961 instead of 359,638 |
| a unit only on the host, then one only on a client | created and removed in place, no reload. Without this PR: 2 reloads of everyone |
| a city only on the host, then one only on a client | created and removed in place, no reload, **but see below** |
| a player with fewer POL fixes joins a Mac host | one reload, then in sync |
| host leaves with a check in the queue, hosts another match | old check dropped, no repair |

**One problem: a coastal city created in place cannot build ships.** After the repair both clients say the tile is on the coast, but `CanProduce` for `UNIT_GALLEY` is false there and true on the host. `AI::CityBuild` then differs at every check until the end of the match (about 75 KB each time):

- `m_unitEvaluations` of the new city: only `UNIT_GALLEY`, -9999 on the client, 3 to 11 on the host
- `m_districtEvaluations` of another city of the same player: one entry, 228 on the client, 193 on the host

After a full reload it is gone, so a step of the load is probably missing for the city.

**How to reproduce:** in a match with one other player, run this on the host only, in the GameCore context of FireTuner, with a free coastal tile: `Players[1]:GetCities():Create(x, y)`. End the turn, then compare on both sides in the InGame context: `city:GetBuildQueue():CanProduce(GameInfo.Units["UNIT_GALLEY"].Hash, true)`.

I don't know if Windows has this too. Not run: Intel Mac, a match of Mac and PC.

My #65 and #66 fix two of the same things (`baisse_bits`, `controles_perimes`). If this PR goes in, they are not needed.
