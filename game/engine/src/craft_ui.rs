//! Crafting UI — inventory screen with 2x2 player crafting or 3x3 table crafting.
//!
//! Game logic (grid manipulation, recipe matching, click handling) is preserved.
//! Rendering uses egui for modern, clean UI with block textures as managed textures.

use crate::armour::{self, ArmourItem, ArmourSlot as ArmSlot};
use crate::block::{BlockId, BlockRegistry};
use crate::crafting::CraftSlot;
use crate::egui_integration::EguiIntegration;
use crate::inventory::Inventory;
use crate::item::{Item, ItemStack};
use crate::window::{self, ClickCtx, ClickResult, Station, WindowClick, WindowMut, WindowSlot};

/// Where the slot painters get a block's icon. The game's [`EguiIntegration`] is the real
/// source (it needs a GPU device to exist); a headless test passes [`NoIcons`], so the whole
/// window can be drawn, tapped and measured on the CPU.
pub trait IconSource {
    /// The egui texture holding this atlas layer's icon, if it has been uploaded.
    fn block_texture(&self, layer: u32) -> Option<egui::TextureId>;
    /// The shield's drawn icon (a board with a rim), painted into `rect`.
    fn paint_shield(&self, painter: &egui::Painter, rect: egui::Rect);
}

impl IconSource for EguiIntegration {
    fn block_texture(&self, layer: u32) -> Option<egui::TextureId> {
        EguiIntegration::block_texture(self, layer)
    }

    fn paint_shield(&self, painter: &egui::Painter, rect: egui::Rect) {
        crate::hud_ui::paint_shield_icon(painter, rect, self);
    }
}

/// No icons at all: every block draws as an empty slot. For tests.
#[cfg(test)]
pub(crate) struct NoIcons;

#[cfg(test)]
impl IconSource for NoIcons {
    fn block_texture(&self, _layer: u32) -> Option<egui::TextureId> {
        None
    }

    fn paint_shield(&self, painter: &egui::Painter, rect: egui::Rect) {
        painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(175, 140, 92));
    }
}

/// The window laid out to fit a small screen (a phone): see the module.
#[path = "craft_ui_compact.rs"]
mod compact;

#[path = "craft_ui_panel.rs"]
pub(crate) mod panel;

/// Theme colours for crafting UI.
const OVERLAY_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(0, 0, 0, 210);
const SLOT_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(24, 24, 32, 255);
const SLOT_BORDER: egui::Color32 = egui::Color32::from_rgb(58, 58, 74);
const RESULT_BORDER: egui::Color32 = egui::Color32::from_rgb(100, 200, 80);
/// Controller slot-cursor highlight — warm gold, 2px, unmistakable at 48px.
const PAD_FOCUS_BORDER: egui::Color32 = egui::Color32::from_rgb(255, 210, 80);
const TITLE_COLOR: egui::Color32 = egui::Color32::from_rgb(220, 200, 120);
const LABEL_COLOR: egui::Color32 = egui::Color32::from_rgb(130, 130, 130);

/// The crafting UI state.
pub struct CraftingUi {
    pub open: bool,
    /// The crafting table the 3×3 grid was opened from; `None` for the 2×2
    /// player grid ([`Self::is_table`], [`Self::station`]). The result
    /// click crafts only while it stands in reach (C3a-2a,
    /// `window::ClickCtx::table_present`).
    pub table: Option<[i32; 3]>,
    pub grid: [[Option<ItemStack>; 3]; 3],
    pub result: Option<ItemStack>,
    pub cursor_item: Option<ItemStack>,
    /// #45 P3 — Mouse-Tweaks paint gesture. `Some(true)` = RMB-drag-distribute
    /// (deposit one carried item per slot); `Some(false)` = LMB-drag-gather
    /// (pull matching items into the cursor). `None` = no drag in progress.
    pub drag_paint: Option<bool>,
    /// Slots already painted in the current drag gesture (so each is acted on
    /// exactly once). Keyed `0..36` for inventory, `100 + r*3 + c` for the grid.
    pub drag_visited: ahash::AHashSet<u32>,
    pub mouse_ndc: [f32; 2],
    /// Controller slot-cursor (gamepad UI navigation, 2026-06-12). `None`
    /// until the first d-pad press while the panel is open — mouse users
    /// never see a highlight. Holds which slot the pad cursor is on.
    pub pad_focus: Option<PadSlot>,
    /// Recipe book (2026-06-12). When `book_open`, the book panel replaces
    /// the grid view; selecting a card pins it as a placement guide (see
    /// `pinned_recipe`) and closes the book.
    pub book_open: bool,
    /// Active category tab — index into `RecipeCategory::ALL`.
    pub book_category: usize,
    /// Controller cursor over the visible card list (index into the filtered
    /// list shown for the active category).
    pub book_focus: usize,
    /// Recipe-book search query (2026-06-13). When non-empty, the book shows
    /// name-matching recipes across ALL categories instead of the active tab.
    pub book_search: String,
    /// Set the frame the book opens so the search field grabs keyboard focus.
    pub focus_book_search: bool,
    /// Placement-guide navigation stack (2026-06-12). Global catalogue indices;
    /// the LAST entry is the recipe currently shown as a "how to place it"
    /// mini-grid card right of the result slot. Empty = no guide. Clicking a
    /// craftable ingredient pushes its recipe (drill down); "← Back" / the
    /// output icon pops (drill up). Replaces the old single `pinned_recipe`.
    pub pinned_recipe_stack: Vec<usize>,
    /// #46 — JEI "show uses" filter. When `Some`, the book lists exactly these
    /// catalogue indices ("what can I make with X"), overriding the category tab;
    /// search still narrows within them. Cleared by Close and by switching tabs.
    pub book_uses_filter: Option<Vec<usize>>,
    /// C3a-2a — every window transition this screen applied (each click, and
    /// each open), with the window's digest after it, waiting to be sent as
    /// window ops when joined (`window_ops::OpLog`). Drained every tick.
    pub ops: crate::window_ops::OpLog,
    /// C3a-fix-2 B-M1 — the window's digest after the last REFUSED forced
    /// close ([`Self::force_close`]); `None` while the last forced close
    /// succeeded or none has been tried since the screen opened.
    forced_close_refused: Option<u32>,
}

impl CraftingUi {
    /// The recipe currently shown in the placement guide, if any.
    pub fn pinned_recipe(&self) -> Option<usize> {
        self.pinned_recipe_stack.last().copied()
    }

    /// Open the recipe book fresh: empty search (auto-focused), first tab.
    pub fn open_book(&mut self) {
        self.book_open = true;
        self.book_focus = 0;
        self.book_search.clear();
        self.focus_book_search = true;
        self.book_uses_filter = None;
    }

    /// #46 — open the book filtered to "what can I make with this item" (JEI U /
    /// right-click "uses"). Empty `indices` still opens the book (shows nothing
    /// used it, which is itself useful information).
    pub fn open_book_uses(&mut self, indices: Vec<usize>) {
        self.book_open = true;
        self.book_focus = 0;
        self.book_search.clear();
        self.focus_book_search = false;
        self.book_uses_filter = Some(indices);
    }
}

impl CraftingUi {
    pub fn new() -> Self {
        Self {
            open: false,
            table: None,
            grid: [[None, None, None], [None, None, None], [None, None, None]],
            result: None,
            cursor_item: None,
            drag_paint: None,
            drag_visited: ahash::AHashSet::new(),
            mouse_ndc: [0.0, 0.0],
            pad_focus: None,
            book_open: false,
            book_category: 0,
            book_focus: 0,
            book_search: String::new(),
            focus_book_search: false,
            pinned_recipe_stack: Vec::new(),
            book_uses_filter: None,
            ops: crate::window_ops::OpLog::default(),
            forced_close_refused: None,
        }
    }

    /// Does the grid hold any item (restored behind a closed screen by a
    /// join, death or correction sync, or left by a full bag)?
    pub fn grid_holds_items(&self) -> bool {
        self.grid.iter().flatten().any(Option::is_some)
    }

    /// C3d run 8 (review H1) — the default-path (Mirror) open, E or a table:
    /// a grid holding items (restored behind a closed screen by a join,
    /// death or correction sync) is first returned to the bag by a real
    /// logged `Close` at the current station, digested over the real grid, so
    /// the server's copy returns it too; then the screen opens. Before this,
    /// the open emptied the grid locally (the pre-existing `bdd4fe87` bug: a
    /// restored grid was lost to the client at its next E, while the server's
    /// copy and the save kept it). A Close a full bag refused opens nothing
    /// new: the screen shows what is left at its own station
    /// ([`Self::show_held_grid`]). Returns whether the asked screen opened.
    pub fn open_crafting(&mut self, table: Option<[i32; 3]>, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>) -> bool {
        if self.grid_holds_items() && !self.close(inv, armour, offhand) {
            self.show_held_grid();
            return false;
        }
        match table {
            Some(cell) => self.open_table_crafting(cell, inv, armour, offhand),
            None => self.open_player_crafting(inv, armour, offhand),
        }
        true
    }

    /// C3d run 8 (review H1) — the return-the-grid `Close` an open sends
    /// first was refused (a full bag): the screen opens at its OWN station
    /// with what is left on it, never at the one asked for. Nothing is sent:
    /// the server's copy is at that station already. C3d run 10 (run-8
    /// review LOW-A) — the station can be the player's 2×2 while a table's
    /// leftovers sit beyond it (a rejoin, or a death sync, restores a grid
    /// but not the table); the screen then draws every cell that holds an
    /// item ([`Self::view_grid_size`]), so nothing is hidden.
    fn show_held_grid(&mut self) {
        self.reset_screen(self.table);
        self.update_result();
    }

    /// C3d run 10 (run-8 review LOW-A) — the side of the grid the screen
    /// draws: the station's, or 3 while a cell beyond the station's 2×2
    /// holds an item. View only: the station, the digest and the click rule
    /// are unchanged (the server's copy is at the same station), and a cell
    /// the station doesn't have is drawn but takes no click; a `Close` once
    /// the bag has room returns it.
    pub fn view_grid_size(&self) -> usize {
        let size = self.station().grid_size();
        let beyond = self.grid.iter().enumerate()
            .any(|(r, row)| row.iter().enumerate().any(|(c, cell)| cell.is_some() && (r >= size || c >= size)));
        if beyond { 3 } else { size }
    }

    /// Open the player's own 2×2 grid (E). Logged as a window op
    /// (`OpenPlayer`, C3a-2a): `inv` and `armour` are the player's, for its
    /// digest.
    pub fn open_player_crafting(&mut self, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) {
        self.reset_screen(None);
        self.log_op(crate::protocol::WireWindowOp::OpenPlayer, inv, armour, offhand);
    }

    /// The screen opens at `table` (or the player's 2×2). C3d run 8 (review
    /// H1) — it never empties the grid: the entry points first return a
    /// grid holding items through a real `Close` ([`Self::open_crafting`],
    /// [`Self::open_joined`]); what a full bag couldn't take stays on screen.
    fn reset_screen(&mut self, table: Option<[i32; 3]>) {
        self.open = true;
        self.table = table;
        self.result = None;
        self.pad_focus = None;
        self.book_open = false;
        self.book_search.clear();
        self.pinned_recipe_stack.clear();
        self.book_uses_filter = None;
        self.forced_close_refused = None;
    }

    /// C3d — a Strict client's auto-refill setting reaches the server as a
    /// reserved `SetAutoRefill` action before any window action that the
    /// setting's digest covers (the session starts by sending it, as the
    /// Mirror op log does).
    pub fn sync_auto_refill_joined(&mut self, remote: &mut crate::remote_client::RemoteClient, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) -> Result<(), String> {
        if remote.pack_request_pending() { return Ok(()); }
        // Run 14 — a refused setting (its `Refused` receipt retired) is sent
        // again: the correction `Replace` keeps each copy's refill setting.
        if std::mem::take(&mut remote.refill_refused) {
            self.ops.forget_auto_refill();
        }
        if self.ops.auto_refill_sent() == Some(inv.auto_refill) {
            return Ok(());
        }
        let digest = self.digest(inv, armour, offhand);
        let action = crate::window_prediction::reserve_op(remote, crate::protocol::WireWindowOp::SetAutoRefill { on: inv.auto_refill }, digest, true, Box::new([]))?;
        self.ops.note_auto_refill_sent(inv.auto_refill);
        remote.send_reserved_action(action)
    }

    /// C3d — [`Self::open_player_crafting`] / [`Self::open_table_crafting`]
    /// for a Strict client: the open is reserved (with the digest of the
    /// window after it) before the screen changes; nothing is logged.
    ///
    /// C3d run 8 (review H1) — a grid holding items is first returned by a
    /// real reserved `Close` at the current station (digested over the real
    /// grid), and the open digests the real grid, never an empty one: the
    /// client never discards grid items locally. A Close a full bag refused
    /// opens nothing new ([`Self::show_held_grid`]; `Ok(false)`).
    pub fn open_joined(&mut self, remote: &mut crate::remote_client::RemoteClient, table: Option<[i32; 3]>, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>, registry: &crate::block::BlockRegistry) -> Result<bool, String> {
        self.sync_auto_refill_joined(remote, inv, armour, offhand)?;
        if self.grid_holds_items() && !self.close_joined(remote, inv, armour, offhand, registry)? {
            self.show_held_grid();
            return Ok(false);
        }
        let station = table.map_or(Station::Player, |cell| Station::Table { cell });
        let digest = window::digest_parts(inv, armour, offhand, &self.cursor_item, &self.grid, station);
        let (op, cells) = match table {
            Some(cell) => (crate::protocol::WireWindowOp::OpenTable { cell }, vec![cell].into_boxed_slice()),
            None => (crate::protocol::WireWindowOp::OpenPlayer, Box::new([]) as Box<[[i32; 3]]>),
        };
        let action = crate::window_prediction::reserve_op(remote, op, digest, true, cells)?;
        self.reset_screen(table);
        remote.send_reserved_action(action)?;
        Ok(true)
    }

    /// C3d — a Strict client asks to open the container at `cell`: reserved,
    /// with the window's digest unchanged (nothing opens until the server
    /// answers). Nothing is logged.
    pub fn open_container_joined(&mut self, remote: &mut crate::remote_client::RemoteClient, cell: [i32; 3], inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) -> Result<(), String> {
        self.sync_auto_refill_joined(remote, inv, armour, offhand)?;
        let digest = self.digest(inv, armour, offhand);
        let action = crate::window_prediction::reserve_op(remote, crate::protocol::WireWindowOp::OpenContainer { cell }, digest, true, vec![cell].into_boxed_slice())?;
        remote.send_reserved_action(action)
    }

    /// C3d — [`Self::apply_container_click`] for a Strict client: the click
    /// is staged on scratch copies first (its digest, mirror included), the
    /// action reserved, and only then the mirror and the window change.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_container_click_joined(
        &mut self,
        remote: &mut crate::remote_client::RemoteClient,
        inv: &mut Inventory,
        armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>,
        container: crate::container_window::ContainerMut,
        cell: [i32; 3],
        click: &crate::container_window::ContainerClick,
        ctx: &ClickCtx,
        registry: &crate::block::BlockRegistry,
    ) -> Result<crate::container_window::ContainerApplied, String> {
        self.sync_auto_refill_joined(remote, inv, armour, offhand)?;
        crate::window_prediction::retain_private_window(inv, offhand, &self.cursor_item, &self.grid)?;
        let raw = crate::staged_window::MarkerWindow::capture_parts(inv, armour, offhand, &self.cursor_item, &self.grid, registry);
        let mut scratch = crate::container_window::ContainerData::of(container.as_ref());
        let staged = crate::staged_window::stage_container(&raw, &mut scratch, click, ctx);
        let digest = staged.after.digest_with(self.station(), Some(scratch.as_ref()));
        let op = crate::protocol::WireWindowOp::Container(click.clone());
        let action = crate::window_prediction::reserve_op(remote, op, digest, staged.result.ok(), vec![cell].into_boxed_slice())?;
        let mut view = WindowMut { inv, armour, offhand, cursor: &mut self.cursor_item, grid: &mut self.grid, container: Some(container) };
        let applied = crate::container_window::apply_container(&mut view, click, ctx);
        self.update_result();
        remote.send_reserved_action(action)?;
        Ok(applied)
    }

    /// C3d — [`Self::close_container`] for a Strict client: a reserved
    /// `WindowClick::Close`; the screen's own open state is left alone.
    pub fn close_container_joined(&mut self, remote: &mut crate::remote_client::RemoteClient, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>, registry: &crate::block::BlockRegistry) -> Result<ClickResult, String> {
        let ctx = ClickCtx::new(false, self.station(), glam::Vec3::ZERO, |_| crate::block::AIR);
        self.apply_joined_click(remote, inv, armour, offhand, &WindowClick::Close, &ctx, registry)
    }

    /// Open the 3×3 grid of the crafting table at `table`. The caller opens
    /// one only while it is in reach (`window::table_in_reach`, the rule its
    /// screen closes by). Logged as a window op (`OpenTable`, C3a-2a).
    pub fn open_table_crafting(&mut self, table: [i32; 3], inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) {
        self.reset_screen(Some(table));
        self.log_op(crate::protocol::WireWindowOp::OpenTable { cell: table }, inv, armour, offhand);
    }

    /// Is the screen a crafting table's 3×3 grid?
    pub fn is_table(&self) -> bool {
        self.table.is_some()
    }

    /// The grid on screen: the player's 2×2 or a table's 3×3.
    pub fn station(&self) -> Station {
        match self.table {
            Some(cell) => Station::Table { cell },
            None => Station::Player,
        }
    }

    /// C3a-2a — log one window op with the window's digest after it. The
    /// auto-refill setting it was applied under is logged first if it
    /// changed (`window_ops::OpLog::sync_auto_refill`) — before this op, so
    /// with the digest of the window as it was.
    fn log_op(&mut self, op: crate::protocol::WireWindowOp, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) {
        let now = window::digest_parts(inv, armour, offhand, &self.cursor_item, &self.grid, self.station());
        self.ops.sync_auto_refill(inv.auto_refill, || now);
        self.ops.record(op, now, true);
    }

    /// C3a-2a — the window ops logged since the last call, for a joined
    /// client to send in order; auto-refill's setting is logged first if it
    /// changed since the last op (`window_ops::OpLog::take`).
    pub fn take_ops(&mut self, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) -> Vec<crate::window_ops::LoggedOp> {
        let now = self.digest(inv, armour, offhand);
        self.ops.take(inv.auto_refill, now)
    }

    /// Called right after the personal inbox is applied, the one place a
    /// joiner's personal state becomes ready: a Mirror session that just
    /// became ready logs its window's settings for the server's copy
    /// ([`Self::log_settings_for_server`]); otherwise nothing.
    pub fn settle_initial_settings(&mut self, remote: &mut crate::remote_client::RemoteClient, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) {
        if let Some(locks) = remote.take_initial_settings_reconcile() {
            self.log_settings_for_server(inv, armour, offhand, locks);
        }
    }

    /// A Mirror joiner's personal state just became ready
    /// (`RemoteClient::take_initial_settings_reconcile`): drop every op still
    /// waiting (all logged before now, digested against the window before
    /// the join `Replace`, so none may go out), then log the ops that bring
    /// the server's copy, which holds the lock mask `server_locks`, to this
    /// window's settings. Its auto-refill first (one logged before now was
    /// never sent), then a `ToggleLock` for each slot whose lock differs. Each
    /// is logged with the digest the server's copy has after it (this
    /// window's contents, the locks toggled so far), so the last one's is
    /// this window's own.
    pub fn log_settings_for_server(&mut self, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>, server_locks: u64) {
        let mut server_copy = inv.clone();
        server_copy.set_locked_mask(server_locks);
        let digest = self.digest(&server_copy, armour, offhand);
        self.ops.discard();
        self.ops.sync_auto_refill(inv.auto_refill, || digest);
        for slot in 0..window::SLOTS {
            if server_copy.is_locked(slot) != inv.is_locked(slot) {
                server_copy.toggle_lock(slot);
                let digest = self.digest(&server_copy, armour, offhand);
                self.ops.record(crate::protocol::WireWindowOp::Click(WindowClick::ToggleLock { slot }), digest, true);
            }
        }
    }

    /// C3a-fix-1 — the window's digest now (`window::digest_parts`), at this
    /// screen's station.
    pub fn digest(&self, inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) -> u32 {
        window::digest_parts(inv, armour, offhand, &self.cursor_item, &self.grid, self.station())
    }

    /// C3b-1 — apply one container click: the shared rule
    /// (`container_window::apply_container`) over `container` (the real one
    /// in single-player or on a host; a joiner's mirror of the server's) plus
    /// this screen's grid and cursor and the player's `inv` and `armour`.
    /// Logged as a window op (`Container`), with the window's digest after
    /// it (the container included), the slots it changed and the claims:
    /// the window's values BEFORE it of the player slots it acts on
    /// (`container_window::claim_slots`), which the server re-runs it over.
    /// `ctx.shared` for a joiner's mirror. A container op doesn't move the
    /// station.
    pub fn apply_container_click(
        &mut self,
        inv: &mut Inventory,
        armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>,
        container: crate::container_window::ContainerMut,
        click: &crate::container_window::ContainerClick,
        ctx: &ClickCtx,
    ) -> crate::container_window::ContainerApplied {
        let station = self.station();
        self.ops.sync_auto_refill(inv.auto_refill, || {
            window::digest_parts(inv, armour, offhand, &self.cursor_item, &self.grid, station)
        });
        let before = crate::container_window::PlayerSlots::of(inv, armour, offhand, &self.cursor_item, &self.grid);
        let mut view = WindowMut { inv, armour, offhand, cursor: &mut self.cursor_item, grid: &mut self.grid, container: Some(container) };
        let applied = crate::container_window::apply_container(&mut view, click, ctx);
        let after = window::digest(&view, station);
        let claims = crate::container_window::claim_slots(click, &applied.touched)
            .into_iter()
            .filter_map(|at| before.wire(at).map(|v| (at, v)))
            .collect();
        self.ops.record_container(
            crate::protocol::WireWindowOp::Container(click.clone()),
            after,
            applied.touched.clone(),
            claims,
            applied.result.ok(),
        );
        applied
    }

    /// C3b-1 — a joined client asked to open the container at `cell`
    /// (`OpenContainer`): logged as a window op, with the window's digest
    /// (no container yet: nothing opens until the server answers).
    pub fn log_open_container(&mut self, cell: [i32; 3], inv: &Inventory, armour: &[Option<ArmourItem>; 4], offhand: &Option<crate::item::ItemStack>) {
        self.log_op(crate::protocol::WireWindowOp::OpenContainer { cell }, inv, armour, offhand);
    }

    /// C3b-1 — a container screen closed (the player, or the reach/kind
    /// rule): `WindowClick::Close`, applied and logged as any close is, so
    /// the server closes the container too. The grid and cursor it returns
    /// are empty while a container is open; this screen's own open state is
    /// left alone.
    pub fn close_container(&mut self, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>) -> ClickResult {
        let ctx = ClickCtx::new(false, self.station(), glam::Vec3::ZERO, |_| crate::block::AIR);
        self.apply_ctx(inv, armour, offhand, &WindowClick::Close, &ctx)
    }

    /// C3a-1 — apply one window click: the pure rule (`window::apply`) over
    /// this screen's grid and cursor plus the player's `inv` and `armour`,
    /// then refresh the result shown. Every item move the screen makes goes
    /// through here. C3a-2a — `eye` is the player's eye and `block_at` reads
    /// its world: a table's reach is part of the rule. Each click is logged
    /// as a window op (`ops`), with the window's digest after it.
    pub fn apply_click(
        &mut self,
        inv: &mut Inventory,
        armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>,
        click: &WindowClick,
        creative: bool,
        eye: glam::Vec3,
        block_at: impl Fn([i32; 3]) -> BlockId,
    ) -> ClickResult {
        let ctx = ClickCtx::new(creative, self.station(), eye, block_at);
        self.apply_ctx(inv, armour, offhand, click, &ctx)
    }

    /// The real joined transition reserves its complete marker recipe before
    /// window::apply. At a failed reservation every holding remains unchanged.
    pub fn apply_joined_click(&mut self, remote: &mut crate::remote_client::RemoteClient, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>, click: &WindowClick, ctx: &ClickCtx, registry: &crate::block::BlockRegistry) -> Result<ClickResult, String> {
        self.sync_auto_refill_joined(remote, inv, armour, offhand)?;
        let action = crate::window_prediction::reserve_click(remote, inv, armour, offhand, &self.cursor_item, &self.grid, click, ctx, registry)?;
        let mut view = WindowMut { inv, armour, offhand, cursor: &mut self.cursor_item, grid: &mut self.grid, container: None };
        let result = window::apply(&mut view, click, ctx);
        self.update_result();
        // A send failure never releases the reserved identity or body keys.
        remote.send_reserved_action(action)?;
        Ok(result)
    }

    /// [`Self::apply_click`] with its context built.
    fn apply_ctx(
        &mut self,
        inv: &mut Inventory,
        armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>,
        click: &WindowClick,
        ctx: &ClickCtx,
    ) -> ClickResult {
        let station = self.station();
        self.ops.sync_auto_refill(inv.auto_refill, || {
            window::digest_parts(inv, armour, offhand, &self.cursor_item, &self.grid, station)
        });
        let mut view = WindowMut { inv, armour, offhand, cursor: &mut self.cursor_item, grid: &mut self.grid, container: None };
        let out = window::apply(&mut view, click, ctx);
        // C3a-fix-1 — digested at the station after the op: a close that
        // returned everything is back at the player's grid (`close` resets
        // `table` just after), as the server's copy is (`window_ops::serve_op`).
        let after = window::digest(&view, window::station_after(station, click, &out));
        // C3b-fix-a (A-L2/A-L3) — with this client's own verdict on it.
        self.ops.record(crate::protocol::WireWindowOp::Click(click.clone()), after, out.ok());
        // L2 — after every click, a refused close's half-emptied grid too.
        self.update_result();
        out
    }

    /// Return all grid + cursor items to the inventory and close the panel
    /// (`WindowClick::Close`).
    ///
    /// `add_item` is non-atomic, so if the inventory can't hold everything the
    /// un-returnable items STAY in the grid/cursor and the panel stays **open**
    /// — nothing is ever deleted (engine audit 2026-06-04, A: `CraftingUi::close`
    /// silently dropped grid/cursor items on a full inventory). Returns `true`
    /// if the panel actually closed; callers can surface a "make room" hint on
    /// `false`.
    ///
    /// C3a-2a — `armour` is the player's, for the close's window-op digest
    /// (`WindowClick::Close` reads no reach, so no body is needed).
    pub fn close(&mut self, inventory: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>) -> bool {
        let ctx = ClickCtx::new(false, self.station(), glam::Vec3::ZERO, |_| crate::block::AIR);
        let all_placed = self.apply_ctx(inventory, armour, offhand, &WindowClick::Close, &ctx).ok();
        if all_placed { self.finish_close(); }
        all_placed
    }

    /// C3d run 6 — adopt the station a whole-window replacement carries: a
    /// table screen the replaced window no longer has closes locally (its
    /// grid and cursor were already replaced), and no `Close` is sent.
    pub fn adopt_station(&mut self, station: Station) {
        match station {
            Station::Table { cell } => self.table = Some(cell),
            Station::Player if self.table.is_some() && self.open => self.finish_close(),
            Station::Player => self.table = None,
        }
    }

    fn finish_close(&mut self) {
            self.open = false;
            // The station goes with the screen, as the server's does
            // (`window_ops::serve_op`).
            self.table = None;
            self.result = None;
            self.pad_focus = None;
            self.book_open = false;
            self.book_search.clear();
            self.pinned_recipe_stack.clear();
    }

    pub fn close_joined(&mut self, remote: &mut crate::remote_client::RemoteClient, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>, registry: &crate::block::BlockRegistry) -> Result<bool, String> {
        let ctx = ClickCtx::new(false, self.station(), glam::Vec3::ZERO, |_| crate::block::AIR);
        let closed = self.apply_joined_click(remote, inv, armour, offhand, &WindowClick::Close, &ctx, registry)?.ok();
        if closed { self.finish_close(); }
        Ok(closed)
    }

    pub fn force_close_joined(&mut self, remote: &mut crate::remote_client::RemoteClient, inv: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>, registry: &crate::block::BlockRegistry, new_tick: bool) -> Result<bool, String> {
        if let Some(refused_at) = self.forced_close_refused && (!new_tick || self.digest(inv, armour, offhand) == refused_at) { return Ok(false); }
        // Review L4 — a reservation error is paced like a refused close: the
        // retry waits for the next tick and a change of the window.
        let closed = match self.close_joined(remote, inv, armour, offhand, registry) {
            Ok(closed) => closed,
            Err(error) => {
                self.forced_close_refused = Some(self.digest(inv, armour, offhand));
                return Err(error);
            }
        };
        self.forced_close_refused = (!closed).then(|| self.digest(inv, armour, offhand));
        Ok(closed)
    }

    /// C3a-fix-2 B-M1 — close the screen because its table is gone or out of
    /// reach (the game loop's per-frame check), paced so a close that can't
    /// return everything isn't retried every frame. `new_tick`: a fixed tick
    /// has run since the last frame.
    ///
    /// The first attempt always goes (logged and sent as a `Close` window op:
    /// a refused close still moves what fits, and the server mirrors it). After
    /// a refusal it is retried at most once a tick, and only when the window's
    /// digest has changed since (the player made room, or something moved);
    /// otherwise it would log a `Close` op per frame, flooding the joiner's own
    /// inputs behind the server's per-tick op budget. Returns whether the
    /// screen closed.
    pub fn force_close(&mut self, inventory: &mut Inventory, armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>, new_tick: bool) -> bool {
        if let Some(refused_at) = self.forced_close_refused
            && (!new_tick || self.digest(inventory, armour, offhand) == refused_at)
        {
            return false;
        }
        let closed = self.close(inventory, armour, offhand);
        self.forced_close_refused = (!closed).then(|| self.digest(inventory, armour, offhand));
        closed
    }

    /// Tests: apply `click` by a body standing beside the screen's table (in
    /// reach of it), or anywhere at the player's grid.
    #[cfg(test)]
    fn apply_test_click(
        &mut self,
        inv: &mut Inventory,
        armour: &mut [Option<ArmourItem>; 4], offhand: &mut Option<crate::item::ItemStack>,
        click: &WindowClick,
    ) -> ClickResult {
        let station = self.station();
        let eye = match station {
            Station::Table { cell } => glam::Vec3::new(cell[0] as f32 + 0.5, cell[1] as f32 + 1.6, cell[2] as f32 + 2.5),
            Station::Player => glam::Vec3::ZERO,
        };
        let ctx = ClickCtx::new(false, station, eye, |_| crate::block::CRAFTING_TABLE);
        self.apply_ctx(inv, armour, offhand, click, &ctx)
    }

    /// Tests: [`Self::apply_test_click`] for a click that never touches the
    /// armour slots.
    #[cfg(test)]
    fn apply_bag_click(&mut self, inv: &mut Inventory, click: &WindowClick) -> ClickResult {
        let mut no_armour = [None; 4];
        self.apply_test_click(inv, &mut no_armour, &mut None, click)
    }

    /// Recipe-book auto-fill (`WindowClick::Autofill`). Returns `false` when
    /// the inventory is short or the recipe needs a table.
    #[cfg(test)]
    pub fn autofill_from_example(&mut self, example: &[[CraftSlot; 3]; 3], inv: &mut Inventory) -> bool {
        self.apply_bag_click(inv, &WindowClick::Autofill { example: *example }).ok()
    }

    /// Recompute the result shown from the grid (`window::recipe_output`).
    pub fn update_result(&mut self) {
        self.result = window::recipe_output(&self.grid, self.station());
    }

    /// Click a crafting-grid cell (`WindowClick::Grid`).
    #[cfg(test)]
    pub fn click_grid_slot(&mut self, row: usize, col: usize, inventory: &mut Inventory, right: bool) -> bool {
        self.apply_bag_click(inventory, &WindowClick::Grid { row, col, right }).ok()
    }

    /// Click the result slot (`WindowClick::Result`).
    #[cfg(test)]
    pub fn click_result(&mut self, inventory: &mut Inventory) -> bool {
        self.apply_bag_click(inventory, &WindowClick::Result).ok()
    }

    /// Spec 28e — click an armour slot (`WindowClick::Armour`);
    /// `armour_slot_idx` is `ArmourSlot as usize` (0..=3).
    #[cfg(test)]
    pub fn click_armour_slot(&mut self, armour_slot_idx: usize, armour_slots: &mut [Option<ArmourItem>; 4]) -> bool {
        let mut unused = Inventory::new();
        self.apply_test_click(&mut unused, armour_slots, &mut None, &WindowClick::Armour { slot: armour_slot_idx }).ok()
    }

    /// Click an inventory slot (`WindowClick::Slot`).
    #[cfg(test)]
    pub fn click_inventory_slot(&mut self, slot: usize, inventory: &mut Inventory, right: bool) -> bool {
        self.apply_bag_click(inventory, &WindowClick::Slot { slot, right }).ok()
    }

    /// End any in-progress drag gesture (call on panel close / no button down).
    pub fn clear_drag(&mut self) {
        self.drag_paint = None;
        self.drag_visited.clear();
    }

    // ── #45 P3 — Mouse-Tweaks drag paint (`WindowClick::Drag*`) ─────────────
    // The draw layer paints each slot once per gesture (`drag_visited`) and
    // sends one slot per paint.

    #[cfg(test)]
    pub fn drag_distribute_into_inventory(&mut self, slot: usize, inventory: &mut Inventory) -> bool {
        self.apply_bag_click(inventory, &WindowClick::DragDistribute { slots: vec![WindowSlot::Inv(slot)] }).ok()
    }

    #[cfg(test)]
    pub fn drag_gather_from_inventory(&mut self, slot: usize, inventory: &mut Inventory) -> bool {
        self.apply_bag_click(inventory, &WindowClick::DragGather { slots: vec![WindowSlot::Inv(slot)] }).ok()
    }
}

impl ClickTarget {
    /// The window transition this click makes, if it moves items. `FillPinned`
    /// needs the pinned card, so the caller builds its `WindowClick::Autofill`;
    /// the rest (book, guide, show-uses) only change what the screen shows.
    pub fn window_click(&self) -> Option<WindowClick> {
        let drag = |at: WindowSlot, distribute: bool| {
            if distribute {
                WindowClick::DragDistribute { slots: vec![at] }
            } else {
                WindowClick::DragGather { slots: vec![at] }
            }
        };
        Some(match *self {
            ClickTarget::GridSlot(row, col, right) => WindowClick::Grid { row, col, right },
            ClickTarget::ResultSlot => WindowClick::Result,
            ClickTarget::InventorySlot(slot, right) => WindowClick::Slot { slot, right },
            ClickTarget::DragInventory(slot, distribute) => drag(WindowSlot::Inv(slot), distribute),
            ClickTarget::DragGrid(r, c, distribute) => drag(WindowSlot::Grid(r, c), distribute),
            ClickTarget::ArmourSlot(slot) => WindowClick::Armour { slot },
            ClickTarget::SortInventory => WindowClick::Sort,
            ClickTarget::ToggleLock(slot) => WindowClick::ToggleLock { slot },
            ClickTarget::TrashCursor => WindowClick::Trash,
            ClickTarget::OffhandSlot(right) => WindowClick::Offhand { right },
            ClickTarget::None
            | ClickTarget::OpenExplorer
            | ClickTarget::OpenBook
            | ClickTarget::FillPinned
            | ClickTarget::DismissPinned
            | ClickTarget::DrillIngredient(_)
            | ClickTarget::PinnedBack
            | ClickTarget::ShowUses(_) => return None,
        })
    }
}

/// Click target for the crafting UI.
#[derive(Debug, PartialEq, Eq)]
pub enum ClickTarget {
    None,
    /// `(row, col, right_click)`. Left = whole stack, right = single item.
    GridSlot(usize, usize, bool),
    ResultSlot,
    /// `(slot, right_click)`. Left = whole stack, right = single item.
    InventorySlot(usize, bool),
    /// #45 P3 — Mouse-Tweaks drag paint over an inventory slot. `(slot,
    /// distribute)`: distribute=true → RMB deposit one; false → LMB gather.
    DragInventory(usize, bool),
    /// #45 P3 — drag paint over a crafting-grid cell. `(row, col, distribute)`.
    DragGrid(usize, usize, bool),
    /// Spec 28e — armour panel slot (0=Helmet, 1=Chestplate, 2=Leggings, 3=Boots).
    ArmourSlot(usize),
    /// The off-hand slot beside the boots; `right` = a right click (one item).
    /// Not a window transition (`window_click` is `None`): `game_loop` applies
    /// `hands::click_offhand` for a local player.
    OffhandSlot(bool),
    /// Recipe book (2026-06-12) — the "📖 Recipes" button was clicked; open
    /// the book panel.
    OpenBook,
    /// Show the item catalogue over the grid. This has no window cost.
    OpenExplorer,
    /// Placement guide (2026-06-12) — "Fill from bag" on the pinned recipe
    /// card; auto-fill the grid from inventory for the pinned recipe.
    FillPinned,
    /// Placement guide — dismiss the pinned recipe card.
    DismissPinned,
    /// Placement guide drill-down (2026-06-12) — a craftable ingredient was
    /// clicked; push this recipe (global catalogue index) onto the nav stack.
    DrillIngredient(usize),
    /// Placement guide — pop the nav stack one level (← Back / output click).
    PinnedBack,
    /// #45 P1 — the "Sort" button: merge + order the main inventory (9..36),
    /// keeping locked slots fixed.
    SortInventory,
    /// #45 P1 — Alt+click a slot to toggle its lock (excluded from sort /
    /// quick-stack / auto-refill). Slot index 0..36.
    ToggleLock(usize),
    /// #45 #28 — the trash slot: clicking it while carrying a stack on the
    /// cursor destroys the carried stack.
    TrashCursor,
    /// #46 — JEI "show uses": hover an inventory slot and press U to open the
    /// recipe book filtered to recipes that consume that slot's item. Carries
    /// the slot index (0..36); game_loop reads the item + builds the filter.
    ShowUses(usize),
}

// ── Controller slot-cursor (gamepad UI navigation, 2026-06-12) ─────────────
//
// Console pattern (Minecraft Bedrock console editions): the d-pad moves a
// highlighted slot cursor; face buttons act on the highlighted slot
// (A = take/place whole stack, X = split/single, B = close). Presses are
// translated into the SAME `ClickTarget` actions the mouse path produces,
// so the lossless click logic above is reused untouched.

/// Which slot the controller cursor is on. Mirrors the panel layout:
/// armour column | crafting grid → result, above 3 main rows + hotbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadSlot {
    /// Armour column, 0=Helmet .. 3=Boots.
    Armour(usize),
    /// Crafting grid cell `(row, col)` — 2×2 or 3×3 depending on `is_table`.
    Grid(usize, usize),
    /// Crafting result slot.
    Result,
    /// Inventory slot: 0..9 = hotbar, 9..36 = main rows. Matches
    /// `ClickTarget::InventorySlot` indexing exactly.
    Inv(usize),
}

impl PadSlot {
    /// Where the cursor lands on the first d-pad press: hotbar slot 0 —
    /// the slot the player most recently interacted with in-world.
    pub fn start() -> Self {
        PadSlot::Inv(0)
    }
}

/// A d-pad direction press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadDir {
    Up,
    Down,
    Left,
    Right,
}

/// Move the slot cursor one step. Pure; clamps at edges (no wrap, v1).
///
/// Vertical seams: grid/armour/result ↕ main-inventory row 0 (columns
/// mapped: armour ↔ col ≤ 1, grid col c ↔ inv col 3+c, result ↔ col ≥ 7);
/// main row 2 ↕ hotbar (same column).
pub fn pad_move(cur: PadSlot, dir: PadDir, is_table: bool) -> PadSlot {
    use PadDir::*;
    use PadSlot::*;
    let g = if is_table { 3usize } else { 2 }; // grid is g×g

    match (cur, dir) {
        // ── Armour column ──────────────────────────────────────────────
        (Armour(i), Up) => Armour(i.saturating_sub(1)),
        (Armour(i), Down) => {
            if i < 3 {
                Armour(i + 1)
            } else {
                Inv(9) // Boots → first main-inventory slot
            }
        }
        (Armour(i), Right) => Grid(i.min(g - 1), 0),
        (Armour(i), Left) => Armour(i),

        // ── Crafting grid ──────────────────────────────────────────────
        (Grid(r, c), Up) => {
            if r > 0 {
                Grid(r - 1, c.min(g - 1))
            } else {
                Grid(r, c)
            }
        }
        (Grid(r, c), Down) => {
            if r < g - 1 {
                Grid(r + 1, c.min(g - 1))
            } else {
                Inv(9 + (3 + c).min(8)) // into main row 0, column-mapped
            }
        }
        (Grid(r, c), Left) => {
            if c > 0 {
                Grid(r, c - 1)
            } else {
                Armour(r.min(3))
            }
        }
        (Grid(r, c), Right) => {
            if c < g - 1 {
                Grid(r, c + 1)
            } else {
                Result
            }
        }

        // ── Result slot ────────────────────────────────────────────────
        (Result, Left) => Grid((g - 1) / 2, g - 1),
        (Result, Down) => Inv(9 + 8), // main row 0, rightmost column
        (Result, _) => Result,

        // ── Hotbar row (Inv 0..9) ──────────────────────────────────────
        (Inv(i), d) if i < 9 => match d {
            Up => Inv(9 + 18 + i), // main row 2, same column
            Down => Inv(i),
            Left => Inv(i.saturating_sub(1)),
            Right => Inv((i + 1).min(8)),
        },

        // ── Main inventory rows (Inv 9..36) ────────────────────────────
        (Inv(i), d) => {
            let i = i.min(35); // defensive clamp — Inv only ever holds 0..36
            let row = (i - 9) / 9;
            let col = (i - 9) % 9;
            match d {
                Up => {
                    if row > 0 {
                        Inv(i - 9)
                    } else if col <= 1 {
                        Armour(3) // up the left edge → Boots
                    } else if col >= 7 {
                        Result
                    } else {
                        Grid(g - 1, col.saturating_sub(3).min(g - 1))
                    }
                }
                Down => {
                    if row < 2 {
                        Inv(i + 9)
                    } else {
                        Inv(col) // main row 2 → hotbar, same column
                    }
                }
                Left => {
                    if col > 0 {
                        Inv(i - 1)
                    } else {
                        Inv(i)
                    }
                }
                Right => {
                    if col < 8 {
                        Inv(i + 1)
                    } else {
                        Inv(i)
                    }
                }
            }
        }
    }
}

/// Translate a face-button press on the focused slot into the click action
/// the mouse path would have produced. `secondary` = X (right-click
/// semantics: split / place-one); otherwise A (left-click semantics:
/// take / place whole stack). Armour and Result have no right-click
/// behaviour, so both buttons act the same there.
pub fn pad_activate(focus: PadSlot, secondary: bool) -> ClickTarget {
    match focus {
        PadSlot::Grid(r, c) => ClickTarget::GridSlot(r, c, secondary),
        PadSlot::Result => ClickTarget::ResultSlot,
        PadSlot::Inv(i) => ClickTarget::InventorySlot(i, secondary),
        PadSlot::Armour(i) => ClickTarget::ArmourSlot(i),
    }
}

// --- egui Rendering ---

/// Draw the crafting UI via egui. Returns a ClickTarget if the user clicked a slot.
pub fn draw_crafting_ui(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    ui_state: &mut CraftingUi,
    inventory: &Inventory,
    armour_slots: &[Option<ArmourItem>; 4],
    offhand: crate::hud_ui::OffhandBox,
    registry: &BlockRegistry,
    icons: &dyn IconSource,
) -> ClickTarget {
    let mut click_target = ClickTarget::None;
    // #45 P3 — Mouse-Tweaks drag paint. Read the pointer button state once; a
    // drag ends (and its painted-slot set clears) the moment no button is held.
    let (any_down, drag_secondary) =
        ctx.input(|i| (i.pointer.any_down(), i.pointer.secondary_down()));
    if !any_down {
        ui_state.clear_drag();
    }
    // C3d run 10 (LOW-A) — every cell holding an item is drawn; only the
    // station's own cells take clicks.
    let grid_size = ui_state.view_grid_size();
    let station_size = ui_state.station().grid_size();
    let slot_size = 48.0;
    let gap = 4.0;
    // Controller slot-cursor: rect of the focused slot, captured while
    // drawing so the carried item can anchor beside it (no mouse on a pad).
    let pad_focus = ui_state.pad_focus;
    let mut focused_rect: Option<egui::Rect> = None;
    // Placement-guide anchor: the result slot's screen rect, captured during
    // draw so the "how to place it" card can sit to its right.
    let mut result_rect: Option<egui::Rect> = None;

    // Per-viewport overlay — covers only this player's viewport rect.
    // Painted via layer_painter rather than an Area: in egui 0.31 a
    // `Sense::hover` Area with no widgets has zero layout size, which
    // clips ui.painter() to zero and silently swallows large `rect_filled`
    // calls (the original symptom — overlay invisible).
    let screen_pts = viewport_points(ctx, viewport);
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new(("craft_overlay", player_index)),
    ))
    .rect_filled(screen_pts, 0.0, OVERLAY_BG);

    let touch = panel::touch(ctx);
    let show_offhand = !matches!(offhand, crate::hud_ui::OffhandBox::Hidden);
    if let Some(plan) = compact::plan_for_input(screen_pts.size(), grid_size, show_offhand, touch) {
        // A small screen: the whole window, laid out to fit (a touch screen cannot scroll it).
        let out = compact::draw_compact(ctx, screen_pts, plan, player_index, ui_state, inventory, armour_slots, offhand, registry, icons, touch);
        click_target = out.click;
        focused_rect = out.focused_rect;
        result_rect = out.result_rect;
    } else {
    // Crafting panel centred within the viewport.
    let panel_origin = egui::pos2(
        screen_pts.center().x - 300.0,
        screen_pts.top() + 30.0,
    );
    egui::Area::new(egui::Id::new(("craft_panel", player_index)))
        .fixed_pos(panel_origin)
        .interactable(true)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            // Pin the panel to exactly 600 wide BEFORE child widgets layout —
            // `set_min_width` alone is a post-layout constraint, so
            // `ui.available_width()` inside `vertical_centered` would return
            // the parent Area's still-zero width and every child would
            // collapse onto a zero-pixel column, leaving the entire panel
            // invisible.
            ui.set_min_width(600.0);
            ui.set_max_width(600.0);
            ui.vertical_centered(|ui| {
                ui.add_space(0.0);

                // Title
                let title = if ui_state.is_table() { "Workbench" } else { "Crafting" };
                ui.label(
                    egui::RichText::new(title)
                        .size(24.0)
                        .color(TITLE_COLOR)
                        .strong(),
                );

                ui.add_space(16.0);

                // Armour column (4 vertical slots) + crafting grid + arrow + result.
                // Armour column is left of the grid — Minecraft's canonical placement.
                ui.horizontal(|ui| {
                    // The off-hand slot is a second column beside the boots.
                    let offhand_w = if matches!(offhand, crate::hud_ui::OffhandBox::Hidden) { 0.0 } else { slot_size + gap };
                    let total_w = (slot_size + gap) + offhand_w + 16.0 + 300.0;
                    ui.add_space((ui.available_width() - total_w) / 2.0);

                    // Armour column
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                        for (i, slot) in armour_slots.iter().enumerate() {
                            let pad_focused = pad_focus == Some(PadSlot::Armour(i));
                            let response = draw_armour_slot(
                                ui, i, slot.as_ref(),
                                icons, slot_size, pad_focused,
                            );
                            if pad_focused {
                                focused_rect = Some(response.rect);
                            }
                            if response.clicked() {
                                click_target = ClickTarget::ArmourSlot(i);
                            }
                        }
                    });

                    // Off-hand slot, level with the boots (Minecraft's place for
                    // it). Click rules: `hands::click_offhand`. BRIDGE: gamepad
                    // slot-cursor skips it (gamepad is parked).
                    if !matches!(offhand, crate::hud_ui::OffhandBox::Hidden) {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                            ui.add_space(3.0 * (slot_size + gap));
                            let held = match offhand {
                                crate::hud_ui::OffhandBox::Holding(stack) => Some(stack.clone()),
                                _ => None,
                            };
                            let response = draw_item_slot(
                                ui, &held, registry, icons, slot_size, false, false, false,
                            );
                            if held.is_none() {
                                paint_shield_silhouette(ui.painter(), response.rect);
                            }
                            if response.clicked() {
                                click_target = ClickTarget::OffhandSlot(false);
                            } else if response.secondary_clicked() {
                                click_target = ClickTarget::OffhandSlot(true);
                            }
                            response.on_hover_text(offhand_hint(ctx));
                        });
                    }

                    ui.add_space(16.0);

                    // Crafting grid
                    ui.vertical(|ui| {
                        for r in 0..grid_size {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                                for c in 0..grid_size {
                                    let pad_focused = pad_focus == Some(PadSlot::Grid(r, c));
                                    let response = draw_item_slot(
                                        ui, &ui_state.grid[r][c], registry, icons, slot_size, false, pad_focused, true,
                                    );
                                    if pad_focused {
                                        focused_rect = Some(response.rect);
                                    }
                                    if r >= station_size || c >= station_size {
                                        continue; // shown, never clicked (LOW-A)
                                    }
                                    if let Some(target) = compact::grid_slot_target(&response, ui_state, (r, c), grid_size, drag_secondary) {
                                        click_target = target;
                                    }
                                }
                            });
                        }
                    });

                    // Arrow
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(grid_size as f32 * (slot_size + gap) / 2.0 - 10.0);
                        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
                        paint_result_arrow(ui.painter(), rect);
                    });
                    ui.add_space(12.0);

                    // Result slot
                    ui.vertical(|ui| {
                        ui.add_space(grid_size as f32 * (slot_size + gap) / 2.0 - slot_size / 2.0);
                        let has_result = ui_state.result.is_some();
                        let pad_focused = pad_focus == Some(PadSlot::Result);
                        let response = draw_item_slot(
                            ui, &ui_state.result, registry, icons, slot_size, has_result, pad_focused, false,
                        );
                        if pad_focused {
                            focused_rect = Some(response.rect);
                        }
                        result_rect = Some(response.rect);
                        if response.clicked() {
                            click_target = ClickTarget::ResultSlot;
                        }
                    });
                });

                ui.add_space(20.0);
                ui.separator();
                ui.add_space(8.0);

                // Inventory label
                ui.label(
                    egui::RichText::new("Inventory")
                        .size(14.0)
                        .color(LABEL_COLOR),
                );
                ui.add_space(4.0);

                // Main inventory (3 rows of 9)
                for row in 0..3 {
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 9.0 * (slot_size + gap)) / 2.0);
                        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                        for col in 0..9 {
                            let slot_idx = 9 + row * 9 + col;
                            let stack = inventory.slot(slot_idx);
                            let pad_focused = pad_focus == Some(PadSlot::Inv(slot_idx));
                            let response = draw_item_slot(
                                ui, &stack.cloned(), registry, icons, slot_size, false, pad_focused, true,
                            );
                            if inventory.is_locked(slot_idx) {
                                mark_locked(ui, response.rect);
                            }
                            if pad_focused {
                                focused_rect = Some(response.rect);
                            }
                            if let Some(target) = compact::inventory_slot_target(ui, &response, ui_state, slot_idx, stack.is_some(), drag_secondary) {
                                click_target = target;
                            }
                        }
                    });
                }

                ui.add_space(8.0);

                // Hotbar label
                ui.label(
                    egui::RichText::new("Hotbar")
                        .size(14.0)
                        .color(LABEL_COLOR),
                );
                ui.add_space(4.0);

                // Hotbar (9 slots)
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 9.0 * (slot_size + gap)) / 2.0);
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for i in 0..9 {
                        let stack = inventory.hotbar_slot(i);
                        let pad_focused = pad_focus == Some(PadSlot::Inv(i));
                        let response = draw_item_slot(
                            ui, &stack.cloned(), registry, icons, slot_size, false, pad_focused, true,
                        );
                        if inventory.is_locked(i) {
                            mark_locked(ui, response.rect);
                        }
                        if pad_focused {
                            focused_rect = Some(response.rect);
                        }
                        if let Some(target) = compact::inventory_slot_target(ui, &response, ui_state, i, stack.is_some(), drag_secondary) {
                            click_target = target;
                        }
                    }
                });

                ui.add_space(12.0);
                // #45 — inventory QoL buttons. Ordinary egui buttons, so they're
                // reachable by mouse, touch, and (via the panel focus) the
                // gamepad cursor. Sort tidies the main 27-slot region; Trash bins
                // whatever is on the cursor; Alt+click a slot to lock it.
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 346.0).max(0.0) / 2.0);
                    if ui.add(qol_button("Explore")).clicked() {
                        click_target = ClickTarget::OpenExplorer;
                    }
                    if ui.add(qol_button("↕ Sort")).clicked() {
                        click_target = ClickTarget::SortInventory;
                    }
                    let trash_armed = ui_state.cursor_item.is_some();
                    let trash = egui::Button::new(
                        egui::RichText::new("🗑 Trash").size(14.0).color(
                            if trash_armed {
                                egui::Color32::from_rgb(230, 150, 150)
                            } else {
                                egui::Color32::from_rgb(120, 100, 100)
                            },
                        ),
                    )
                    .min_size(egui::vec2(110.0, 30.0))
                    .fill(egui::Color32::from_rgb(44, 28, 28))
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(90, 50, 50)));
                    if ui.add(trash).clicked() {
                        click_target = ClickTarget::TrashCursor;
                    }
                });

                ui.add_space(6.0);
                // Recipe book opener (2026-06-12). Y on a controller also
                // opens it (wired in game_loop) — the hint says so.
                let book_btn = egui::Button::new(
                    egui::RichText::new("📖 Recipe Book").size(14.0)
                        .color(egui::Color32::from_rgb(220, 200, 120)),
                )
                .min_size(egui::vec2(160.0, 30.0))
                .fill(egui::Color32::from_rgb(48, 42, 28))
                .corner_radius(egui::CornerRadius::same(6))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(90, 78, 44)));
                if ui.add(book_btn).clicked() {
                    click_target = ClickTarget::OpenBook;
                }

                ui.add_space(10.0);
                // Footer legend — controller hints once the pad cursor is
                // active (console pattern: no hover tooltips on a pad, so
                // discoverability lives on-screen).
                let footer = if pad_focus.is_some() {
                    "D-pad Move · A Take/Place · X Split/One · Y Recipe Book · B Close"
                } else {
                    "Click to move · Alt+click to lock · hover+U for uses · Esc to close"
                };
                ui.label(
                    egui::RichText::new(footer)
                        .size(12.0)
                        .color(egui::Color32::from_rgb(90, 90, 90)),
                );
            });
        });

    }

    // Placement guide (2026-06-12) — "how to place it" mini-grid card pinned
    // to the right of the result slot. Shows the exact ingredient layout for
    // the recipe the player picked from the book, so they can replicate it.
    // Drill-down: hover an ingredient for its name, click a craftable one to
    // jump to its recipe; ← Back / output click returns up the stack.
    if let (Some(gidx), Some(anchor)) = (ui_state.pinned_recipe(), result_rect)
        && let Some(card) = crate::crafting_catalogue::all_cards().get(gidx) {
            let has_parent = ui_state.pinned_recipe_stack.len() > 1;
            let mut guide_bounds = screen_pts;
            if touch {
                let close = crate::hud_ui::touch_close_chip_rect(ctx.content_rect());
                if guide_bounds.intersects(close) {
                    // On short phones, keep Hide to the left of the floating
                    // Close. A tall view has space below it instead.
                    if close.left() - guide_bounds.left() >= 280.0 && guide_bounds.height() < 380.0 {
                        guide_bounds.max.x = close.left() - 4.0;
                    } else {
                        guide_bounds.min.y = close.bottom() + 4.0;
                    }
                }
            }
            if let Some(guide_action) = draw_placement_guide(
                ctx, player_index, (anchor, guide_bounds), card, has_parent, registry, icons,
            ) {
                click_target = guide_action;
            }
        }

    // Draw cursor item following mouse via `layer_painter` instead of an
    // `Area`. An Area would occupy hit-test space at the cursor — even with
    // `interactable(false)`, in egui 0.31 it blocks the click from reaching
    // the slot widget beneath, so click-to-place silently fails. A direct
    // painter has no widgets and no hit-test region, so clicks fall through
    // to the slot the user is placing onto.
    //
    // Controller slot-cursor: there is no meaningful pointer on a pad, so
    // while the pad cursor is active the carried item anchors beside the
    // focused slot instead of following the mouse.
    paint_carried_item(ctx, viewport, player_index, ui_state.cursor_item.as_ref(),
        if pad_focus.is_some() { focused_rect.map(|r| r.right_top() + egui::vec2(10.0, 6.0)) } else { None },
        pad_focus.is_some(), registry, icons);

    click_target
}

/// Match the actual two-by-two bag panel, including its off-hand slot.
/// A narrow split can stack the grid above the bag. A short one needs
/// enough width for the two columns. Use the drawable area in points.
pub(crate) fn inventory_fits(ctx: &egui::Context, viewport: &crate::screen::ViewportRect) -> bool {
    let room = viewport_points(ctx, viewport).size();
    compact::plan_for_input(room, 2, true, panel::touch(ctx))
        .is_none_or(|plan| plan.size.x <= room.x && plan.size.y <= room.y)
}

/// A viewport (physical pixels, as the game passes it) in egui points, clipped to the content
/// area, so layout and hit-tests are in the units egui draws in.
pub(crate) fn viewport_points(ctx: &egui::Context, viewport: &crate::screen::ViewportRect) -> egui::Rect {
    let ppp = ctx.pixels_per_point().max(0.5);
    egui::Rect::from_min_size(
        egui::pos2(viewport.x as f32 / ppp, viewport.y as f32 / ppp),
        egui::vec2(viewport.width as f32 / ppp, viewport.height as f32 / ppp),
    )
    .intersect(ctx.content_rect())
}

/// A carried stack has no hit-test region, including outside the bag panel.
/// Missing or another viewport's pointer uses a deterministic local anchor.
#[allow(clippy::too_many_arguments)]
pub fn paint_carried_item(
    ctx: &egui::Context,
    viewport: &crate::screen::ViewportRect,
    player_index: usize,
    cursor: Option<&ItemStack>,
    controller_anchor: Option<egui::Pos2>,
    controller_active: bool,
    registry: &BlockRegistry,
    icons: &dyn IconSource,
) {
    let Some(cursor) = cursor else { return };
    let rect = viewport_points(ctx, viewport);
    let pointer = if controller_active { None } else { ctx.input(|i| i.pointer.latest_pos()).filter(|p| rect.contains(*p)) };
    let pos = controller_anchor.filter(|p| rect.contains(*p)).or(pointer).unwrap_or(rect.center() + egui::vec2(28.0, 28.0));
    let cursor_size = 48.0 * 0.8;
    let icon_rect = egui::Rect::from_center_size(pos, egui::vec2(cursor_size, cursor_size));
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new(("cursor_item", player_index)),
    )).with_clip_rect(rect);
    paint_item_icon(&painter, icon_rect, cursor, registry, icons);

    // Floating name label next to the cursor — so the player can read
    // what they're carrying without having to drop it onto a slot.
    let label_text = if cursor.count > 1 {
        format!("{} ({})", cursor.item.name(registry), cursor.count)
    } else {
        cursor.item.name(registry)
    };
    let label_anchor = icon_rect.right_top() + egui::vec2(8.0, 0.0);
    let font = egui::FontId::proportional(13.0);
    let text_galley =
        painter.layout_no_wrap(label_text.clone(), font.clone(), egui::Color32::WHITE);
    let bg_rect = egui::Rect::from_min_size(
        label_anchor + egui::vec2(-4.0, -2.0),
        text_galley.size() + egui::vec2(8.0, 4.0),
    );
    painter.rect_filled(
        bg_rect,
        3.0,
        egui::Color32::from_rgba_premultiplied(0, 0, 0, 200),
    );
    painter.galley(label_anchor, text_galley, egui::Color32::WHITE);
}


/// Spec 28e — draw one armour slot in the inventory overlay's left column.
/// Shows the equipped piece (icon + durability bar) or an empty-slot
/// placeholder labelled with the slot name. Returns the click response.
fn draw_armour_slot(
    ui: &mut egui::Ui,
    armour_slot_idx: usize,
    piece: Option<&ArmourItem>,
    _icons: &dyn IconSource,
    size: f32,
    pad_focused: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(size, size),
        egui::Sense::click(),
    );

    let bg = if response.hovered() || pad_focused {
        egui::Color32::from_rgba_premultiplied(40, 45, 60, 255)
    } else {
        SLOT_BG
    };
    // Armour slots get a slightly warmer border so they read as a
    // separate "equipment" region from the inventory grid. The controller
    // slot-cursor overrides with the shared gold focus ring.
    let (border, stroke_w) = if pad_focused {
        (PAD_FOCUS_BORDER, 2.0_f32)
    } else {
        (egui::Color32::from_rgb(110, 90, 60), 1.0_f32)
    };
    ui.painter().rect_filled(rect, 3.0, bg);
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(stroke_w, border), egui::StrokeKind::Inside);

    let slot_kind = match armour_slot_idx {
        0 => ArmSlot::Helmet,
        1 => ArmSlot::Chestplate,
        2 => ArmSlot::Leggings,
        3 => ArmSlot::Boots,
        _ => ArmSlot::Helmet,
    };

    let icon_rect = rect.shrink(4.0);
    let label_text = match piece {
        Some(p) => armour::armour_label(p.slot, p.material).to_string(),
        None => match slot_kind {
            ArmSlot::Helmet => "Empty Helmet".into(),
            ArmSlot::Chestplate => "Empty Chestplate".into(),
            ArmSlot::Leggings => "Empty Leggings".into(),
            ArmSlot::Boots => "Empty Boots".into(),
        },
    };

    if let Some(p) = piece {
        // The same silhouette the inventory grid and the hotbar draw for this piece.
        crate::item_icon::paint_armour_icon(ui.painter(), icon_rect, p.slot, p.material);

        // Durability bar (green→red), same shape as the tool bar.
        let max_dur = armour::max_durability(p.slot, p.material);
        if p.durability < max_dur {
            let pct = p.durability as f32 / max_dur as f32;
            let bar_h = 3.0;
            let bar_rect = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 2.0, rect.bottom() - bar_h - 2.0),
                egui::vec2(rect.width() - 4.0, bar_h),
            );
            ui.painter().rect_filled(bar_rect, 1.0, egui::Color32::from_rgb(200, 50, 50));
            let fill_rect = egui::Rect::from_min_size(
                bar_rect.left_top(),
                egui::vec2(bar_rect.width() * pct, bar_h),
            );
            ui.painter().rect_filled(fill_rect, 1.0, egui::Color32::from_rgb(50, 200, 50));
        }
    } else {
        paint_equipment_outline(ui.painter(), rect, slot_kind);
    }

    response.on_hover_text(label_text)
}

/// Placement-guide card (2026-06-12): a small "how to place it" panel pinned
/// to the right of the result slot. Renders the recipe's exact ingredient
/// layout as a mini 3×3 grid → output, with a "Fill from bag" button and a
/// dismiss ✕.
///
/// Drill-down: each ingredient cell shows its name on hover; clicking a cell
/// whose item is itself craftable returns [`ClickTarget::DrillIngredient`] to
/// jump to that recipe. `has_parent` (we drilled in from another recipe) shows
/// a "← Back" button and makes the output icon a back affordance, both
/// returning [`ClickTarget::PinnedBack`].
fn draw_placement_guide(
    ctx: &egui::Context,
    player_index: usize,
    (anchor, bounds): (egui::Rect, egui::Rect),
    card: &crate::crafting_catalogue::RecipeCard,
    has_parent: bool,
    registry: &BlockRegistry,
    icons: &dyn IconSource,
) -> Option<ClickTarget> {
    let cell = 30.0_f32;
    let gap = 3.0;
    // Sit just right of the result slot, nudged up so the 3-row grid centres
    // roughly on the slot.
    let origin = anchor.right_top() + egui::vec2(20.0, -28.0);
    let mut result = None;

    let touch = panel::touch(ctx);
    egui::Area::new(egui::Id::new(("placement_guide", player_index)))
        .constrain_to(bounds)
        .fixed_pos(origin)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_rgb(28, 30, 40))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(90, 78, 44)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_max_width((3.0 * (cell + gap) + 150.0).min((bounds.width() - 24.0).max(1.0)));
                    // Header: [← Back] title … [✕]
                    ui.horizontal(|ui| {
                        if has_parent
                            && ui
                                .add(egui::Button::new(egui::RichText::new("← Back").size(12.0))
                                    .fill(egui::Color32::from_rgb(40, 44, 60))
                                    .corner_radius(egui::CornerRadius::same(4)))
                                .on_hover_text("Back to the recipe you came from")
                                .clicked()
                        {
                            result = Some(ClickTarget::PinnedBack);
                        }
                        ui.label(
                            egui::RichText::new("How to place").size(13.0).color(TITLE_COLOR).strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(egui::RichText::new(if touch { "Hide" } else { "✕" }).size(13.0))
                                    .fill(egui::Color32::from_rgb(46, 31, 31))
                                    .corner_radius(egui::CornerRadius::same(4)))
                                .on_hover_text("Hide this guide")
                                .clicked()
                            {
                                result = Some(ClickTarget::DismissPinned);
                            }
                        });
                    });
                    ui.label(egui::RichText::new(&card.name).size(12.0).color(egui::Color32::from_rgb(190, 200, 220)));
                    ui.add_space(6.0);

                    // Mini grid → output, on one row.
                    ui.horizontal(|ui| {
                        // 3×3 layout (cells anchored top-left as stored). Each
                        // non-empty cell is interactive: hover = name, click =
                        // drill into that ingredient's recipe if one exists.
                        let (grid_rect, _) = ui.allocate_exact_size(
                            egui::vec2(3.0 * cell + 2.0 * gap, 3.0 * cell + 2.0 * gap),
                            egui::Sense::hover(),
                        );
                        for (r, row) in card.example_grid.iter().enumerate() {
                            for (c, &slot) in row.iter().enumerate() {
                                let cell_rect = egui::Rect::from_min_size(
                                    grid_rect.min + egui::vec2(c as f32 * (cell + gap), r as f32 * (cell + gap)),
                                    egui::vec2(cell, cell),
                                );
                                paint_mini_cell(ui.painter(), cell_rect, slot, registry, icons);

                                let item = match slot {
                                    CraftSlot::Block(b) => Some(Item::Block(b)),
                                    CraftSlot::Material(m) => Some(Item::Material(m)),
                                    CraftSlot::Empty => None,
                                };
                                if let Some(item) = item {
                                    let drill =
                                        crate::crafting_catalogue::recipe_index_for_output(&item);
                                    let name = item.name(registry);
                                    let id = ui.id().with(("guide_cell", r, c));
                                    let resp = ui.interact(cell_rect, id, egui::Sense::click());
                                    // Highlight a craftable ingredient so it
                                    // reads as clickable.
                                    if drill.is_some() {
                                        ui.painter().rect_stroke(
                                            cell_rect,
                                            3.0,
                                            egui::Stroke::new(
                                                if resp.hovered() { 2.0_f32 } else { 1.0_f32 },
                                                egui::Color32::from_rgb(120, 170, 230),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    let hover = if drill.is_some() {
                                        format!("{name}\n(click to see how to make it)")
                                    } else {
                                        name
                                    };
                                    let resp = resp.on_hover_text(hover);
                                    if resp.clicked()
                                        && let Some(target) = drill {
                                            result = Some(ClickTarget::DrillIngredient(target));
                                        }
                                }
                            }
                        }
                        // Arrow + output. The output is a "← Back" affordance
                        // when we drilled in from a parent recipe.
                        ui.add_space(6.0);
                        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
                        paint_result_arrow(ui.painter(), rect);
                        ui.add_space(6.0);
                        let (out_rect, _) = ui.allocate_exact_size(egui::vec2(cell, cell), egui::Sense::hover());
                        paint_item_icon(ui.painter(), out_rect, &card.output, registry, icons);
                        let out_name = card.output.item.name(registry);
                        let out_id = ui.id().with("guide_output");
                        let out_resp = ui.interact(out_rect, out_id, egui::Sense::click());
                        let out_hover = if has_parent {
                            format!("{out_name}\n(click to go back)")
                        } else {
                            out_name
                        };
                        let out_resp = out_resp.on_hover_text(out_hover);
                        if out_resp.clicked() && has_parent {
                            result = Some(ClickTarget::PinnedBack);
                        }
                    });

                    ui.add_space(8.0);
                    if ui
                        .add(egui::Button::new(
                            egui::RichText::new("⛏ Fill from bag").size(12.0).color(egui::Color32::from_rgb(184, 232, 184)),
                        )
                        .fill(egui::Color32::from_rgb(45, 70, 45))
                        .corner_radius(egui::CornerRadius::same(5)))
                        .on_hover_text("Lay these items into the grid from your inventory")
                        .clicked()
                    {
                        result = Some(ClickTarget::FillPinned);
                    }
                });
        });

    result
}

/// #45 — a styled inventory-QoL button (Sort etc.), matching the Recipe Book
/// button's footprint for a tidy row.
fn qol_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(label.to_string())
            .size(14.0)
            .color(egui::Color32::from_rgb(200, 210, 230)),
    )
    .min_size(egui::vec2(110.0, 30.0))
    .fill(egui::Color32::from_rgb(30, 36, 48))
    .corner_radius(egui::CornerRadius::same(6))
    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 82, 110)))
}

/// #45 — paint a small amber corner wedge + padlock glyph on a locked slot so
/// the lock state reads at a glance.
fn mark_locked(ui: &egui::Ui, rect: egui::Rect) {
    let amber = egui::Color32::from_rgb(255, 200, 90);
    let p = ui.painter();
    let tl = rect.left_top();
    // Top-left wedge.
    p.add(egui::Shape::convex_polygon(
        vec![
            tl,
            tl + egui::vec2(12.0, 0.0),
            tl + egui::vec2(0.0, 12.0),
        ],
        amber,
        egui::Stroke::NONE,
    ));
    p.text(
        tl + egui::vec2(2.0, 1.0),
        egui::Align2::LEFT_TOP,
        "\u{1F512}",
        egui::FontId::proportional(9.0),
        egui::Color32::from_rgb(40, 30, 0),
    );
}

/// Paint one cell of the placement-guide mini grid: the ingredient icon, or a
/// faint empty slot.
fn paint_mini_cell(
    painter: &egui::Painter,
    rect: egui::Rect,
    slot: CraftSlot,
    registry: &BlockRegistry,
    icons: &dyn IconSource,
) {
    painter.rect_filled(rect, 3.0, SLOT_BG);
    painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0_f32, SLOT_BORDER), egui::StrokeKind::Inside);
    let stack = match slot {
        CraftSlot::Block(b) => Some(ItemStack::new_block(b, 1)),
        CraftSlot::Material(m) => Some(ItemStack::new_material(m, 1)),
        CraftSlot::Empty => None,
    };
    if let Some(s) = stack {
        paint_item_icon(painter, rect.shrink(3.0), &s, registry, icons);
    }
}

fn offhand_hint(ctx: &egui::Context) -> &'static str {
    if panel::touch(ctx) {
        "Other hand. Tap the two arrows beside the hotbar to swap."
    } else {
        "Off-hand (F swaps it with your hand)"
    }
}

/// The phone font has no right arrow. Draw the same connector between
/// ingredients and result in the inventory, at a table and on a guide.
fn paint_result_arrow(painter: &egui::Painter, rect: egui::Rect) {
    let c = rect.center();
    let half = rect.width().min(rect.height()) * 0.43;
    let tip = c + egui::vec2(half, 0.0);
    let stroke = egui::Stroke::new(2.0_f32, crate::brand::STONE);
    painter.line_segment([c - egui::vec2(half, 0.0), tip], stroke);
    for side in [-1.0, 1.0] {
        painter.line_segment([tip, tip + egui::vec2(-half * 0.72, side * half * 0.72)], stroke);
    }
}

/// An empty slot shows the shape of the piece it takes. Keep the slot
/// centre clear enough to distinguish the outline from an equipped item.
fn paint_equipment_outline(painter: &egui::Painter, rect: egui::Rect, kind: ArmSlot) {
    let points: &[(i8, i8)] = match kind {
        ArmSlot::Helmet => &[
            (-12, 9), (-12, -4), (-7, -10), (7, -10), (12, -4), (12, 9),
            (7, 9), (7, 0), (-7, 0), (-7, 9),
        ],
        ArmSlot::Chestplate => &[
            (-14, -7), (-6, -12), (-3, -7), (3, -7), (6, -12), (14, -7),
            (14, 0), (9, 0), (9, 12), (-9, 12), (-9, 0), (-14, 0),
        ],
        ArmSlot::Leggings => &[
            (-10, -12), (10, -12), (10, 12), (3, 12), (2, 0), (-2, 0), (-3, 12), (-10, 12),
        ],
        ArmSlot::Boots => &[
            (-13, 9), (-13, 4), (-8, 1), (-8, -10), (-2, -10), (-2, 9),
        ],
    };
    let draw = |mirror: f32| {
        let outline = points.iter().map(|&(x, y)| {
            rect.center() + egui::vec2(x as f32 * mirror, y as f32) * (rect.width() / 48.0)
        }).collect();
        painter.add(egui::Shape::closed_line(outline, egui::Stroke::new(1.5_f32, crate::brand::MUTED_TEXT)));
    };
    draw(1.0);
    if matches!(kind, ArmSlot::Boots) {
        draw(-1.0);
    }
}

/// A shield marks the other hand while the slot is empty.
fn paint_shield_silhouette(painter: &egui::Painter, rect: egui::Rect) {
    let c = rect.center();
    let u = rect.width() / 48.0;
    let pt = |dx: f32, dy: f32| egui::pos2(c.x + dx * u, c.y + dy * u);
    let outline = vec![
        pt(-11.0, -14.0),
        pt(11.0, -14.0),
        pt(11.0, 2.0),
        pt(7.0, 10.0),
        pt(0.0, 15.0),
        pt(-7.0, 10.0),
        pt(-11.0, 2.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        outline,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        egui::Stroke::new(1.5_f32, crate::brand::MUTED_TEXT),
    ));
}

pub(crate) fn draw_item_slot(
    ui: &mut egui::Ui,
    stack: &Option<ItemStack>,
    registry: &BlockRegistry,
    icons: &dyn IconSource,
    size: f32,
    highlight: bool,
    pad_focused: bool,
    sense_drag: bool,
) -> egui::Response {
    // #45 P3 — inventory + grid slots sense drag so a Mouse-Tweaks paint gesture
    // (RMB-distribute / LMB-gather) registers, and `.clicked()` does NOT fire at
    // the end of a drag (so a paint doesn't also trigger a single-slot move).
    let sense = if sense_drag {
        egui::Sense::click_and_drag()
    } else {
        egui::Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);

    // Slot background
    let bg = if response.hovered() || pad_focused {
        egui::Color32::from_rgba_premultiplied(40, 45, 60, 255)
    } else {
        SLOT_BG
    };
    // Controller slot-cursor ring wins over the result highlight — the
    // player needs to see where the cursor is even on the result slot.
    let (border, stroke_w) = if pad_focused {
        (PAD_FOCUS_BORDER, 2.0_f32)
    } else if highlight {
        (RESULT_BORDER, 1.0_f32)
    } else {
        (SLOT_BORDER, 1.0_f32)
    };
    ui.painter().rect_filled(rect, 3.0, bg);
    ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(stroke_w, border), egui::StrokeKind::Inside);

    // Item content
    if let Some(stack) = stack {
        let icon_rect = rect.shrink(4.0);

        crate::item_icon::paint_item_icon(ui.painter(), icon_rect, &stack.item, registry, icons);

        // Stack count
        if stack.count > 1 {
            let text = format!("{}", stack.count);
            ui.painter().text(
                rect.right_bottom() + egui::vec2(-3.0, -3.0),
                egui::Align2::RIGHT_BOTTOM,
                &text,
                egui::FontId::proportional(13.0),
                egui::Color32::from_rgb(20, 20, 20),
            );
            ui.painter().text(
                rect.right_bottom() + egui::vec2(-4.0, -4.0),
                egui::Align2::RIGHT_BOTTOM,
                &text,
                egui::FontId::proportional(13.0),
                egui::Color32::WHITE,
            );
        }

        // Durability bar
        if let Item::Tool(tool) = &stack.item {
            let max_dur = crate::crafting::Tool::new(tool.tool_type, tool.material).durability;
            if tool.durability < max_dur {
                let pct = tool.durability as f32 / max_dur as f32;
                let bar_h = 3.0;
                let bar_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0, rect.bottom() - bar_h - 2.0),
                    egui::vec2(rect.width() - 4.0, bar_h),
                );
                ui.painter().rect_filled(bar_rect, 1.0, egui::Color32::from_rgb(200, 50, 50));
                let fill_rect = egui::Rect::from_min_size(
                    bar_rect.left_top(),
                    egui::vec2(bar_rect.width() * pct, bar_h),
                );
                ui.painter().rect_filled(fill_rect, 1.0, egui::Color32::from_rgb(50, 200, 50));
            }
        }
    }

    // Hover tooltip — Minecraft-style "what is this thing?" label. Item
    // textures don't always read clearly at 48 px, and tools currently render
    // as single-letter colour squares; the name on hover removes the guesswork.
    

    if let Some(stack) = stack {
        let name = stack.item.name(registry);
        let label = if stack.count > 1 {
            format!("{} ({})", name, stack.count)
        } else {
            name
        };
        response.on_hover_text(label)
    } else {
        response
    }
}

/// Paint the cursor-following item icon directly via a `Painter`, with no
/// containing widget so clicks fall through to the slot beneath.
fn paint_item_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    stack: &ItemStack,
    registry: &BlockRegistry,
    icons: &dyn IconSource,
) {
    crate::item_icon::paint_item_icon(painter, rect, &stack.item, registry, icons);

    if stack.count > 1 {
        painter.text(
            rect.right_bottom() + egui::vec2(-4.0, -4.0),
            egui::Align2::RIGHT_BOTTOM,
            format!("{}", stack.count),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
    }
}

#[cfg(test)]
mod tests {
    //! Spec 28e — armour-slot click handling.
    //!
    //! These exercise the pure click-routing logic (`click_armour_slot`)
    //! without spinning up egui. The rendering path is exercised by hand
    //! in the playtest gate.
    use super::*;
    use crate::armour::{ArmourItem, ArmourMaterial, ArmourSlot as ArmSlot};

    fn empty_slots() -> [Option<ArmourItem>; 4] { [None, None, None, None] }

    #[test]
    fn equip_from_empty_cursor_picks_up_piece() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        slots[ArmSlot::Helmet as usize] = Some(ArmourItem::new(ArmSlot::Helmet, ArmourMaterial::Iron));
        let ok = ui.click_armour_slot(ArmSlot::Helmet as usize, &mut slots);
        assert!(ok);
        assert!(slots[ArmSlot::Helmet as usize].is_none(), "slot must be empty after unequip");
        match ui.cursor_item.as_ref().expect("cursor must carry the piece") {
            ItemStack { item: Item::Armour(a), count: 1 } => {
                assert_eq!(a.slot, ArmSlot::Helmet);
                assert_eq!(a.material, ArmourMaterial::Iron);
            }
            _ => panic!("cursor doesn't carry the expected armour piece"),
        }
    }

    #[test]
    fn equip_matching_armour_from_cursor_fills_slot() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        ui.cursor_item = Some(ItemStack {
            item: Item::Armour(ArmourItem::new(ArmSlot::Chestplate, ArmourMaterial::Diamond)),
            count: 1,
        });
        let ok = ui.click_armour_slot(ArmSlot::Chestplate as usize, &mut slots);
        assert!(ok);
        assert!(ui.cursor_item.is_none(), "cursor must be empty after equip");
        let p = slots[ArmSlot::Chestplate as usize].as_ref().unwrap();
        assert_eq!(p.material, ArmourMaterial::Diamond);
    }

    #[test]
    fn equip_swaps_when_slot_was_occupied() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        slots[ArmSlot::Boots as usize] = Some(ArmourItem::new(ArmSlot::Boots, ArmourMaterial::Leather));
        ui.cursor_item = Some(ItemStack {
            item: Item::Armour(ArmourItem::new(ArmSlot::Boots, ArmourMaterial::Iron)),
            count: 1,
        });
        let ok = ui.click_armour_slot(ArmSlot::Boots as usize, &mut slots);
        assert!(ok);
        assert_eq!(
            slots[ArmSlot::Boots as usize].unwrap().material,
            ArmourMaterial::Iron,
        );
        match ui.cursor_item.as_ref().expect("cursor carries the swapped piece") {
            ItemStack { item: Item::Armour(a), .. } => assert_eq!(a.material, ArmourMaterial::Leather),
            _ => panic!("cursor lost the swapped-out piece"),
        }
    }

    #[test]
    fn mismatched_slot_equip_is_a_no_op_and_keeps_cursor() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        ui.cursor_item = Some(ItemStack {
            item: Item::Armour(ArmourItem::new(ArmSlot::Helmet, ArmourMaterial::Iron)),
            count: 1,
        });
        // Try to put a Helmet into the Chestplate slot.
        let ok = ui.click_armour_slot(ArmSlot::Chestplate as usize, &mut slots);
        assert!(!ok, "wrong-slot equip should report no-op");
        assert!(slots[ArmSlot::Chestplate as usize].is_none(), "slot must remain empty");
        // Cursor still carries the helmet — player doesn't lose the item.
        match ui.cursor_item.as_ref().expect("cursor must keep the helmet") {
            ItemStack { item: Item::Armour(a), .. } => {
                assert_eq!(a.slot, ArmSlot::Helmet);
                assert_eq!(a.material, ArmourMaterial::Iron);
            }
            _ => panic!("cursor lost its item on mismatched click"),
        }
    }

    #[test]
    fn click_armour_slot_with_non_armour_cursor_is_no_op() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        ui.cursor_item = Some(ItemStack::new_block(crate::block::STONE, 32));
        let ok = ui.click_armour_slot(ArmSlot::Helmet as usize, &mut slots);
        assert!(!ok);
        assert!(slots[ArmSlot::Helmet as usize].is_none());
        // Cursor still carries the stone — player can drop it back into
        // the inventory grid without losing it.
        let cursor = ui.cursor_item.as_ref().unwrap();
        assert_eq!(cursor.count, 32);
        assert!(matches!(cursor.item, Item::Block(_)));
    }

    #[test]
    fn click_result_matching_cursor_merges_up_to_max() {
        // Regression (pre-alpha bug hunt 2026-06-22): picking up a crafted result
        // while the cursor holds the SAME item must merge onto the cursor up to
        // max_stack. The old code routed the result to the inventory and left the
        // cursor unchanged (and on a partial inventory fit it duplicated the result
        // onto the cursor). 60 + 4 (a log's planks) → cursor fills to 64.
        // (L2, 2026-10-07: the click crafts what the grid matches, so the
        // log is in the grid rather than a bare `ui.result`.)
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        ui.cursor_item = Some(ItemStack::new_block(crate::block::OAK_PLANKS, 60));
        ui.grid[0][0] = Some(ItemStack::new_block(crate::block::OAK_LOG, 1));
        ui.update_result();
        assert_eq!(ui.result.as_ref().map(|s| s.count), Some(4), "a log makes four planks");
        ui.click_result(&mut inv);
        assert_eq!(
            ui.cursor_item.as_ref().unwrap().count,
            64,
            "matching cursor merges the result up to max_stack"
        );
    }

    #[test]
    fn click_result_full_inventory_different_cursor_preserves_cursor() {
        // Regression: with a FULL inventory and a DIFFERENT item on the cursor, the
        // old code overwrote the cursor with the full result (conjuring it from
        // nowhere — an item dup) and dropped the cursor's own stack. The fix must
        // leave the cursor untouched when the result can't be delivered.
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        for _ in 0..36 {
            let _ = inv.add_item(ItemStack::new_block(crate::block::STONE, 64)); // fill every slot
        }
        ui.cursor_item = Some(ItemStack::new_block(crate::block::STONE, 10));
        ui.grid[0][0] = Some(ItemStack::new_block(crate::block::OAK_LOG, 1));
        ui.update_result();
        assert!(!ui.click_result(&mut inv), "nowhere for the planks to go");
        let cursor = ui.cursor_item.as_ref().expect("cursor must be preserved");
        assert!(
            matches!(cursor.item, Item::Block(b) if b == crate::block::STONE) && cursor.count == 10,
            "cursor keeps its original Stone x10 — no conjured result, no loss"
        );
    }

    #[test]
    fn click_result_that_cannot_be_placed_consumes_nothing() {
        // Audit 2026-09-27: a pickaxe on the cursor + a full inventory used to
        // consume the planks' log and delete the 4-plank result.
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        for _ in 0..36 {
            let _ = inv.add_item(ItemStack::new_block(crate::block::STONE, 64));
        }
        ui.grid[0][0] = Some(ItemStack::new_block(crate::block::OAK_LOG, 1));
        ui.update_result();
        assert!(ui.result.is_some(), "a log crafts planks");
        ui.cursor_item = Some(ItemStack::new_block(crate::block::DIRT, 3));
        assert!(!ui.click_result(&mut inv), "the craft is refused");
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(1), "the log is not consumed");
        assert!(ui.result.is_some(), "the result is still on offer");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(3), "cursor untouched");

        // Same with a stacking cursor whose overflow has nowhere to go.
        ui.cursor_item = Some(ItemStack::new_block(crate::block::OAK_PLANKS, 62));
        assert!(!ui.click_result(&mut inv), "2 fit the cursor but 2 would be lost");
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(1));
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(62));
    }

    #[test]
    fn click_empty_slot_with_empty_cursor_is_a_no_op() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        let ok = ui.click_armour_slot(ArmSlot::Leggings as usize, &mut slots);
        // Returning true here is harmless — the slot was empty so we
        // "picked up" nothing — assert state is unchanged.
        assert!(ok);
        assert!(ui.cursor_item.is_none());
        assert!(slots[ArmSlot::Leggings as usize].is_none());
    }

    #[test]
    fn invalid_armour_slot_index_returns_false() {
        let mut ui = CraftingUi::new();
        let mut slots = empty_slots();
        assert!(!ui.click_armour_slot(99, &mut slots));
    }

    // --- Crafting item-loss regressions (engine audit 2026-06-04, A) ---
    use crate::block;
    use crate::crafting::{Tool, ToolMaterial, ToolType};

    fn grid_cursor_count(ui: &CraftingUi, b: crate::block::BlockId) -> u32 {
        let mut n = 0u32;
        for r in 0..3 {
            for c in 0..3 {
                if let Some(s) = &ui.grid[r][c] {
                    if matches!(s.item, Item::Block(x) if x == b) { n += s.count as u32; }
                }
            }
        }
        if let Some(s) = &ui.cursor_item {
            if matches!(s.item, Item::Block(x) if x == b) { n += s.count as u32; }
        }
        n
    }

    #[test]
    fn multi_count_cursor_onto_occupied_grid_cell_loses_nothing() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 1));
        ui.cursor_item = Some(ItemStack::new_block(block::DIRT, 10));
        // Old behaviour placed 1 dirt and put the displaced stone on the cursor,
        // silently deleting the other 9 dirt.
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        assert_eq!(grid_cursor_count(&ui, block::DIRT), 10, "no dirt deleted");
        assert_eq!(grid_cursor_count(&ui, block::STONE), 1, "no stone deleted");
    }

    #[test]
    fn single_count_cursor_still_swaps_into_occupied_cell() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 1));
        ui.cursor_item = Some(ItemStack::new_block(block::DIRT, 1));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        // Swap: dirt into the cell, stone onto the cursor.
        assert!(matches!(ui.grid[0][0].as_ref().unwrap().item, Item::Block(b) if b == block::DIRT));
        assert!(matches!(ui.cursor_item.as_ref().unwrap().item, Item::Block(b) if b == block::STONE));
    }

    #[test]
    fn right_click_tops_up_matching_grid_cell_by_one() {
        // Minecraft: right-click adds one to a cell already holding the same
        // item; the cursor keeps the remainder. This is the click-to-stack /
        // batch-crafting path (left-click would dump the whole stack — see
        // left_click_merges_whole_stack_into_matching_grid_cell).
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 1));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), true);
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(2), "cell topped up to 2");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(4), "cursor keeps the other 4");
    }

    // ── Minecraft left/right-click semantics (2026-06-07) ──────────────────
    // Left = whole stack, Right = single item / half on pickup.

    #[test]
    fn left_click_drops_whole_stack_into_empty_grid_cell() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(5), "whole stack dropped");
        assert!(ui.cursor_item.is_none(), "cursor emptied");
    }

    #[test]
    fn right_click_drops_one_into_empty_grid_cell() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), true);
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(1), "one dropped");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(4), "cursor keeps 4");
    }

    #[test]
    fn left_click_merges_whole_stack_into_matching_grid_cell_up_to_max() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 60));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 10));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(64), "merged up to the 64 cap");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(6), "remainder stays on cursor");
    }

    #[test]
    fn right_click_empty_cursor_picks_up_half_from_grid_cell() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), true);
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(3), "picked up the ceil-half");
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(2), "left the floor-half");
    }

    #[test]
    fn left_click_empty_cursor_picks_up_whole_grid_cell() {
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(5), "picked up the whole stack");
        assert!(ui.grid[0][0].is_none(), "cell emptied");
    }

    #[test]
    fn right_click_holding_places_one_into_empty_inventory_slot() {
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_inventory_slot(9, &mut inv, true);
        assert_eq!(inv.slot(9).map(|s| s.count), Some(1), "one placed");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(4), "cursor keeps 4");
    }

    #[test]
    fn right_click_holding_adds_one_to_matching_inventory_slot() {
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        inv.set_slot(9, Some(ItemStack::new_block(block::STONE, 2)));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_inventory_slot(9, &mut inv, true);
        assert_eq!(inv.slot(9).map(|s| s.count), Some(3), "slot got one more");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(4), "cursor keeps 4");
    }

    #[test]
    fn right_click_empty_cursor_picks_up_half_from_inventory_slot() {
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        inv.set_slot(9, Some(ItemStack::new_block(block::STONE, 5)));
        ui.click_inventory_slot(9, &mut inv, true);
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(3), "picked up the ceil-half");
        assert_eq!(inv.slot(9).map(|s| s.count), Some(2), "left the floor-half");
    }

    #[test]
    fn left_click_holding_places_whole_stack_into_empty_inventory_slot() {
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_inventory_slot(9, &mut inv, false);
        assert_eq!(inv.slot(9).map(|s| s.count), Some(5), "whole stack placed");
        assert!(ui.cursor_item.is_none(), "cursor emptied");
    }

    #[test]
    fn same_item_single_cursor_into_occupied_grid_cell_stacks_not_swaps() {
        // A 1-count cursor of the SAME item used to swap (a visual no-op that
        // left the item on the cursor). It should now add to the cell so you
        // can click-to-stack one at a time. (Different-item swap still works —
        // see single_count_cursor_still_swaps_into_occupied_cell.)
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 1));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 1));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(2), "stacked to 2");
        assert!(ui.cursor_item.is_none(), "cursor emptied");
    }

    #[test]
    fn stacking_into_full_grid_cell_is_a_no_op_and_loses_nothing() {
        // A full cell (== max_stack) of the same item can't take more: the
        // click is a safe no-op (no swap that would strand the cursor stack).
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 64));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        ui.click_grid_slot(0, 0, &mut Inventory::new(), false);
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(64), "full cell unchanged");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(5), "cursor keeps all 5");
    }

    #[test]
    fn drag_distribute_drops_one_per_slot_and_conserves_count() {
        // #45 P3 RMB-drag — a carried stack of 5 painted across 3 empty slots
        // leaves one in each + 2 on the cursor; total is conserved.
        let mut ui = CraftingUi::new();
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 5));
        let mut inv = Inventory::new();
        for s in [9usize, 10, 11] {
            assert!(ui.drag_distribute_into_inventory(s, &mut inv));
        }
        for s in [9, 10, 11] {
            assert_eq!(inv.slot(s).map(|x| x.count), Some(1), "one stone in slot {s}");
        }
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(2), "2 left on cursor");
        // Total stone conserved (3 placed + 2 carried = 5).
        let in_slots: u32 = (9..12).filter_map(|s| inv.slot(s)).map(|x| x.count as u32).sum();
        assert_eq!(in_slots + 2, 5);
        // A different item already in a slot is skipped (no overwrite, no loss).
        inv.set_slot(12, Some(ItemStack::new_block(block::DIRT, 1)));
        assert!(!ui.drag_distribute_into_inventory(12, &mut inv));
        assert_eq!(inv.slot(12).map(|x| x.count), Some(1));
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(2), "cursor untouched on skip");
    }

    #[test]
    fn drag_gather_pulls_matching_into_cursor_and_conserves_count() {
        // #45 P3 LMB-drag — gather scattered stone into the cursor.
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        inv.set_slot(9, Some(ItemStack::new_block(block::STONE, 3)));
        inv.set_slot(10, Some(ItemStack::new_block(block::STONE, 4)));
        inv.set_slot(11, Some(ItemStack::new_block(block::DIRT, 9)));
        // Empty cursor adopts the first painted slot's item, then collects.
        assert!(ui.drag_gather_from_inventory(9, &mut inv));
        assert!(ui.drag_gather_from_inventory(10, &mut inv));
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(7), "3+4 gathered");
        assert!(inv.slot(9).is_none() && inv.slot(10).is_none());
        // A non-matching slot is skipped (dirt stays put).
        assert!(!ui.drag_gather_from_inventory(11, &mut inv));
        assert_eq!(inv.slot(11).map(|x| x.count), Some(9));
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(7), "cursor unchanged on skip");
    }

    #[test]
    fn close_with_full_inventory_keeps_items_and_stays_open() {
        let mut ui = CraftingUi::new();
        ui.open = true;
        ui.table = Some([0, 64, 0]);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 5));
        ui.cursor_item = Some(ItemStack::new_block(block::DIRT, 3));
        let mut inv = Inventory::new();
        for i in 0..36 {
            inv.set_slot(i, Some(ItemStack::new_tool(
                Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))));
        }
        let closed = ui.close(&mut inv, &mut [None; 4], &mut None);
        assert!(!closed, "can't close into a full inventory");
        assert!(ui.open, "UI stays open so the items aren't stranded");
        assert_eq!(ui.grid[0][0].as_ref().map(|s| s.count), Some(5), "grid item preserved");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(3), "cursor item preserved");
    }

    /// How many `Close` ops the screen has logged, draining its log.
    fn closes_logged(ui: &mut CraftingUi, inv: &Inventory) -> usize {
        ui.take_ops(inv, &[None; 4], &None)
            .iter()
            .filter(|l| matches!(l.op, crate::protocol::WireWindowOp::Click(WindowClick::Close)))
            .count()
    }

    /// C3a-fix-2 B-M1 — a forced close that can't return everything (a full
    /// bag, items in the grid, the table gone) logs and sends ONE `Close`, not
    /// one per frame: at 240 fps, over 100 ticks, one; then one more per
    /// change of the window, and none at all between ticks.
    #[test]
    fn a_stuck_forced_close_sends_at_most_one_close_per_digest_change() {
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        for i in 0..36 {
            inv.set_slot(i, Some(ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))));
        }
        let mut armour = [None; 4];
        ui.open_table_crafting([0, 64, 0], &inv, &armour, &None);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 5));
        let _ = closes_logged(&mut ui, &inv); // the open
        // 240 fps against 20 ticks a second: 12 frames to a tick.
        let mut closes = 0;
        for _tick in 0..100 {
            for frame in 0..12 {
                assert!(!ui.force_close(&mut inv, &mut armour, &mut None, frame == 0), "the bag is full: it stays open");
            }
            closes += closes_logged(&mut ui, &inv);
        }
        assert_eq!(closes, 1, "one Close, not one per frame");
        assert!(ui.open && ui.grid[0][0].is_some(), "nothing was lost");
        // The player makes room for part of it: the window changed, so the
        // next tick's retry goes (and it closes).
        inv.set_slot(0, None);
        assert!(!ui.force_close(&mut inv, &mut armour, &mut None, false), "not until a tick has run");
        assert_eq!(closes_logged(&mut ui, &inv), 0);
        assert!(ui.force_close(&mut inv, &mut armour, &mut None, true));
        assert_eq!(closes_logged(&mut ui, &inv), 1);
        assert!(!ui.open);
        // A refusal that moved something is retried on the next tick's change
        // only: one slot for two cells.
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        for i in 1..36 {
            inv.set_slot(i, Some(ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))));
        }
        ui.open_table_crafting([0, 64, 0], &inv, &armour, &None);
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 5));
        ui.grid[0][1] = Some(ItemStack::new_block(block::DIRT, 5));
        let _ = closes_logged(&mut ui, &inv);
        assert!(!ui.force_close(&mut inv, &mut armour, &mut None, true), "first try: one cell fits, the other stays");
        assert_eq!(closes_logged(&mut ui, &inv), 1, "the first refused Close is still sent");
        for _ in 0..20 {
            assert!(!ui.force_close(&mut inv, &mut armour, &mut None, true), "no change: no retry");
        }
        assert_eq!(closes_logged(&mut ui, &inv), 0);
    }

    #[test]
    fn a_refused_close_refreshes_the_result_shown() {
        // L2: room for one plank only. The close returns one cell, stays
        // open, and the result shown is the three planks' (not a table).
        let mut ui = CraftingUi::new();
        ui.open = true;
        let mut inv = Inventory::new();
        for i in 1..36 {
            inv.set_slot(i, Some(ItemStack::new_tool(Tool::new(ToolType::Pickaxe, ToolMaterial::Iron))));
        }
        inv.set_slot(0, Some(ItemStack::new_block(block::OAK_PLANKS, 63)));
        for (r, c) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            ui.grid[r][c] = Some(ItemStack::new_block(block::OAK_PLANKS, 1));
        }
        ui.update_result();
        let table = ui.result.clone().expect("four planks make a table");
        assert!(!ui.close(&mut inv, &mut [None; 4], &mut None));
        assert!(ui.open);
        assert_ne!(ui.result, Some(table), "the stale table is gone");
        assert_eq!(ui.result, window::recipe_output(&ui.grid, ui.station()));
    }

    #[test]
    fn close_with_room_returns_items_and_closes() {
        let mut ui = CraftingUi::new();
        ui.open = true;
        ui.grid[0][0] = Some(ItemStack::new_block(block::STONE, 5));
        ui.cursor_item = Some(ItemStack::new_block(block::DIRT, 3));
        let mut inv = Inventory::new();
        let closed = ui.close(&mut inv, &mut [None; 4], &mut None);
        assert!(closed);
        assert!(!ui.open);
        assert!(ui.grid[0][0].is_none() && ui.cursor_item.is_none());
        let total: u32 = inv.slots_iter().flatten().map(|s| s.count as u32).sum();
        assert_eq!(total, 8, "all items landed in the inventory");
    }

    #[test]
    fn click_inventory_slot_does_not_overflow_on_overfull_slot() {
        // A slot holding more than max_stack (legacy save, or the old chest
        // 255-cap bug) merged with a cursor used `existing + cursor` on u8 —
        // 250 + 50 overflows and panics in debug (engine audit A). Must be a
        // safe no-op: no room, cursor unchanged.
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        let mut overfull = ItemStack::new_block(block::STONE, 64);
        overfull.count = 250;
        inv.set_slot(9, Some(overfull));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 50));
        ui.click_inventory_slot(9, &mut inv, false);
        assert_eq!(inv.slot(9).map(|s| s.count), Some(250), "over-max slot unchanged");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(50), "cursor keeps its stack");
    }

    #[test]
    fn click_inventory_slot_merge_caps_at_max_and_keeps_remainder() {
        let mut ui = CraftingUi::new();
        let mut inv = Inventory::new();
        inv.set_slot(9, Some(ItemStack::new_block(block::STONE, 60)));
        ui.cursor_item = Some(ItemStack::new_block(block::STONE, 20));
        ui.click_inventory_slot(9, &mut inv, false);
        assert_eq!(inv.slot(9).map(|s| s.count), Some(64), "merged up to the 64 cap");
        assert_eq!(ui.cursor_item.as_ref().map(|s| s.count), Some(16), "remainder stays on cursor");
    }

    // ── Controller slot-cursor: pad_move / pad_activate ─────────────────
    use super::{pad_activate, pad_move, PadDir, PadSlot};
    use PadDir::{Down, Left, Right, Up};
    use PadSlot::{Armour, Grid, Inv, Result as ResultSlot};

    #[test]
    fn armour_column_up_down_clamps_at_helmet() {
        assert_eq!(pad_move(Armour(0), Up, true), Armour(0));
        assert_eq!(pad_move(Armour(0), Down, true), Armour(1));
        assert_eq!(pad_move(Armour(2), Down, true), Armour(3));
        assert_eq!(pad_move(Armour(0), Left, true), Armour(0), "left edge clamps");
    }

    #[test]
    fn armour_down_from_boots_enters_main_inventory() {
        assert_eq!(pad_move(Armour(3), Down, true), Inv(9));
        assert_eq!(pad_move(Armour(3), Down, false), Inv(9));
    }

    #[test]
    fn armour_right_enters_grid_row_clamped() {
        assert_eq!(pad_move(Armour(0), Right, true), Grid(0, 0));
        assert_eq!(pad_move(Armour(2), Right, true), Grid(2, 0));
        // 2×2 grid: boots row clamps to grid row 1.
        assert_eq!(pad_move(Armour(3), Right, false), Grid(1, 0));
    }

    #[test]
    fn grid_right_edge_reaches_result() {
        assert_eq!(pad_move(Grid(1, 2), Right, true), ResultSlot);
        assert_eq!(pad_move(Grid(0, 1), Right, false), ResultSlot, "2×2 right edge is col 1");
        assert_eq!(pad_move(Grid(0, 0), Right, true), Grid(0, 1), "interior moves stay in grid");
    }

    #[test]
    fn grid_left_edge_returns_to_armour() {
        assert_eq!(pad_move(Grid(0, 0), Left, true), Armour(0));
        assert_eq!(pad_move(Grid(2, 0), Left, true), Armour(2));
        assert_eq!(pad_move(Grid(1, 1), Left, true), Grid(1, 0));
    }

    #[test]
    fn grid_down_from_bottom_row_lands_in_main_inventory_column_mapped() {
        // Grid col c maps to inventory col 3+c (grid sits centre-left above).
        assert_eq!(pad_move(Grid(2, 0), Down, true), Inv(9 + 3));
        assert_eq!(pad_move(Grid(2, 2), Down, true), Inv(9 + 5));
        assert_eq!(pad_move(Grid(1, 1), Down, false), Inv(9 + 4), "2×2 bottom row is row 1");
        assert_eq!(pad_move(Grid(0, 0), Down, true), Grid(1, 0), "interior moves stay in grid");
    }

    #[test]
    fn result_left_returns_to_grid_and_down_to_inventory() {
        assert_eq!(pad_move(ResultSlot, Left, true), Grid(1, 2));
        assert_eq!(pad_move(ResultSlot, Left, false), Grid(0, 1));
        assert_eq!(pad_move(ResultSlot, Down, true), Inv(9 + 8));
        assert_eq!(pad_move(ResultSlot, Up, true), ResultSlot, "up/right clamp");
        assert_eq!(pad_move(ResultSlot, Right, true), ResultSlot);
    }

    #[test]
    fn main_rows_move_up_down_within_inventory() {
        assert_eq!(pad_move(Inv(9 + 4), Down, true), Inv(9 + 13));
        assert_eq!(pad_move(Inv(9 + 13), Down, true), Inv(9 + 22));
        assert_eq!(pad_move(Inv(9 + 22), Up, true), Inv(9 + 13));
        assert_eq!(pad_move(Inv(9 + 13), Up, true), Inv(9 + 4));
    }

    #[test]
    fn main_row2_down_reaches_hotbar_same_column() {
        assert_eq!(pad_move(Inv(9 + 18 + 4), Down, true), Inv(4));
        assert_eq!(pad_move(Inv(9 + 18), Down, true), Inv(0));
        assert_eq!(pad_move(Inv(9 + 18 + 8), Down, true), Inv(8));
    }

    #[test]
    fn hotbar_up_returns_to_main_row2_same_column() {
        assert_eq!(pad_move(Inv(4), Up, true), Inv(9 + 18 + 4));
        assert_eq!(pad_move(Inv(0), Up, true), Inv(9 + 18));
    }

    #[test]
    fn hotbar_left_right_clamp_and_down_stays() {
        assert_eq!(pad_move(Inv(0), Left, true), Inv(0));
        assert_eq!(pad_move(Inv(8), Right, true), Inv(8));
        assert_eq!(pad_move(Inv(3), Right, true), Inv(4));
        assert_eq!(pad_move(Inv(3), Down, true), Inv(3));
    }

    #[test]
    fn main_row0_up_routes_to_armour_grid_or_result_by_column() {
        // Left edge (cols 0-1) → armour column.
        assert_eq!(pad_move(Inv(9), Up, true), Armour(3));
        assert_eq!(pad_move(Inv(9 + 1), Up, true), Armour(3));
        // Middle (cols 2-6) → grid bottom row, column-mapped + clamped.
        assert_eq!(pad_move(Inv(9 + 2), Up, true), Grid(2, 0));
        assert_eq!(pad_move(Inv(9 + 4), Up, true), Grid(2, 1));
        assert_eq!(pad_move(Inv(9 + 6), Up, true), Grid(2, 2));
        assert_eq!(pad_move(Inv(9 + 6), Up, false), Grid(1, 1), "2×2 clamps col");
        // Right edge (cols 7-8) → result.
        assert_eq!(pad_move(Inv(9 + 7), Up, true), ResultSlot);
        assert_eq!(pad_move(Inv(9 + 8), Up, true), ResultSlot);
    }

    #[test]
    fn main_rows_left_right_clamp_at_row_edges() {
        assert_eq!(pad_move(Inv(9), Left, true), Inv(9), "row 0 left edge clamps");
        assert_eq!(pad_move(Inv(9 + 8), Right, true), Inv(9 + 8), "row 0 right edge clamps");
        assert_eq!(pad_move(Inv(9 + 9), Left, true), Inv(9 + 9), "row 1 left edge clamps (no wrap)");
    }

    #[test]
    fn every_move_stays_in_bounds() {
        // Exhaustive sweep: from every reachable slot, every direction, both
        // grid sizes — the cursor must always land on a valid slot.
        let mut all: Vec<PadSlot> = Vec::new();
        for i in 0..4 {
            all.push(Armour(i));
        }
        for r in 0..3 {
            for c in 0..3 {
                all.push(Grid(r, c));
            }
        }
        all.push(ResultSlot);
        for i in 0..36 {
            all.push(Inv(i));
        }
        let valid = |s: PadSlot, g: usize| match s {
            Armour(i) => i < 4,
            Grid(r, c) => r < g && c < g,
            ResultSlot => true,
            Inv(i) => i < 36,
        };
        for &is_table in &[false, true] {
            let g = if is_table { 3 } else { 2 };
            for &slot in &all {
                // Skip start positions that aren't valid for this grid size.
                if !valid(slot, 3) {
                    continue;
                }
                for &dir in &[Up, Down, Left, Right] {
                    let next = pad_move(slot, dir, is_table);
                    assert!(
                        valid(next, g.max(if valid(slot, g) { g } else { 3 })),
                        "pad_move({slot:?}, {dir:?}, is_table={is_table}) → {next:?} out of bounds"
                    );
                }
            }
        }
    }

    #[test]
    fn pad_activate_maps_to_click_targets() {
        assert_eq!(pad_activate(Grid(1, 2), false), ClickTarget::GridSlot(1, 2, false));
        assert_eq!(pad_activate(Grid(0, 0), true), ClickTarget::GridSlot(0, 0, true));
        assert_eq!(pad_activate(Inv(13), false), ClickTarget::InventorySlot(13, false));
        assert_eq!(pad_activate(Inv(5), true), ClickTarget::InventorySlot(5, true));
        assert_eq!(pad_activate(ResultSlot, false), ClickTarget::ResultSlot);
        assert_eq!(pad_activate(ResultSlot, true), ClickTarget::ResultSlot, "no right-click semantics on result");
        assert_eq!(pad_activate(Armour(2), false), ClickTarget::ArmourSlot(2));
        assert_eq!(pad_activate(Armour(2), true), ClickTarget::ArmourSlot(2));
    }

    #[test]
    fn pad_focus_resets_on_open_and_close() {
        let mut ui = CraftingUi::new();
        assert_eq!(ui.pad_focus, None);
        ui.pad_focus = Some(PadSlot::start());
        ui.open_player_crafting(&Inventory::new(), &[None; 4], &None);
        assert_eq!(ui.pad_focus, None, "opening resets the pad cursor");
        ui.pad_focus = Some(Grid(0, 0));
        let mut inv = Inventory::new();
        assert!(ui.close(&mut inv, &mut [None; 4], &mut None));
        assert_eq!(ui.pad_focus, None, "closing resets the pad cursor");
    }

    #[test]
    fn pad_start_is_hotbar_slot_zero() {
        assert_eq!(PadSlot::start(), Inv(0));
    }

    // ── Recipe-book autofill (2026-06-12) ──────────────────────────────────
    use crate::crafting_catalogue;

    /// Find a catalogue card by name (tests rely on stable generated names).
    fn card_named(name: &str) -> &'static crafting_catalogue::RecipeCard {
        crafting_catalogue::all_cards()
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no card named {name}"))
    }

    #[test]
    fn autofill_lays_the_grid_and_produces_the_cards_output() {
        // Iron Pickaxe: 3 IronIngot + 2 Stick. Stock exactly that.
        let card = card_named("Iron Pickaxe");
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        let mut inv = Inventory::new();
        inv.set_slot(0, Some(ItemStack::new_material(crate::item::MaterialId::IronIngot, 3)));
        inv.set_slot(1, Some(ItemStack::new_material(crate::item::MaterialId::Stick, 2)));

        assert!(ui.autofill_from_example(&card.example_grid, &mut inv));
        // Grid now equals the example → the live matcher yields the output.
        let mut craft_grid = [[CraftSlot::Empty; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                if let Some(s) = &ui.grid[r][c] {
                    craft_grid[r][c] = CraftSlot::from_item(&s.item);
                }
            }
        }
        assert_eq!(
            format!("{:?}", crate::crafting::match_recipe(&craft_grid)),
            format!("{:?}", Some(card.output.clone())),
            "autofilled grid must produce the card output",
        );
        // Ingredients consumed.
        assert_eq!(inv.count_material(crate::item::MaterialId::IronIngot), 0);
        assert_eq!(inv.count_material(crate::item::MaterialId::Stick), 0);
    }

    #[test]
    fn autofill_fails_and_takes_nothing_when_short() {
        let card = card_named("Iron Pickaxe");
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        let mut inv = Inventory::new();
        // Only 1 iron — not enough (needs 3).
        inv.set_slot(0, Some(ItemStack::new_material(crate::item::MaterialId::IronIngot, 1)));
        inv.set_slot(1, Some(ItemStack::new_material(crate::item::MaterialId::Stick, 2)));

        assert!(!ui.autofill_from_example(&card.example_grid, &mut inv));
        // Nothing taken — items still in inventory, grid empty.
        assert_eq!(inv.count_material(crate::item::MaterialId::IronIngot), 1);
        assert_eq!(inv.count_material(crate::item::MaterialId::Stick), 2);
        assert!(ui.grid.iter().flatten().all(|c| c.is_none()), "grid must be empty on failure");
    }

    #[test]
    fn autofill_returns_prior_grid_contents_to_inventory() {
        let card = card_named("Crafting Table"); // 4 oak planks
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        // Pre-existing junk in the grid that must be returned, not lost.
        ui.grid[2][2] = Some(ItemStack::new_block(crate::block::DIRT, 5));
        let mut inv = Inventory::new();
        inv.set_slot(0, Some(ItemStack::new_block(crate::block::OAK_PLANKS, 4)));

        assert!(ui.autofill_from_example(&card.example_grid, &mut inv));
        // The 5 dirt came back into the inventory.
        let dirt: u32 = (0..36)
            .filter_map(|i| inv.slot(i))
            .filter(|s| matches!(s.item, Item::Block(b) if b == crate::block::DIRT))
            .map(|s| s.count as u32)
            .sum();
        assert_eq!(dirt, 5, "prior grid contents must return to inventory");
    }

    /// Tier 3 S8a (W §1, owner 2026-12-03): the Gas Works is 4 iron blocks, 2 glass, 2 copper ingots and a
    /// Bloomery, shaped. The card's grid is the matcher's one data line; the recipe book's real fill lays it
    /// from a bag holding exactly the bill, and the result is one Gas Works with the bag emptied. Iron
    /// INGOTS in the corners (the owner's possible switch, not taken), every one-cell near miss, a furnace
    /// for the Bloomery and glass panes make nothing at all.
    #[test]
    fn the_gas_works_recipe_fills_from_its_card_and_refuses_a_near_miss() {
        use crate::crafting_catalogue::{CraftStation, RecipeCategory};
        use crate::item::MaterialId;
        let card = card_named("Gas Works");
        let i = CraftSlot::Block(crate::block::IRON_BLOCK);
        let g = CraftSlot::Block(crate::block::GLASS);
        let k = CraftSlot::Material(MaterialId::CopperIngot);
        let b = CraftSlot::Block(crate::block::BLOOMERY);
        let full = [[i, g, i], [k, b, k], [i, g, i]];
        assert_eq!(card.example_grid, full, "the card shows the recipe");
        assert_eq!(card.example_grid, crate::crafting::GAS_WORKS_PATTERN, "one data line");
        // The bill is counted from the same line (S8a diff review, minor): the four iron blocks, two glass, two
        // copper ingots and the Bloomery, and a switch of the corners to iron ingots would move the bill with it.
        let bill = |ings: &[crate::crafting_catalogue::RecipeIngredient]| ings.iter().map(|i| (i.item.clone(), i.count, i.fuzzy)).collect::<Vec<_>>();
        assert_eq!(bill(&card.ingredients), bill(&crate::crafting_catalogue::bill_of_grid(&crate::crafting::GAS_WORKS_PATTERN)), "the bill is the pattern's");
        assert_eq!(
            bill(&card.ingredients),
            vec![
                (crate::item::Item::Block(crate::block::IRON_BLOCK), 4, None),
                (crate::item::Item::Block(crate::block::GLASS), 2, None),
                (crate::item::Item::Material(MaterialId::CopperIngot), 2, None),
                (crate::item::Item::Block(crate::block::BLOOMERY), 1, None),
            ]
        );
        let ingot = CraftSlot::Material(MaterialId::IronIngot);
        assert_eq!(
            bill(&crate::crafting_catalogue::bill_of_grid(&[[ingot, g, ingot], [k, b, k], [ingot, g, ingot]]))[0],
            (crate::item::Item::Material(MaterialId::IronIngot), 4, None),
            "the corners' item is what the bill counts"
        );
        assert_eq!(card.station, CraftStation::Workbench);
        assert_eq!(card.category, RecipeCategory::Stations);
        // The real fill, from a bag holding exactly the bill.
        let mut ui = CraftingUi::new();
        ui.table = Some([0, 64, 0]);
        let mut inv = Inventory::new();
        inv.set_slot(0, Some(ItemStack::new_block(crate::block::IRON_BLOCK, 4)));
        inv.set_slot(1, Some(ItemStack::new_block(crate::block::GLASS, 2)));
        inv.set_slot(2, Some(ItemStack::new_material(MaterialId::CopperIngot, 2)));
        inv.set_slot(3, Some(ItemStack::new_block(crate::block::BLOOMERY, 1)));
        assert!(ui.autofill_from_example(&card.example_grid, &mut inv), "the card fills");
        let mut laid = [[CraftSlot::Empty; 3]; 3];
        for (r, row) in ui.grid.iter().enumerate() {
            for (c, s) in row.iter().enumerate() {
                if let Some(s) = s {
                    laid[r][c] = CraftSlot::from_item(&s.item);
                }
            }
        }
        assert_eq!(laid, full, "the fill lays the pattern");
        assert_eq!(format!("{:?}", crate::crafting::match_recipe(&laid)), format!("{:?}", Some(ItemStack::new_block(crate::block::GAS_WORKS, 1))));
        assert!((0..36).all(|s| inv.slot(s).is_none()), "the bill is exactly what the grid takes");
        let makes_anything = |g: &[[CraftSlot; 3]; 3]| crate::crafting::match_recipe(g).is_some();
        let ingot = CraftSlot::Material(MaterialId::IronIngot);
        assert!(!makes_anything(&[[ingot, g, ingot], [k, b, k], [ingot, g, ingot]]), "iron ingots in the corners");
        for r in 0..3 {
            for c in 0..3 {
                let mut less = full;
                less[r][c] = CraftSlot::Empty;
                assert!(!makes_anything(&less), "({r}, {c}) empty");
            }
        }
        assert!(!makes_anything(&[[i, g, i], [k, CraftSlot::Block(crate::block::FURNACE), k], [i, g, i]]), "a furnace, not a Bloomery");
        let pane = CraftSlot::Block(crate::block::GLASS_PANE);
        assert!(!makes_anything(&[[i, pane, i], [k, b, k], [i, pane, i]]), "glass panes");
    }

    /// Tier 3 S9-1 — the Foundation Stone (shown as the Cornerstone) and the Keystone: each card's grid is the
    /// matcher's one data line, the recipe book's real fill lays it from a bag holding exactly the bill, and
    /// every one-cell near miss makes nothing. The Keystone takes any dye and a diamond, an amethyst or a copper
    /// ingot at its core, and never a Satori; the card's fuzzy bill counts a red dye and a diamond as held.
    #[test]
    fn the_cornerstone_and_keystone_recipes_fill_from_their_cards_and_refuse_a_near_miss() {
        use crate::crafting_catalogue::{CraftStation, RecipeCategory};
        use crate::item::MaterialId;
        let makes = |g: &[[CraftSlot; 3]; 3]| crate::crafting::match_recipe(g).map(|s| format!("{:?}", s.item));
        let laid_of = |ui: &CraftingUi| {
            let mut laid = [[CraftSlot::Empty; 3]; 3];
            for (r, row) in ui.grid.iter().enumerate() {
                for (c, s) in row.iter().enumerate() {
                    if let Some(s) = s {
                        laid[r][c] = CraftSlot::from_item(&s.item);
                    }
                }
            }
            laid
        };
        for (name, block, pattern, bag) in [
            (
                "Cornerstone",
                crate::block::WORK_STONE,
                crate::crafting::WORK_STONE_PATTERN,
                vec![ItemStack::new_block(crate::block::COBBLESTONE, 4), ItemStack::new_block(crate::block::BLUEPRINT_PAPER, 1)],
            ),
            (
                "Keystone",
                crate::block::WORK_KEYSTONE,
                crate::crafting::WORK_KEYSTONE_PATTERN,
                vec![
                    ItemStack::new_block(crate::block::COBBLESTONE, 4),
                    ItemStack::new_material(MaterialId::BlueDye, 1),
                    ItemStack::new_material(MaterialId::CopperIngot, 1),
                ],
            ),
        ] {
            let card = card_named(name);
            assert_eq!(card.example_grid, pattern, "{name}: one data line");
            assert_eq!(card.output, ItemStack::new_block(block, 1), "{name}: makes one");
            assert_eq!(card.station, CraftStation::Workbench, "{name}");
            assert_eq!(card.category, RecipeCategory::Building, "{name}");
            let mut ui = CraftingUi::new();
            ui.table = Some([0, 64, 0]);
            let mut inv = Inventory::new();
            for (s, st) in bag.iter().enumerate() {
                inv.set_slot(s, Some(st.clone()));
            }
            assert!(ui.autofill_from_example(&card.example_grid, &mut inv), "{name}: the card fills");
            let laid = laid_of(&ui);
            assert_eq!(laid, pattern, "{name}: the fill lays the pattern");
            assert_eq!(makes(&laid), Some(format!("{:?}", Item::Block(block))), "{name}");
            assert!((0..36).all(|s| inv.slot(s).is_none()), "{name}: the bill is exactly what the grid takes");
            for r in 0..3 {
                for c in 0..3 {
                    if pattern[r][c] != CraftSlot::Empty {
                        let mut less = pattern;
                        less[r][c] = CraftSlot::Empty;
                        assert_eq!(makes(&less), None, "{name}: ({r}, {c}) empty");
                    }
                }
            }
        }
        // The Keystone's dye and core.
        let c = CraftSlot::Block(crate::block::COBBLESTONE);
        let keystone = |d: CraftSlot, k: CraftSlot| [[c, d, c], [c, k, c], [CraftSlot::Empty; 3]];
        let dye = |m| CraftSlot::Material(m);
        for d in crate::item::DYES {
            for k in crate::crafting::KEYSTONE_CORES {
                assert_eq!(makes(&keystone(dye(d), dye(k))), Some(format!("{:?}", Item::Block(crate::block::WORK_KEYSTONE))), "{d:?} {k:?}");
            }
        }
        assert_eq!(makes(&keystone(dye(MaterialId::RedDye), dye(MaterialId::Satori))), None, "never a Satori");
        assert_eq!(makes(&keystone(dye(MaterialId::RedDye), dye(MaterialId::IronIngot))), None, "an iron ingot is no core");
        assert_eq!(makes(&keystone(dye(MaterialId::Diamond), dye(MaterialId::Diamond))), None, "a dye at the top");
        let stone = CraftSlot::Block(crate::block::STONE);
        assert_eq!(makes(&[[stone, dye(MaterialId::RedDye), stone], [stone, dye(MaterialId::Diamond), stone], [CraftSlot::Empty; 3]]), None, "stone is not cobblestone");
        // Shifted down a row, it is the same recipe.
        assert!(makes(&[[CraftSlot::Empty; 3], [c, dye(MaterialId::RedDye), c], [c, dye(MaterialId::Amethyst), c]]).is_some(), "anywhere in the grid");
        // The card's fuzzy bill: a red dye and a diamond count as held.
        let card = card_named("Keystone");
        let mut inv = Inventory::new();
        inv.set_slot(0, Some(ItemStack::new_block(crate::block::COBBLESTONE, 4)));
        inv.set_slot(1, Some(ItemStack::new_material(MaterialId::RedDye, 1)));
        inv.set_slot(2, Some(ItemStack::new_material(MaterialId::Diamond, 1)));
        assert!(crate::crafting_catalogue::can_craft(&inv, card), "a red dye and a diamond satisfy the bill");
        inv.set_slot(2, Some(ItemStack::new_material(MaterialId::Satori, 1)));
        assert!(!crate::crafting_catalogue::can_craft(&inv, card), "a Satori does not");
    }
}

#[cfg(test)]
#[path = "craft_ui_phone_tests.rs"]
mod phone_tests;

#[cfg(test)]
#[path = "craft_ui_panel_tests.rs"]
mod panel_tests;

#[cfg(test)]
mod icon_tests {
    use super::*;

    /// Every shape one `paint_item_icon` call puts down for `stack`, with no atlas
    /// icons available (a headless pass).
    fn shapes_of(stack: &ItemStack) -> Vec<egui::epaint::Shape> {
        let ctx = egui::Context::default();
        let reg = BlockRegistry::new();
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(48.0, 48.0));
            paint_item_icon(&painter, rect, stack, &reg, &NoIcons);
        });
        out.shapes.into_iter().map(|s| s.shape).collect()
    }

    /// The fill colours of every filled rect in `shapes`.
    fn fills(shapes: &[egui::epaint::Shape]) -> Vec<egui::Color32> {
        fn walk(s: &egui::epaint::Shape, out: &mut Vec<egui::Color32>) {
            match s {
                egui::epaint::Shape::Rect(r) => out.push(r.fill),
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        shapes.iter().for_each(|s| walk(s, &mut out));
        out
    }

    #[test]
    fn the_lantern_icon_is_a_drawn_lantern_not_a_texture_layer() {
        // A stone's icon is its atlas layer: with no atlas, nothing is drawn.
        assert!(shapes_of(&ItemStack::new_block(crate::block::STONE, 1)).is_empty());
        // The lantern is painted: a frame, a lit window and a grey cap, with a handle.
        let lantern = shapes_of(&ItemStack::new_block(crate::block::LANTERN, 1));
        assert!(lantern.len() >= 4, "a frame, a window, a cap and a handle: {} shapes", lantern.len());
        let colours = fills(&lantern);
        let lit = |c: &egui::Color32| c.r() > 200 && c.g() > 170 && c.b() < 140;
        assert!(colours.iter().any(lit), "a lit yellow window: {colours:?}");
        // And it is not the old icon, the black fill of the lid layer (34, 34, 40).
        assert!(!colours.iter().all(|c| *c == egui::Color32::from_rgb(34, 34, 40)));
    }
}
