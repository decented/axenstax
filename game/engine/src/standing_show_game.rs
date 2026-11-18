//! Living World Tier 3 S2, step B5b: the client's half of how standing shows (spec §7.4). The rules
//! are pure and tested in `standing_show`; this file feeds them from the client's own copy of the
//! world and draws what they decide. Presentation only: it changes nothing in the simulation,
//! saves nothing and sends nothing, so every path (standalone, a lending host, `--solo-hosted`, a
//! joiner) runs it from what its own client already holds.
//!
//! * The greeting reads the villagers of `crew_mood::crew_villagers` (the real ones, or a joiner's
//!   mirrored ones), the seats' bodies, the Place whose footprint holds the villager (the authority's
//!   table for a local seat, the `PlaceState` views for a joined one) and the member bit that
//!   Place gives the seat. The line is drawn over the villager's head in each seat's own viewport.
//! * The player's own sign looks at the same two sources about twice a second
//!   (`standing_show::SignMemory`): one toast and a one-off flame at the Hearth.

use glam::Vec3;
use web_time::{Duration, Instant};

use crate::authorship::AuthorKey;
use crate::screen::ViewportRect;
use crate::standing_show::{
    find_hearth, greetings, joined_member_of, joined_place_of, local_member_of, local_place_of, project_to_viewport, table_rows, GreetSeat,
    Greeted, Lightings, SignMemory, GREET_EVERY_TICKS, GREET_SECS, MAX_ACTIVE, SIGN_EVERY_TICKS, SIGN_LINE, SIGN_TOAST_SECS,
};
use crate::GameState;

/// A greeting over a villager's head until `until`.
#[derive(Clone, Debug)]
struct ActiveLine {
    villager: u64,
    at: Vec3,
    line: String,
    until: Instant,
}

/// A line over a villager is drawn for a seat only when the villager is this near its eye (blocks):
/// in split-screen a seat far from the villager has no use for the line.
const DRAW_RADIUS: f32 = 24.0;
/// How high over the villager's feet the line sits (blocks).
const HEAD_HEIGHT: f32 = 2.3;

/// Everything about how standing shows that the client holds. Runtime only, never saved.
#[derive(Default)]
pub(crate) struct Show {
    /// Each local seat's memory of the Places, for the player's own sign (a joined seat's lives in
    /// its `RemoteClient`, which is new for every connection).
    sign: Vec<SignMemory>,
    greeted: Greeted,
    active: Vec<ActiveLine>,
    lightings: Lightings,
}

impl Show {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

/// The name seat `seat` of `seats` is shown by: a joined seat's own signed handle (`joined` is
/// `Some`, possibly empty: a joiner with no handle stays "friend"), else a local seat's roster name
/// when the game has a server that holds one, else (split-screen) its seat label so two seats are not
/// both "friend". Empty when none is known. A free function so the glue is tested without a window.
pub(crate) fn seat_shown_name_for(joined: Option<String>, hosted: Option<&crate::hosted_server::HostedServer>, seat: usize, seats: usize) -> String {
    if let Some(handle) = joined {
        return handle;
    }
    let Ok(n) = u8::try_from(seat) else { return String::new() };
    let roster = hosted.and_then(|hs| hs.roster_name(&AuthorKey::Local(n)));
    crate::places::standing::local_seat_name(roster, n, seats)
}

impl GameState {
    /// The passes of how standing shows, from the main tick.
    pub(crate) fn tick_standing_show(&mut self) {
        if self.players.is_empty() {
            return;
        }
        if self.tick_counter.is_multiple_of(SIGN_EVERY_TICKS) {
            self.look_for_standing_signs();
        }
        if self.tick_counter.is_multiple_of(GREET_EVERY_TICKS) {
            self.greet_from_villagers();
        }
        self.burn_lit_hearths();
    }

    /// The name seat `pidx` is shown by ([`seat_shown_name_for`]).
    fn seat_shown_name(&self, pidx: usize) -> String {
        let joined = self.remote_client.as_ref().map(|rc| rc.own_handle().unwrap_or_default().to_string());
        seat_shown_name_for(joined, self.hosted_server.as_ref(), pidx, self.players.len())
    }

    // ── The player's own sign ─────────────────────────────────────────────────────────────

    /// Look at the Places for a seat that has just become of one. A local seat reads the
    /// authority's table (an admission lands at the day mark); a joined seat reads `you_are_member`
    /// of the views it has been sent.
    fn look_for_standing_signs(&mut self) {
        let mut lit: Vec<Option<[i32; 3]>> = Vec::new();
        if let Some(rc) = self.remote_client.as_mut() {
            let world = &self.world;
            for (key, hearth_y) in rc.standing_sign_looks() {
                lit.push(find_hearth(key, hearth_y, |x, y, z| world.get_block(x, y, z) == crate::block::HEARTH));
            }
        } else {
            let seats = self.players.len();
            self.standing_show.sign.resize_with(seats, SignMemory::default);
            for seat in 0..seats {
                let Ok(n) = u8::try_from(seat) else { break };
                let me = AuthorKey::Local(n);
                for key in self.standing_show.sign[seat].observe(table_rows(&self.world.places, &me)) {
                    lit.push(self.world.places.places.get(&key).and_then(|p| p.hearth).map(|(x, y, z)| [x, y, z]));
                }
            }
        }
        for cell in lit {
            self.show_own_sign(cell);
        }
    }

    /// One toast, and the Hearth lights. It is no block or texture change: one world mesh serves
    /// every split-screen seat, so a lasting per-viewer look is impossible (and the toast is the one
    /// shared field every toast uses).
    fn show_own_sign(&mut self, hearth: Option<[i32; 3]>) {
        self.toast = Some((SIGN_LINE.to_string(), Instant::now() + Duration::from_secs(SIGN_TOAST_SECS)));
        if let Some(cell) = hearth
            && self.particles.is_enabled()
        {
            self.standing_show.lightings.light(cell);
        }
    }

    /// Put out this tick's flames from every Hearth that is burning.
    fn burn_lit_hearths(&mut self) {
        if self.standing_show.lightings.is_empty() {
            return;
        }
        for cell in self.standing_show.lightings.step() {
            let top = Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 1.0, cell[2] as f32 + 0.5);
            let seed = self.tick_counter ^ ((cell[0] as u64) << 32) ^ ((cell[2] as u64) << 8) ^ cell[1] as u64;
            self.particles.flame(top, 3, seed);
            self.particles.burst_embers(top, 1, seed ^ 0xE0);
        }
    }

    // ── Villagers greet ───────────────────────────────────────────────────────────────────

    /// One greeting pass: villagers near a living local seat say their line, once a day each.
    fn greet_from_villagers(&mut self) {
        let now = Instant::now();
        self.standing_show.active.retain(|l| now < l.until);
        let villagers = crate::crew_mood::crew_villagers(self.joined(), &self.ecs, self.remote_mobs.ecs());
        if villagers.is_empty() {
            return;
        }
        let alive: Vec<usize> = (0..self.players.len()).filter(|&i| !self.players[i].is_dead()).collect();
        let seats: Vec<GreetSeat> =
            alive.iter().map(|&i| GreetSeat { pos: self.players[i].player.pos, name: self.seat_shown_name(i) }).collect();
        if seats.is_empty() {
            return;
        }
        let (pace, creative) = (self.world.pace, self.is_creative);
        let day = crate::shelf::day_of_tick(self.tick_counter);
        let said = match self.remote_client.as_ref() {
            Some(rc) => {
                let places = rc.remote_places();
                greetings(
                    &seats,
                    &villagers,
                    |at| joined_place_of(places, pace, creative, at),
                    |_, place| joined_member_of(places, place),
                    &mut self.standing_show.greeted,
                    day,
                )
            }
            None => {
                let places = &self.world.places;
                greetings(
                    &seats,
                    &villagers,
                    |at| local_place_of(places, pace, at),
                    |i, place| u8::try_from(alive[i]).is_ok_and(|n| local_member_of(places, &AuthorKey::Local(n), place)),
                    &mut self.standing_show.greeted,
                    day,
                )
            }
        };
        let until = now + Duration::from_secs(GREET_SECS);
        for g in said {
            if self.standing_show.active.len() >= MAX_ACTIVE {
                self.standing_show.active.remove(0);
            }
            self.standing_show.active.push(ActiveLine { villager: g.villager, at: g.at, line: g.line, until });
        }
    }

    /// Where the villager `key` stands now, in this client's own copy of the world (the mirror for
    /// a joiner), or `fallback` when it has gone.
    fn villager_now(&self, key: u64, fallback: Vec3) -> Vec3 {
        let ecs = if self.joined() { self.remote_mobs.ecs() } else { &self.ecs };
        hecs::Entity::from_bits(key)
            .and_then(|e| ecs.get::<&crate::entity::Position>(e).ok().map(|p| p.0))
            .unwrap_or(fallback)
    }

    /// Draw the greetings that are showing, over the villagers' heads, in seat `pidx`'s viewport.
    /// Small and plain, in the colours of Satoshi's speech card; never interactive. Nothing floats
    /// over a player: only villagers carry a line.
    pub(crate) fn draw_villager_greetings(&mut self, pidx: usize, viewport: &ViewportRect) {
        let now = Instant::now();
        self.standing_show.active.retain(|l| now < l.until);
        if self.standing_show.active.is_empty() || self.players[pidx].is_dead() {
            return;
        }
        let ctx = &self.renderer.egui.ctx;
        let ppp = ctx.pixels_per_point().max(1.0);
        let (x, y) = (viewport.x as f32 / ppp, viewport.y as f32 / ppp);
        let (w, h) = (viewport.width as f32 / ppp, viewport.height as f32 / ppp);
        let view_proj = self.players[pidx].camera.view_projection_matrix();
        let eye = self.players[pidx].player.eye_pos();
        for l in &self.standing_show.active {
            let at = self.villager_now(l.villager, l.at);
            if at.distance(eye) > DRAW_RADIUS {
                continue;
            }
            let Some((sx, sy)) = project_to_viewport(view_proj, at + Vec3::new(0.0, HEAD_HEIGHT, 0.0), x, y, w, h) else {
                continue;
            };
            egui::Area::new(egui::Id::new(("villager_greeting", pidx, l.villager)))
                .fixed_pos(egui::pos2(sx, sy))
                .pivot(egui::Align2::CENTER_BOTTOM)
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgba_premultiplied(24, 20, 36, 225))
                        .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 210, 130)))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(egui::RichText::new(l.line.as_str()).size(13.0).color(egui::Color32::from_rgb(235, 235, 245))).wrap_mode(egui::TextWrapMode::Extend));
                        });
                });
        }
    }
}
