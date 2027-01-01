use crate::config::Config;
use mod_api::ClientHost;

/// Whether a target block lies below the floor of the player's feet.
pub fn below_floor(block_y: i32, feet_y: f64) -> bool {
    feet_y.is_finite() && (block_y as f64) < feet_y.floor()
}

/// Protects every target block below the floor of the player's feet while enabled.
pub fn protects_pos(host: &dyn ClientHost, config: &Config, pos: [i32; 3]) -> bool {
    if !config.flat_digger {
        return false;
    }

    let Some(player) = host.local_player() else {
        return false;
    };
    if player.entity().is_shift_key_down(host).unwrap_or(false) {
        return false;
    }
    let Some([_, feet_y, _]) = player.entity().position(host) else {
        return false;
    };
    below_floor(pos[1], feet_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_rule_handles_negative_and_fractional_feet() {
        assert!(below_floor(-3, -1.2));
        assert!(!below_floor(-2, -1.2));
        assert!(below_floor(4, 5.0));
        assert!(!below_floor(5, 5.0));
        assert!(below_floor(4, 5.999));
        assert!(!below_floor(5, 5.999));
    }
}
