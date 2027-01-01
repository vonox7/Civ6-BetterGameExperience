//! What the visibility manager remembers of the map after a load: the rules shared by both systems.

/// No improvement, no route.
#[allow(dead_code)]
pub const NONE: i32 = -1;

/// The game writes an improvement or a route that is made into the shared layer, but not that one
/// is gone; a loaded game builds the layer from the map, where it is gone. True: write `NONE`.
#[allow(dead_code)]
pub fn disappeared(before: i32, after: i32) -> bool {
    before != NONE && after == NONE
}

/// The layer all players share in the visibility manager, next to one per player.
#[allow(dead_code)]
pub const SHARED_LAYER: i32 = 1000;

/// What a player remembers of a tile and the post-load pass overwrote with the map: (player, tile,
/// old value). The pass writes one tile after the other and reads the local player back for the
/// display, so a write stays until the pass comes to another tile.
#[allow(dead_code)]
#[derive(Default)]
pub struct Pending(Vec<(i32, u32, i32)>);

#[allow(dead_code)]
impl Pending {
    pub const fn new() -> Self {
        Pending(Vec::new())
    }

    /// Before a write to `tile` (None: the pass is over): the writes to undo now.
    pub fn to_undo(&mut self, tile: Option<u32>) -> Vec<(i32, u32, i32)> {
        if self.0.first().map(|p| p.1) == tile { Vec::new() } else { std::mem::take(&mut self.0) }
    }

    /// `player`'s memory of `tile` was `old` and the pass changed it. The shared layer follows the
    /// map: it stays.
    pub fn note(&mut self, player: i32, tile: u32, old: i32) {
        if player != SHARED_LAYER {
            self.0.push((player, tile, old));
        }
    }
}
