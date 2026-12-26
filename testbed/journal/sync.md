# Journal: desyncs and stuck turns

## Now (2026-12-26, 17:20)

- The desync of real matches at turns 60 to 65 is reproduced: after a resume with only b restarted, barbarian camps
  and units stand on different tiles from turn 4 (runs 1226-165102, 171016, 171123).
- A fix is written on this branch (`proxy/src/alea_terrain_mac.rs`: `TerrainBuilder`'s random generator starts afresh with
  every game). Not verified yet at the time of this entry.
