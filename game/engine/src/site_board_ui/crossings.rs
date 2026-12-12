//! Two ways to meet a bridge request. The board shares only the existing
//! job. These Plans are drawings to read, never inventory or a job queue.

use crate::block::{COBBLESTONE, OAK_LOG, OAK_PLANKS};
use crate::plan::{CapturedCell, PlanData};

const SHORTEST: u8 = 3;
const LONGEST: u8 = 12;

#[derive(Clone, Copy, PartialEq)]
enum Route {
    Footbridge,
    Landing,
}

#[derive(Clone, Copy)]
struct Study {
    route: Route,
    length: u8,
}

impl Study {
    fn plan(self) -> &'static PlanData {
        // The choice is small and fixed. Build a drawing once on first use,
        // avoiding a new Plan hash on every displayed frame.
        use std::sync::OnceLock;
        type Drawing = OnceLock<PlanData>;
        static PLANS: [[Drawing; (LONGEST - SHORTEST + 1) as usize]; 2] =
            [const { [const { OnceLock::new() }; (LONGEST - SHORTEST + 1) as usize] }; 2];
        PLANS[usize::from(self.route == Route::Landing)][usize::from(self.length - SHORTEST)]
            .get_or_init(|| self.draw())
    }

    fn draw(self) -> PlanData {
        let (name, width, height) = match self.route {
            Route::Footbridge => ("Footbridge", 2, 1),
            Route::Landing => ("Sheltered landing", 4, 5),
        };
        let mut cells = Vec::new();
        for z in 0..self.length {
            for x in 0..width {
                let mut place = |ry, block_id| {
                    cells.push(CapturedCell {
                        rx: x,
                        ry,
                        rz: z,
                        block_id,
                        meta: 0,
                    });
                };
                // Both routes leave a continuous two-block-wide walkway.
                let edge = width == 4 && (x == 0 || x == 3);
                place(0, if edge { COBBLESTONE } else { OAK_PLANKS });
                if self.route == Route::Landing && z < 3 {
                    if edge && z != 1 {
                        for y in 1..=3 {
                            place(y, OAK_LOG);
                        }
                    }
                    place(4, OAK_PLANKS);
                }
            }
        }
        // A layer at a time so there is always an adjoining block to build from.
        cells.sort_by_key(|c| c.ry);
        PlanData::built_in_from_cells(name.into(), width, self.length, height, cells)
    }
}

pub(super) fn show(ui: &mut egui::Ui, player: usize, pad: Option<super::BoardPad>) -> egui::Rect {
    let id = egui::Id::new(("crossings", player));
    let toggle = pad.is_some_and(|p| p.compare);
    let open = toggle.then(|| {
        let header_id = ui.make_persistent_id(egui::Id::new(id));
        !egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), header_id, false).is_open()
    });
    let response = egui::CollapsingHeader::new("Compare crossings")
        .id_salt(id)
        .open(open)
        .show(ui, |ui| {
            let mut study = ui.data(|d| d.get_temp::<Study>(id)).unwrap_or(Study {
                route: Route::Footbridge,
                length: 6,
            });
            if let Some(pad) = pad {
                ui.weak("Left/right to choose · LB/RB to change length");
                if pad.route != 0 {
                    study.route = if pad.route < 0 { Route::Footbridge } else { Route::Landing };
                }
                study.length = study.length.saturating_add_signed(pad.length).clamp(SHORTEST, LONGEST);
            }
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut study.route, Route::Footbridge, "Footbridge");
                ui.selectable_value(&mut study.route, Route::Landing, "Sheltered landing");
            });
            ui.label(match study.route {
                Route::Footbridge => "Leave space for the reeds. Lay two rows of planks side by side.",
                Route::Landing => "Make a dry spot to fish. Stand four posts on the stone edges and roof the first three rows.",
            });
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(study.length > SHORTEST, egui::Button::new("Shorter")).clicked() {
                    study.length -= 1;
                }
                if ui.add_enabled(study.length < LONGEST, egui::Button::new("Longer")).clicked() {
                    study.length += 1;
                }
            });
            let plan = study.plan();
            ui.label(format!("{} across · {} long · {} high", plan.width, plan.depth, plan.height));
            crate::plan_drawing::show(ui, id.with("view"), plan, |block| match block {
                OAK_LOG => [0.45, 0.24, 0.12],
                OAK_PLANKS => [0.85, 0.61, 0.33],
                _ => [0.59, 0.63, 0.69],
            });
            let counts = crate::plan::cell_block_counts(&plan.cells);
            for (block, name) in [(OAK_PLANKS, "Oak Planks"), (COBBLESTONE, "Cobblestone"), (OAK_LOG, "Oak Logs")] {
                if let Some(n) = counts.get(&block) {
                    ui.label(format!("{n} × {name}"));
                }
            }
            ui.label("These blocks make up the drawing. Local supplies decide what you spend when you build by hand.");
            ui.weak("Only you see this choice. The board keeps the job.");
            ui.data_mut(|d| d.insert_temp(id, study));
        });
    if open == Some(true) {
        response.header_response.scroll_to_me(Some(egui::Align::TOP));
    }
    response.header_response.rect
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_board_controller_preview_changes_only_the_viewing_seats_drawing() {
        use crate::site_board_ui::BoardPad;

        let ctx = egui::Context::default();
        let draw = |pad0, pad1| {
            ctx.begin_pass(egui::RawInput::default());
            egui::CentralPanel::default().show(&ctx, |ui| {
                show(ui, 0, pad0);
                show(ui, 1, pad1);
            });
            let _ = ctx.end_pass();
        };
        let selection = |seat: usize| {
            ctx.data(|d| d.get_temp::<Study>(egui::Id::new(("crossings", seat))))
                .map(|study| (study.plan().name.as_str(), study.length))
        };

        draw(None, None);
        draw(Some(BoardPad { compare: true, ..BoardPad::default() }), None);
        draw(Some(BoardPad { route: 1, length: 1, ..BoardPad::default() }), None);
        assert_eq!(selection(0), Some(("Sheltered landing", 7)));
        assert!(selection(1).is_none());

        draw(None, Some(BoardPad { compare: true, ..BoardPad::default() }));
        draw(None, Some(BoardPad::default()));
        assert_eq!(selection(0), Some(("Sheltered landing", 7)));
        assert_eq!(selection(1), Some(("Footbridge", 6)));
    }

    #[test]
    fn both_crossings_have_a_two_wide_clear_walk_and_a_supported_deck_at_every_length() {
        for length in SHORTEST..=LONGEST {
            for route in [Route::Footbridge, Route::Landing] {
                let study = Study { route, length };
                let plan = study.plan();
                let mut occupied = std::collections::HashMap::new();
                for c in &plan.cells {
                    assert!(c.rx < plan.width && c.ry < plan.height && c.rz < plan.depth);
                    assert_eq!(occupied.insert((c.rx, c.ry, c.rz), c.block_id), None);
                }
                for z in 0..length {
                    for x in (plan.width / 2 - 1)..=plan.width / 2 {
                        assert_eq!(occupied[&(x, 0, z)], OAK_PLANKS);
                        for y in 1..=3 {
                            assert!(!occupied.contains_key(&(x, y, z)));
                        }
                    }
                }
                let n = crate::plan::cell_block_counts(&plan.cells);
                let deck = 2 * u32::from(length);
                if route == Route::Landing {
                    assert_eq!(
                        (n[&OAK_PLANKS], n[&COBBLESTONE], n[&OAK_LOG]),
                        (deck + 12, deck, 12)
                    );
                } else {
                    assert_eq!(n.len(), 1);
                    assert_eq!(n[&OAK_PLANKS], deck);
                }
            }
        }
    }
}
