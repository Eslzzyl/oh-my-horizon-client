//! Client-side quality-of-life utilities for Horizon, distributed as a Wasm mod.
mod config;
mod features;
mod hooks;
mod hotkeys;
mod picker;
mod shortcuts;
mod state;
mod support;
mod ui;

use std::sync::{Arc, Mutex, OnceLock, RwLock, RwLockReadGuard};

use mod_api::{
    CameraPoseEvent, CameraType, CameraTypeCycleEvent, ClickInput, ClientChatReceivedEvent,
    ClientClickInputEvent, ClientHost, ClientLevelLoadEvent, ClientLevelUnloadEvent,
    ClientMiningPredictEvent, ClientParticleAddedEvent, ClientPlayerLoggingOutEvent,
    ClientTickPostEvent, ClientTickPreEvent, CommandEvent, DataLoadContext, EntityOutlineEvent,
    Flow, Hooks, InputKeyEvent, InteractionKeyMappingTriggeredEvent, KeyAction, KeyMappingPreEvent,
    LoopContext, ModifyDefaultComponentsEvent, MouseButtonPostEvent, MovementInputV2Event,
    PlayerTurnEvent, RegisterClientCommandsEvent, Registrar, RegistrationContext,
    RenderFramePreEvent, RenderLevelStageEvent, RenderLivingPreEvent, RenderNonLivingPreEvent,
    ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenKeyReleasedPreEvent,
    ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenOpening, ScreenOpeningEvent,
    ScreenRenderPostEvent, ScreenRenderPreEvent, ScreenWidgetClickEvent, ScreenWidgetsEvent,
    SettingChangedEvent,
};

use config::Config;
use state::State;

#[derive(Default)]
pub struct Mod {
    config: OnceLock<RwLock<Config>>,
    state: Mutex<State>,
    ui: Mutex<ui::Ui>,
    shortcuts: Mutex<shortcuts::Shortcuts>,
    initialized: OnceLock<()>,
    movement: Mutex<features::movement::Controller>,
    freecam: Mutex<features::freecam::Controller>,
    auto_fish: Mutex<features::auto_fish::Controller>,
    rapid_click: Mutex<features::rapid_click::Controller>,
    rendering: Arc<features::rendering::Controller>,
    waypoints: Mutex<features::waypoints::Controller>,
}

impl Mod {
    fn ensure_settings(&self, host: &dyn ClientHost) {
        self.initialized.get_or_init(|| {
            self.movement.lock().unwrap().reload(host);
            self.freecam.lock().unwrap().reload(host);
            self.auto_fish.lock().unwrap().reload(host);
            self.rapid_click.lock().unwrap().reload(host);
            self.rendering.reload(host);
            self.waypoints.lock().unwrap().reload(host);
        });
    }

    fn refresh_settings(&self, host: &dyn ClientHost) {
        self.ensure_settings(host);
        self.movement.lock().unwrap().reload(host);
        self.freecam.lock().unwrap().reload(host);
        self.auto_fish.lock().unwrap().reload(host);
        self.rapid_click.lock().unwrap().reload(host);
        self.rendering.reload(host);
        self.waypoints.lock().unwrap().reload(host);
        *self
            .config
            .get_or_init(|| RwLock::new(Config::default()))
            .write()
            .unwrap() = Config::load(host);
        self.shortcuts.lock().unwrap().reload(host);
    }

    fn shortcut_action(&self, host: &mut dyn ClientHost, action: Option<shortcuts::Action>) {
        match action {
            Some(shortcuts::Action::OpenConfig) => self.ui.lock().unwrap().open_settings(host),
            Some(shortcuts::Action::CaptureTarget) => self.ui.lock().unwrap().capture(host),
            Some(shortcuts::Action::SendTargetCoordinates) => {
                self.waypoints.lock().unwrap().send_target(host)
            }
            Some(shortcuts::Action::ClearWaypoint) => self.waypoints.lock().unwrap().clear(host),
            Some(shortcuts::Action::Toggle(key)) => {
                let value = !host.setting_bool(key).unwrap_or(false);
                host.set_setting(config::MOD_ID, key, if value { "true" } else { "false" });
                self.refresh_settings(host);
            }
            None => {}
        }
    }

    fn config(&self, host: &dyn ClientHost) -> RwLockReadGuard<'_, Config> {
        self.config
            .get_or_init(|| RwLock::new(Config::load(host)))
            .read()
            .unwrap()
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, context: &RegistrationContext) {
        config::register(registrar, context);
        self.rendering.register(registrar, context);
    }

    fn modify_default_components(
        &self,
        context: &dyn DataLoadContext,
        _: &mut ModifyDefaultComponentsEvent<'_>,
    ) {
        shortcuts::migrate(context);
    }

    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut SettingChangedEvent<'_>) {
        if event.mod_id == config::MOD_ID {
            self.refresh_settings(host);
        }
    }

    fn client_mining_predict(
        &self,
        host: &dyn ClientHost,
        event: &mut ClientMiningPredictEvent,
    ) -> Flow {
        self.ensure_settings(host);
        if self.freecam.lock().unwrap().active() {
            return Flow::Cancel;
        }
        if matches!(
            self.movement.lock().unwrap().predict_mining(host, event),
            Flow::Cancel
        ) {
            return Flow::Cancel;
        }
        hooks::mining::predict(host, &self.config(host), event)
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        if self.freecam.lock().unwrap().active() {
            event.swing_hand = false;
            return Flow::Cancel;
        }
        let config = self.config(host);
        hooks::interaction::triggered(host, &config, event)
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        self.waypoints
            .lock()
            .unwrap()
            .update(event.elapsed.as_secs_f32());
        let changed = self.ui.lock().unwrap().update(host);
        if changed {
            self.refresh_settings(host);
        }
        self.rendering.frame(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        self.ensure_settings(host);
        self.freecam.lock().unwrap().tick_pre(host);
        if self.freecam.lock().unwrap().active() {
            self.auto_fish.lock().unwrap().reset();
        } else {
            self.auto_fish.lock().unwrap().eligible(host);
        }
        let config = self.config(host);
        let mut state = self.state.lock().unwrap();
        hooks::client_tick::tick(host, &config, &mut state.elytra);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        self.freecam.lock().unwrap().tick_post(host);
    }

    fn movement_input_v2(&self, _: &dyn ClientHost, event: &mut MovementInputV2Event) {
        self.freecam.lock().unwrap().movement_input(event);
    }

    fn player_turn(&self, _: &dyn ClientHost, event: &mut PlayerTurnEvent) -> Flow {
        self.freecam.lock().unwrap().turn(event)
    }

    fn camera_pose(&self, _: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        self.freecam.lock().unwrap().pose(event);
    }

    fn camera_type_cycle(&self, _: &mut dyn ClientHost, event: &mut CameraTypeCycleEvent<'_>) {
        if self.freecam.lock().unwrap().active() {
            *event.next = CameraType::ThirdPersonBack;
        }
    }

    fn client_click_input(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientClickInputEvent,
    ) -> Option<ClickInput> {
        self.ensure_settings(host);
        if let Some(input) = self.freecam.lock().unwrap().click_input(event.vanilla) {
            self.auto_fish.lock().unwrap().reset();
            return Some(input);
        }
        let rapid = self.rapid_click.lock().unwrap().input(host, event);
        let mut input = rapid.unwrap_or(event.vanilla);
        let fishing = self
            .auto_fish
            .lock()
            .unwrap()
            .input(host, event, &mut input);
        if fishing { Some(input) } else { rapid }
    }

    fn entity_outline(&self, host: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        self.ensure_settings(host);
        hooks::entity_render::outline(host, &self.config(host), event);
    }

    fn render_living_pre(&self, _: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        self.rendering.living(event.entity.death_time)
    }

    fn render_non_living_pre(
        &self,
        _: &dyn ClientHost,
        event: &mut RenderNonLivingPreEvent<'_>,
    ) -> Flow {
        self.rendering.non_living(event.kind)
    }

    fn client_particle_added(
        &self,
        _: &dyn LoopContext,
        _: &mut ClientParticleAddedEvent<'_>,
    ) -> Flow {
        self.rendering.particle()
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        self.ensure_settings(host);
        let action = self.shortcuts.lock().unwrap().input(host, event);
        self.shortcut_action(host, action);
    }

    fn key_mapping_pre(
        &self,
        host: &mut dyn ClientHost,
        event: &mut KeyMappingPreEvent<'_>,
    ) -> Flow {
        let (action, cancel) =
            self.shortcuts
                .lock()
                .unwrap()
                .mapping_pre(host, event.mapping, event.pressed);
        if cancel {
            self.shortcut_action(host, action);
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_opening(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenOpeningEvent<'_>,
    ) -> Option<ScreenOpening> {
        let mut shortcuts = self.shortcuts.lock().unwrap();
        if event.current.id == "options" && event.new.id != "options" {
            shortcuts.reload(host);
        }
        None
    }

    fn mouse_button_post(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPostEvent) {
        let action = self.shortcuts.lock().unwrap().mouse(
            host,
            event.button,
            if event.pressed {
                KeyAction::Press
            } else {
                KeyAction::Release
            },
        );
        self.shortcut_action(host, action);
    }

    fn register_client_commands(
        &self,
        _: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        features::waypoints::register(event.commands);
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        self.ensure_settings(host);
        if self
            .waypoints
            .lock()
            .unwrap()
            .handle_command(host, event.command)
        {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        self.ensure_settings(host);
        if !event.overlay {
            let waypoints = self.waypoints.lock().unwrap();
            if waypoints.parse_enabled() {
                *event.message = waypoints.parse_chat_text(event.message);
            }
        }
        Flow::Continue
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        self.ensure_settings(host);
        self.waypoints.lock().unwrap().render_level_stage(
            host,
            event.stage,
            event.view,
            &mut *event.draw,
        );
    }

    fn screen_widgets(&self, host: &dyn ClientHost, event: &mut ScreenWidgetsEvent<'_>) {
        self.ui.lock().unwrap().widgets(host, event);
    }

    fn screen_widget_click(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenWidgetClickEvent<'_>,
    ) -> Option<bool> {
        self.ui.lock().unwrap().click(host, event)
    }

    fn screen_render_pre(&self, _: &dyn ClientHost, _: &mut ScreenRenderPreEvent<'_>) -> Flow {
        if self.ui.lock().unwrap().editing_hotkeys() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        self.ui.lock().unwrap().render(host, event);
    }

    fn screen_mouse_scrolled_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseScrolledPreEvent<'_>,
    ) -> Flow {
        let mut ui = self.ui.lock().unwrap();
        if let Some(flow) = ui.hotkey_scroll(host, event.screen.mouse, event.scroll) {
            return flow;
        }
        ui.input(host, |w| w.mouse_scrolled(event.screen.mouse, event.scroll))
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        let mut ui = self.ui.lock().unwrap();
        if let Some(flow) = ui.hotkey_mouse(host, event.screen.mouse, event.button, event.modifiers)
        {
            return flow;
        }
        ui.input(host, |w| {
            w.mouse_pressed(host, event.screen.mouse, event.button, event.modifiers)
        })
    }

    fn screen_mouse_button_released_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonReleasedPreEvent<'_>,
    ) -> Flow {
        let mut ui = self.ui.lock().unwrap();
        if ui.editing_hotkeys() {
            return Flow::Cancel;
        }
        ui.input(host, |w| w.mouse_released(event.button))
    }

    fn screen_mouse_dragged_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseDraggedPreEvent<'_>,
    ) -> Flow {
        let mut ui = self.ui.lock().unwrap();
        if ui.editing_hotkeys() {
            return Flow::Cancel;
        }
        ui.input(host, |w| {
            w.mouse_dragged(host, event.screen.mouse, event.button)
        })
    }

    fn screen_key_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        let mut ui = self.ui.lock().unwrap();
        if let Some(flow) = ui.hotkey_key(host, event.key) {
            return flow;
        }
        if ui.escape(host, event.key) {
            return Flow::Cancel;
        }
        ui.input(host, |w| w.key_pressed(host, event.key, event.modifiers))
    }

    fn screen_key_released_pre(
        &self,
        _: &dyn ClientHost,
        _: &mut ScreenKeyReleasedPreEvent<'_>,
    ) -> Flow {
        if self.ui.lock().unwrap().editing_hotkeys() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_char_typed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        let mut ui = self.ui.lock().unwrap();
        if ui.editing_hotkeys() {
            return Flow::Cancel;
        }
        ui.input(host, |w| w.char_typed(host, event.c))
    }

    fn client_level_load(&self, host: &mut dyn ClientHost, event: &mut ClientLevelLoadEvent<'_>) {
        self.freecam.lock().unwrap().reset(host);
        self.auto_fish.lock().unwrap().reset();
        self.waypoints
            .lock()
            .unwrap()
            .change_dimension(event.dimension);
    }

    fn client_level_unload(&self, host: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        self.freecam.lock().unwrap().reset(host);
        self.auto_fish.lock().unwrap().reset();
        *self.state.lock().unwrap() = State::default();
        *self.ui.lock().unwrap() = ui::Ui::default();
    }

    fn client_player_logging_out(
        &self,
        host: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        self.freecam.lock().unwrap().reset(host);
        self.waypoints.lock().unwrap().unload();
        self.auto_fish.lock().unwrap().reset();
        self.shortcuts.lock().unwrap().clear_pressed();
    }
}
