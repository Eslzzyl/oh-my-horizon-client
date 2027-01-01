use mod_api::{ClickInput, ClientClickInputEvent, ClientHost, SettingSpec};

const PREFIX: &str = "oh_my_horizon_client.setting";
const DEFAULT_COUNT: u32 = 2;
const MAX_COUNT: u32 = 64;

pub struct Controller {
    left: bool,
    right: bool,
    left_count: u32,
    right_count: u32,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            left: false,
            right: false,
            left_count: DEFAULT_COUNT,
            right_count: DEFAULT_COUNT,
        }
    }
}

impl Controller {
    pub fn definitions() -> Vec<SettingSpec> {
        let label = |key| format!("{PREFIX}.{key}");
        let mut specs = Vec::with_capacity(4);
        for (enabled, count) in [
            ("clicking.fast_left", "clicking.left_count"),
            ("clicking.fast_right", "clicking.right_count"),
        ] {
            specs.push(
                SettingSpec::toggle(enabled, label(enabled), false)
                    .tooltip(format!("{PREFIX}.{enabled}.tooltip")),
            );
            specs.push(
                SettingSpec::range(
                    count,
                    label(count),
                    1.0,
                    f64::from(MAX_COUNT),
                    1.0,
                    f64::from(DEFAULT_COUNT),
                )
                .tooltip(format!("{PREFIX}.{count}.tooltip")),
            );
        }
        specs
    }

    pub fn reload(&mut self, host: &dyn ClientHost) {
        self.left = host.setting_bool("clicking.fast_left").unwrap_or(false);
        self.right = host.setting_bool("clicking.fast_right").unwrap_or(false);
        self.left_count = host
            .setting_f64("clicking.left_count")
            .unwrap_or(f64::from(DEFAULT_COUNT))
            .round() as u32;
        self.right_count = host
            .setting_f64("clicking.right_count")
            .unwrap_or(f64::from(DEFAULT_COUNT))
            .round() as u32;
    }

    pub fn input(
        &self,
        host: &dyn ClientHost,
        event: &ClientClickInputEvent,
    ) -> Option<ClickInput> {
        let mut input = event.vanilla;
        let left = self.left && input.attack_down;
        let right = self.right && input.use_down;
        // Only the queued phase consumes counts. A replacement here acts this tick,
        // so synthetic presses cannot build a backlog after the button is released.
        if event.held_repeat || !(left || right) || !host.playing() || !host.window_focused() {
            return None;
        }
        if left {
            input.attack_clicks = input.attack_clicks.max(self.left_count);
        }
        if right {
            input.use_clicks = input.use_clicks.max(self.right_count);
        }
        // Keep the engine's action paths, held mining and all cooldowns unchanged.
        (input != event.vanilla).then_some(input)
    }
}

#[cfg(test)]
mod tests {
    use mod_api::Host;

    use super::*;

    struct InputHost {
        playing: bool,
        focused: bool,
    }
    impl Default for InputHost {
        fn default() -> Self {
            Self {
                playing: true,
                focused: true,
            }
        }
    }
    impl Host for InputHost {}
    mod_api::impl_host_areas!(InputHost);
    impl ClientHost for InputHost {}
    mod_api::impl_client_host_areas!(InputHost, except(client_input, screens));
    impl mod_api::prelude::ClientInputClientHost for InputHost {
        fn playing(&self) -> bool {
            self.playing
        }
    }
    impl mod_api::prelude::ScreensClientHost for InputHost {
        fn window_focused(&self) -> bool {
            self.focused
        }
    }

    fn held() -> ClientClickInputEvent {
        ClientClickInputEvent {
            held_repeat: false,
            vanilla: ClickInput {
                miss_time: 8,
                right_click_delay: 4,
                use_delay: 4,
                attack_clicks: 1,
                use_clicks: 1,
                attack_down: true,
                use_down: true,
            },
        }
    }

    #[test]
    fn buttons_are_independent_and_keep_cooldowns_and_held_mining() {
        let host = InputHost::default();
        let event = held();
        for (left, right) in [(true, false), (false, true), (true, true)] {
            let controller = Controller {
                left,
                right,
                left_count: 3,
                right_count: 5,
            };
            let input = controller.input(&host, &event).unwrap();
            assert_eq!(input.attack_clicks, if left { 3 } else { 1 });
            assert_eq!(input.use_clicks, if right { 5 } else { 1 });
            assert_eq!(
                (input.miss_time, input.right_click_delay, input.use_delay),
                (8, 4, 4)
            );
            assert!(input.attack_down && input.use_down);
        }
    }

    #[test]
    fn release_and_held_repeat_never_schedule_extra_clicks() {
        let controller = Controller {
            left: true,
            right: true,
            ..Controller::default()
        };
        let host = InputHost::default();
        let mut event = held();
        event.held_repeat = true;
        assert!(controller.input(&host, &event).is_none());
        event.held_repeat = false;
        (event.vanilla.attack_down, event.vanilla.use_down) = (false, false);
        assert!(controller.input(&host, &event).is_none());
        assert!(Controller::default().input(&host, &held()).is_none());
    }

    #[test]
    fn unfocused_windows_and_open_screens_do_not_synthesize_clicks() {
        let controller = Controller {
            left: true,
            right: true,
            ..Controller::default()
        };
        for (playing, focused) in [(false, true), (true, false), (false, false)] {
            assert!(
                controller
                    .input(&InputHost { playing, focused }, &held())
                    .is_none()
            );
        }
    }

    #[test]
    fn counts_cover_one_through_queue_limit_without_accumulating() {
        let host = InputHost::default();
        for count in [1, MAX_COUNT] {
            let controller = Controller {
                left: true,
                right: true,
                left_count: count,
                right_count: count,
            };
            let mut event = held();
            (event.vanilla.attack_clicks, event.vanilla.use_clicks) = (0, 0);
            for _ in 0..3 {
                let input = controller.input(&host, &event).unwrap();
                assert_eq!((input.attack_clicks, input.use_clicks), (count, count));
            }
            (event.vanilla.attack_down, event.vanilla.use_down) = (false, false);
            assert!(controller.input(&host, &event).is_none());
        }
    }

    #[test]
    fn queued_physical_clicks_are_preserved_when_above_configured_rate() {
        let controller = Controller {
            left: true,
            right: true,
            left_count: 2,
            right_count: 4,
        };
        let mut event = held();
        (event.vanilla.attack_clicks, event.vanilla.use_clicks) = (7, 1);
        let input = controller.input(&InputHost::default(), &event).unwrap();
        assert_eq!((input.attack_clicks, input.use_clicks), (7, 4));
    }
}
