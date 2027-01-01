use crate::config::Config;
use crate::features::entity_highlight;
use mod_api::{ClientHost, EntityOutlineEvent};

/// Apply client-only entity outlines while preserving vanilla and other-mod outlines.
pub fn outline(host: &dyn ClientHost, config: &Config, event: &mut EntityOutlineEvent<'_>) {
    entity_highlight::outline(host, config, event);
}
