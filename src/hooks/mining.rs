use crate::config::Config;
use crate::features::{break_protection, flat_digger};
use mod_api::{ClientHost, ClientMiningPredictEvent, Flow};

/// Vetoes instant and held mining predictions for protected blocks.
pub fn predict(
    host: &dyn ClientHost,
    config: &Config,
    event: &mut ClientMiningPredictEvent,
) -> Flow {
    let pos = event.prediction.pos;
    let blocked = break_protection::protects_pos(host, config, pos)
        || flat_digger::protects_pos(host, config, pos);
    if blocked {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}
