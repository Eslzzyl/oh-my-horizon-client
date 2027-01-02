use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use mod_api::{
    AddDestroyEffectsEvent, AddHitEffectsEvent, BlockPart, ClientHost, Flow, Registrar,
    RegistrationContext, RegistrationReadError, SettingSpec,
};

const PREFIX: &str = "oh_my_horizon_client.setting";
// The pinned 26.4.1 SDK's Wasm registration context does not receive registry data.
// This list comes from that game's generated registries.json, minecraft:block entries.
const BUILTIN_BLOCKS_VERSION: &str = "26.4.1";
const BUILTIN_BLOCKS: &str = include_str!("vanilla_blocks_26_4_1.txt");
const BLOCK_PARTICLES: u8 = 1;
const DEAD_MOBS: u8 = 2;
const FALLING_BLOCKS: u8 = 4;
const ALL_PARTICLES: u8 = 8;
const SETTINGS: [(&str, u8); 4] = [
    (
        "rendering.disable_block_breaking_particles",
        BLOCK_PARTICLES,
    ),
    ("rendering.hide_dead_mobs", DEAD_MOBS),
    ("rendering.hide_falling_blocks", FALLING_BLOCKS),
    ("rendering.disable_particles", ALL_PARTICLES),
];

#[derive(Default)]
pub struct Controller {
    // Rendering and particle callbacks read one cached word, without config IO or a mutex.
    flags: AtomicU8,
}

impl Controller {
    pub fn definitions() -> Vec<SettingSpec> {
        SETTINGS
            .iter()
            .map(|(key, _)| {
                SettingSpec::toggle(*key, format!("{PREFIX}.{key}"), false)
                    .tooltip(format!("{PREFIX}.{key}.tooltip"))
            })
            .collect()
    }

    pub fn register(
        self: &Arc<Self>,
        registrar: &mut dyn Registrar,
        context: &RegistrationContext,
    ) {
        match context.registry("minecraft:block") {
            Ok(blocks) => self.register_blocks(registrar, blocks.iter().map(String::as_str)),
            Err(RegistrationReadError::Unavailable)
                if context.game_version() == BUILTIN_BLOCKS_VERSION =>
            {
                self.register_blocks(registrar, BUILTIN_BLOCKS.lines());
            }
            Err(error) => context.refuse(&format!(
                "Cannot register block particle controls: {error}; the bundled block list targets Minecraft {BUILTIN_BLOCKS_VERSION}"
            )),
        }
    }

    fn register_blocks<'a>(
        self: &Arc<Self>,
        registrar: &mut dyn Registrar,
        blocks: impl Iterator<Item = &'a str>,
    ) {
        let part: Arc<dyn BlockPart> = self.clone();
        for id in blocks {
            let key = registrar.block_key(id);
            registrar.attach_block_part(key, std::any::type_name::<Self>(), part.clone());
        }
    }

    pub fn reload(&self, host: &dyn ClientHost) {
        let flags = SETTINGS.iter().fold(0, |flags, (key, bit)| {
            flags
                | if host.setting_bool(key).unwrap_or(false) {
                    *bit
                } else {
                    0
                }
        });
        let previous = self.flags.swap(flags, Ordering::Relaxed);
        if flags & ALL_PARTICLES != 0 && previous & ALL_PARTICLES == 0 {
            host.clear_particles();
        }
    }

    fn block_material(&self, material: &mut Option<(String, u32)>) {
        if self.flags.load(Ordering::Relaxed) & (BLOCK_PARTICLES | ALL_PARTICLES) != 0 {
            *material = None;
        }
    }

    pub fn living(&self, death_time: i32) -> Flow {
        if self.flags.load(Ordering::Relaxed) & DEAD_MOBS != 0 && death_time > 0 {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    pub fn non_living(&self, kind: &str) -> Flow {
        if self.flags.load(Ordering::Relaxed) & FALLING_BLOCKS != 0
            && kind == "minecraft:falling_block"
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    pub fn particle(&self) -> Flow {
        if self.flags.load(Ordering::Relaxed) & ALL_PARTICLES != 0 {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    pub fn frame(&self, host: &dyn ClientHost) {
        // Also removes direct controlled particles, vibrations and pickup animations.
        // This runs per rendered frame, including while a menu or pause is active.
        if self.flags.load(Ordering::Relaxed) & ALL_PARTICLES != 0 {
            host.clear_particles();
        }
    }
}

#[mod_api::horizon_part]
impl BlockPart for Controller {
    fn add_hit_effects(&self, _: &mut dyn ClientHost, event: &mut AddHitEffectsEvent<'_>) {
        self.block_material(event.material);
    }

    fn add_destroy_effects(&self, _: &mut dyn ClientHost, event: &mut AddDestroyEffectsEvent<'_>) {
        self.block_material(event.material);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use mod_api::{ClientHost, Host, prelude::ClientViewClientHost};

    use super::*;

    #[derive(Default)]
    struct RenderHost {
        flags: Cell<u8>,
        clears: Cell<usize>,
    }
    impl Host for RenderHost {}
    mod_api::impl_host_areas!(RenderHost);
    impl ClientHost for RenderHost {}
    mod_api::impl_client_host_areas!(RenderHost, except(config, effects, client_view));
    impl mod_api::prelude::ConfigClientHost for RenderHost {
        fn setting_bool(&self, key: &str) -> Option<bool> {
            SETTINGS
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, flag)| self.flags.get() & flag != 0)
        }
    }
    impl mod_api::prelude::EffectsClientHost for RenderHost {
        fn clear_particles(&self) -> bool {
            self.clears.set(self.clears.get() + 1);
            true
        }
    }
    impl mod_api::prelude::ClientViewClientHost for RenderHost {
        fn is_paused(&self) -> bool {
            true
        }
    }

    fn material() -> Option<(String, u32)> {
        Some(("block/stone".into(), 0x123456))
    }

    #[test]
    fn bundled_block_registry_registers_all_builtin_blocks_without_a_snapshot() {
        let blocks: Vec<_> = BUILTIN_BLOCKS.lines().collect();
        assert_eq!(blocks.len(), 1311);
        assert!(blocks.windows(2).all(|pair| pair[0] < pair[1]));
        for id in ["minecraft:air", "minecraft:stone", "minecraft:oak_log"] {
            assert!(blocks.binary_search(&id).is_ok());
        }

        struct RegisterBlocks;
        #[mod_api::__subscriptions]
        impl mod_api::Hooks for RegisterBlocks {
            fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
                // Recreate the Wasm wire context: runtime metadata crosses, registry data does not.
                let mut writer = mod_api::wire::Writer::new();
                writer.put(&None::<mod_api::InstanceDirectory>);
                writer.put(&Some(mod_api::RuntimeEnvironment::new(
                    mod_api::Dist::Client,
                    BUILTIN_BLOCKS_VERSION.into(),
                    "test".into(),
                    false,
                )));
                writer.put(&None::<Arc<dyn mod_api::StartupScreen>>);
                let context: RegistrationContext =
                    mod_api::wire::Reader::new(writer.bytes()).take().unwrap();
                assert_eq!(
                    context.registry("minecraft:block"),
                    Err(RegistrationReadError::Unavailable)
                );
                Arc::new(Controller::default()).register(registrar, &context);
            }
        }
        let mods = || {
            vec![mod_api::ModEntry::new(
                "block_filter",
                Box::new(RegisterBlocks),
            )]
        };
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }

    #[test]
    fn settings_independently_control_the_four_effects() {
        let host = RenderHost::default();
        let controller = Controller::default();
        for (flags, blocks, dead, falling, particles) in [
            (0, false, false, false, false),
            (BLOCK_PARTICLES, true, false, false, false),
            (DEAD_MOBS, false, true, false, false),
            (FALLING_BLOCKS, false, false, true, false),
            (ALL_PARTICLES, true, false, false, true),
        ] {
            host.flags.set(flags);
            controller.reload(&host);
            let mut crumb = material();
            controller.block_material(&mut crumb);
            assert_eq!(crumb.is_none(), blocks);
            assert_eq!(matches!(controller.living(1), Flow::Cancel), dead);
            assert_eq!(
                matches!(
                    controller.non_living("minecraft:falling_block"),
                    Flow::Cancel
                ),
                falling
            );
            assert_eq!(matches!(controller.particle(), Flow::Cancel), particles);
        }
    }

    #[test]
    fn disabled_debris_filter_preserves_material_and_an_earlier_suppression() {
        let controller = Controller::default();
        let mut crumb = material();
        controller.block_material(&mut crumb);
        assert_eq!(crumb, material());
        crumb = None;
        controller.block_material(&mut crumb);
        assert_eq!(crumb, None);
    }

    #[test]
    fn death_filter_keeps_living_models_and_releases_dying_models_when_disabled() {
        let host = RenderHost::default();
        let controller = Controller::default();
        host.flags.set(DEAD_MOBS);
        controller.reload(&host);
        assert!(matches!(controller.living(0), Flow::Continue));
        for death_time in [1, 19, 20] {
            assert!(matches!(controller.living(death_time), Flow::Cancel));
        }
        host.flags.set(0);
        controller.reload(&host);
        assert!(matches!(controller.living(1), Flow::Continue));
    }

    #[test]
    fn falling_filter_preserves_items_tnt_and_other_entity_types() {
        let host = RenderHost::default();
        let controller = Controller::default();
        host.flags.set(FALLING_BLOCKS);
        controller.reload(&host);
        assert!(matches!(
            controller.non_living("minecraft:falling_block"),
            Flow::Cancel
        ));
        for kind in [
            "minecraft:item",
            "minecraft:tnt",
            "minecraft:painting",
            "example:falling_block",
        ] {
            assert!(matches!(controller.non_living(kind), Flow::Continue));
        }
        host.flags.set(0);
        controller.reload(&host);
        assert!(matches!(
            controller.non_living("minecraft:falling_block"),
            Flow::Continue
        ));
    }

    #[test]
    fn particle_toggle_clears_immediately_and_on_paused_frames_until_disabled() {
        let host = RenderHost::default();
        let controller = Controller::default();
        controller.frame(&host);
        assert_eq!(host.clears.get(), 0);
        host.flags.set(ALL_PARTICLES);
        controller.reload(&host);
        assert_eq!(host.clears.get(), 1);
        assert!(host.is_paused());
        for expected in 2..=4 {
            controller.frame(&host);
            assert_eq!(host.clears.get(), expected);
        }
        controller.reload(&host);
        assert_eq!(host.clears.get(), 4);
        host.flags.set(0);
        controller.reload(&host);
        controller.frame(&host);
        assert_eq!(host.clears.get(), 4);
        assert!(matches!(controller.particle(), Flow::Continue));
    }

    #[test]
    fn master_particle_toggle_preserves_the_independent_debris_choice() {
        let host = RenderHost::default();
        let controller = Controller::default();
        for flags in [ALL_PARTICLES | BLOCK_PARTICLES, BLOCK_PARTICLES] {
            host.flags.set(flags);
            controller.reload(&host);
            let mut crumb = material();
            controller.block_material(&mut crumb);
            assert_eq!(crumb, None);
        }
        assert!(matches!(controller.particle(), Flow::Continue));
        host.flags.set(ALL_PARTICLES);
        controller.reload(&host);
        host.flags.set(0);
        controller.reload(&host);
        let mut crumb = material();
        controller.block_material(&mut crumb);
        assert_eq!(crumb, material());
        assert!(matches!(controller.particle(), Flow::Continue));
    }
}
