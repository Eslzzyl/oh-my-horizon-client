use crate::config::Config;
use mod_api::{ClientHost, EntityRef, MenuClick, MenuSlotBacking, MouseButton, WorldEpoch};

const ELYTRA_ID: &str = "minecraft:elytra";

#[derive(Default)]
pub struct ElytraState {
    was_gliding: bool,
    world_epoch: Option<WorldEpoch>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Elytra,
    Chestplate,
}

#[derive(Default)]
struct FlightConditions {
    on_ground: bool,
    gliding: bool,
    in_water: bool,
    levitating: bool,
}

impl FlightConditions {
    fn target(&self, chest_is_elytra: bool, was_gliding: bool) -> Option<Target> {
        if chest_is_elytra && was_gliding && !self.gliding {
            Some(Target::Chestplate)
        } else if !chest_is_elytra
            && !self.on_ground
            && !self.gliding
            && !self.in_water
            && !self.levitating
        {
            Some(Target::Elytra)
        } else {
            None
        }
    }
}

fn matches_target(target: Target, id: &str) -> bool {
    match target {
        Target::Elytra => id == ELYTRA_ID,
        Target::Chestplate => id.contains("_chestplate"),
    }
}

fn candidate_slot(
    count: usize,
    target: Target,
    mut id: impl FnMut(usize) -> Option<String>,
) -> Option<usize> {
    (0..count).find(|&slot| id(slot).is_some_and(|id| matches_target(target, &id)))
}

fn has_levitation(host: &dyn ClientHost, player: EntityRef) -> bool {
    host.living(player)
        .zip(host.effect_key("minecraft:levitation"))
        .is_some_and(|(living, effect)| living.potion_affected(host, effect))
}

pub fn tick(host: &mut dyn ClientHost, config: &Config, state: &mut ElytraState) {
    if !config.auto_switch_elytra {
        state.was_gliding = false;
        return;
    }
    let Some(player) = host.local_player() else {
        *state = ElytraState::default();
        return;
    };
    let epoch = player.entity().epoch();
    if state.world_epoch != Some(epoch) {
        state.was_gliding = false;
        state.world_epoch = Some(epoch);
    }
    let gliding = host.local_is_fall_flying();
    let chest_is_elytra = host
        .local_chest_armor()
        .is_some_and(|stack| stack.item().id(host) == ELYTRA_ID);
    let movement = FlightConditions {
        on_ground: host.local_is_on_ground(),
        gliding,
        in_water: player.entity().is_in_water(host).unwrap_or(false),
        levitating: has_levitation(host, player.entity()),
    };
    let target = movement.target(chest_is_elytra, state.was_gliding);
    state.was_gliding = gliding;
    let Some(target) = target else { return };

    let Some(mut menu) = player.container_menu(host) else {
        return;
    };
    const CHEST_SLOT: usize = 6;
    if !matches!(
        menu.slot_backing(host, CHEST_SLOT),
        Some(MenuSlotBacking::Player(38))
    ) {
        host.close_screen();
        let Some(inventory) = player.container_menu(host) else {
            return;
        };
        menu = inventory;
        if !matches!(
            menu.slot_backing(host, CHEST_SLOT),
            Some(MenuSlotBacking::Player(38))
        ) {
            return;
        }
    }
    let Some(count) = menu.slot_count(host) else {
        return;
    };
    let Some(slot) = candidate_slot(count, target, |slot| {
        menu.slot(host, slot)
            .flatten()
            .map(|stack| stack.item().id(host))
    }) else {
        return;
    };
    let pickup = |slot| MenuClick::Pickup {
        slot: Some(slot),
        button: MouseButton::Left,
    };
    let _ = menu.click(host, &[pickup(slot), pickup(CHEST_SLOT), pickup(slot)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_jump_or_walking_off_a_ledge_equips_without_a_second_key_edge() {
        let mut movement = FlightConditions {
            on_ground: true,
            ..Default::default()
        };
        assert_eq!(movement.target(false, false), None);
        movement.on_ground = false;
        assert_eq!(movement.target(false, false), Some(Target::Elytra));
        assert_eq!(movement.target(true, false), None);
    }

    #[test]
    fn takeoff_obeys_original_water_gliding_and_levitation_conditions() {
        for movement in [
            FlightConditions {
                in_water: true,
                ..Default::default()
            },
            FlightConditions {
                gliding: true,
                ..Default::default()
            },
            FlightConditions {
                levitating: true,
                ..Default::default()
            },
        ] {
            assert_eq!(movement.target(false, false), None);
        }
        assert_eq!(
            FlightConditions::default().target(false, false),
            Some(Target::Elytra)
        );
    }

    #[test]
    fn stopping_gliding_restores_a_chestplate_before_landing_including_in_water() {
        let movement = FlightConditions {
            in_water: true,
            ..Default::default()
        };
        assert_eq!(movement.target(true, true), Some(Target::Chestplate));
        assert_eq!(movement.target(true, false), None);
        assert_eq!(
            FlightConditions {
                gliding: true,
                ..Default::default()
            }
            .target(true, true),
            None
        );
    }

    #[test]
    fn inventory_search_includes_crafting_and_offhand_in_screen_handler_order() {
        assert_eq!(
            candidate_slot(46, Target::Elytra, |slot| {
                [1, 9, 36, 45].contains(&slot).then(|| ELYTRA_ID.to_owned())
            }),
            Some(1)
        );
        assert_eq!(
            candidate_slot(46, Target::Elytra, |slot| {
                (slot == 45).then(|| ELYTRA_ID.to_owned())
            }),
            Some(45)
        );
        assert_eq!(
            candidate_slot(46, Target::Chestplate, |slot| {
                (slot == 12).then(|| "example:custom_chestplate".to_owned())
            }),
            Some(12)
        );
        assert_eq!(
            candidate_slot(46, Target::Chestplate, |_| Some(ELYTRA_ID.to_owned())),
            None
        );
    }
}
