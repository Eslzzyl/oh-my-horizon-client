use crate::config::Config;
use mod_api::{ClientHost, CrosshairTarget, Hand};

fn anchor_use_blocks(enabled: bool, works: bool, is_anchor: bool) -> bool {
    enabled && !works && is_anchor
}

fn bed_use_blocks(enabled: bool, explodes: bool, is_bed: bool) -> bool {
    enabled && explodes && is_bed
}

fn water_use_blocks(evaporates: bool, enabled: bool, held: Option<&str>) -> bool {
    enabled && evaporates && held == Some("minecraft:water_bucket")
}

/// OMMC blocks every bed/anchor interaction in a dimension where that block is unsafe.
pub fn blocks_use(host: &dyn ClientHost, config: &Config, hand: Hand) -> bool {
    if !config.prevent_water_wastage
        && !config.prevent_bed_explosion
        && !config.prevent_anchor_explosion
    {
        return false;
    }
    let Some(dimension) = host
        .client_session()
        .client_level()
        .and_then(|level| level.dimension_type(host))
    else {
        return false;
    };
    if config.prevent_water_wastage && dimension.water_evaporates {
        let held = host
            .local_held_stack(hand)
            .map(|stack| stack.item().id(host));
        if water_use_blocks(true, true, held.as_deref()) {
            return true;
        }
    }
    let Some(CrosshairTarget::Block { state, .. }) = host.crosshair_target() else {
        return false;
    };
    if config.prevent_bed_explosion
        && dimension.bed_destroy_on_use
        && bed_use_blocks(
            true,
            true,
            host.block_in_tag(state.block(), "minecraft:beds")
                .unwrap_or(false),
        )
    {
        return true;
    }
    config.prevent_anchor_explosion
        && !dimension.respawn_anchor_works
        && anchor_use_blocks(
            true,
            false,
            state.block().id(host) == "minecraft:respawn_anchor",
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_protection_blocks_all_interactions_in_unsafe_dimensions() {
        assert!(anchor_use_blocks(true, false, true));
        assert!(!anchor_use_blocks(true, true, true));
        assert!(!anchor_use_blocks(false, false, true));
        assert!(!anchor_use_blocks(true, false, false));
    }

    #[test]
    fn bed_and_water_rules_require_hazard_and_matching_target_or_item() {
        assert!(bed_use_blocks(true, true, true));
        assert!(!bed_use_blocks(true, false, true));
        assert!(!bed_use_blocks(true, true, false));
        assert!(!bed_use_blocks(false, true, true));
        assert!(water_use_blocks(true, true, Some("minecraft:water_bucket")));
        assert!(!water_use_blocks(true, true, Some("minecraft:lava_bucket")));
        assert!(!water_use_blocks(
            false,
            true,
            Some("minecraft:water_bucket")
        ));
    }
}
