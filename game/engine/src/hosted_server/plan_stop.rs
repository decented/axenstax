//! Mirror seats get fresh, private offers on a successful chest open.
//! The wire never names the destination, the price or the actor in a stop.

use super::HostedServer;
use crate::item_actions::ItemNote;
use crate::plan_stop::{self, Offer, Offers, Pending};

impl HostedServer {
    pub(super) fn offer_stops(&mut self, i: usize, chest: [i32; 3]) -> Offers {
        let mut pending = [None; 2];
        if self.mirror_slot(i)
            && !self.plan_read_not_now(i)
            && let Some(key) = self.joiner_author_key(i)
        {
            let sp = &self.server.players[i];
            let jobs = plan_stop::choices(&self.server.world, chest.into(), &key);
            for (slot, job) in pending.iter_mut().zip(jobs) {
                let mut ticket = [0; 16];
                if getrandom::fill(&mut ticket).is_err() {
                    break;
                }
                let offer = Offer {
                    anchor: job.anchor.into(),
                    ticket,
                };
                *slot = Some(Pending {
                    job,
                    chest,
                    offer,
                    attach_gen: sp.attach_gen,
                    respawns: sp.respawns,
                });
            }
        }
        self.server.players[i].container_sent.plan_stops = pending;
        pending.map(|p| p.map(|p| p.offer))
    }

    pub(super) fn serve_plan_stop(&mut self, i: usize, ticket: [u8; 16]) -> Result<(), ItemNote> {
        if !self.mirror_slot(i) {
            return Err(ItemNote::NotHere);
        }
        let sp = &mut self.server.players[i];
        // A matching ticket is spent even on refusal. No old press can take
        // effect after making room, reopening or replacing a job at its site.
        let offer = sp
            .container_sent
            .plan_stops
            .iter_mut()
            .find(|entry| entry.is_some_and(|p| p.offer.ticket == ticket))
            .and_then(Option::take)
            .ok_or(ItemNote::LookAgain)?;
        let opened_kind = sp.container_sent.open_kind;
        if (offer.attach_gen, offer.respawns) != (sp.attach_gen, sp.respawns)
            || sp.open_container != Some(offer.chest)
            || self.plan_read_not_now(i)
            || opened_kind.is_none()
            || self.container_open_verdict(i, offer.chest).ok() != opened_kind
        {
            return Err(ItemNote::LookAgain);
        }
        let key = self.joiner_author_key(i).ok_or(ItemNote::SignInToBuild)?;
        // A normal container push carries the result to everyone still
        // looking in this chest, including the starter.
        plan_stop::stop(&mut self.server.world, offer.chest.into(), &key, offer.job)
    }
}
