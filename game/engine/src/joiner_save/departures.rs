//! A disconnect changes who holds a remote player's record, never the
//! generation on disk. The next complete save publishes it with the world.
//! See Spec 02 §8.2.1.

use super::JoinerSave;
use crate::{handover::live::personal_adapter as personal, joiner_stage::Row, server::GameServer};
use std::{cell::RefCell, collections::BTreeMap};

type Key = [u8; 32];
// One more than the widest Keep's player count. Each record fits 64 KiB.
const LIMIT: usize = 256;
const FULL: &str = "This world needs to save the players who left. Ask the host to save, then try again.";
const CONFLICT: &str = "Conflicting player records. Stop this session and reopen the last complete save.";
const RETRY: &str =
    "A departing player's record is incomplete. Its seat is held. Check the saved player data and retry saving.";

enum Held {
    Captured(Vec<u8>),
    // A refused capture must keep its source intact. Do not reuse this
    // disconnected seat until a save or a verified return can capture it.
    Retry { slot: usize, generation: u32 },
}

#[derive(Default)]
pub(crate) struct Departures {
    // Only a complete save lets players go through a shared reference.
    rows: RefCell<BTreeMap<Key, Held>>,
    conflict: bool,
}

impl Departures {
    pub(crate) fn pending(&self) -> bool {
        self.conflict || !self.rows.borrow().is_empty()
    }

    pub(crate) fn holds_slot(&self, i: usize) -> bool {
        self.rows
            .borrow()
            .values()
            .any(|row| matches!(row, Held::Retry { slot, .. } if *slot == i))
    }

    pub(crate) fn holds_any_slot(&self) -> bool {
        self.rows.borrow().values().any(|row| matches!(row, Held::Retry { .. }))
    }

    pub(crate) fn admitted(&mut self, key: Key) {
        self.rows.get_mut().remove(&key);
    }

    pub(crate) fn waiting(&self, key: Key) -> bool {
        self.rows.borrow().contains_key(&key)
    }
}

impl GameServer {
    // Joins and releases run serially. A live signed seat itself reserves
    // space for its departure. A returning player already owns a place.
    pub(crate) fn reserve_departure(&self, key: Key) -> Result<(), &'static str> {
        if self.departures.conflict {
            return Err(CONFLICT);
        }
        let mut count = self.departures.rows.borrow().len();
        let mut returning = self.departures.waiting(key);
        for sp in self.players.iter().filter(|p| p.is_in_world()) {
            let Some(other) = sp.verified_pubkey else { continue };
            if key == other {
                if !sp.server_simulated {
                    return Err("This player is already playing locally here.");
                }
                if returning {
                    return Err(CONFLICT);
                }
                returning = true;
            }
            count += usize::from(sp.server_simulated);
        }
        if count > LIMIT || (count == LIMIT && !returning) {
            return Err(FULL);
        }
        Ok(())
    }

    pub(crate) fn retain_departure(&mut self, i: usize) -> Result<(), &'static str> {
        let sp = &self.players[i];
        let Some(key) = sp
            .verified_pubkey
            .filter(|_| sp.server_simulated && sp.is_in_world() && !sp.awaiting_reattach)
        else {
            return Ok(());
        };
        // Only an invariant failure can bypass the admission reservation.
        // Never evict another identity or silently pick one of two records.
        if self.departures.waiting(key) || self.departures.rows.borrow().len() >= LIMIT {
            self.departures.conflict = true;
            return Err(CONFLICT);
        }
        let capture = self
            .joiner_slot(i)
            .and_then(|_| self.joiner_capture(i))
            .and_then(|save| personal::encode_record(key, &save));
        let held = match capture {
            Ok(bytes) => Held::Captured(bytes),
            Err(_) => Held::Retry {
                slot: i,
                generation: sp.attach_gen,
            },
        };
        let retry = matches!(held, Held::Retry { .. });
        self.departures.rows.get_mut().insert(key, held);
        if retry { Err(RETRY) } else { Ok(()) }
    }

    fn departure(&self, key: Key, held: &Held) -> Result<JoinerSave, String> {
        if self.failed_joiner_reads.contains(&key) {
            return Err(RETRY.into());
        }
        match *held {
            Held::Captured(ref bytes) => JoinerSave::decode(bytes),
            Held::Retry { slot, generation } => {
                let sp = self.players.get(slot).ok_or(CONFLICT)?;
                if sp.connected
                    || sp.attach_gen != generation
                    || !sp.server_simulated
                    || sp.verified_pubkey != Some(key)
                {
                    return Err(CONFLICT.into());
                }
                if sp.personal_read_failed {
                    return Err(RETRY.into());
                }
                let saved = self.joiner_capture(slot).map_err(|_| RETRY)?;
                personal::encode_record(key, &saved).map_err(|_| RETRY)?;
                Ok(saved)
            }
        }
    }

    // This player already proved their history before entering the world.
    // Recheck the previous generation on *each* return and save. An I/O
    // failure here refuses this attempt without losing that earlier proof
    // or lifting the session guard on a failed initial read.
    fn check_departure(
        &self,
        dir: &std::path::Path,
        proof: Option<&personal::Proof>,
        key: Key,
        saved: &JoinerSave,
        admitting: bool,
    ) -> Result<(), String> {
        let binding = saved.personal.as_ref().map(|p| &p.binding);
        let disk = if let Some(proof) = proof.filter(|p| p.has_participant(key)) {
            proof.confirm_authority_durable(dir)?;
            let prior = personal::load_or_bootstrap_unwritten(dir, key, proof)?.ok_or(CONFLICT)?;
            if prior.personal.is_none() {
                return Err(CONFLICT.into());
            }
            Some(prior)
        } else {
            // A first departure can predate the first sidecar. During a
            // lent-world save the server's own world can be an empty shell.
            if let Some(bound) = binding
                && !matches!(bound, crate::progression::GameplayBinding::WorldLocal {
                    scope, player: crate::progression::WorldPlayer::Npub(owner)
                } if *owner == key && (self.world.quest_scope == Some(*scope)
                    || (!admitting && self.world.quest_scope.is_none())))
            {
                return Err(CONFLICT.into());
            }
            crate::bounded::read_regular_file(&self.joiner_path(key), super::MAX_JOINER_SAVE_BYTES)
                .map_err(|_| "A saved player record could not be read. Check the file and retry.")?
                .as_deref()
                .map(JoinerSave::decode)
                .transpose()?
        };
        if let Some(prior) = disk.as_ref().and_then(|s| s.personal.as_ref())
            && binding != Some(&prior.binding)
        {
            return Err(CONFLICT.into());
        }
        Ok(())
    }

    pub(super) fn returning_joiner(&self, key: Key) -> Result<JoinerSave, String> {
        let rows = self.departures.rows.borrow();
        let saved = self.departure(key, rows.get(&key).ok_or(CONFLICT)?)?;
        let dir = crate::save::world_dir(&self.world_name);
        self.check_departure(&dir, personal::proof(&dir)?.as_ref(), key, &saved, true)?;
        Ok(saved)
    }

    pub(super) fn append_departures(&self, rows: &mut Vec<Row>, check_disk: bool) -> Result<(), String> {
        let held = self.departures.rows.borrow();
        if self.departures.conflict || rows.len() + held.len() > LIMIT {
            return Err(CONFLICT.into());
        }
        if rows.is_empty() && held.is_empty() {
            return Ok(());
        }
        let mut names = std::collections::BTreeSet::new();
        for row in rows.iter() {
            if !names.insert(row.name.as_str()) {
                return Err(CONFLICT.into());
            }
        }
        if held
            .keys()
            .any(|key| names.contains(Self::joiner_file_name(key).as_str()))
        {
            return Err(CONFLICT.into());
        }
        for sp in self.players.iter().filter(|p| !p.server_simulated && p.is_in_world()) {
            if let Some(key) = &sp.verified_pubkey
                && (held.contains_key(key) || names.contains(Self::joiner_file_name(key).as_str()))
            {
                return Err(CONFLICT.into());
            }
        }
        // A dedicated server can be looking after the owner's unclaimed
        // local snapshot. Only the explicit role cut can move that record.
        if let Some(selected) = &self.selected_local_personal
            && let Some(personal) = JoinerSave::decode(&selected.0)?.personal
            && let Some(key) = personal.binding.context().participant()
            && (held.contains_key(&key) || names.contains(Self::joiner_file_name(&key).as_str()))
        {
            return Err(CONFLICT.into());
        }
        let dir = (check_disk && !held.is_empty()).then(|| crate::save::world_dir(&self.world_name));
        let proof = dir.as_deref().map(personal::proof).transpose()?.flatten();
        for (&key, row) in held.iter() {
            let saved = self.departure(key, row)?;
            let bytes = if let Some(dir) = &dir {
                self.check_departure(dir, proof.as_ref(), key, &saved, false)?;
                personal::checked_record(dir, key, &saved)?
            } else {
                personal::encode_record(key, &saved)?
            };
            rows.push(Row {
                name: Self::joiner_file_name(&key),
                bytes,
            });
        }
        Ok(())
    }

    /// `rows` are on the disk, saved while play went on. Let go of each departed
    /// player whose record is still the one saved. A player who left after the
    /// rows were taken, or came back and left again, waits for the next save.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn departures_saved(&self, rows: &[Row]) {
        let is_saved = |key: Key, held: &Held| {
            let name = Self::joiner_file_name(&key);
            let Some(row) = rows.iter().find(|row| row.name == name) else { return false };
            // As `append_departures` made the row. One that cannot be made now is kept.
            self.departure(key, held)
                .and_then(|saved| personal::encode_record(key, &saved))
                .is_ok_and(|bytes| bytes == row.bytes)
        };
        self.departures.rows.borrow_mut().retain(|&key, held| !is_saved(key, held));
    }

    /// Every row was taken and published within one call, so nobody can have left
    /// in between.
    pub(crate) fn joiners_published(&self) {
        self.departures.rows.borrow_mut().clear();
        for sp in &self.players {
            sp.lock_unsaved.set(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::WorldsRootGuard;
    use crate::server::ServerPlayer;

    fn seat(key: Key) -> ServerPlayer {
        let mut sp = ServerPlayer::new(glam::Vec3::ZERO);
        sp.server_simulated = true;
        sp.verified_pubkey = Some(key);
        sp.enter_world();
        sp
    }

    #[test]
    fn reservations_bound_reused_seats_until_publication_releases_capacity() {
        let _root = WorldsRootGuard::new("departure-limit");
        let mut server = GameServer::new(1, "w".into(), 42);
        for n in 0..LIMIT {
            let key = [u8::try_from(n).unwrap(); 32];
            server.reserve_departure(key).unwrap();
            server.players[0] = seat(key);
            server.retain_departure(0).unwrap();
            server.players[0].connected = false;
        }
        let new = std::array::from_fn(|i| i as u8);
        assert_eq!(server.reserve_departure(new), Err(FULL));
        assert!(server.reserve_departure([1; 32]).is_ok(), "returns keep their place");
        assert_eq!(server.joiner_rows_in_memory().unwrap().len(), LIMIT);
        server.try_save().unwrap();
        assert!(!server.departures.pending());
        assert!(server.reserve_departure(new).is_ok());
        let folder = crate::save::world_dir("w");
        assert_eq!(
            crate::handover::live::eligibility::saved_record_keys(&folder)
                .unwrap()
                .len(),
            LIMIT
        );
    }

    #[test]
    fn a_duplicate_live_departed_or_local_identity_cannot_commit() {
        let _root = WorldsRootGuard::new("departure-duplicate");
        let mut server = GameServer::new(2, "w".into(), 42);
        let key = [17; 32];
        server.players[0] = seat(key);
        server.players[1] = seat(key);
        assert!(server.try_save().is_err());
        assert!(server.joiner_rows_in_memory().is_err());
        server.retain_departure(0).unwrap();
        server.players[0].connected = false;
        assert!(server.try_save().is_err());
        server.players[1].server_simulated = false;
        assert!(server.reserve_departure(key).is_err());
        assert!(server.try_save().is_err());
        assert!(!crate::save::world_dir("w").join("world.dat").exists());
        assert!(server.departures.pending());
    }

    /// Play goes on while a save writes. Clearing everyone held once it finished
    /// left a player who had since gone out of the next save.
    #[test]
    fn only_the_departures_a_save_took_are_let_go_when_it_finishes() {
        let _root = WorldsRootGuard::new("departure-taken");
        let mut server = GameServer::new(3, "w".into(), 42);
        let [early, late, again]: [Key; 3] = [[1; 32], [2; 32], [3; 32]];
        for (i, key) in [early, late, again].into_iter().enumerate() {
            server.players[i] = seat(key);
        }
        let leave = |server: &mut GameServer, i: usize| {
            server.retain_departure(i).unwrap();
            server.players[i].connected = false;
        };
        leave(&mut server, 0);
        leave(&mut server, 2);
        let rows = server.joiner_rows().unwrap();
        assert_eq!(rows.len(), 3, "two held and one still playing");

        // While those are written, one player mines a stone and goes, and another
        // comes back, mines one and goes again.
        let stone = || Some(crate::item::ItemStack::new_block(crate::block::STONE, 1));
        server.players[1].inventory.set_slot(0, stone());
        leave(&mut server, 1);
        server.departures.admitted(again);
        server.players[2] = seat(again);
        server.players[2].inventory.set_slot(0, stone());
        leave(&mut server, 2);

        server.departures_saved(&rows);
        assert!(!server.departures.waiting(early), "saved as it was held");
        for key in [late, again] {
            assert!(server.departures.waiting(key), "changed since the rows were taken");
        }
        let next = server.joiner_rows().unwrap();
        assert_eq!(next.len(), 2, "both are in the next save");
        server.departures_saved(&next);
        assert!(!server.departures.pending());
    }
}
