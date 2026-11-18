//! Tier 3 S2 step B5a — the Welcome (T §7.3, §11.3) on a REAL `HostedServer` and real
//! `RemoteClient`s over the channel transport: a Mirror member (A), a Strict member (S) and a
//! signed-in Mirror guest (G) share one dedicated server, in one place. A server admits each
//! connection with the mode it holds then (`select_inventory_mode`), so the Strict seat joins after
//! the two Mirror ones.
//!
//! What they pin: two members welcoming one guest in one tick land once; a token of another
//! generation, and a token from before a reconnect, name nobody; a replay changes nothing and is
//! answered as before (Mirror by the connection's remembered answers, Strict by the retained
//! terminal result); the Hearth window lists members alphabetically and only present guests; and
//! the owed protection correction (B4fa) never holds a Welcome.
use super::c3d_client_edit_tests::Joined;
use super::c3d_places_tests::fate;
use super::*;
use crate::action_identity::{ActionFate, ActionHeader, InventoryMode};
use crate::authorship::AuthorKey;
use crate::hearth_wire::{GuestToken, HearthOp};
use crate::item_actions::ItemNote;
use crate::joiner_actions::{Asked, Pending};
use crate::places::state::{Member, PlaceKey};
use crate::remote_client::{RemoteClient, RequestOutcome};
use crate::strict_requests::route_item;
use crate::test_integration::places_joined::{cell_beside, founded_by_the_host, rig, settle};
use crate::test_integration::push_joiner::Joiner;

/// G's signing secret (a signed-in Mirror guest) and S's verified public key (set on the server's
/// copy of the Strict seat, whose join is a guest's).
const SECRET_G: [u8; 32] = [0x39; 32];
const KEY_S: [u8; 32] = [0x3a; 32];

fn npub_of(pk: &[u8; 32]) -> AuthorKey {
    AuthorKey::Npub(crate::hosted_server::pubkey_to_npub(pk))
}

/// The key a joiner that signed its join with `secret` is verified as.
fn key_of_secret(secret: &[u8; 32]) -> AuthorKey {
    npub_of(&nostr::Keys::new(nostr::SecretKey::from_slice(secret).expect("a valid secret")).public_key().to_bytes())
}

fn member_row(name: &str) -> Member {
    Member { joined_seq: 1, joined_lived_day: 0, last_name: name.into() }
}

/// What a client heard of its item actions: `(accepted, note)`.
type Heard = Vec<(bool, u8)>;

fn drain_items(rc: &mut RemoteClient) -> Heard {
    let (items, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut rc.pending_outcomes).into_iter().partition(|o| matches!(o, RequestOutcome::Item(_)));
    rc.pending_outcomes = rest;
    items.into_iter().filter_map(|o| if let RequestOutcome::Item(out) = o { Some((out.accepted, out.note)) } else { None }).collect()
}

fn peek_items(rc: &RemoteClient) -> Heard {
    rc.pending_outcomes.iter().filter_map(|o| if let RequestOutcome::Item(out) = o { Some((out.accepted, out.note)) } else { None }).collect()
}

const REFUSED: (bool, u8) = (false, 33);
const LANDED: (bool, u8) = (true, 0);

/// One dedicated Survival server at pace Steady, a founder's (the host's seat 0) Hearth two blocks
/// from the joiners, and in its place: A (Mirror, a member), S (Strict, a member unless a test says
/// otherwise) and G (Mirror, a guest), all verified and standing together.
struct Table {
    s: Joined,
    a: Joiner,
    g: Joiner,
    cell: [i32; 3],
    place: PlaceKey,
    key_a: AuthorKey,
    seq: u32,
}

fn table(tag: &str, s_member: bool) -> Table {
    let (guard, mut hs, mut a, slot_a) = rig(tag, true);
    let c = cell_beside(&hs, slot_a, 2, 0, 0);
    let place = founded_by_the_host(&mut hs, c);
    let key_a = AuthorKey::Npub(verified_npub(hs.server.players[slot_a].verified_pubkey).expect("A is signed in"));
    let mut g = Joiner::join_signed(&mut hs, 2, SECRET_G);
    settle(&mut g, &mut hs);
    let at = hs.server.players[slot_a].player.pos;
    hs.server.players[g.slot].player.pos = at;

    // The Strict seat joins last, under the mode the server then holds.
    hs.select_inventory_mode(InventoryMode::Strict).expect("a dedicated server selects Strict");
    let rc = RemoteClient::from_transport(Box::new(hs.attach_test_remote()), crate::remote_client::build_join_request_guest("Builder", 0), None);
    let mut s = Joined {
        _g: guard,
        hs,
        rc,
        i: 0,
        inv: crate::inventory::Inventory::new(),
        armour: [None; 4],
        offhand: None,
        ui: crate::craft_ui::CraftingUi::new(),
        inbox: Default::default(),
        world: crate::world::World::new(),
        intake: Default::default(),
        reg: crate::block::BlockRegistry::new(),
        actions: Default::default(),
    };
    for _ in 0..20 {
        a.ack();
        g.ack();
        s.pump();
        a.take_in();
        g.take_in();
        if s.rc.player_index().is_some() {
            break;
        }
    }
    for _ in 0..2 {
        s.pump();
    }
    s.i = s.rc.player_index().expect("the Strict seat joined") as usize;
    assert_eq!(s.rc.inventory_mode, InventoryMode::Strict, "the seat is Strict");
    let applied = s.rc.applied_window_boundary();
    crate::window_events::apply_through(&mut s.hs.server.players[s.i], applied, 0);
    s.hs.server.players[s.i].player.pos = at;
    s.hs.server.players[s.i].verified_pubkey = Some(KEY_S);
    let cs = crate::chunk::CHUNK_SIZE as i32;
    s.hs.hold_column_for_test(s.i, (at.x.floor() as i32 / cs, at.z.floor() as i32 / cs));

    let mut t = Table { s, a, g, cell: [c.0, c.1, c.2], place, key_a: key_a.clone(), seq: 0 };
    let me_a = key_a;
    let pl = t.place_mut();
    pl.members.insert(me_a, member_row("Ann"));
    if s_member {
        pl.members.insert(npub_of(&KEY_S), member_row("Sol"));
    }
    for _ in 0..25 {
        t.tick();
    }
    t
}

impl Table {
    fn hs(&mut self) -> &mut HostedServer {
        &mut self.s.hs
    }
    fn place_mut(&mut self) -> &mut crate::places::state::Place {
        let key = self.place;
        self.s.hs.server.world.places.places.get_mut(&key).expect("the place")
    }
    fn row_g(&self) -> Option<crate::places::state::Pending> {
        self.s.hs.server.world.places.places[&self.place].pending.get(&key_of_secret(&SECRET_G)).cloned()
    }
    fn welcomed_g(&self) -> bool {
        self.row_g().is_some_and(|r| r.welcomed)
    }
    fn token_g(&self) -> GuestToken {
        GuestToken::Joiner { slot: self.g.slot as u8, generation: self.s.hs.server.players[self.g.slot].attach_gen }
    }

    /// One tick with every client taking in.
    fn tick(&mut self) {
        self.a.ack();
        self.g.ack();
        self.s.pump();
        self.a.take_in();
        self.g.take_in();
    }

    /// One tick whose outcomes are heard before the Strict seat applies them (the next
    /// [`Self::tick`] does): A's, drained, and S's, peeked.
    fn tick_hearing(&mut self) -> (Heard, Heard) {
        self.a.ack();
        self.g.ack();
        self.s.hs.tick();
        self.s.rc.poll();
        self.a.take_in();
        self.g.take_in();
        (drain_items(&mut self.a.rc), peek_items(&self.s.rc))
    }

    /// Mirror member A sends request number `seq` to welcome `token`.
    fn mirror_welcome_as(&mut self, seq: u32, token: GuestToken) {
        let pkt = protocol::ItemActionPacket {
            seq,
            action: protocol::ItemAction::Hearth { cell: self.cell, op: HearthOp::Welcome { token } },
            events_applied: u32::MAX,
            hand: crate::hands::Hand::Main,
        };
        self.a.rc.send_item_action(&pkt);
    }

    fn mirror_welcome(&mut self, token: GuestToken) -> u32 {
        self.seq += 1;
        let seq = self.seq;
        self.mirror_welcome_as(seq, token);
        seq
    }

    /// Strict member S reserves and sends a typed Welcome of `token`, as the game loop does.
    fn strict_welcome(&mut self, token: GuestToken) -> ActionHeader {
        let pending = Pending { kind: Asked::Welcome { token }, mob: None, hotbar_slot: 0, held: None, hand: crate::hands::Hand::Main };
        let packet = protocol::ItemActionPacket {
            seq: 0,
            action: protocol::ItemAction::Hearth { cell: self.cell, op: HearthOp::Welcome { token } },
            events_applied: 0,
            hand: crate::hands::Hand::Main,
        };
        let window = self.s.ui.digest(&self.s.inv, &self.s.armour, &None);
        let s = &mut self.s;
        let header = route_item(Some(&mut s.rc), &mut s.ui, &s.inv, &s.armour, &None, &mut s.actions, pending, packet)
            .expect("routed")
            .expect("a Strict seat sends the Welcome typed");
        assert_eq!(self.s.ui.digest(&self.s.inv, &self.s.armour, &None), window, "routing predicted nothing");
        header
    }
}

// ── Landing once ──────────────────────────────────────────────────────────────────────────────

/// Two members, one Mirror and one Strict, welcome the same guest in the same tick: one lands and
/// the other is refused with the one note, whichever the server reads first, and the guest's row
/// says welcomed once.
#[test]
fn a_welcome_from_a_mirror_and_a_strict_member_lands_once() {
    let mut t = table("welcome-once", true);
    assert!(!t.welcomed_g() && t.row_g().is_none(), "G has no row yet");
    let token = t.token_g();
    t.mirror_welcome(token);
    let action = t.strict_welcome(token);
    let (mirror, strict) = t.tick_hearing();
    assert_eq!((mirror.len(), strict.len()), (1, 1), "each member was answered once");
    let (mirror_landed, strict_landed) = (mirror[0] == LANDED, strict[0] == LANDED);
    assert!(mirror_landed ^ strict_landed, "exactly one landed: mirror {mirror:?}, strict {strict:?}");
    assert_eq!(if mirror_landed { strict[0] } else { mirror[0] }, REFUSED, "the other was refused with the one note");
    t.tick();
    assert_eq!(fate(&t.s, action), Some(if strict_landed { ActionFate::Accepted } else { ActionFate::Refused }), "S's receipt says the same");
    let row = t.row_g().expect("the welcome made G's row");
    assert!(row.welcomed && row.earned == 0, "welcomed once, nothing earned");
    assert!(!t.place_mut().members.contains_key(&key_of_secret(&SECRET_G)), "and nobody was admitted by it");
    t.s.assert_honest("a Welcome refused or accepted by the typed path");
    assert_eq!(t.s.sp().strict_corrections.counted(), 0, "a refused Welcome costs no correction");
}

// ── Tokens ────────────────────────────────────────────────────────────────────────────────────

/// A token naming a connection generation that is not the guest's now, a seat token for a joiner and
/// a token for a slot nobody holds are each refused, in both modes, with nothing written.
#[test]
fn a_welcome_with_a_stale_token_is_refused() {
    let mut t = table("welcome-stale", true);
    let GuestToken::Joiner { slot, generation } = t.token_g() else { unreachable!("a joiner's token") };
    let wrong = [
        GuestToken::Joiner { slot, generation: generation + 1 },
        GuestToken::Joiner { slot, generation: generation.wrapping_sub(1) },
        GuestToken::Seat { seat: slot },
        GuestToken::Joiner { slot: 200, generation },
    ];
    for token in wrong {
        t.mirror_welcome(token);
        let action = t.strict_welcome(token);
        let (mirror, strict) = t.tick_hearing();
        assert_eq!((mirror, strict), (vec![REFUSED], vec![REFUSED]), "{token:?}");
        t.tick();
        assert_eq!(fate(&t.s, action), Some(ActionFate::Refused), "{token:?}");
        assert!(t.row_g().is_none(), "{token:?}: nothing was written");
    }
    t.s.assert_honest("stale Welcomes");
    // The token the window held is still good.
    t.mirror_welcome(t.token_g());
    assert_eq!(t.tick_hearing().0, vec![LANDED]);
}

/// G leaves and comes back: the slot takes a new connection generation, so the token the window
/// held before names nobody, and the new one lands.
#[test]
fn a_welcome_token_from_before_a_reconnect_is_refused() {
    let mut t = table("welcome-reconnect", true);
    let before = t.token_g();
    let old_slot = t.g.slot;
    let _ = t.hs().release_slot(old_slot, None);
    for _ in 0..3 {
        t.tick();
    }
    t.g = Joiner::join_signed(&mut t.s.hs, 2, SECRET_G);
    settle(&mut t.g, &mut t.s.hs);
    let at = t.s.hs.server.players[t.s.i].player.pos;
    let slot = t.g.slot;
    t.s.hs.server.players[slot].player.pos = at;
    for _ in 0..25 {
        t.tick();
    }
    let after = t.token_g();
    assert_ne!(before, after, "a reconnect gave the slot a new generation");
    t.mirror_welcome(before);
    let action = t.strict_welcome(before);
    let (mirror, strict) = t.tick_hearing();
    assert_eq!((mirror, strict), (vec![REFUSED], vec![REFUSED]), "the token from before names nobody");
    t.tick();
    assert_eq!(fate(&t.s, action), Some(ActionFate::Refused));
    assert!(t.row_g().is_none());
    t.strict_welcome(after);
    let (_, strict) = t.tick_hearing();
    assert_eq!(strict, vec![LANDED], "the new token lands");
    assert!(t.welcomed_g());
}

// ── Replay ────────────────────────────────────────────────────────────────────────────────────

/// A replayed Welcome is answered as the first was and changes nothing more. Mirror keeps no row
/// per request, so the connection remembers its last answers by request number; Strict gets the
/// retained terminal result through `receive_typed_action`'s duplicate path. The guest is no longer
/// listed by then, so a fresh judging of either would refuse: the same answer proves it was not judged again.
#[test]
fn a_replayed_welcome_returns_the_same_result() {
    // Mirror: the same request number twice.
    let mut t = table("welcome-replay-mirror", true);
    let token = t.token_g();
    t.mirror_welcome_as(77, token);
    assert_eq!(t.tick_hearing().0, vec![LANDED]);
    let after_first = t.row_g().expect("G's row");
    t.mirror_welcome_as(77, token);
    assert_eq!(t.tick_hearing().0, vec![LANDED], "the replay is answered as the first was");
    assert_eq!(t.row_g().as_ref(), Some(&after_first), "and changed nothing more");
    t.mirror_welcome_as(78, token);
    assert_eq!(t.tick_hearing().0, vec![REFUSED], "a new request for the same guest is judged and refused");
    // A refusal is replayed the same too.
    let stale = GuestToken::Joiner { slot: 99, generation: 1 };
    t.mirror_welcome_as(90, stale);
    assert_eq!(t.tick_hearing().0, vec![REFUSED]);
    t.mirror_welcome_as(90, stale);
    assert_eq!(t.tick_hearing().0, vec![REFUSED]);

    // Strict: the same typed action sent again once it is terminal.
    let mut t = table("welcome-replay-strict", true);
    let token = t.token_g();
    let action = t.strict_welcome(token);
    let (_, first) = t.tick_hearing();
    assert_eq!(first, vec![LANDED]);
    assert_eq!(fate(&t.s, action), Some(ActionFate::Accepted));
    let after_first = t.row_g().expect("G's row");
    // The receipt has not been applied (the client has not polled it into its journal), so the
    // journal still retains the packet: the client sends it again, as one that never heard would.
    t.s.rc.send_reserved_action(action).expect("the journal still holds the action");
    let (_, again) = t.tick_hearing();
    assert_eq!(again, first, "no second outcome: the server did not serve it again");
    assert_eq!(fate(&t.s, action), Some(ActionFate::Accepted), "the retained result is the same Accepted row");
    assert_eq!(t.row_g().as_ref(), Some(&after_first), "and nothing changed");
    for _ in 0..3 {
        t.tick();
    }
    t.s.assert_honest("a replayed Welcome");
    assert_eq!(t.s.sp().strict_refusals.world_fact, 0, "a re-judging would have refused: it was not judged again");
}

// ── The window's guest list ───────────────────────────────────────────────────────────────────

/// The Hearth window a joiner is sent lists the roll alphabetically and only the present guests: a
/// guest out of the footprint, a dead one, a keyless joiner and a welcomed one are not listed, and a
/// guest who walks in is.
#[test]
fn the_hearth_view_lists_members_alphabetically_and_present_guests_only() {
    let mut t = table("welcome-view", true);
    let mut keyless = Joiner::join(&mut t.s.hs, 2, false);
    settle(&mut keyless, &mut t.s.hs);
    let mut far = Joiner::join_signed(&mut t.s.hs, 2, [0x3b; 32]);
    settle(&mut far, &mut t.s.hs);
    let mut dead = Joiner::join_signed(&mut t.s.hs, 2, [0x3c; 32]);
    settle(&mut dead, &mut t.s.hs);
    let mut done = Joiner::join_signed(&mut t.s.hs, 2, [0x3d; 32]);
    settle(&mut done, &mut t.s.hs);
    let at = t.s.hs.server.players[t.g.slot].player.pos;
    for (slot, shift) in [(keyless.slot, 0.0), (dead.slot, 0.0), (done.slot, 0.0), (far.slot, 600.0)] {
        t.s.hs.server.players[slot].player.pos = glam::Vec3::new(at.x + shift, at.y, at.z);
    }
    t.s.hs.server.players[dead.slot].combat.dead = true;
    let key_done = key_of_secret(&[0x3d; 32]);
    crate::places::standing::welcome_row(t.place_mut(), &key_done, "Done", 3, 1);
    // Members on the roll: out of order, mixed case, and one never seen by name.
    for (k, name) in [("npub1zed", "zed"), ("npub1bea", "Bea"), ("npub1ann", "ann"), ("npub1none", "")] {
        t.place_mut().members.insert(AuthorKey::Npub(k.into()), member_row(name));
    }
    let cell = t.cell;
    t.a.rc.open_hearth(cell);
    for _ in 0..45 {
        t.tick();
        keyless.ack();
        keyless.take_in();
    }
    let body = t.a.rc.hearth_body().expect("A's window opened").clone();
    let handle_a = t.s.hs.server.players[t.a.slot].display_name.clone();
    let handle_s = t.s.hs.server.players[t.s.i].display_name.clone();
    // The roll: the founder (the host's seat 0, never seen by name) and "npub1none" (unseen) read
    // "a traveller", the three named rows by their last names, A and S by their roster handles.
    let mut expected: Vec<String> = ["a traveller", "a traveller", "ann", "Bea", "zed"].iter().map(|n| n.to_string()).collect();
    expected.extend([handle_a, handle_s]);
    expected.sort_by(|x, y| x.to_lowercase().cmp(&y.to_lowercase()).then_with(|| x.cmp(y)));
    assert_eq!(body.member_names(), expected, "alphabetical by the name shown, never by seniority");
    let handle_g = t.s.hs.server.players[t.g.slot].display_name.clone();
    assert_eq!(body.guest_rows(), vec![(t.token_g(), handle_g.clone())], "only G is a present guest");
    assert!(body.you_are_member && body.may_welcome, "A is a member, with a guest to welcome");

    // The far guest walks in: it is listed, in the order the window sorts them.
    t.s.hs.server.players[far.slot].player.pos = at;
    for _ in 0..45 {
        t.tick();
        far.ack();
        far.take_in();
    }
    let body = t.a.rc.hearth_body().expect("the window is still open").clone();
    let handle_far = t.s.hs.server.players[far.slot].display_name.clone();
    let mut want = vec![handle_g, handle_far];
    want.sort_by(|x, y| x.to_lowercase().cmp(&y.to_lowercase()).then_with(|| x.cmp(y)));
    assert_eq!(body.guest_rows().iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(), want, "the guest who walked in is listed");
    // A welcome takes the guest off the list.
    let token = t.token_g();
    t.mirror_welcome(token);
    for _ in 0..45 {
        t.tick();
        far.ack();
        far.take_in();
    }
    let body = t.a.rc.hearth_body().expect("the window is still open").clone();
    assert!(body.guest_rows().iter().all(|(tok, _)| *tok != token), "a welcomed guest is no longer listed");
    assert_eq!(body.guest_rows().len(), 1, "the other guest still is");
}

// ── The owed-correction gate ──────────────────────────────────────────────────────────────────

/// A Strict seat that owes a protection correction (it was a guest whose retried break of a member's
/// torch was refused) and has since become a member welcomes a guest: the Welcome reads the Place
/// table and the bodies, never the client's window, so it is served at once, not held until the
/// owed correction goes, and it sends no correction of its own.
#[test]
fn a_welcome_sent_while_a_protection_correction_is_owed_is_served_at_once() {
    let mut t = table("welcome-owed", false);
    // A member's torch beside S, which S's client has too, and S's pickaxe on both copies.
    let at = t.s.hs.server.players[t.s.i].player.pos;
    let torch = [at.x.floor() as i32, at.y.floor() as i32, at.z.floor() as i32 + 2];
    let pick = crate::crafting::Tool::new(crate::crafting::ToolType::Pickaxe, crate::crafting::ToolMaterial::Stone);
    let stack = crate::item::ItemStack { item: crate::item::Item::Tool(pick), count: 1 };
    let i = t.s.i;
    t.s.hs.server.players[i].inventory.set_slot(1, Some(stack.clone()));
    t.s.inv.set_slot(1, Some(stack));
    t.s.hs.server.world.place_player_block_as(torch[0], torch[1], torch[2], crate::block::TORCH, Some(&AuthorKey::Local(0)));
    t.s.world.set_block(torch[0], torch[1], torch[2], crate::block::TORCH);
    let tick_ack = |t: &mut Table| t.tick();
    t.s.harvest(torch, 1);
    tick_ack(&mut t);
    tick_ack(&mut t);
    assert_eq!(t.s.sp().strict_corrections.protection_sent_ticks().len(), 1, "the first refusal's correction went at once");
    t.s.harvest(torch, 1);
    tick_ack(&mut t);
    assert_eq!(t.s.sp().strict_corrections.protection_sent_ticks().len(), 1, "the retry's correction is owed");
    assert_ne!(t.s.client_digest(), t.s.server_digest(), "the client predicted a wear the server did not make");

    // S is admitted at a day mark (here: its row appears) and welcomes G while the correction is owed.
    t.place_mut().members.insert(npub_of(&KEY_S), member_row("Sol"));
    let token = t.token_g();
    let action = t.strict_welcome(token);
    tick_ack(&mut t);
    assert_eq!(fate(&t.s, action), Some(ActionFate::Accepted), "served in the very next tick, not held for the owed correction");
    assert!(t.welcomed_g(), "and it landed");
    assert_eq!(t.s.sp().strict_corrections.protection_sent_ticks().len(), 1, "it sent no correction of its own");
    for _ in 0..30 {
        tick_ack(&mut t);
    }
    assert_eq!(t.s.sp().strict_corrections.counted(), 0, "nothing counted towards the rate bound");
}
