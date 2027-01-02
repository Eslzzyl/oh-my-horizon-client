use mod_api::{ClientHost, Registrar, RegistrationContext, SettingSpec};

use crate::support::filter::{EntityFilter, FilterMode, PatternList};

pub const MOD_ID: &str = "oh_my_horizon_client";
const PREFIX: &str = "oh_my_horizon_client.setting";
const DEFAULT_BLOCKS: [&str; 2] = ["minecraft:budding_amethyst", "_bud"];
const DEFAULT_ENTITIES: [&str; 1] = ["minecraft:wandering_trader"];

#[derive(Clone, Debug)]
pub struct Config {
    pub break_protection: bool,
    pub break_blocks: PatternList,
    pub flat_digger: bool,
    pub prevent_bed_explosion: bool,
    pub prevent_anchor_explosion: bool,
    pub prevent_water_wastage: bool,
    pub auto_switch_elytra: bool,
    pub highlight_entities: bool,
    pub highlight_filter: EntityFilter,
    pub highlight_color: u32,
    pub highlight_named: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            break_protection: false,
            break_blocks: PatternList::substrings(DEFAULT_BLOCKS),
            flat_digger: false,
            prevent_bed_explosion: false,
            prevent_anchor_explosion: false,
            prevent_water_wastage: false,
            auto_switch_elytra: false,
            highlight_entities: false,
            highlight_filter: EntityFilter {
                mode: FilterMode::Allowlist,
                allowlist: PatternList::new(DEFAULT_ENTITIES),
                denylist: PatternList::default(),
            },
            highlight_color: 0xffffff,
            highlight_named: false,
        }
    }
}

impl Config {
    pub fn load(host: &dyn ClientHost) -> Self {
        let defaults = Self::default();
        Self {
            break_protection: host
                .setting_bool("mining.break_protection")
                .unwrap_or(defaults.break_protection),
            break_blocks: host
                .setting_text_list("mining.break_blocks")
                .map(PatternList::substrings)
                .unwrap_or(defaults.break_blocks),
            flat_digger: host
                .setting_bool("mining.flat_digger")
                .unwrap_or(defaults.flat_digger),
            prevent_bed_explosion: host
                .setting_bool("interaction.prevent_bed_explosion")
                .unwrap_or(defaults.prevent_bed_explosion),
            prevent_anchor_explosion: host
                .setting_bool("interaction.prevent_anchor_explosion")
                .unwrap_or(defaults.prevent_anchor_explosion),
            prevent_water_wastage: host
                .setting_bool("interaction.prevent_water_wastage")
                .unwrap_or(defaults.prevent_water_wastage),
            auto_switch_elytra: host
                .setting_bool("equipment.auto_switch_elytra")
                .unwrap_or(defaults.auto_switch_elytra),
            highlight_entities: host
                .setting_bool("highlight.enabled")
                .unwrap_or(defaults.highlight_entities),
            highlight_filter: EntityFilter {
                mode: match host.setting_choice("highlight.filter_mode").unwrap_or(0) {
                    1 => FilterMode::Denylist,
                    2 => FilterMode::All,
                    _ => FilterMode::Allowlist,
                },
                allowlist: host
                    .setting_text_list("highlight.allowlist")
                    .map(PatternList::new)
                    .unwrap_or(defaults.highlight_filter.allowlist),
                denylist: host
                    .setting_text_list("highlight.denylist")
                    .map(PatternList::new)
                    .unwrap_or(defaults.highlight_filter.denylist),
            },
            highlight_color: host
                .setting_color("highlight.color")
                .unwrap_or(defaults.highlight_color),
            highlight_named: host
                .setting_bool("highlight.named")
                .unwrap_or(defaults.highlight_named),
        }
    }
}

pub fn register(registrar: &mut dyn Registrar, context: &RegistrationContext) {
    for spec in definitions() {
        let category = spec.key.split('.').next().expect("grouped setting key");
        let category = format!("{PREFIX}.{category}");
        let key = spec.key.clone();
        if let Err(error) = registrar.register_setting(spec) {
            context.refuse(&format!("Cannot register setting {key}: {error}"));
            return;
        }
        if let Err(error) = registrar.categorize_setting(&key, &category) {
            context.refuse(&format!("Cannot categorize setting {key}: {error}"));
            return;
        }
    }
}

fn definitions() -> Vec<SettingSpec> {
    let label = |key| format!("{PREFIX}.{key}");
    let toggle = |key| {
        SettingSpec::toggle(key, label(key), false).tooltip(format!("{PREFIX}.{key}.tooltip"))
    };
    let mut specs = vec![
        toggle("mining.break_protection"),
        SettingSpec::text_list(
            "mining.break_blocks",
            label("mining.break_blocks"),
            DEFAULT_BLOCKS,
            256,
        )
        .tooltip(label("mining.break_blocks.tooltip")),
        toggle("mining.flat_digger"),
        toggle("interaction.prevent_bed_explosion"),
        toggle("interaction.prevent_anchor_explosion"),
        toggle("interaction.prevent_water_wastage"),
        toggle("equipment.auto_switch_elytra"),
        toggle("highlight.enabled"),
        SettingSpec::choice(
            "highlight.filter_mode",
            label("highlight.filter_mode"),
            [
                "oh_my_horizon_client.choice.allowlist",
                "oh_my_horizon_client.choice.denylist",
                "oh_my_horizon_client.choice.all",
            ],
            0,
        )
        .tooltip(label("highlight.filter_mode.tooltip")),
        SettingSpec::text_list(
            "highlight.allowlist",
            label("highlight.allowlist"),
            DEFAULT_ENTITIES,
            256,
        )
        .tooltip(label("highlight.allowlist.tooltip")),
        SettingSpec::text_list(
            "highlight.denylist",
            label("highlight.denylist"),
            std::iter::empty::<String>(),
            256,
        )
        .tooltip(label("highlight.denylist.tooltip")),
        SettingSpec::color("highlight.color", label("highlight.color"), 0xffffff)
            .tooltip(label("highlight.color.tooltip")),
        toggle("highlight.named"),
    ];
    specs.extend(crate::features::auto_fish::Controller::definitions());
    specs.extend(crate::features::movement::Controller::definitions());
    specs.extend(crate::features::freecam::Controller::definitions());
    specs.extend(crate::features::rapid_click::Controller::definitions());
    specs.extend(crate::features::rendering::Controller::definitions());
    specs.extend(crate::features::waypoints::definitions());
    specs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_labels_tooltips_and_choices_exist_in_both_languages() {
        let en: mod_api::serde_json::Value = mod_api::serde_json::from_str(include_str!(
            "../assets/oh_my_horizon_client/lang/en_us.json"
        ))
        .unwrap();
        let zh: mod_api::serde_json::Value = mod_api::serde_json::from_str(include_str!(
            "../assets/oh_my_horizon_client/lang/zh_cn.json"
        ))
        .unwrap();
        let en = en.as_object().unwrap();
        let zh = zh.as_object().unwrap();
        for spec in definitions() {
            spec.check().unwrap();
            for key in std::iter::once(spec.label.as_str()).chain(spec.tooltip.as_deref()) {
                assert!(
                    en.get(key)
                        .and_then(|value| value.as_str())
                        .is_some_and(|text| !text.is_empty()),
                    "Missing English text: {key}"
                );
                assert!(
                    zh.get(key)
                        .and_then(|value| value.as_str())
                        .is_some_and(|text| !text.is_empty()),
                    "Missing Chinese text: {key}"
                );
            }
            if let mod_api::SettingKind::Choice { options, .. } = spec.kind {
                for key in options {
                    assert!(en.contains_key(&key), "Missing English choice: {key}");
                    assert!(zh.contains_key(&key), "Missing Chinese choice: {key}");
                }
            }
        }
        assert_eq!(en.keys().collect::<Vec<_>>(), zh.keys().collect::<Vec<_>>());
    }
}
