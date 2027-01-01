use crate::config::Config;
use crate::features::{break_protection, flat_digger, use_protection};
use mod_api::{
    ClientHost, CrosshairTarget, Flow, InteractionKey, InteractionKeyMappingTriggeredEvent,
};

/// Vetoes the pre-action interaction hook before vanilla queues mining or sends a use packet.
/// This covers both queued presses and held actions without pending packet state.
pub fn triggered(
    host: &mut dyn ClientHost,
    config: &Config,
    event: &mut InteractionKeyMappingTriggeredEvent,
) -> Flow {
    let blocked = match event.key {
        InteractionKey::Attack => {
            if !config.break_protection && !config.flat_digger {
                false
            } else {
                match host.crosshair_target() {
                    Some(CrosshairTarget::Block { pos, state, .. }) => {
                        break_protection::protects_state(host, config, state)
                            || flat_digger::protects_pos(host, config, [pos.x, pos.y, pos.z])
                    }
                    _ => false,
                }
            }
        }
        InteractionKey::Use => use_protection::blocks_use(host, config, event.hand),
        InteractionKey::PickBlock => false,
        _ => false,
    };
    break_protection::veto(&mut event.swing_hand, blocked)
}
