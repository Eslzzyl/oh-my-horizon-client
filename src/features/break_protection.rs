use crate::{config::Config, support::filter::translated_name};
use mod_api::{BlockState, ClientHost, Flow};

/// Match OMMC's ID/name substrings plus the requested wildcard extension.
fn protects_id(config: &Config, id: &str, name: impl FnOnce() -> String) -> bool {
    config.break_protection && config.break_blocks.matches_named(id, name)
}

/// Returns the id of a loaded block state, if registry metadata is available.
fn block_id(host: &dyn ClientHost, state: BlockState) -> String {
    state.block().id(host)
}

/// Checks a block state against the configured protected-block filter.
pub fn protects_state(host: &dyn ClientHost, config: &Config, state: BlockState) -> bool {
    if !config.break_protection {
        return false;
    }
    let id = block_id(host, state);
    protects_id(config, &id, || translated_name(host, "block", &id))
}

/// Checks a loaded block at a position against the configured protected-block filter.
pub fn protects_pos(host: &dyn ClientHost, config: &Config, pos: [i32; 3]) -> bool {
    if !config.break_protection {
        return false;
    }
    host.client_session()
        .client_level()
        .and_then(|level| level.block_state(host, pos))
        .is_some_and(|state| protects_state(host, config, state))
}

/// Converts a veto decision to the hook flow while suppressing the client swing.
pub fn veto(swing_hand: &mut bool, blocked: bool) -> Flow {
    if blocked {
        *swing_hand = false;
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_filter_honors_toggle_and_globs() {
        let mut config = Config::default();
        assert!(!protects_id(
            &config,
            "minecraft:budding_amethyst",
            String::new
        ));
        config.break_protection = true;
        assert!(protects_id(
            &config,
            "minecraft:budding_amethyst",
            String::new
        ));
        assert!(protects_id(
            &config,
            "minecraft:large_amethyst_bud",
            String::new
        ));
        assert!(protects_id(&config, "other:custom_bud", String::new));
        assert!(!protects_id(
            &config,
            "minecraft:amethyst_block",
            String::new
        ));
    }

    #[test]
    fn cancellation_suppresses_swing_and_allowed_actions_keep_prior_swing_state() {
        let mut swing = true;
        assert!(matches!(veto(&mut swing, true), Flow::Cancel));
        assert!(!swing);
        assert!(matches!(veto(&mut swing, false), Flow::Continue));
        assert!(!swing);
        swing = true;
        assert!(matches!(veto(&mut swing, false), Flow::Continue));
        assert!(swing);
    }
}
