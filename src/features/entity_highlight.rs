use crate::config::Config;
use mod_api::{ClientHost, EntityOutlineEvent, EntityRef};

fn apply_outline(
    config: &Config,
    kind: &str,
    has_custom_name: impl FnOnce() -> bool,
    outline: &mut Option<u32>,
) {
    if outline.is_none()
        && config.highlight_entities
        && (config.highlight_filter.matches(kind) || (config.highlight_named && has_custom_name()))
    {
        *outline = Some(config.highlight_color);
    }
}

pub fn outline(host: &dyn ClientHost, config: &Config, event: &mut EntityOutlineEvent<'_>) {
    apply_outline(
        config,
        event.kind,
        || {
            let Some(player) = host.local_player() else {
                return false;
            };
            let entity = EntityRef::new(player.entity().epoch(), event.entity_id);
            entity.custom_name(host).ok().flatten().is_some()
        },
        event.outline,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::filter::PatternList;

    #[test]
    fn disabled_highlighting_preserves_the_existing_outline() {
        let config = Config::default();
        let mut outline = Some(0x123456);
        apply_outline(
            &config,
            "minecraft:wandering_trader",
            || panic!("name read while disabled"),
            &mut outline,
        );
        assert_eq!(outline, Some(0x123456));
    }

    #[test]
    fn matching_entities_preserve_vanilla_or_other_mod_outline_colors() {
        let config = Config {
            highlight_entities: true,
            highlight_named: true,
            ..Default::default()
        };
        let mut outline = Some(0x123456);
        apply_outline(
            &config,
            "minecraft:wandering_trader",
            || panic!("existing outline"),
            &mut outline,
        );
        assert_eq!(outline, Some(0x123456));
    }

    #[test]
    fn a_matching_type_skips_the_custom_name_read() {
        let config = Config {
            highlight_entities: true,
            highlight_named: true,
            ..Default::default()
        };
        let mut outline = None;
        apply_outline(
            &config,
            "minecraft:wandering_trader",
            || panic!("unnecessary name read"),
            &mut outline,
        );
        assert_eq!(outline, Some(config.highlight_color));
    }

    #[test]
    fn named_matching_is_independent_of_the_type_filter() {
        let mut config = Config {
            highlight_entities: true,
            highlight_named: true,
            ..Default::default()
        };
        config.highlight_filter.allowlist = PatternList::default();
        let mut outline = None;
        apply_outline(&config, "minecraft:zombie", || true, &mut outline);
        assert_eq!(outline, Some(config.highlight_color));
        config.highlight_named = false;
        let mut outline = Some(0x123456);
        apply_outline(
            &config,
            "minecraft:zombie",
            || panic!("named matching disabled"),
            &mut outline,
        );
        assert_eq!(outline, Some(0x123456));
    }

    #[test]
    fn unmatched_unnamed_entities_keep_their_existing_outline() {
        let config = Config {
            highlight_entities: true,
            highlight_named: true,
            ..Default::default()
        };
        let mut outline = Some(0x123456);
        apply_outline(&config, "minecraft:zombie", || false, &mut outline);
        assert_eq!(outline, Some(0x123456));
    }
}
