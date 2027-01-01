use mod_api::{ClientHost, ClientMiningPredictEvent, Flow, Hand, SettingSpec};

use crate::support::filter::{PatternList, translated_name};

const PREFIX: &str = "oh_my_horizon_client.setting";
const SCAFFOLD_ID: &str = "minecraft:scaffolding";
const DEFAULT_ITEMS: [&str; 2] = ["minecraft:air", "minecraft:scaffolding"];

#[derive(Clone, Debug)]
pub struct Controller {
    prevent_scaffold_break: bool,
    scaffold_break_items: PatternList,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            prevent_scaffold_break: false,
            scaffold_break_items: PatternList::substrings(DEFAULT_ITEMS),
        }
    }
}

impl Controller {
    pub fn definitions() -> Vec<SettingSpec> {
        let label = |key| format!("{PREFIX}.{key}");
        vec![
            SettingSpec::toggle(
                "scaffolding.prevent_break",
                label("scaffolding.prevent_break"),
                false,
            )
            .tooltip(label("scaffolding.prevent_break.tooltip")),
            SettingSpec::text_list(
                "scaffolding.break_allowlist",
                label("scaffolding.break_allowlist"),
                DEFAULT_ITEMS,
                256,
            )
            .tooltip(label("scaffolding.break_allowlist.tooltip")),
        ]
    }

    pub fn reload(&mut self, host: &dyn ClientHost) {
        self.prevent_scaffold_break = host
            .setting_bool("scaffolding.prevent_break")
            .unwrap_or(false);
        self.scaffold_break_items = host
            .setting_text_list("scaffolding.break_allowlist")
            .map(PatternList::substrings)
            .unwrap_or_else(|| PatternList::substrings(DEFAULT_ITEMS));
    }

    pub fn predict_mining(
        &self,
        host: &dyn ClientHost,
        event: &mut ClientMiningPredictEvent,
    ) -> Flow {
        if !self.prevent_scaffold_break {
            return Flow::Continue;
        }
        let scaffold = host
            .client_session()
            .client_level()
            .and_then(|level| level.block_state(host, event.prediction.pos))
            .is_some_and(|state| is_scaffolding_id(&state.block().id(host)));
        if scaffold && !self.main_hand_matches(host) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn main_hand_matches(&self, host: &dyn ClientHost) -> bool {
        let held = host.local_held_stack(Hand::Main);
        let id = held.as_ref().map(|stack| stack.item().id(host));
        let id = id.as_deref().unwrap_or("minecraft:air");
        self.scaffold_break_items
            .matches_named(id, || translated_name(host, "item", id))
    }
}

fn is_scaffolding_id(id: &str) -> bool {
    id == SCAFFOLD_ID
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffold_predicate_distinguishes_exact_block_id() {
        assert!(is_scaffolding_id("minecraft:scaffolding"));
        assert!(!is_scaffolding_id("minecraft:scaffold"));
        assert!(!is_scaffolding_id("other:scaffolding"));
    }

    #[test]
    fn default_main_hand_exemptions_are_air_and_scaffolding() {
        let controller = Controller::default();
        assert!(controller.scaffold_break_items.matches("minecraft:air"));
        assert!(
            controller
                .scaffold_break_items
                .matches("minecraft:scaffolding")
        );
        assert!(
            !controller
                .scaffold_break_items
                .matches("minecraft:diamond_pickaxe")
        );
        assert!(!PatternList::substrings(["pickaxe"]).matches("minecraft:stick"));
        assert!(PatternList::substrings(["pickaxe"]).matches("minecraft:diamond_pickaxe"));
    }
}
