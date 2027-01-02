//! Ordered keyboard and mouse shortcuts, stored in the mod data-files root.
//!
//! The first four bindings retain the old setting names and defaults.  Their
//! values are read from the old registered-setting snapshot during migration,
//! then stored verbatim in the per-mod data-files root.  A blank value unbinds
//! a shortcut and an invalid value disables it.

use std::sync::OnceLock;

use mod_api::{ClientHost, ConfigPath, DataLoadContext, InputKeyEvent, KeyAction};

/// Original setting names retained as stable storage and migration keys.
pub const OPEN_CONFIG_SETTING: &str = "keys.open_config";
pub const CAPTURE_TARGET_SETTING: &str = "keys.capture_target";
pub const SEND_TARGET_COORDINATES_SETTING: &str = "keys.send_target_coordinates";
pub const CLEAR_WAYPOINT_SETTING: &str = "keys.clear_waypoint";

pub const DEFAULT_OPEN_CONFIG: &str = "O+C";
pub const DEFAULT_CAPTURE_TARGET: &str = "O+I";
pub const DEFAULT_SEND_TARGET_COORDINATES: &str = "O+P";
pub const DEFAULT_CLEAR_WAYPOINT: &str = "C";

const MOD_SHIFT: u32 = 1;
const MOD_CONTROL: u32 = 2;
const MOD_ALT: u32 = 4;
const MOD_ID: &str = "oh_my_horizon_client";
const LEGACY_KEYS: [&str; 4] = [
    OPEN_CONFIG_SETTING,
    CAPTURE_TARGET_SETTING,
    SEND_TARGET_COORDINATES_SETTING,
    CLEAR_WAYPOINT_SETTING,
];

/// The action a matched shortcut asks the parent to perform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    OpenConfig,
    CaptureTarget,
    SendTargetCoordinates,
    ClearWaypoint,
    /// Toggle the named registered setting.
    Toggle(&'static str),
}

/// One row in the shared shortcut editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BindingSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub default: &'static str,
    pub action: Action,
}

/// Stable ordering shared by the editor and shortcut runtime.
pub const BINDINGS: &[BindingSpec] = &[
    BindingSpec {
        key: OPEN_CONFIG_SETTING,
        label: "oh_my_horizon_client.setting.keys.open_config",
        default: DEFAULT_OPEN_CONFIG,
        action: Action::OpenConfig,
    },
    BindingSpec {
        key: CAPTURE_TARGET_SETTING,
        label: "oh_my_horizon_client.setting.keys.capture_target",
        default: DEFAULT_CAPTURE_TARGET,
        action: Action::CaptureTarget,
    },
    BindingSpec {
        key: SEND_TARGET_COORDINATES_SETTING,
        label: "oh_my_horizon_client.setting.keys.send_target_coordinates",
        default: DEFAULT_SEND_TARGET_COORDINATES,
        action: Action::SendTargetCoordinates,
    },
    BindingSpec {
        key: CLEAR_WAYPOINT_SETTING,
        label: "oh_my_horizon_client.setting.keys.clear_waypoint",
        default: DEFAULT_CLEAR_WAYPOINT,
        action: Action::ClearWaypoint,
    },
    BindingSpec {
        key: "keys.toggle_break_protection",
        label: "oh_my_horizon_client.setting.mining.break_protection",
        default: "",
        action: Action::Toggle("mining.break_protection"),
    },
    BindingSpec {
        key: "keys.toggle_flat_digger",
        label: "oh_my_horizon_client.setting.mining.flat_digger",
        default: "",
        action: Action::Toggle("mining.flat_digger"),
    },
    BindingSpec {
        key: "keys.toggle_prevent_bed_explosion",
        label: "oh_my_horizon_client.setting.interaction.prevent_bed_explosion",
        default: "",
        action: Action::Toggle("interaction.prevent_bed_explosion"),
    },
    BindingSpec {
        key: "keys.toggle_prevent_anchor_explosion",
        label: "oh_my_horizon_client.setting.interaction.prevent_anchor_explosion",
        default: "",
        action: Action::Toggle("interaction.prevent_anchor_explosion"),
    },
    BindingSpec {
        key: "keys.toggle_prevent_water_wastage",
        label: "oh_my_horizon_client.setting.interaction.prevent_water_wastage",
        default: "",
        action: Action::Toggle("interaction.prevent_water_wastage"),
    },
    BindingSpec {
        key: "keys.toggle_auto_switch_elytra",
        label: "oh_my_horizon_client.setting.equipment.auto_switch_elytra",
        default: "",
        action: Action::Toggle("equipment.auto_switch_elytra"),
    },
    BindingSpec {
        key: "keys.toggle_enabled",
        label: "oh_my_horizon_client.setting.highlight.enabled",
        default: "",
        action: Action::Toggle("highlight.enabled"),
    },
    BindingSpec {
        key: "keys.toggle_prevent_break",
        label: "oh_my_horizon_client.setting.scaffolding.prevent_break",
        default: "",
        action: Action::Toggle("scaffolding.prevent_break"),
    },
    BindingSpec {
        key: "keys.toggle_freecam",
        label: "oh_my_horizon_client.setting.freecam.enabled",
        default: "",
        action: Action::Toggle("freecam.enabled"),
    },
    BindingSpec {
        key: "keys.toggle_auto_fish",
        label: "oh_my_horizon_client.setting.fishing.enabled",
        default: "",
        action: Action::Toggle("fishing.enabled"),
    },
    BindingSpec {
        key: "keys.toggle_fast_left",
        label: "oh_my_horizon_client.setting.clicking.fast_left",
        default: "",
        action: Action::Toggle("clicking.fast_left"),
    },
    BindingSpec {
        key: "keys.toggle_fast_right",
        label: "oh_my_horizon_client.setting.clicking.fast_right",
        default: "",
        action: Action::Toggle("clicking.fast_right"),
    },
    BindingSpec {
        key: "keys.toggle_block_breaking_particles",
        label: "oh_my_horizon_client.setting.rendering.disable_block_breaking_particles",
        default: "",
        action: Action::Toggle("rendering.disable_block_breaking_particles"),
    },
    BindingSpec {
        key: "keys.toggle_dead_mobs",
        label: "oh_my_horizon_client.setting.rendering.hide_dead_mobs",
        default: "",
        action: Action::Toggle("rendering.hide_dead_mobs"),
    },
    BindingSpec {
        key: "keys.toggle_falling_blocks",
        label: "oh_my_horizon_client.setting.rendering.hide_falling_blocks",
        default: "",
        action: Action::Toggle("rendering.hide_falling_blocks"),
    },
    BindingSpec {
        key: "keys.toggle_particles",
        label: "oh_my_horizon_client.setting.rendering.disable_particles",
        default: "",
        action: Action::Toggle("rendering.disable_particles"),
    },
];

static LEGACY: OnceLock<[Option<String>; 4]> = OnceLock::new();

/// Capture the old values from the owning preload's guest-safe settings snapshot.
/// The pinned Wasm registration context does not supply these snapshot reads.
/// Old files remain intact; a later runtime read migrates each missing new file.
pub fn migrate(context: &dyn DataLoadContext) {
    LEGACY.get_or_init(|| std::array::from_fn(|index| context.setting(MOD_ID, LEGACY_KEYS[index])));
}

/// Read a binding verbatim, migrating an old first-four value when needed.
pub fn value(host: &dyn ClientHost, index: usize) -> String {
    let Some(spec) = BINDINGS.get(index) else {
        return String::new();
    };
    let Ok(path) = ConfigPath::new(spec.key) else {
        return spec.default.to_owned();
    };
    let stored = host
        .data_files()
        .read(&path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    let legacy = if index < 4 {
        LEGACY.get().and_then(|values| values[index].clone())
    } else {
        None
    };
    let (value, from_legacy) = choose_value(stored, legacy, spec.default);
    if from_legacy && index < 4 {
        let _ = host.data_files().write(&path, value.as_bytes());
    }
    value
}

fn choose_value(stored: Option<String>, legacy: Option<String>, default: &str) -> (String, bool) {
    if let Some(value) = stored {
        (value, false)
    } else if let Some(value) = legacy {
        (value, true)
    } else {
        (default.to_owned(), false)
    }
}

/// Store a binding verbatim in its stable per-mod data-file.
pub fn save(host: &dyn ClientHost, index: usize, value: &str) -> bool {
    let Some(spec) = BINDINGS.get(index) else {
        return false;
    };
    let Ok(path) = ConfigPath::new(spec.key) else {
        return false;
    };
    host.data_files().write(&path, value.as_bytes()).is_ok()
}

/// Render a stored chord in the compact editor form where possible.
pub fn display(value: &str) -> String {
    let Ok(chord) = parse_chord(value) else {
        return value.trim().to_owned();
    };
    chord
        .keys
        .iter()
        .map(KeyToken::display)
        .collect::<Vec<_>>()
        .join("+")
}

/// Return the vanilla physical key name for a mouse button index.
pub fn mouse_key(button: i32) -> String {
    match button {
        0 => "key.mouse.left".to_owned(),
        1 => "key.mouse.right".to_owned(),
        2 => "key.mouse.middle".to_owned(),
        n if n >= 3 => format!("key.mouse.{}", n + 1),
        n => format!("key.mouse.{n}"),
    }
}

/// Cached, parsed shortcut settings and currently held physical input order.
#[derive(Default)]
pub struct Shortcuts {
    chords: Vec<Chord>,
    native_mappings: Vec<(String, String)>,
    pressed: Vec<String>,
    pre_dispatched: String,
    loaded: bool,
}

impl Shortcuts {
    /// Reload all shared bindings from data-files.
    pub fn reload(&mut self, host: &dyn ClientHost) {
        self.chords.clear();
        self.native_mappings = host
            .all_keybinds()
            .into_iter()
            .filter(|binding| binding.owner.is_empty())
            .map(|binding| (binding.id, binding.key))
            .collect();
        for index in 0..BINDINGS.len() {
            let text = value(host, index);
            self.chords.push(parse_chord(&text).unwrap_or_default());
        }
        self.loaded = true;
        self.pressed.retain(|key| host.is_key_down(key));
    }

    /// Handle a physical key before vanilla/Horizon executes its mapping.
    ///
    /// Returns the action and whether to cancel the native mapping. Held-key
    /// repeats remain cancelled without retriggering the action. The tracked
    /// physical key also prevents a duplicate action from the later input hook.
    pub fn mapping_pre(
        &mut self,
        host: &dyn ClientHost,
        mapping: &str,
        pressed: bool,
    ) -> (Option<Action>, bool) {
        if !self.loaded {
            self.reload(host);
        }
        let Some(key) = self
            .native_mappings
            .iter()
            .find(|(id, _)| id == mapping)
            .map(|(_, key)| key.as_str())
        else {
            return (None, false);
        };
        let modifiers = host.modifiers().bits;
        let action = Self::process(
            &self.chords,
            &mut self.pressed,
            host,
            key,
            if pressed {
                KeyAction::Press
            } else {
                KeyAction::Release
            },
            modifiers,
        );
        if action.is_some() {
            self.pre_dispatched.clear();
            self.pre_dispatched.push_str(key);
        }
        let cancel = action.is_some()
            || (pressed
                && eligible(
                    host.playing(),
                    host.window_focused(),
                    host.current_screen().is_some(),
                )
                && self
                    .chords
                    .iter()
                    .any(|chord| chord_matches(chord, &self.pressed, key, modifiers)));
        (action, cancel)
    }

    /// Process a keyboard event, returning a matched action only on a new press.
    pub fn input(&mut self, host: &dyn ClientHost, event: &InputKeyEvent<'_>) -> Option<Action> {
        if !self.loaded {
            self.reload(host);
        }
        if event.action == KeyAction::Press && self.pre_dispatched == event.key {
            self.pre_dispatched.clear();
            return None;
        }
        Self::process(
            &self.chords,
            &mut self.pressed,
            host,
            event.key,
            event.action,
            event.modifiers,
        )
    }

    /// Process a mouse button event using the same ordered chord state.
    pub fn mouse(
        &mut self,
        host: &dyn ClientHost,
        button: i32,
        action: KeyAction,
    ) -> Option<Action> {
        if !self.loaded {
            self.reload(host);
        }
        let key = mouse_key(button);
        if action == KeyAction::Press && self.pre_dispatched == key {
            self.pre_dispatched.clear();
            return None;
        }
        Self::process(
            &self.chords,
            &mut self.pressed,
            host,
            &key,
            action,
            host.modifiers().bits,
        )
    }

    /// Forget all held keys, such as when a custom editor takes focus.
    pub fn clear_pressed(&mut self) {
        self.pressed.clear();
        self.pre_dispatched.clear();
    }

    fn process(
        chords: &[Chord],
        pressed: &mut Vec<String>,
        host: &dyn ClientHost,
        key: &str,
        action: KeyAction,
        modifiers: u32,
    ) -> Option<Action> {
        if action == KeyAction::Release {
            pressed.retain(|held| held != key);
        }
        pressed.retain(|held| host.is_key_down(held));
        if action != KeyAction::Press {
            return None;
        }
        if !host.window_focused() {
            pressed.clear();
            return None;
        }
        if !append_press(pressed, key) {
            return None;
        }
        if !eligible(host.playing(), true, host.current_screen().is_some()) {
            return None;
        }
        for (index, chord) in chords.iter().enumerate() {
            if chord_matches(chord, pressed, key, modifiers) {
                return Some(BINDINGS[index].action);
            }
        }
        None
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Chord {
    keys: Vec<KeyToken>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum KeyToken {
    Physical(String),
    Modifier(u32),
}

impl KeyToken {
    fn display(&self) -> String {
        match self {
            Self::Modifier(MOD_SHIFT) => "Shift".to_owned(),
            Self::Modifier(MOD_CONTROL) => "Ctrl".to_owned(),
            Self::Modifier(MOD_ALT) => "Alt".to_owned(),
            Self::Modifier(_) => "Modifier".to_owned(),
            Self::Physical(key) => {
                if let Some(name) = key.strip_prefix("key.keyboard.") {
                    if name.len() == 1 {
                        return name.to_ascii_uppercase();
                    }
                    return name
                        .replace('.', " ")
                        .split_whitespace()
                        .map(capitalize)
                        .collect::<Vec<_>>()
                        .join(" ");
                }
                if let Some(name) = key.strip_prefix("key.mouse.") {
                    return format!("Mouse {}", capitalize(name));
                }
                key.clone()
            }
        }
    }
}

fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    first.to_ascii_uppercase().to_string() + chars.as_str()
}

fn eligible(playing: bool, focused: bool, screen_open: bool) -> bool {
    playing && focused && !screen_open
}

fn append_press(pressed: &mut Vec<String>, key: &str) -> bool {
    if pressed.iter().any(|held| held == key) {
        return false;
    }
    pressed.push(key.to_owned());
    true
}

fn chord_matches(chord: &Chord, pressed: &[String], event_key: &str, modifiers: u32) -> bool {
    if chord.keys.is_empty() || pressed.last().is_none_or(|key| key != event_key) {
        return false;
    }
    let expected_modifiers = chord.keys.iter().fold(0, |bits, token| match token {
        KeyToken::Modifier(bit) => bits | bit,
        KeyToken::Physical(key) => bits | physical_modifier_bits(key),
    });
    let event_modifier = physical_modifier_bits(event_key);
    if modifiers & !expected_modifiers != 0 || modifiers | event_modifier != expected_modifiers {
        return false;
    }
    let mut physical_index = 0usize;
    let mut saw_physical = false;
    for token in &chord.keys {
        match token {
            KeyToken::Physical(expected) => {
                if pressed
                    .get(physical_index)
                    .is_none_or(|actual| actual != expected)
                {
                    return false;
                }
                physical_index += 1;
                saw_physical = true;
            }
            KeyToken::Modifier(bit) => {
                if pressed
                    .get(physical_index)
                    .is_some_and(|actual| is_modifier_key(actual, *bit))
                {
                    physical_index += 1;
                } else if saw_physical || modifiers & bit == 0 {
                    return false;
                }
            }
        }
    }
    physical_index == pressed.len()
}

fn physical_modifier_bits(key: &str) -> u32 {
    [MOD_SHIFT, MOD_CONTROL, MOD_ALT]
        .into_iter()
        .find(|bit| is_modifier_key(key, *bit))
        .unwrap_or(0)
}

fn is_modifier_key(key: &str, bit: u32) -> bool {
    let Some(name) = key.strip_prefix("key.keyboard.") else {
        return false;
    };
    match bit {
        MOD_SHIFT => name == "left.shift" || name == "right.shift" || name == "shift",
        MOD_CONTROL => {
            name == "left.control"
                || name == "right.control"
                || name == "control"
                || name == "left.ctrl"
                || name == "right.ctrl"
        }
        MOD_ALT => name == "left.alt" || name == "right.alt" || name == "alt",
        _ => false,
    }
}

fn parse_chord(value: &str) -> Result<Chord, ()> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(Chord::default());
    }
    let mut keys = Vec::new();
    for part in value.split('+') {
        let token = part.trim();
        if token.is_empty() {
            return Err(());
        }
        let key = parse_token(token).ok_or(())?;
        if keys.contains(&key) {
            return Err(());
        }
        keys.push(key);
    }
    Ok(Chord { keys })
}

fn parse_token(token: &str) -> Option<KeyToken> {
    let lower = token.to_ascii_lowercase();
    match lower.as_str() {
        "ctrl" | "control" => return Some(KeyToken::Modifier(MOD_CONTROL)),
        "shift" => return Some(KeyToken::Modifier(MOD_SHIFT)),
        "alt" => return Some(KeyToken::Modifier(MOD_ALT)),
        "mouseleft" => return Some(KeyToken::Physical("key.mouse.left".to_owned())),
        "mouseright" => return Some(KeyToken::Physical("key.mouse.right".to_owned())),
        "mousemiddle" => return Some(KeyToken::Physical("key.mouse.middle".to_owned())),
        _ if lower
            .strip_prefix("mouse")
            .is_some_and(|name| name.parse::<u8>().is_ok()) =>
        {
            let number = lower.strip_prefix("mouse").unwrap().parse::<u8>().ok()?;
            return Some(KeyToken::Physical(format!("key.mouse.{}", number.max(1))));
        }
        _ => {}
    }
    let token = lower.as_str();
    if let Some(name) = token.strip_prefix("key.mouse.") {
        return valid_name(name).then(|| KeyToken::Physical(format!("key.mouse.{name}")));
    }
    if let Some(name) = token.strip_prefix("key.keyboard.") {
        return canonical_keyboard(name)
            .map(|name| KeyToken::Physical(format!("key.keyboard.{name}")));
    }
    let name = match token {
        "space" => "space",
        "tab" => "tab",
        "enter" | "return" => "enter",
        "escape" | "esc" => "escape",
        "backspace" => "backspace",
        "delete" | "del" => "delete",
        "insert" | "ins" => "insert",
        "home" => "home",
        "end" => "end",
        "pageup" => "page.up",
        "pagedown" => "page.down",
        "up" | "arrowup" => "up",
        "down" | "arrowdown" => "down",
        "left" | "arrowleft" => "left",
        "right" | "arrowright" => "right",
        "capslock" => "caps.lock",
        "numlock" => "num.lock",
        "scrolllock" => "scroll.lock",
        "printscreen" => "print.screen",
        "pause" => "pause",
        "comma" | "," => "comma",
        "period" | "dot" | "." => "period",
        "slash" | "/" => "slash",
        "semicolon" | ";" => "semicolon",
        "apostrophe" | "quote" | "'" => "apostrophe",
        "leftbracket" | "lbracket" | "[" => "left.bracket",
        "rightbracket" | "rbracket" | "]" => "right.bracket",
        "backslash" | "\\" => "backslash",
        "minus" | "-" => "minus",
        "equal" | "equals" | "=" => "equal",
        "grave" | "backtick" | "`" => "grave.accent",
        _ => return parse_simple_keyboard(token),
    };
    Some(KeyToken::Physical(format!("key.keyboard.{name}")))
}

fn parse_simple_keyboard(token: &str) -> Option<KeyToken> {
    if token.len() == 1 && token.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(KeyToken::Physical(format!("key.keyboard.{token}")));
    }
    let number = token.strip_prefix('f')?.parse::<u8>().ok()?;
    (1..=24)
        .contains(&number)
        .then(|| KeyToken::Physical(format!("key.keyboard.f{number}")))
}

fn canonical_keyboard(name: &str) -> Option<String> {
    if !valid_name(name) {
        return None;
    }
    if let Some(number) = name.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        if (1..=24).contains(&number) {
            return Some(format!("f{number}"));
        }
    }
    Some(name.to_owned())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.is_ascii()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(value: &str) -> Chord {
        parse_chord(value).unwrap()
    }
    fn match_keys(value: &str, keys: &[&str], modifiers: u32) -> bool {
        let keys = keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>();
        chord_matches(
            &chord(value),
            &keys,
            keys.last().map(String::as_str).unwrap_or_default(),
            modifiers,
        )
    }

    #[test]
    fn ordered_chords_reject_reversed_and_extra_keys() {
        assert!(match_keys("O+C", &["key.keyboard.o", "key.keyboard.c"], 0));
        assert!(!match_keys("O+C", &["key.keyboard.c", "key.keyboard.o"], 0));
        assert!(!match_keys(
            "O+C",
            &["key.keyboard.o", "key.keyboard.x", "key.keyboard.c"],
            0
        ));
        // Holding O must not turn the later C into the standalone clear action.
        assert!(!match_keys("C", &["key.keyboard.o", "key.keyboard.c"], 0));
    }

    #[test]
    fn defaults_and_gates_are_stable() {
        assert_eq!(BINDINGS[0].default, "O+C");
        assert_eq!(BINDINGS[1].default, "O+I");
        assert_eq!(BINDINGS[2].default, "O+P");
        assert_eq!(BINDINGS[3].default, "C");
        assert!(eligible(true, true, false));
        assert!(!eligible(false, true, false));
        assert!(!eligible(true, false, false));
        assert!(!eligible(true, true, true));
    }

    #[test]
    fn legacy_modifiers_and_arbitrary_multi_key_chords_work() {
        assert!(match_keys("Ctrl+G", &["key.keyboard.g"], MOD_CONTROL));
        assert!(match_keys(
            "Ctrl+G",
            &["key.keyboard.left.control", "key.keyboard.g"],
            MOD_CONTROL
        ));
        assert!(match_keys(
            "A+B+C+D",
            &[
                "key.keyboard.a",
                "key.keyboard.b",
                "key.keyboard.c",
                "key.keyboard.d"
            ],
            0
        ));
        assert!(match_keys(
            "key.keyboard.left.shift",
            &["key.keyboard.left.shift"],
            0
        ));
        assert!(match_keys(
            "key.keyboard.left.shift",
            &["key.keyboard.left.shift"],
            MOD_SHIFT
        ));
        assert!(!match_keys(
            "O+C",
            &["key.keyboard.o", "key.keyboard.c"],
            MOD_SHIFT
        ));
    }

    #[test]
    fn parsing_accepts_emitted_keyboard_and_mouse_names() {
        assert_eq!(display("key.keyboard.keypad.1+Mouse4"), "Keypad 1+Mouse 4");
        assert_eq!(mouse_key(0), "key.mouse.left");
        assert_eq!(mouse_key(3), "key.mouse.4");
        assert!(parse_chord(" ").unwrap().keys.is_empty());
        assert!(parse_chord("O+").is_err());
    }

    #[test]
    fn release_repeat_and_unbound_values_do_not_match() {
        assert!(parse_chord("").unwrap().keys.is_empty());
        assert!(!chord_matches(
            &Chord::default(),
            &["key.keyboard.c".to_owned()],
            "key.keyboard.c",
            0
        ));
        let mut pressed = Vec::new();
        assert!(append_press(&mut pressed, "key.keyboard.o"));
        assert!(!append_press(&mut pressed, "key.keyboard.o"));
        pressed.retain(|key| key != "key.keyboard.o");
        assert!(append_press(&mut pressed, "key.keyboard.o"));
    }

    #[test]
    fn new_file_and_legacy_migration_priority_preserve_blank() {
        assert_eq!(
            choose_value(Some(String::new()), Some("O+C".to_owned()), "C"),
            (String::new(), false)
        );
        assert_eq!(
            choose_value(None, Some(String::new()), "C"),
            (String::new(), true)
        );
        assert_eq!(choose_value(None, None, "C"), ("C".to_owned(), false));
    }
}
