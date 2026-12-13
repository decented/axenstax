//! Tier 3 S1 step 4b — interrupted saves (T §11.2): a save cut after any number of chunk writes and
//! before `world.dat`, at each of the three sites that write chunks and then commit
//! (`save::write_world_folder_encoded`, `save::autosave_world_with`, `GameServer::commit_world_files`),
//! through the test-only `save::LEGACY_CUT_AFTER_CHUNKS`. What each leaves: a Place's Hearth cell
//! that holds no Hearth (the Place is Removed on the record's lived day, a village loses its
//! hearth), a Hearth no standing Place names (an ordinary block), and a keg-lighter row with no
//! burning keg (dropped).

use glam::Vec3;

use super::places::{break_hearth, lived_days, place_hearth, FOUNDER};
use crate::authorship::AuthorKey;
use crate::block;
use crate::places::hearth::Placement;
use crate::places::state::{Member, PlaceKey, PlaceKind};
use crate::places_edit::{self, HearthEdit};
use crate::player_slot::PlayerSlot;
use crate::save::{self, WorldsRootGuard, LEGACY_CUT_AFTER_CHUNKS};
use crate::server::GameServer;
use crate::world::World;

pub(super) const CELL: (i32, i32, i32) = (400, 64, 400);
const KEY: PlaceKey = PlaceKey::new(25, 25);

#[derive(Clone, Copy, Debug)]
pub(super) enum Site {
    /// `save_world`, so `write_world_folder_encoded`.
    Folder,
    /// `autosave_world`, so `autosave_world_with`.
    Autosave,
    /// `GameServer::try_save`, so `commit_world_files`.
    Server,
}

pub(super) const SITES: [Site; 3] = [Site::Folder, Site::Autosave, Site::Server];

/// A world that saves at one of the sites, at pace Steady.
pub(super) struct Rig {
    site: Site,
    name: String,
    world: World,
    slot: PlayerSlot,
    server: Option<GameServer>,
}

impl Rig {
    pub(super) fn new(site: Site, tag: &str) -> Self {
        let name = format!("places-cut-{tag}-{site:?}").to_lowercase();
        let (world, server) = match site {
            Site::Server => (World::new(), Some(GameServer::new(0, name.clone(), 42))),
            _ => (World::new(), None),
        };
        let mut rig = Self { site, name, world, slot: PlayerSlot::new(0, Vec3::new(0.0, 70.0, 0.0), 1.0), server };
        rig.world().pace = 2;
        // One stone beside the Hearth's cell keeps its chunk from being all air once the Hearth is gone.
        rig.world().set_block(CELL.0 + 1, CELL.1, CELL.2, block::STONE);
        rig
    }

    pub(super) fn world(&mut self) -> &mut World {
        match &mut self.server {
            Some(s) => &mut s.world,
            None => &mut self.world,
        }
    }

    pub(super) fn save(&mut self) -> Result<(), String> {
        match self.site {
            Site::Folder => save::save_world(&self.name, &self.world, std::slice::from_ref(&self.slot), 42, &[], &[], None, None),
            Site::Autosave => save::autosave_world(&self.name, &self.world, std::slice::from_ref(&self.slot), 42, &[], &[], None, None),
            Site::Server => self.server.as_mut().expect("a server").try_save(),
        }
    }

    /// A save the process was killed in, after `after` chunk files and before `world.dat`.
    pub(super) fn save_cut_after(&mut self, after: usize) {
        LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(Some(after)));
        let result = self.save();
        LEGACY_CUT_AFTER_CHUNKS.with(|c| c.set(None));
        assert!(result.is_err(), "{:?}: the save was cut short, not made", self.site);
    }

    /// The chunk files the last whole save left, with their bytes: what a test sets back over a later
    /// save's (a chunk file that did not make it, so the record commits beside an older chunk).
    pub(super) fn chunk_files(&self) -> Vec<(std::path::PathBuf, Vec<u8>)> {
        let mut dir = save::world_dir(&self.name);
        if matches!(self.site, Site::Autosave) {
            dir.push("autosave");
        }
        dir.push("chunks");
        let files = std::fs::read_dir(&dir).expect("a chunks directory").filter_map(Result::ok).map(|e| e.path());
        files
            .filter(|p| p.extension().is_some_and(|x| x == "chunk"))
            .map(|p| {
                let bytes = std::fs::read(&p).expect("a chunk file");
                (p, bytes)
            })
            .collect()
    }

    /// Write `files` (from [`Self::chunk_files`]) back, over what a later save wrote.
    pub(super) fn put_back_chunk_files(&self, files: &[(std::path::PathBuf, Vec<u8>)]) {
        for (path, bytes) in files {
            std::fs::write(path, bytes).expect("a chunk file written back");
        }
    }

    /// What a fresh start loads from disk (its pace is the world meta's, which these saves
    /// do not write: set as a menu-made world carries it).
    pub(super) fn load(&self) -> World {
        let mut w = self.load_record();
        w.pace = 2;
        w
    }

    fn load_record(&self) -> World {
        match self.site {
            Site::Server => {
                let mut back = GameServer::new(0, self.name.clone(), 42);
                back.initial_load().expect("the world loads");
                std::mem::replace(&mut back.world, World::new())
            }
            Site::Folder => {
                let mut w = World::new();
                save::load_world(&self.name, &mut w).expect("the world loads");
                w
            }
            Site::Autosave => {
                let mut w = World::new();
                save::load_autosave(&self.name, &mut w).expect("the autosave loads");
                w
            }
        }
    }
}

/// A founded Place with a member and a risen rung, saved whole, then its Hearth broken: the
/// state the next (cut short) save would have written.
fn founded_and_saved(site: Site, tag: &str) -> Rig {
    let mut rig = Rig::new(site, tag);
    lived_days(rig.world(), 5);
    place_hearth(rig.world(), CELL, &FOUNDER).expect("the founder's Hearth");
    let p = rig.world().places.places.get_mut(&KEY).expect("a Place");
    p.members.insert(
        AuthorKey::Npub("npub1friend".into()),
        Member { joined_seq: 1, joined_lived_day: 5, last_name: "Friend".into() },
    );
    p.rungs[0].progress = 600_000_000;
    rig.save().expect("the first save is whole");
    rig
}

#[test]
fn an_interrupted_save_after_breaking_a_hearth_loads_its_place_removed() {
    let _root = WorldsRootGuard::new("places-cut-break");
    for site in SITES {
        let mut rig = founded_and_saved(site, "break");
        let saved_day = rig.world().use_record.lived_day();
        let before = rig.world().places.places[&KEY].clone();
        break_hearth(rig.world(), CELL, Some(&FOUNDER), false).expect("the founder breaks it");
        assert!(rig.world().places.places[&KEY].removed());

        // Killed before the first chunk file: the old chunks and the old record agree.
        rig.save_cut_after(0);
        let w = rig.load();
        assert_eq!(w.get_block(CELL.0, CELL.1, CELL.2), block::HEARTH, "{site:?}: the old chunk");
        assert_eq!(w.places.places[&KEY], before, "{site:?}: the old record, the Place standing as it was");

        // Killed after the chunk files, before world.dat: the new chunk (no Hearth) under the old record.
        rig.save_cut_after(1);
        let w = rig.load();
        assert_eq!(w.get_block(CELL.0, CELL.1, CELL.2), block::AIR, "{site:?}: the new chunk came back");
        let p = &w.places.places[&KEY];
        assert!(p.removed(), "{site:?}: the Place whose Hearth is gone is Removed");
        assert_eq!((p.hearth, p.removed_lived_day), (None, saved_day), "{site:?}: on the record's lived day");
        assert_eq!((p.incarnation, p.members.len(), p.rungs[0].progress), (before.incarnation, 2, 600_000_000), "{site:?}: kept as it was");

        // Restorable for three lived days, as any removed Place.
        let mut within = rig.load();
        lived_days(&mut within, 2);
        assert_eq!(
            place_hearth(&mut within, CELL, &FOUNDER),
            Ok(HearthEdit::Place(Placement::Restore(KEY))),
            "{site:?}: two lived days on, the same column restores it"
        );
        let p = &within.places.places[&KEY];
        assert_eq!((p.kind, p.incarnation, p.members.len()), (PlaceKind::Hearth, before.incarnation, 2));
        let mut late = rig.load();
        lived_days(&mut late, 3);
        late.places.expire_removed(late.use_record.lived_day());
        assert!(!late.places.places.contains_key(&KEY), "{site:?}: forgotten after three lived days");
        assert_eq!(place_hearth(&mut late, CELL, &FOUNDER), Ok(HearthEdit::Place(Placement::Found(KEY))));
        assert_ne!(late.places.places[&KEY].incarnation, before.incarnation, "{site:?}: a new place");
    }
}

/// The old record names a Hearth whose column has lost its last block. Check both
/// ways that can be recorded before world.dat commits, including a legacy
/// autosave with no chunk file (review of step 4b, finding 1).
#[test]
fn a_hearth_column_with_no_surviving_blocks_is_missing_at_restore() {
    let _root = WorldsRootGuard::new("places-cut-empty-column");
    for site in SITES {
        let mut rig = founded_and_saved(site, "empty");
        let saved_day = rig.world().use_record.lived_day();
        let before = rig.world().places.places[&KEY].clone();
        // Nothing left in the column: the stone beside the Hearth, then the Hearth itself.
        rig.world().set_block(CELL.0 + 1, CELL.1, CELL.2, block::AIR);
        break_hearth(rig.world(), CELL, Some(&FOUNDER), false).expect("the founder breaks it");
        rig.save_cut_after(0);

        if matches!(site, Site::Autosave) {
            // The autosave writes an all-air section so the next manual save
            // knows what to delete. Cutting before that write keeps the Hearth.
            let old = rig.load();
            assert_eq!(old.get_block(CELL.0, CELL.1, CELL.2), block::HEARTH);
            assert_eq!(old.places.places[&KEY], before);
            rig.save_cut_after(1);
            let empty = rig.load();
            assert_eq!(empty.get_block(CELL.0, CELL.1, CELL.2), block::AIR);
            let p = &empty.places.places[&KEY];
            assert!(p.removed());
            assert_eq!((p.hearth, p.removed_lived_day), (None, saved_day));
            assert_eq!((p.incarnation, p.members.len()), (before.incarnation, 2));

            // Reproduce the pre-journal layout in which all three sites
            // deleted the last section before writing the new world.dat.
            let files = rig.chunk_files();
            assert_eq!(files.len(), 1);
            std::fs::remove_file(&files[0].0).expect("legacy autosave deleted the last section");
        }
        assert!(rig.chunk_files().is_empty(), "{site:?}: no surviving chunk file");
        let w = rig.load();
        let (cx, cz) = (CELL.0.div_euclid(16), CELL.2.div_euclid(16));
        assert!(!w.column_holds_blocks(cx, cz), "{site:?}: the column's chunk file went with the save");
        assert_eq!(w.get_block(CELL.0, CELL.1, CELL.2), block::AIR);
        let p = &w.places.places[&KEY];
        assert!(p.removed(), "{site:?}: a Hearth whose column has no chunk file is missing, not unknown");
        assert_eq!((p.hearth, p.removed_lived_day), (None, saved_day), "{site:?}: on the record's lived day");
        assert_eq!((p.incarnation, p.members.len()), (before.incarnation, 2), "{site:?}: kept as it was");

        // The restore check itself, on a world with no chunk at all: the Place goes, and so does a lighter row.
        let mut v = World::new();
        v.pace = 2;
        v.places.places.insert(KEY, before.clone());
        v.places.lighters.insert((CELL.0, CELL.1, CELL.2 + 2), FOUNDER);
        let mut record = save::minimal_world_save_for_tests(9);
        record.places = crate::places_save::capture(&v);
        crate::places_save::restore(&mut v, &record);
        assert!(v.places.places[&KEY].removed(), "{site:?}: no chunk at all");
        assert!(v.places.lighters.is_empty(), "{site:?}: no keg in a column with no chunk");
    }
}

#[test]
fn a_hearth_no_standing_place_names_founds_nothing_and_breaks_as_a_block() {
    let _root = WorldsRootGuard::new("places-cut-orphan");
    let stranger = AuthorKey::Npub("npub1stranger".into());
    for site in SITES {
        let mut rig = Rig::new(site, "orphan");
        rig.save().expect("the first save, with no Hearth");
        // A Hearth placed since the commit: its chunk is written, its founding is not.
        place_hearth(rig.world(), CELL, &FOUNDER).expect("founds live");
        assert_eq!(rig.world().places.places.len(), 1);
        rig.save_cut_after(1);

        let mut w = rig.load();
        assert_eq!(w.get_block(CELL.0, CELL.1, CELL.2), block::HEARTH, "{site:?}: the Hearth came back");
        assert!(w.places.places.is_empty(), "{site:?}: founding it is not in the record");
        // It founds nothing, counts in no rule, and a Places step leaves it be.
        let (ecs, gen_, reg) = (hecs::World::new(), crate::biome::BiomeGenerator::new(42, crate::biome::Generator::V2), crate::block::BlockRegistry::new());
        crate::places_phase::run(&mut w, &ecs, &gen_, &reg, &[Vec3::new(400.5, 66.0, 400.5)], &[], 20);
        assert!(w.places.places.is_empty());
        assert_eq!(w.get_block(CELL.0, CELL.1, CELL.2), block::HEARTH);
        // Anyone breaks it as an ordinary block, and it drops itself.
        assert_eq!(places_edit::judge(&w, CELL, block::HEARTH, block::AIR, Some(&stranger), false), Ok(HearthEdit::None));
        assert_eq!(reg.mine_drop(block::HEARTH), crate::item::ItemStack::new_block(block::HEARTH, 1));
        assert_eq!(break_hearth(&mut w, CELL, Some(&stranger), false), Ok(HearthEdit::None), "{site:?}");
        assert_eq!(w.get_block(CELL.0, CELL.1, CELL.2), block::AIR);
        assert!(w.places.places.is_empty());
        // Placed again, it is judged as any placement: here it founds.
        assert_eq!(place_hearth(&mut w, CELL, &FOUNDER), Ok(HearthEdit::Place(Placement::Found(KEY))), "{site:?}");
        assert_eq!(w.places.places[&KEY].hearth, Some(CELL));
    }
}

#[test]
fn a_village_hearth_lost_in_an_interrupted_save_leaves_the_village_without_one() {
    let _root = WorldsRootGuard::new("places-cut-village");
    for site in SITES {
        let mut rig = Rig::new(site, "village");
        lived_days(rig.world(), 4);
        rig.world().village_anchors.insert((0, 0), [CELL.0, 64, CELL.2]);
        assert_eq!(rig.world().make_village_places(), 1);
        let hearth = (CELL.0 + 6, 64, CELL.2);
        rig.world().set_block(hearth.0 + 1, hearth.1, hearth.2, block::STONE);
        assert_eq!(place_hearth(rig.world(), hearth, &FOUNDER), Ok(HearthEdit::Place(Placement::Village(KEY))));
        rig.save().expect("the first save is whole");
        // The village's hearth is broken; its chunk is written, the record is not.
        rig.world().set_block(hearth.0, hearth.1, hearth.2, block::AIR);
        assert_eq!(rig.world().places.places[&KEY].hearth, None, "broken live: cleared at once");
        rig.save_cut_after(1);

        let w = rig.load();
        assert_eq!(w.get_block(hearth.0, hearth.1, hearth.2), block::AIR);
        let v = &w.places.places[&KEY];
        assert_eq!((v.kind, v.hearth), (PlaceKind::Village, None), "{site:?}: a village without a hearth, still a village");
        assert!(!v.removed());
    }
}

#[test]
fn a_keg_lighter_row_whose_keg_does_not_burn_is_dropped_at_restore() {
    use crate::power::{PowerDeviceData, PowerDeviceKind};
    let _root = WorldsRootGuard::new("places-cut-lighter");
    let (burning, spent, gone) = ((400, 64, 410), (402, 64, 410), (404, 64, 410));
    let mut w = World::new();
    w.pace = 2;
    for (cell, charge) in [(burning, 40), (spent, 0)] {
        w.set_block(cell.0, cell.1, cell.2, block::BLASTING_KEG);
        let mut d = PowerDeviceData::new(PowerDeviceKind::BlastingKeg, crate::meta::Facing::default());
        d.charge = charge;
        w.insert_power_device(cell, d);
    }
    for cell in [burning, spent, gone] {
        w.places.lighters.insert(cell, FOUNDER);
    }
    let mut record = save::minimal_world_save_for_tests(9);
    record.places = crate::places_save::capture(&w);
    assert_eq!(record.places.as_ref().map(|p| p.lighters.len()), Some(3), "the record names all three");
    // The world the chunks left: a keg still burning, one whose fuse is spent, and a cell with none.
    crate::places_save::restore(&mut w, &record);
    let rows: Vec<_> = w.places.lighters.keys().copied().collect();
    assert_eq!(rows, vec![burning], "only a row whose cell holds a burning Blasting Keg stays");
}
