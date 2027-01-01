use mod_api::{
    CameraPoseEvent, CameraType, ClickInput, ClientHost, EntityRef, Flow, MovementInputV2Event,
    PlayerTurnEvent, SettingSpec,
};

use crate::config::MOD_ID;

const ENABLED: &str = "freecam.enabled";
const PREFIX: &str = "oh_my_horizon_client.setting";
const DEFAULT_SPEED: f64 = 1.0;

#[derive(Clone, Copy, Default)]
struct Motion {
    forward: f64,
    strafe: f64,
    vertical: f64,
    sprint: bool,
}

struct Camera {
    player: EntityRef,
    position: [f64; 3],
    previous: [f64; 3],
    yaw: f32,
    pitch: f32,
    saved_view: CameraType,
}

impl Camera {
    fn advance(&mut self, motion: Motion, speed: f64) {
        let length = (motion.forward * motion.forward
            + motion.strafe * motion.strafe
            + motion.vertical * motion.vertical)
            .sqrt()
            .max(1.0);
        let distance = speed * if motion.sprint { 3.0 } else { 1.0 } / length;
        let (sin, cos) = f64::from(self.yaw).to_radians().sin_cos();
        self.position[0] += (motion.strafe * cos - motion.forward * sin) * distance;
        self.position[1] += motion.vertical * distance;
        self.position[2] += (motion.forward * cos + motion.strafe * sin) * distance;
    }
}

pub struct Controller {
    enabled: bool,
    speed: f64,
    camera: Option<Camera>,
    motion: Motion,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            enabled: false,
            speed: DEFAULT_SPEED,
            camera: None,
            motion: Motion::default(),
        }
    }
}

impl Controller {
    pub fn definitions() -> Vec<SettingSpec> {
        let label = |key| format!("{PREFIX}.{key}");
        vec![
            SettingSpec::toggle(ENABLED, label(ENABLED), false)
                .tooltip(label("freecam.enabled.tooltip")),
            SettingSpec::range(
                "freecam.speed",
                label("freecam.speed"),
                0.05,
                8.0,
                0.05,
                DEFAULT_SPEED,
            )
            .tooltip(label("freecam.speed.tooltip")),
        ]
    }

    pub fn reload(&mut self, host: &dyn ClientHost) {
        self.enabled = host.setting_bool(ENABLED).unwrap_or(false);
        self.speed = host.setting_f64("freecam.speed").unwrap_or(DEFAULT_SPEED);
        if !self.enabled {
            self.stop(host);
        }
    }

    pub fn active(&self) -> bool {
        self.camera.is_some()
    }

    /// Establish the detached view before this tick's movement and interactions.
    pub fn tick_pre(&mut self, host: &dyn ClientHost) {
        self.motion = Motion::default();
        if !self.enabled {
            return;
        }
        let Some(player) = host.local_player() else {
            self.reset(host);
            return;
        };
        let entity = player.entity();
        if let Some(camera) = self.camera.as_mut() {
            if camera.player != entity {
                self.reset(host);
            } else {
                camera.previous = camera.position;
            }
            return;
        }
        let (Some(position), Some([yaw, pitch])) =
            (entity.eye_position(host), host.local_rotation())
        else {
            return;
        };
        self.camera = Some(Camera {
            player: entity,
            position,
            previous: position,
            yaw,
            pitch,
            saved_view: host.camera_type(),
        });
        host.set_camera_type(CameraType::ThirdPersonBack);
    }

    pub fn movement_input(&mut self, event: &mut MovementInputV2Event) {
        if !self.active() {
            return;
        }
        self.motion = Motion {
            forward: f64::from(event.forward),
            strafe: f64::from(event.strafe),
            vertical: f64::from(u8::from(event.jump)) - f64::from(u8::from(event.sneak)),
            sprint: event.sprint,
        };
        (event.forward, event.strafe) = (0.0, 0.0);
        (event.jump, event.sneak, event.sprint) = (false, false, false);
        (
            event.forward_key,
            event.backward_key,
            event.left_key,
            event.right_key,
        ) = (false, false, false, false);
        event.hold_sprint_off = true;
    }

    /// Advance after input was captured; menus, focus loss and pause stop flight.
    pub fn tick_post(&mut self, host: &dyn ClientHost) {
        if let Some(camera) = self.camera.as_mut()
            && host.playing()
            && host.window_focused()
            && !host.is_paused()
        {
            camera.advance(self.motion, self.speed);
        }
    }

    pub fn turn(&mut self, event: &PlayerTurnEvent) -> Flow {
        let Some(camera) = self.camera.as_mut() else {
            return Flow::Continue;
        };
        camera.yaw += (event.xo * 0.15) as f32;
        camera.pitch = (camera.pitch + (event.yo * 0.15) as f32).clamp(-90.0, 90.0);
        Flow::Cancel
    }

    pub fn pose(&self, event: &mut CameraPoseEvent<'_>) {
        if let Some(camera) = &self.camera {
            for axis in 0..3 {
                event.position[axis] = camera.previous[axis]
                    + (camera.position[axis] - camera.previous[axis]) * f64::from(event.partial);
            }
            (event.yaw, event.pitch) = (camera.yaw, camera.pitch);
        }
    }

    pub fn click_input(&self, mut input: ClickInput) -> Option<ClickInput> {
        if !self.active() {
            return None;
        }
        (input.attack_clicks, input.use_clicks) = (0, 0);
        (input.attack_down, input.use_down) = (false, false);
        Some(input)
    }

    /// Dimension changes, respawns and disconnects release the view and its toggle.
    pub fn reset(&mut self, host: &dyn ClientHost) {
        self.stop(host);
        if self.enabled {
            self.enabled = false;
            host.set_setting(MOD_ID, ENABLED, "false");
        }
    }

    fn stop(&mut self, host: &dyn ClientHost) {
        if let Some(camera) = self.camera.take() {
            host.set_camera_type(camera.saved_view);
        }
        self.motion = Motion::default();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use mod_api::{Host, PlayerRef, WorldEpoch};

    use super::*;

    struct ViewHost {
        view: Cell<CameraType>,
        enabled: Cell<bool>,
        player: Option<PlayerRef>,
        playing: bool,
        focused: bool,
        paused: bool,
    }

    impl Default for ViewHost {
        fn default() -> Self {
            Self {
                view: Cell::new(CameraType::ThirdPersonBack),
                enabled: Cell::new(true),
                player: None,
                playing: true,
                focused: true,
                paused: false,
            }
        }
    }

    impl Host for ViewHost {}
    mod_api::impl_host_areas!(ViewHost, except(config));
    impl mod_api::prelude::ConfigHost for ViewHost {
        fn set_setting(&self, mod_id: &str, key: &str, value: &str) {
            assert_eq!((mod_id, key, value), (MOD_ID, ENABLED, "false"));
            self.enabled.set(false);
        }
    }
    impl ClientHost for ViewHost {}
    mod_api::impl_client_host_areas!(
        ViewHost,
        except(client_view, config, client_input, screens, menus)
    );
    impl mod_api::prelude::ClientViewClientHost for ViewHost {
        fn camera_type(&self) -> CameraType {
            self.view.get()
        }
        fn set_camera_type(&self, view: CameraType) {
            self.view.set(view);
        }
        fn is_paused(&self) -> bool {
            self.paused
        }
    }
    impl mod_api::prelude::ConfigClientHost for ViewHost {
        fn setting_bool(&self, _: &str) -> Option<bool> {
            Some(self.enabled.get())
        }
        fn setting_f64(&self, _: &str) -> Option<f64> {
            Some(DEFAULT_SPEED)
        }
    }
    impl mod_api::prelude::ClientInputClientHost for ViewHost {
        fn playing(&self) -> bool {
            self.playing
        }
    }
    impl mod_api::prelude::ScreensClientHost for ViewHost {
        fn window_focused(&self) -> bool {
            self.focused
        }
    }
    impl mod_api::prelude::MenusClientHost for ViewHost {
        fn local_player(&self) -> Option<PlayerRef> {
            self.player
        }
    }

    fn active(view: CameraType) -> Controller {
        Controller {
            enabled: true,
            camera: Some(Camera {
                player: EntityRef::new(WorldEpoch::new(1), 7),
                position: [0.0, 64.0, 0.0],
                previous: [0.0, 64.0, 0.0],
                yaw: 0.0,
                pitch: 0.0,
                saved_view: view,
            }),
            ..Controller::default()
        }
    }

    fn movement() -> MovementInputV2Event {
        MovementInputV2Event {
            forward: 1.0,
            strafe: 1.0,
            jump: true,
            sneak: false,
            forward_key: true,
            backward_key: false,
            left_key: true,
            right_key: false,
            sprint: true,
            hold_sprint_off: false,
        }
    }

    #[test]
    fn flight_consumes_player_input_and_normalizes_diagonal_speed() {
        let mut controller = active(CameraType::FirstPerson);
        let mut event = movement();
        controller.movement_input(&mut event);
        assert_eq!((event.forward, event.strafe), (0.0, 0.0));
        assert!(!event.jump && !event.sneak && !event.sprint);
        assert!(!event.forward_key && !event.backward_key && !event.left_key && !event.right_key);
        assert!(event.hold_sprint_off);
        controller.tick_post(&ViewHost::default());
        let pos = controller.camera.as_ref().unwrap().position;
        let distance = (pos[0] * pos[0] + (pos[1] - 64.0).powi(2) + pos[2] * pos[2]).sqrt();
        assert!((distance - 3.0).abs() < 1e-10);
        assert!((pos[0] - pos[2]).abs() < 1e-10);
        assert!(pos[1] > 64.0);
    }

    #[test]
    fn mouse_turn_isolated_from_player_and_pitch_clamped_in_both_directions() {
        let mut controller = active(CameraType::FirstPerson);
        let mut event = PlayerTurnEvent {
            xo: 100.0,
            yo: 1000.0,
            cancelled: false,
        };
        assert!(matches!(controller.turn(&event), Flow::Cancel));
        let mut position = [0.0; 3];
        let mut pose = CameraPoseEvent {
            partial: 0.5,
            position: &mut position,
            yaw: 0.0,
            pitch: 0.0,
        };
        controller.pose(&mut pose);
        assert_eq!((pose.yaw, pose.pitch), (15.0, 90.0));
        event.yo = -2000.0;
        controller.turn(&event);
        assert_eq!(controller.camera.as_ref().unwrap().pitch, -90.0);
        controller.camera = None;
        assert!(matches!(controller.turn(&event), Flow::Continue));
    }

    #[test]
    fn camera_position_interpolates_and_ignores_collision_geometry() {
        let mut controller = active(CameraType::FirstPerson);
        controller.camera.as_mut().unwrap().yaw = 90.0;
        controller.motion.forward = 1.0;
        controller.speed = 8.0;
        controller.tick_post(&ViewHost::default());
        let mut position = [0.0; 3];
        controller.pose(&mut CameraPoseEvent {
            partial: 0.25,
            position: &mut position,
            yaw: 0.0,
            pitch: 0.0,
        });
        assert!((position[0] + 2.0).abs() < 1e-10);
        assert_eq!(position[1], 64.0);
        assert!(position[2].abs() < 1e-10);
    }

    #[test]
    fn menus_focus_loss_and_pause_stop_flight() {
        let mut controller = active(CameraType::FirstPerson);
        controller.motion.forward = 1.0;
        for (playing, focused, paused) in [
            (false, true, false),
            (true, false, false),
            (true, true, true),
        ] {
            controller.tick_post(&ViewHost {
                playing,
                focused,
                paused,
                ..ViewHost::default()
            });
            assert_eq!(
                controller.camera.as_ref().unwrap().position,
                [0.0, 64.0, 0.0]
            );
        }
    }

    #[test]
    fn reset_restores_every_perspective_clears_input_and_disables_reentry() {
        for view in [
            CameraType::FirstPerson,
            CameraType::ThirdPersonBack,
            CameraType::ThirdPersonFront,
        ] {
            let host = ViewHost::default();
            let mut controller = active(view);
            controller.motion.forward = 1.0;
            controller.reset(&host);
            assert_eq!(host.view.get(), view);
            assert!(!host.enabled.get());
            assert!(!controller.active());
            assert_eq!(controller.motion.forward, 0.0);
            controller.tick_pre(&host);
            controller.reset(&host);
            assert!(!controller.active());
            assert_eq!(host.view.get(), view);
        }
    }

    #[test]
    fn disabling_from_settings_releases_the_camera_immediately() {
        let host = ViewHost::default();
        host.enabled.set(false);
        let mut controller = active(CameraType::ThirdPersonFront);
        controller.reload(&host);
        assert!(!controller.active());
        assert_eq!(host.view.get(), CameraType::ThirdPersonFront);
    }

    #[test]
    fn missing_or_replaced_player_releases_the_old_camera() {
        for player in [
            None,
            Some(mod_api::__private::game::player_ref(
                EntityRef::new(WorldEpoch::new(1), 8),
                42,
            )),
        ] {
            let host = ViewHost {
                player,
                ..ViewHost::default()
            };
            let mut controller = active(CameraType::FirstPerson);
            controller.tick_pre(&host);
            assert!(!controller.active());
            assert!(!host.enabled.get());
            assert_eq!(host.view.get(), CameraType::FirstPerson);
        }
    }

    #[test]
    fn mod_hooks_prioritize_freecam_over_rapid_clicks_and_perspective_changes() {
        let mut host = ViewHost::default();
        let client = crate::Mod::default();
        client.initialized.set(()).unwrap();
        *client.freecam.lock().unwrap() = active(CameraType::FirstPerson);
        client.rapid_click.lock().unwrap().reload(&host);
        let mut event = mod_api::ClientClickInputEvent {
            held_repeat: false,
            vanilla: ClickInput {
                attack_down: true,
                use_down: true,
                ..ClickInput::default()
            },
        };
        for phase in [false, true] {
            event.held_repeat = phase;
            let input = mod_api::Hooks::client_click_input(&client, &mut host, &mut event).unwrap();
            assert_eq!((input.attack_clicks, input.use_clicks), (0, 0));
            assert!(!input.attack_down && !input.use_down);
        }
        let mut next = CameraType::FirstPerson;
        mod_api::Hooks::camera_type_cycle(
            &client,
            &mut host,
            &mut mod_api::CameraTypeCycleEvent {
                previous: CameraType::ThirdPersonFront,
                next: &mut next,
            },
        );
        assert_eq!(next, CameraType::ThirdPersonBack);
        client.freecam.lock().unwrap().reset(&host);
        event.held_repeat = false;
        let input = mod_api::Hooks::client_click_input(&client, &mut host, &mut event).unwrap();
        assert_eq!((input.attack_clicks, input.use_clicks), (1, 1));
        assert_eq!(host.view.get(), CameraType::FirstPerson);
    }

    #[test]
    fn detached_camera_blocks_queued_and_held_actions_in_both_phases() {
        let controller = active(CameraType::FirstPerson);
        let input = ClickInput {
            attack_clicks: 64,
            use_clicks: 64,
            attack_down: true,
            use_down: true,
            miss_time: 7,
            right_click_delay: 4,
            use_delay: 4,
        };
        let blocked = controller.click_input(input).unwrap();
        assert_eq!((blocked.attack_clicks, blocked.use_clicks), (0, 0));
        assert!(!blocked.attack_down && !blocked.use_down);
        assert_eq!(
            (
                blocked.miss_time,
                blocked.right_click_delay,
                blocked.use_delay
            ),
            (7, 4, 4)
        );
        assert!(Controller::default().click_input(input).is_none());
    }
}
