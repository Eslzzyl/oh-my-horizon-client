use crate::config::Config;
use crate::features::auto_switch_elytra::{self, ElytraState};
use mod_api::ClientHost;

/// Update automatic Elytra/chestplate switching for one client tick.
pub fn tick(host: &mut dyn ClientHost, config: &Config, state: &mut ElytraState) {
    auto_switch_elytra::tick(host, config, state);
}
