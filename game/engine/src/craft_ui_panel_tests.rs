//! Drive the actual touch path including pointer lift, scroll inertia and
//! clipping. No mouse wheel, hardware keys or controller are available.
use super::*;
use crate::chest::{ChestData, ChestTier};
use crate::container_window::ContainerClick;
use crate::egui_integration::{configure_style_for, touch_events};
use crate::furnace::{ClickMode, FurnaceData, SlotKind};
use crate::furnace_ui::FurnaceUiOutcome;
use crate::inventory_explorer::{ExplorerCategory, ExplorerEntry, ExplorerOutcome, ExplorerState};
use crate::item::MaterialId;
use crate::recipe_book_ui::RecipeBookAction;
use crate::screen::ViewportRect;

const SCREENS: [(egui::Vec2, f32); 7] = [
    (egui::vec2(800.0, 360.0), 3.0),
    (egui::vec2(360.0, 640.0), 3.0),
    (egui::vec2(1024.0, 768.0), 2.0),
    (egui::vec2(768.0, 1024.0), 2.0),
    (egui::vec2(580.0, 320.0), 3.0),
    (egui::vec2(768.0, 576.0), 2.0),
    (egui::vec2(766.0, 336.0), 3.0),
];

struct Screen<F> {
    ctx: egui::Context,
    bounds: egui::Rect,
    viewport: ViewportRect,
    draw: F,
    out: egui::FullOutput,
}

impl<T, F: FnMut(&egui::Context, &ViewportRect) -> T> Screen<F> {
    fn new(size: egui::Vec2, ppp: f32, draw: F) -> Self {
        let ctx = egui::Context::default();
        configure_style_for(&ctx, true);
        ctx.set_pixels_per_point(ppp);
        let mut screen = Self {
            ctx,
            bounds: egui::Rect::from_min_size(egui::Pos2::ZERO, size),
            viewport: ViewportRect::full((size.x * ppp) as u32, (size.y * ppp) as u32),
            draw,
            out: Default::default(),
        };
        for frame in touch_events::tap(egui::pos2(1.0, 1.0)) {
            screen.frame(frame);
        }
        for _ in 0..6 {
            screen.frame(vec![]);
        }
        screen
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> T {
        let input = egui::RawInput {
            screen_rect: Some(self.bounds),
            events,
            ..Default::default()
        };
        let mut result = None;
        self.out = self
            .ctx
            .run_ui(input, |root| result = Some((self.draw)(root.ctx(), &self.viewport)));
        result.unwrap()
    }

    fn tap(&mut self, at: egui::Pos2) -> T {
        let mut result = None;
        for events in touch_events::tap(at) {
            result = Some(self.frame(events));
        }
        self.frame(vec![]);
        result.unwrap()
    }

    fn drawn_text<'a>(&'a self, label: &'a str) -> impl Iterator<Item = (egui::Rect, egui::Rect)> + 'a {
        self.out.shapes.iter().filter_map(move |shape| {
            let egui::Shape::Text(text) = &shape.shape else { return None };
            (text.galley.text() == label)
                .then(|| (text.galley.rect.translate(text.pos.to_vec2()), shape.clip_rect))
        })
    }

    fn text(&self, label: &str) -> Option<egui::Pos2> {
        self.drawn_text(label).find_map(|(rect, clip)| {
            (self.bounds.contains_rect(rect) && clip.contains_rect(rect)).then_some(rect.center())
        })
    }

    fn shown(&self, label: &str) -> egui::Pos2 {
        self.text(label).unwrap_or_else(|| {
            let drawn: Vec<_> = self.drawn_text(label).collect();
            panic!("missing or clipped {label:?} at {:?}; drawn bounds and clip: {drawn:?}", self.bounds);
        })
    }

    /// The scroll body includes the centre of these panels. Keep the
    /// drag entirely within the viewport and check it never activates a row.
    fn reveal(&mut self, label: &str, idle: impl Fn(&T) -> bool) -> egui::Pos2 {
        for _ in 0..12 {
            if let Some(at) = self.text(label) {
                return at;
            }
            let centre = self.bounds.center();
            // On a tablet the capped Plan panel can be much shorter than
            // the screen. Start inside its body, away from the lower margin.
            let drag_height = self.bounds.height().min(520.0);
            let distance = self.drawn_text(label).next().map_or(drag_height * 0.4, |(rect, clip)| {
                // A previous swipe can leave the sought label above the clip.
                // Scroll back towards its centre in that case.
                ((rect.center().y - clip.center().y) * 0.6).clamp(-drag_height * 0.4, drag_height * 0.4)
            });
            let from = centre + egui::vec2(0.0, distance * 0.6);
            let to = centre - egui::vec2(0.0, distance * 0.4);
            for events in touch_events::drag(from, to, 9) {
                assert!(idle(&self.frame(events)), "drag triggered a row");
            }
            for _ in 0..32 {
                self.frame(vec![]);
            }
        }
        self.shown(label)
    }

    /// The centre of the final slot in the first or final fully visible
    /// row. Every column of that row must be visible and tappable.
    fn last_column(&self, first: bool) -> egui::Pos2 {
        let mut slots: Vec<_> = self
            .out
            .shapes
            .iter()
            .filter_map(|s| {
                let egui::Shape::Rect(r) = &s.shape else { return None };
                (r.fill == SLOT_BG
                    && r.rect.width() <= 46.1
                    && s.clip_rect.contains_rect(r.rect)
                    && self.bounds.contains_rect(r.rect))
                .then_some(r.rect)
            })
            .collect();
        slots.sort_by(|a, b| a.top().total_cmp(&b.top()).then(a.left().total_cmp(&b.left())));
        let row = if first {
            slots[0].top()
        } else {
            slots.last().unwrap().top()
        };
        let row: Vec<_> = slots.iter().filter(|s| (s.top() - row).abs() < 1.0).collect();
        assert_eq!(row.len(), 9, "{:?} {row:?}", self.bounds);
        row[8].center()
    }
}

#[test]
fn plan_choices_follow_the_full_quote_and_cancel_stays_within_reach() {
    use crate::hud_ui::{BuildChoice, draw_build_choice};
    let long_quote = "10 stone, 20 cobblestone, 9 oak planks, 4 logs, 1 hearth. ".repeat(18);
    for (size, ppp) in SCREENS {
        let mut screen = Screen::new(size, ppp, |ctx, vp| {
            draw_build_choice(ctx, vp, 0, "Quarry station", Some(&long_quote), None)
        });
        let back = screen.shown("Cancel");
        assert!(screen.text("Build it automatically").is_none());
        let auto = screen.reveal("Build it automatically", |c| *c == BuildChoice::None);
        assert_eq!(screen.tap(auto), BuildChoice::Auto, "{size:?}");
        let layers = screen.reveal("Guide me — layer by layer", |c| *c == BuildChoice::None);
        assert_eq!(screen.tap(layers), BuildChoice::GuideLayers, "{size:?}");
        assert_eq!(screen.shown("Cancel"), back);
        assert_eq!(screen.tap(back), BuildChoice::Cancel);
    }
}

#[test]
fn touch_chest_transfers_from_the_ninth_column_in_both_directions_without_a_stop_offer() {
    let mut chest = ChestData::for_tier(ChestTier::Satori);
    chest.slots[8] = Some(ItemStack::new_material(MaterialId::Coal, 10));
    let mut inv = Inventory::new();
    inv.set_slot(35, Some(ItemStack::new_material(MaterialId::Coal, 9)));
    for (size, ppp) in SCREENS {
        let mut screen = Screen::new(size, ppp, |ctx, vp| {
            crate::chest_ui::show_chest_dialog(ctx, &chest, &inv, (5, 65, 7), 0, vp, &[], None, None)
        });
        let close = screen.shown("Close");
        let whole = screen.shown("Move whole stacks");
        let top = screen.last_column(true);
        // A press held past the long-touch threshold (including the
        // hover tooltip and the eventual lift) must not move anything.
        for events in std::iter::once(touch_events::start(top))
            .chain((0..65).map(|_| vec![]))
            .chain([touch_events::end(top), vec![]])
        {
            let idle = screen.frame(events);
            assert!(idle.clicks.is_empty() && !idle.close_requested, "hold at {size:?}");
        }
        let take = screen.tap(top);
        assert_eq!(
            take.clicks,
            [ContainerClick::Withdraw { slot: 8, all: false }],
            "{size:?}"
        );
        assert!(screen.tap(whole).clicks.is_empty());
        screen.reveal("Take all", |r| r.clicks.is_empty() && !r.close_requested);
        assert_eq!(screen.shown("Close"), close);
        assert_eq!(screen.shown("Move whole stacks"), whole);
        let bottom = screen.last_column(false);
        assert!(
            screen.shown("9").distance(bottom) < 32.0,
            "the last inventory row at {size:?}"
        );
        let put = screen.tap(bottom);
        assert_eq!(
            put.clicks,
            [ContainerClick::Deposit { slot: 35, all: true }],
            "{size:?}"
        );
        assert!(screen.tap(screen.shown("Close")).close_requested);
    }
}

#[test]
fn touch_furnace_reaches_the_last_hotbar_slot_and_keeps_close_in_view() {
    let mut inv = Inventory::new();
    inv.set_slot(8, Some(ItemStack::new_material(MaterialId::Coal, 10)));
    let reg = BlockRegistry::new();
    let data = FurnaceData::default();
    let keys = crate::keybindings::Bindings::default();
    for (size, ppp) in SCREENS {
        let mut screen = Screen::new(size, ppp, |ctx, vp| {
            crate::furnace_ui::draw_furnace_ui(ctx, vp, 0, &data, &reg, &NoIcons, &keys, false, &inv)
        });
        let close = screen.shown("Close");
        screen.tap(screen.shown("Move whole stacks"));
        screen.reveal("10", |action| *action == FurnaceUiOutcome::InProgress);
        assert_eq!(screen.shown("Close"), close);
        let result = screen.tap(screen.last_column(false));
        assert_eq!(
            result,
            FurnaceUiOutcome::SlotClick {
                kind: SlotKind::Fuel,
                mode: ClickMode::Stack,
                from: 8
            },
            "{size:?}"
        );
        assert_eq!(screen.tap(close), FurnaceUiOutcome::Closed);
    }
}

#[test]
fn touch_catalogues_scroll_to_the_last_entry_and_keep_back_pinned() {
    let reg = BlockRegistry::new();
    let inv = Inventory::new();
    let entries: Vec<_> = (1..=20)
        .map(|i| ExplorerEntry {
            label: format!("Coal {i}"),
            category: ExplorerCategory::Materials,
            item: Item::Material(MaterialId::Coal),
        })
        .collect();
    for (size, ppp) in SCREENS {
        let mut state = ExplorerState::new();
        let mut explorer = Screen::new(size, ppp, |ctx, vp| {
            crate::inventory_explorer::draw_inventory_explorer(ctx, vp, 0, true, &inv, &reg, &mut state, &entries)
        });
        let back = explorer.shown("Back");
        let last = explorer.reveal("Coal 20", |r| matches!(r, ExplorerOutcome::InProgress));
        assert_eq!(explorer.shown("Back"), back);
        let ExplorerOutcome::GiveToInventory(stack) = explorer.tap(last) else {
            panic!("tap missed at {size:?}")
        };
        assert_eq!(stack, ItemStack::new_material(MaterialId::Coal, 1));
        assert!(matches!(explorer.tap(back), ExplorerOutcome::Closed));

        let mut craft = CraftingUi::new();
        craft.open_book_uses((0..20).collect());
        let mut book = Screen::new(size, ppp, |ctx, vp| {
            crate::recipe_book_ui::draw_recipe_book(ctx, vp, 0, &mut craft, &inv, &reg)
        });
        let back = book.shown("Back");
        let last = book.reveal(&crate::crafting_catalogue::all_cards()[19].name, |r| {
            *r == RecipeBookAction::None
        });
        assert_eq!(book.shown("Back"), back);
        assert_eq!(book.tap(last), RecipeBookAction::Fill(19));
        assert_eq!(book.tap(back), RecipeBookAction::Close);
    }
}

#[test]
fn wood_is_read_only_in_survival_and_the_recipe_stock_label_fits_on_touch_screens() {
    use crate::{block, crafting_catalogue, inventory_explorer};
    let reg = BlockRegistry::new();
    let entries = inventory_explorer::enumerate_all_items(&reg);
    let mut inv = Inventory::new();
    inv.set_slot(0, Some(ItemStack::new_block(block::OAK_LOG, 1)));
    let oak = crafting_catalogue::recipe_index_for_output(&Item::Block(block::OAK_PLANKS)).unwrap();
    for (size, ppp) in SCREENS {
        let mut state = ExplorerState { query: "wood".into(), ..Default::default() };
        let mut explorer = Screen::new(size, ppp, |ctx, vp| {
            inventory_explorer::draw_inventory_explorer(ctx, vp, 0, false, &inv, &reg, &mut state, &entries)
        });
        let log = explorer.reveal("Oak Log  ×1", |r| matches!(r, ExplorerOutcome::InProgress));
        assert!(matches!(explorer.tap(log), ExplorerOutcome::InProgress));

        let mut craft = CraftingUi::new();
        craft.open_book_uses(vec![oak]);
        craft.book_search = "wood".into();
        let mut book = Screen::new(size, ppp, |ctx, vp| {
            crate::recipe_book_ui::draw_recipe_book(ctx, vp, 0, &mut craft, &inv, &reg)
        });
        let stock = book.reveal("Ingredients in bag", |r| *r == RecipeBookAction::None);
        assert_eq!(book.tap(stock), RecipeBookAction::Fill(oak));
        assert_eq!(inv.slot(0).unwrap().count, 1);
    }
}

#[test]
fn plan_study_touch_switches_partners_and_layers_and_back_only_closes_one_page() {
    use crate::item::{Item, ItemStack};
    use crate::plan::PlanData;
    use crate::plan_ui::{InspectDialogOutcome, InspectMaker, NameDraft};

    let reg = BlockRegistry::new();
    let left = crate::plan_wash::washed(&PlanData::debug_3x3_stone());
    let mut raised = left.clone();
    raised.height = 2;
    raised.cells[0].ry = 1;
    let mut bag = Inventory::new();
    for (slot, plan) in [(2, left.clone()), (10, raised), (35, left.clone())] {
        bag.set_slot(slot, Some(ItemStack { item: Item::Plan(Box::new(plan)), count: 1 }));
    }
    for (size, ppp) in SCREENS {
        let mut draft = None;
        let mut study = None;
        let mut screen = Screen::new(size, ppp, |ctx, vp| {
            let draft = NameDraft::for_window(&mut draft, crate::persona_bound::Stamp::of(0, None, 0), 2);
            crate::plan_ui::show_inspect_dialog(ctx, vp, 0, &left, &bag, false, &reg,
                &InspectMaker::default(), draft, &mut study, None)
        });
        let idle = |result: &InspectDialogOutcome| *result == InspectDialogOutcome::InProgress;
        for (action, label) in [
            ("Study", "Slot 11"), ("Next", "Slot 36"), ("Previous", "Slot 11"),
            ("Turn both", "Slot 3"), ("Layers", "Up"), ("Up", "Empty"),
        ] {
            let at = screen.reveal(action, idle);
            assert!(idle(&screen.tap(at)), "{action} at {size:?}");
            // Let a newly opened egui area finish its sizing pass.
            screen.frame(vec![]);
            screen.shown(label);
            screen.shown("Back");
            assert!(screen.text("Place in world").is_none());
        }
        screen.reveal("0 kept · 0 changed · 1 added · 0 removed", idle);
        assert!(idle(&screen.tap(screen.shown("Back"))));
        screen.frame(vec![]);
        screen.shown("Place in world");
        assert_eq!(screen.tap(screen.shown("Close")), InspectDialogOutcome::Closed);
    }
}

#[test]
fn touch_capture_can_study_a_variation_before_deciding_without_altering_either_plan() {
    use crate::item::{Item, ItemStack};
    use crate::plan::{PendingCapture, PlanCaptureCandidate, PlanData};
    use crate::plan_ui::CaptureDialogOutcome::{Cancelled, InProgress};

    let reg = BlockRegistry::new();
    let mut master = PlanData::debug_3x3_stone();
    master.name = "Ferry pier".to_string();
    let mut sketch = master.clone();
    sketch.name = "Shelter".to_string();
    sketch.height = 2;
    sketch.cells[3].ry = 1;
    let mut inventory = crate::inventory::Inventory::new();
    inventory.set_slot(5, Some(ItemStack { item: Item::Plan(Box::new(master.clone())), count: 1 }));

    for (size, ppp) in SCREENS {
        let candidate = PlanCaptureCandidate { data: sketch.clone(), tile_positions: vec![(4, 7, 9)] };
        let mut pending = PendingCapture::begin(candidate, &inventory);
        let mut panel = Screen::new(size, ppp, |ctx, vp| {
            let name = pending.parent_for_display(&inventory);
            crate::plan_ui::show_capture_dialog(ctx, vp, 0, &mut pending, name.as_deref(), None, &reg)
        });
        for action in ["Compare drawings", "Turn both", "Layers", "Up"] {
            let at = panel.reveal(action, |out| *out == InProgress);
            assert_eq!(panel.tap(at), InProgress, "{action} at {size:?}");
            if action == "Compare drawings" {
                // Keep the actions and the tops of both drawings in view.
                // On a short screen a flick used to jump over this row.
                for label in ["Turn both", "Layers", "Master", "New"] {
                    panel.shown(label);
                }
            }
            panel.shown("Confirm");
            panel.shown("Cancel");
        }
        panel.reveal("0 kept · 0 changed · 1 added · 0 removed", |out| *out == InProgress);
        assert_eq!(panel.tap(panel.shown("Cancel")), Cancelled);
        drop(panel);
        assert_eq!(pending.candidate.data, sketch);
        assert_eq!(pending.candidate.tile_positions, vec![(4, 7, 9)]);
        assert_eq!(pending.take_parent(&inventory).as_ref(), Some(&master));
    }
}

#[test]
fn plan_capture_keeps_confirm_and_cancel_on_screen_with_a_long_material_list() {
    use crate::plan::{PendingCapture, PlanCaptureCandidate, PlanData};
    use crate::plan_ui::CaptureDialogOutcome;
    let reg = BlockRegistry::new();
    let mut data = PlanData::debug_3x3_stone();
    data.name = "A".repeat(crate::plan_claim::PLAN_NAME_CHARS);
    for (i, cell) in data.cells.iter_mut().enumerate() {
        cell.block_id = (i + 1) as _;
    }
    for (size, ppp) in SCREENS {
        for (label, outcome) in [
            ("Confirm", CaptureDialogOutcome::Confirmed),
            ("Cancel", CaptureDialogOutcome::Cancelled),
        ] {
            let mut pending = PendingCapture {
                candidate: PlanCaptureCandidate {
                    data: data.clone(),
                    tile_positions: vec![],
                },
                parent_match: None,
                mark_as_derivative: false,
            };
            let mut panel = Screen::new(size, ppp, |ctx, vp| {
                crate::plan_ui::show_capture_dialog(ctx, vp, 0, &mut pending, None, None, &reg)
            });
            assert_eq!(panel.tap(panel.shown(label)), outcome, "{size:?}");
        }
    }
}

/// A screen that may not type a name is told why where the field would be, and can still keep the capture.
#[test]
fn plan_capture_says_why_a_name_cannot_be_typed_and_still_confirms() {
    use crate::plan::{PendingCapture, PlanCaptureCandidate, PlanData};
    use crate::plan_ui::CaptureDialogOutcome;
    use crate::writing::{PLAN_NAME_JOINED, WRITING_OFF, WRITING_OFF_SHARED};
    let reg = BlockRegistry::new();
    for (size, ppp) in SCREENS {
        for why in [WRITING_OFF, WRITING_OFF_SHARED, PLAN_NAME_JOINED] {
            let mut data = PlanData::debug_3x3_stone();
            data.name = "The given name".into();
            let mut pending = PendingCapture {
                candidate: PlanCaptureCandidate { data, tile_positions: vec![] },
                parent_match: None,
                mark_as_derivative: false,
            };
            let mut panel = Screen::new(size, ppp, |ctx, vp| {
                crate::plan_ui::show_capture_dialog(ctx, vp, 0, &mut pending, None, Some(why), &reg)
            });
            panel.reveal(why, |out| *out == CaptureDialogOutcome::InProgress);
            assert!(panel.text("The given name").is_none(), "no field at {size:?}");
            assert_eq!(panel.tap(panel.shown("Confirm")), CaptureDialogOutcome::Confirmed, "{size:?}");
        }
    }
}

#[test]
fn touch_mill_store_keeps_the_reading_and_first_nine_slots_in_reach() {
    let chest = ChestData::for_tier(ChestTier::Satori);
    let inv = Inventory::new();
    for (size, ppp) in SCREENS {
        let mut screen = Screen::new(size, ppp, |ctx, vp| {
            crate::chest_ui::show_chest_dialog(
                ctx, &chest, &inv, (5, 65, 7), 0, vp, &[], None, Some("Sawmill · one whole tree at a time"),
            )
        });
        let heading = screen.shown("Sawmill · one whole tree at a time\nSatori Chest — take from here (72 slots)");
        let slot = screen.last_column(true);
        assert!(slot.y > heading.y);
        assert!(screen.tap(screen.shown("Close")).close_requested);
    }
}

#[test]
fn touch_repair_bench_keeps_close_and_reaches_the_quote_and_repair() {
    use crate::repair_ui::{RepairUiOutcome as Action, RepairView, draw_repair_ui};
    let quote = RepairView {
        tool_name: Some("Iron pickaxe"),
        current: 14,
        max: 150,
        material_name: "Iron Ingot",
        material_have: 3,
        durability_restored: 44,
        material_consumed: 1,
        sats_tax: 8,
        sats_chargeable: false,
        blocked_reason: None,
    };
    for (size, ppp) in SCREENS.into_iter().chain([(egui::vec2(320.0, 650.0), 3.0)]) {
        let mut panel = Screen::new(size, ppp, |ctx, vp| draw_repair_ui(ctx, vp, 0, &quote));
        let close = panel.shown("Close");
        let repair = panel.reveal("Repair", |r| *r == Action::InProgress);
        panel.shown("Restore 44 durability for 1 × Iron Ingot");
        assert_eq!(panel.shown("Close"), close);
        assert_eq!(panel.tap(repair), Action::Repair);
        assert_eq!(panel.tap(close), Action::Closed);
    }

    let charged = RepairView { sats_chargeable: true, ..quote };
    let mut panel = Screen::new(egui::vec2(765.0, 344.0), 3.0, |ctx, vp| draw_repair_ui(ctx, vp, 0, &charged));
    panel.reveal("Restore 44 durability for 1 × Iron Ingot and 8 sats", |r| *r == Action::InProgress);

    let blocked = RepairView { blocked_reason: Some("Already at full durability."), ..quote };
    let mut panel = Screen::new(egui::vec2(768.0, 344.0), 3.0, |ctx, vp| {
        let seat = ViewportRect { x: vp.width / 2, width: vp.width / 2, ..*vp };
        draw_repair_ui(ctx, &seat, 1, &blocked)
    });
    assert!(panel.shown("Repair Bench").x > 384.0);
    assert!(panel.shown("Already at full durability.").x > 384.0);
    assert!(panel.text("Repair").is_none());
    assert_eq!(panel.tap(panel.shown("Close")), Action::Closed);
}

#[test]
fn touch_village_bell_scrolls_past_long_names_with_close_pinned() {
    use crate::village_bell_ui::{BellDialogOutcome as Action, HouseEntry, show_bell_dialog};
    let houses: Vec<_> = (0..12)
        .map(|i| HouseEntry {
            plaque_pos: (i, 64, 0),
            plan_name: "The house on the quiet bank beyond the footbridge".to_owned(),
            architect_npub: format!("npub1{i:07}"),
        })
        .collect();
    for (size, ppp) in SCREENS.into_iter().chain([(egui::vec2(320.0, 650.0), 3.0)]) {
        let mut panel = Screen::new(size, ppp, |ctx, vp| show_bell_dialog(ctx, vp, 0, &houses, false, false));
        let close = panel.shown("Close");
        assert!(panel.text("Tip 1 sat").is_none());
        panel.reveal("by npub10000011…", |r| *r == Action::InProgress);
        assert!(panel.text("Tip all architects").is_none());
        assert_eq!(panel.shown("Close"), close);
        assert_eq!(panel.tap(close), Action::Closed);
    }
}

#[test]
fn touch_village_bell_keeps_the_tip_gates_and_the_right_house() {
    use crate::village_bell_ui::{BellDialogOutcome as Action, HouseEntry, show_bell_dialog};
    for (signed, eligible) in [(false, true), (true, false), (true, true)] {
        let houses = [HouseEntry {
            plaque_pos: (1, 64, 3),
            plan_name: "Cottage".into(),
            architect_npub: if signed { "npub1abcdefg".into() } else { String::new() },
        }];
        let mut panel = Screen::new(egui::vec2(320.0, 650.0), 3.0, |ctx, vp| {
            show_bell_dialog(ctx, vp, 0, &houses, eligible, true)
        });
        let one = panel.tap(panel.shown("Tip 1 sat"));
        assert_eq!(one, if signed && eligible { Action::TipHouse(0) } else { Action::InProgress });
        let all = panel.reveal("Tip all architects", |r| *r == Action::InProgress);
        assert_eq!(panel.tap(all), if signed && eligible { Action::TipAll } else { Action::InProgress });
    }
}
