use crate::commands::complete::{matching, CompletionContext};
use crate::commands::dispatch::{CommandContext, CommandResult};
use crate::commands::registry::Command;
use crate::play_mode::PlayMode;

pub struct GamemodeCommand;

/// Every word `/gamemode` accepts. The first name of a row is the one Tab
/// offers; the short forms and numbers still work when typed.
const MODES: &[(&[&str], PlayMode)] = &[
    (&["survival", "s", "0"], PlayMode::Survival),
    (&["creative", "c", "1"], PlayMode::Creative),
    (&["adventure", "a", "2"], PlayMode::Adventure),
    (&["spectator", "sp", "spec", "3"], PlayMode::Spectator),
];

impl Command for GamemodeCommand {
    fn name(&self) -> &'static str {
        "gamemode"
    }
    fn aliases(&self) -> &'static [&'static str] {
        &["gm"]
    }
    fn help(&self) -> &'static str {
        "Switch play mode: survival, creative, adventure, spectator"
    }
    fn usage(&self) -> &'static str {
        "/gamemode <survival|creative|adventure|spectator> | /gm <s|c|a|sp>"
    }
    fn complete(&self, args_before: &[&str], partial: &str, _ctx: &CompletionContext) -> Vec<String> {
        match args_before {
            [] => matching(MODES.iter().map(|(names, _)| names[0]), partial),
            _ => Vec::new(),
        }
    }
    fn execute(&self, ctx: &mut CommandContext, args: &[String]) -> CommandResult {
        let target = match args.first() {
            Some(s) => s.to_lowercase(),
            None => {
                let msg = "usage: /gamemode <survival|creative|adventure|spectator>".to_string();
                ctx.error(msg.clone());
                return CommandResult::Error(msg);
            }
        };
        let mode = match MODES.iter().find(|(names, _)| names.contains(&target.as_str())) {
            Some((_, mode)) => *mode,
            None => {
                let msg = format!(
                    "unknown mode: {target} (survival|creative|adventure|spectator)"
                );
                ctx.error(msg.clone());
                return CommandResult::Error(msg);
            }
        };
        if *ctx.play_mode == mode {
            ctx.info(format!("already in {}", mode.label().to_lowercase()));
            return CommandResult::Silent;
        }
        // Creative never cancels a death that has happened, and no mode changes
        // under a death screen: Respawn comes first (the pause menu's switch is
        // locked the same way, `world_exit::creative_switch_locked`).
        if ctx.players.iter().any(|p| p.combat.dead) {
            let msg = "Press Respawn first.".to_string();
            ctx.error(msg.clone());
            return CommandResult::Error(msg);
        }
        // Set the source of truth + keep the is_creative projection in lock-step.
        *ctx.play_mode = mode;
        *ctx.is_creative = mode.is_creative();
        // Tier 3 T §11.1, S2 (§7.2) — the Places flag follows at once, as `GameState::set_play_mode` does it:
        // a frame action between this switch and the next fixed tick (a Feast Table, a Shelf) must judge its
        // deed in the new mode.
        ctx.world.places.creative = mode.is_creative();
        // The creative exemption follows at once (`GameState::set_play_mode`'s rule).
        for slot in ctx.players.iter_mut() {
            if mode.is_creative() {
                slot.combat.keep_creative_whole();
            } else {
                slot.combat.leave_creative();
            }
        }
        // Flight: Creative+Spectator fly; grounded modes drop the player.
        if let Some(slot) = ctx.players.get_mut(ctx.player_idx) {
            slot.player.flying = mode.flies();
        }
        // Tier 3 S8g — Spectator holds no grapple rope (the noclip step lets go too).
        if mode == PlayMode::Spectator {
            for slot in ctx.players.iter_mut() {
                slot.player.cut_rope();
            }
        }
        // Ledger: entering Creative is a one-way "ever creative" / breaks
        // "pure survival". Adventure/Spectator do NOT trip the ledger.
        if mode.is_creative() {
            *ctx.ever_creative_marker = true;
            *ctx.pure_survival_broken_marker = true;
        }
        ctx.success(format!("Switched to {}", mode.label().to_lowercase()));
        CommandResult::Success
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play_mode::PlayMode;
    use crate::world::World;
    use crate::commands::registry::{CommandRegistry, OpLevel};
    use crate::player_slot::PlayerSlot;

    fn run(args: &[&str], mode: PlayMode) -> (CommandResult, PlayMode, bool, bool) {
        let mut players = vec![PlayerSlot::new(0, glam::Vec3::ZERO, 0.5)];
        run_for(&mut players, args, mode)
    }

    fn run_for(players: &mut Vec<PlayerSlot>, args: &[&str], mode: PlayMode) -> (CommandResult, PlayMode, bool, bool) {
        let mut world = World::new();
        run_in(&mut world, players, args, mode)
    }

    fn run_in(world: &mut World, players: &mut Vec<PlayerSlot>, args: &[&str], mode: PlayMode) -> (CommandResult, PlayMode, bool, bool) {
        let cmd = GamemodeCommand;
        let mut t = 0u32;
        let mut s = 4u32;
        let mut log = Vec::new();
        let mut pm = mode;
        let mut ch = false;
        let mut ev = false;
        let mut ps = false;
        let mut creative = mode.is_creative();
        let reg = CommandRegistry::new();
        let mut ctx = CommandContext {
            world,
            world_time: &mut t,
            world_time_step: &mut s,
            is_creative: &mut creative,
            play_mode: &mut pm,
            seed: 42,
            world_name: "test",
            players,
            player_idx: 0,
            op_level: OpLevel::Op,
            current_tick: 0,
            log: &mut log,
            registry: &reg,
            cheats_used_marker: &mut ch,
            ever_creative_marker: &mut ev,
            pure_survival_broken_marker: &mut ps,
        };
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let r = cmd.execute(&mut ctx, &owned);
        (r, pm, ev, ps)
    }

    /// Creative never cancels a death that has happened: while a player here is
    /// dead (the death screen waiting for Respawn) the mode does not change, to
    /// Creative or to anything else, the ledger is not stamped, and the reply says
    /// what to do. Alive again, the switch works.
    #[test]
    fn a_dead_player_presses_respawn_before_the_mode_changes() {
        let mut players = vec![PlayerSlot::new(0, glam::Vec3::ZERO, 0.5)];
        players[0].combat.die(crate::survival::DamageCause::Generic);
        for (args, from) in [(&["creative"][..], PlayMode::Survival), (&["sp"][..], PlayMode::Survival), (&["survival"][..], PlayMode::Creative)] {
            let (r, pm, ev, ps) = run_for(&mut players, args, from);
            let CommandResult::Error(msg) = &r else { panic!("{args:?} while dead: {r:?}, not refused") };
            assert!(msg.contains("Respawn"), "the reply says to press Respawn: {msg}");
            assert_eq!(pm, from, "{args:?}: the mode does not change");
            assert!(!ev && !ps, "nothing is stamped on the ledger");
        }
        assert!(players[0].combat.dead, "and the player is still dead");
        assert!(!players[0].player.flying);
        players[0].combat.respawn();
        let (r, pm, _, _) = run_for(&mut players, &["creative"], PlayMode::Survival);
        assert_eq!((r, pm), (CommandResult::Success, PlayMode::Creative));
    }

    /// Tier 3 S2 (T §7.2, review of the B4 fix steps) — `/gamemode` sets the Places creative flag at once, as
    /// `GameState::set_play_mode` does, so a Feast or Shelf transfer a frame later judges its deed in the new mode
    /// (the tick would only write the flag at its start). Both ways, and a refused switch leaves it alone.
    #[test]
    fn gamemode_sets_the_places_creative_flag_at_once() {
        let mut players = vec![PlayerSlot::new(0, glam::Vec3::ZERO, 0.5)];
        let mut world = World::new();
        assert!(!world.places.creative);
        let (r, pm, _, _) = run_in(&mut world, &mut players, &["creative"], PlayMode::Survival);
        assert_eq!((r, pm), (CommandResult::Success, PlayMode::Creative));
        assert!(world.places.creative, "creative at once");
        run_in(&mut world, &mut players, &["adventure"], PlayMode::Creative);
        assert!(!world.places.creative, "adventure is not creative");
        world.places.creative = true;
        run_in(&mut world, &mut players, &["survival"], PlayMode::Creative);
        assert!(!world.places.creative, "survival is not creative");
    }

    #[test]
    fn switch_to_adventure() {
        let (r, pm, ev, ps) = run(&["adventure"], PlayMode::Survival);
        assert_eq!(r, CommandResult::Success);
        assert_eq!(pm, PlayMode::Adventure);
        assert!(!ev); // entering adventure is NOT "ever creative"
        assert!(!ps);
    }

    #[test]
    fn switch_to_spectator() {
        let (r, pm, _, _) = run(&["spectator"], PlayMode::Survival);
        assert_eq!(r, CommandResult::Success);
        assert_eq!(pm, PlayMode::Spectator);
    }

    #[test]
    fn creative_still_sets_ledger() {
        let (r, pm, ev, ps) = run(&["creative"], PlayMode::Survival);
        assert_eq!(r, CommandResult::Success);
        assert_eq!(pm, PlayMode::Creative);
        assert!(ev);
        assert!(ps);
    }

    #[test]
    fn switch_to_survival_no_ledger() {
        let (r, pm, ev, ps) = run(&["survival"], PlayMode::Creative);
        assert_eq!(r, CommandResult::Success);
        assert_eq!(pm, PlayMode::Survival);
        assert!(!ev);
        assert!(!ps);
    }

    #[test]
    fn already_in_target_is_silent() {
        let (r, pm, _, _) = run(&["survival"], PlayMode::Survival);
        assert_eq!(r, CommandResult::Silent);
        assert_eq!(pm, PlayMode::Survival);
    }

    #[test]
    fn shorthand_a_is_adventure() {
        let (r, pm, _, _) = run(&["a"], PlayMode::Survival);
        assert_eq!(r, CommandResult::Success);
        assert_eq!(pm, PlayMode::Adventure);
    }

    #[test]
    fn shorthand_c_is_creative() {
        let (r, pm, _, _) = run(&["c"], PlayMode::Survival);
        assert_eq!(r, CommandResult::Success);
        assert_eq!(pm, PlayMode::Creative);
    }

    #[test]
    fn no_args_errors() {
        let (r, _, _, _) = run(&[], PlayMode::Survival);
        assert!(matches!(r, CommandResult::Error(_)));
    }

    #[test]
    fn unknown_mode_errors() {
        let (r, _, _, _) = run(&["banana"], PlayMode::Survival);
        assert!(matches!(r, CommandResult::Error(_)));
    }
}
