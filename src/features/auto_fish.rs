use mod_api::{ClickInput, ClientClickInputEvent, ClientHost, Hand, SettingSpec};

const PREFIX: &str = "oh_my_horizon_client.setting";
const DEFAULT_DELAY: f64 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    AwaitClear,
    Ready,
    Fishing,
    Reeling {
        at: u64,
    },
    Casting,
}

#[derive(Default)]
pub struct Controller {
    enabled: bool,
    delay_ms: u64,
    phase: Phase,
}

impl Controller {
    pub fn definitions() -> Vec<SettingSpec> {
        vec![
            SettingSpec::toggle(
                "fishing.enabled",
                format!("{PREFIX}.fishing.enabled"),
                false,
            )
            .tooltip(format!("{PREFIX}.fishing.enabled.tooltip")),
            SettingSpec::range(
                "fishing.recast_delay",
                format!("{PREFIX}.fishing.recast_delay"),
                0.0,
                10.0,
                0.1,
                DEFAULT_DELAY,
            )
            .tooltip(format!("{PREFIX}.fishing.recast_delay.tooltip")),
        ]
    }

    pub fn reload(&mut self, host: &dyn ClientHost) {
        let enabled = host.setting_bool("fishing.enabled").unwrap_or(false);
        if self.enabled != enabled {
            self.reset();
        }
        self.enabled = enabled;
        self.delay_ms = (host
            .setting_f64("fishing.recast_delay")
            .unwrap_or(DEFAULT_DELAY)
            * 1000.0)
            .round() as u64;
    }

    pub fn reset(&mut self) {
        self.phase = Phase::AwaitClear;
    }

    pub fn eligible(&mut self, host: &dyn ClientHost) -> bool {
        let eligible = self.enabled
            && host.playing()
            && host.window_focused()
            && host
                .local_held_stack(Hand::Main)
                .is_some_and(|stack| stack.item().id(host) == "minecraft:fishing_rod");
        if !eligible {
            self.reset();
        }
        eligible
    }

    /// Run once in the queued-click phase, preserving physical and rapid-click input.
    pub fn input(
        &mut self,
        host: &dyn ClientHost,
        event: &ClientClickInputEvent,
        input: &mut ClickInput,
    ) -> bool {
        if event.held_repeat || !self.eligible(host) {
            return false;
        }
        let hook = host.client_session().client_fishing_hook();
        let manual = event.vanilla.use_clicks > 0 || event.vanilla.use_down;
        if manual {
            // A manual cast from Ready is expected. Other manual uses end the cycle.
            if !matches!(self.phase, Phase::Ready | Phase::AwaitClear) {
                self.reset();
            }
            if hook.is_none() {
                self.phase = Phase::Ready;
            }
            return false;
        }
        if self.advance(hook.as_ref().map(|hook| hook.biting), host.millis()) {
            input.use_clicks = input.use_clicks.max(1);
            true
        } else {
            false
        }
    }

    /// `hook` is None with no float, or the local float's bite state.
    fn advance(&mut self, hook: Option<bool>, now: u64) -> bool {
        match self.phase {
            Phase::AwaitClear if hook.is_none() => self.phase = Phase::Ready,
            Phase::Ready if hook.is_some() => self.phase = Phase::Fishing,
            Phase::Fishing if hook.is_none() => self.phase = Phase::Ready,
            Phase::Fishing if hook == Some(true) => {
                self.phase = Phase::Reeling { at: now };
                return true;
            }
            Phase::Reeling { at } if hook.is_none() && now.saturating_sub(at) >= self.delay_ms => {
                self.phase = Phase::Casting;
                return true;
            }
            Phase::Casting if hook.is_some() => self.phase = Phase::Fishing,
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_cast_starts_cycle_and_recast_observes_delay_and_removal() {
        let mut c = Controller {
            delay_ms: 1000,
            ..Controller::default()
        };
        assert!(!c.advance(None, 0));
        assert!(!c.advance(Some(false), 50));
        assert!(c.advance(Some(true), 100));
        assert!(!c.advance(Some(true), 1100));
        assert!(!c.advance(None, 1099));
        assert!(c.advance(None, 1100));
        assert!(!c.advance(None, 1200));
        assert!(!c.advance(Some(false), 1250));
        assert!(c.advance(Some(true), 1300));
    }

    #[test]
    fn existing_float_requires_new_manual_cast_and_zero_delay_waits_for_removal() {
        let mut c = Controller::default();
        assert!(!c.advance(Some(true), 0));
        assert!(!c.advance(None, 1));
        assert!(!c.advance(Some(false), 2));
        assert!(c.advance(Some(true), 3));
        assert!(!c.advance(Some(true), 4));
        assert!(c.advance(None, 4));
        c.reset();
        assert!(!c.advance(None, 5));
        assert!(!c.advance(None, 6));
    }
}
