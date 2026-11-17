//! Tier 3 S1 — freedom from hunger on the client (spec §6.1): the one question a seat's eat and
//! metabolism ask, and the HUD leaf asks, answered from the Place table the seat plays in.
//!
//! A local seat (standalone, a lending host's, `--solo-hosted`, split-screen included) asks the
//! world's own Place table through `places::boons_at`, the authority's function. A joined seat asks
//! the Places it was told of (`places_client::boons_at`): a prediction (the leaf), which the server
//! corrects, since a joiner's meals and metabolism are the server's (`GameServer::body_fed`).

use crate::places::boons::Boons;
use crate::GameState;

impl GameState {
    /// Block column of seat `pidx`'s feet.
    pub(crate) fn seat_column(&self, pidx: usize) -> (i32, i32) {
        let p = self.players[pidx].player.pos;
        (p.x.floor() as i32, p.z.floor() as i32)
    }

    /// What seat `pidx`'s column is granted. A local seat (standalone, a lending host's,
    /// `--solo-hosted`, split-screen included) asks the world's own Place table; a joined seat asks
    /// the Places it was told of, a prediction the server corrects. Guests are fed like anyone
    /// (§6.5): nothing here asks who the body is.
    pub(crate) fn seat_boons(&self, pidx: usize) -> Boons {
        let (x, z) = self.seat_column(pidx);
        match self.remote_client.as_ref() {
            Some(rc) => crate::places_client::boons_at(rc.remote_places(), self.world.pace, self.is_creative, x, z),
            None => crate::places::boons::boons_at(&self.world.places, self.world.pace, x, z),
        }
    }

    /// Is seat `pidx` fed (T §6.1)? False outside every Place, in a quiet one, in Creative and in
    /// a world with no turn.
    pub(crate) fn seat_fed(&self, pidx: usize) -> bool {
        self.seat_boons(pidx).fed
    }
}
