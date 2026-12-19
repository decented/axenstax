//! The trial events one power batch raises, in the order a trial must hear
//! them. A turbine or wheel that starts turning in the same batch that lights
//! a lamp is heard first: Catch the Wind and Power Plant's wheel and turbine
//! ways wait for `SourceTurned` before `PowerDevice`, so the other order would
//! drop the lamp and leave the trial waiting on a lamp that is already lit.
use super::{ChallengeEvent, TurningSource};
use crate::protocol::BlockChange;

/// Every `SourceTurned` in `changes` (in batch order), then one `PowerDevice`
/// if any lamp lit.
pub fn power_challenge_events(changes: &[BlockChange]) -> Vec<ChallengeEvent> {
    let mut out: Vec<ChallengeEvent> = changes
        .iter()
        .filter_map(|bc| match bc.new_block {
            crate::block::WATER_WHEEL_TURNING => Some(TurningSource::WaterWheel),
            crate::block::WINDMILL_TURNING => Some(TurningSource::Windmill),
            _ => None,
        })
        .map(|kind| ChallengeEvent::SourceTurned { kind })
        .collect();
    if changes.iter().any(|bc| bc.new_block == crate::block::ELECTRIC_LAMP_LIT) {
        out.push(ChallengeEvent::PowerDevice);
    }
    out
}
