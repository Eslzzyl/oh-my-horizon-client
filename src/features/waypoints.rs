use mod_api::{
    ClientHost, Command, RenderLevelStage, SettingSpec, Text, WorldBeam, WorldDepth,
    WorldDrawContext, WorldLine, WorldRenderView, WorldText,
};

use mod_api::text::{TextClick, TextContent, TextHover};

const PREFIX: &str = "oh_my_horizon_client.setting";
const COMMAND: &str = "highlightWaypoint";
const MARKER_COLOR: u32 = 0xffff_0000;

#[derive(Clone, Debug, PartialEq)]
struct Waypoint {
    pos: [i32; 3],
    beam_seconds: f32,
    label_distance: Option<u64>,
    label: WorldText,
}

impl Waypoint {
    fn new(pos: [i32; 3]) -> Self {
        Self {
            pos,
            beam_seconds: 0.0,
            label_distance: None,
            label: WorldText::new([0.0; 3], "", 0xffcc_cccc, WorldDepth::ThroughWalls).background(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Controller {
    highlight: bool,
    parse_chat: bool,
    force_chat_parse: bool,
    dimension: Option<String>,
    waypoint: Option<Waypoint>,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            highlight: true,
            parse_chat: true,
            force_chat_parse: false,
            dimension: None,
            waypoint: None,
        }
    }
}

/// Settings owned by this feature. The parent registers these alongside its other settings.
pub fn definitions() -> Vec<SettingSpec> {
    let label = |key: &str| format!("{PREFIX}.{key}");
    let toggle = |key: &str, default| {
        SettingSpec::toggle(key, label(key), default).tooltip(format!("{PREFIX}.{key}.tooltip"))
    };
    vec![
        toggle("waypoints.highlight", true),
        toggle("waypoints.parse_chat", true),
        toggle("waypoints.force_chat_parse", false),
    ]
}

/// Register client command usages in a `register_client_commands` hook.
pub fn register(commands: &mut Vec<Command>) {
    commands.push(Command::new("highlightWaypoint clear"));
    commands.push(Command::new(
        "highlightWaypoint <x:number> <y:number> <z:number>",
    ));
    // The catch-all keeps malformed invocations local, so they cannot leak to a server.
    commands.push(Command::new("highlightWaypoint [args:text]"));
}

impl Controller {
    /// Refresh cached options after a setting change. Existing markers are retained.
    pub fn reload(&mut self, host: &dyn ClientHost) {
        self.highlight = host.setting_bool("waypoints.highlight").unwrap_or(true);
        self.parse_chat = host.setting_bool("waypoints.parse_chat").unwrap_or(true);
        self.force_chat_parse = host
            .setting_bool("waypoints.force_chat_parse")
            .unwrap_or(false);
    }

    pub fn parse_enabled(&self) -> bool {
        self.parse_chat
    }

    /// Drop connection-owned state on disconnect, retaining the user's options.
    pub fn unload(&mut self) {
        self.waypoint = None;
        self.dimension = None;
    }

    pub fn change_dimension(&mut self, dimension: &str) {
        if let Some(previous) = self.dimension.as_deref() {
            if previous == dimension {
                return;
            }
            if let Some(marker) = self.waypoint.as_mut() {
                match (previous, dimension) {
                    ("minecraft:overworld", "minecraft:the_nether") => {
                        marker.pos[0] /= 8;
                        marker.pos[2] /= 8;
                    }
                    ("minecraft:the_nether", "minecraft:overworld") => {
                        marker.pos[0] = marker.pos[0].wrapping_mul(8);
                        marker.pos[2] = marker.pos[2].wrapping_mul(8);
                    }
                    _ => self.waypoint = None,
                }
            }
            if let Some(marker) = self.waypoint.as_mut() {
                marker.label_distance = None;
            }
        }
        self.dimension = Some(dimension.to_owned());
    }

    pub fn update(&mut self, elapsed_seconds: f32) {
        if let Some(marker) = self.waypoint.as_mut() {
            marker.beam_seconds = (marker.beam_seconds - elapsed_seconds).max(0.0);
        }
    }

    fn select(&mut self, pos: [i32; 3]) {
        if let Some(marker) = self.waypoint.as_mut().filter(|marker| marker.pos == pos) {
            marker.beam_seconds = 10.0;
        } else {
            self.waypoint = Some(Waypoint::new(pos));
        }
    }

    /// Transform coordinate literals into local `/highlightWaypoint` click actions.
    /// Every component is cloned with its original metadata and style; an existing click action
    /// wins unless `waypoints.force_chat_parse` is enabled.
    pub fn parse_chat_text(&self, text: &Text) -> Text {
        if !self.parse_chat {
            return text.clone();
        }
        transform_text(text, self.force_chat_parse)
    }

    /// Handle a command invocation's raw line. Return `true` when this is our local command,
    /// including malformed arguments, so it is never sent to the server.
    pub fn handle_command(&mut self, host: &mut dyn ClientHost, line: &str) -> bool {
        let mut words = line.trim().split_whitespace();
        let Some(root) = words.next() else {
            return false;
        };
        let root = root.strip_prefix('/').unwrap_or(root);
        if root != COMMAND {
            return false;
        }
        let args = (words.next(), words.next(), words.next(), words.next());
        if let (Some("clear"), None, None, None) = args {
            self.clear(host);
            return true;
        }
        let (Some(x), Some(y), Some(z), None) = args else {
            self.status(host, "waypoints.usage", Vec::new());
            return true;
        };
        let Some(pos) = parse_coords(x, y, z) else {
            self.status(host, "waypoints.invalid_coordinates", Vec::new());
            return true;
        };
        if host.local_player().is_none() {
            self.status(host, "waypoints.no_world", Vec::new());
            return true;
        }
        if self.dimension.is_none() {
            self.change_dimension(host.dimension());
        }
        self.select(pos);
        true
    }

    /// Send the block currently under the crosshair. The message follows the normal
    /// client send path and therefore retains server policy/signing/rate limits.
    pub fn send_target(&mut self, host: &mut dyn ClientHost) {
        let hit = host
            .local_player()
            .and_then(|player| host.living(player.entity()))
            .and_then(|player| player.attribute_value(host, "minecraft:block_interaction_range"))
            .and_then(|reach| host.raycast(reach as f32));
        let Some(hit) = hit else {
            self.status(host, "waypoints.no_target", Vec::new());
            return;
        };
        let message = format!("[{}, {}, {}]", hit.block_x, hit.block_y, hit.block_z);
        if let Err(error) = host.send_chat(&message) {
            self.status(host, "waypoints.send_failed", vec![Text::literal(error)]);
        }
    }

    /// Clear the local marker. This never sends a command or changes the world.
    pub fn clear(&mut self, _: &mut dyn ClientHost) {
        self.waypoint = None;
    }

    /// Keep a camera-facing target visible at the render-distance limit, through terrain.
    pub fn render_level_stage(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
    ) {
        if !self.highlight || stage != RenderLevelStage::AfterLevel || self.waypoint.is_none() {
            return;
        }
        let Some(camera) = host.camera() else {
            return;
        };
        let Some(marker) = self.waypoint.as_mut() else {
            return;
        };
        let max_distance = f64::from(host.graphics_options().render_distance) * 16.0;
        let (at, distance, adjusted_distance) =
            marker_placement(marker.pos, view.camera, max_distance);
        let scale = (adjusted_distance * 0.1 + 1.0) * 0.0266;
        let yaw = f64::from(camera.yaw).to_radians();
        let pitch = f64::from(camera.pitch).to_radians();
        let right = [yaw.cos(), 0.0, yaw.sin()];
        let up = [
            -yaw.sin() * pitch.sin(),
            pitch.cos(),
            yaw.cos() * pitch.sin(),
        ];
        let point = |x: f64, y: f64| {
            std::array::from_fn(|axis| at[axis] + (right[axis] * x + up[axis] * y) * scale)
        };
        const TARGET: [([f64; 2], [f64; 2]); 12] = [
            ([-10.0, -5.0], [-10.0, -10.0]),
            ([-10.0, -10.0], [-5.0, -10.0]),
            ([5.0, -10.0], [10.0, -10.0]),
            ([10.0, -10.0], [10.0, -5.0]),
            ([10.0, 5.0], [10.0, 10.0]),
            ([10.0, 10.0], [5.0, 10.0]),
            ([-5.0, 10.0], [-10.0, 10.0]),
            ([-10.0, 10.0], [-10.0, 5.0]),
            ([-4.0, 0.0], [4.0, 0.0]),
            ([0.0, -4.0], [0.0, 4.0]),
            ([-2.0, -2.0], [2.0, 2.0]),
            ([-2.0, 2.0], [2.0, -2.0]),
        ];
        let lines = TARGET.map(|(a, b)| {
            WorldLine::new(
                point(a[0], a[1]),
                point(b[0], b[1]),
                MARKER_COLOR,
                2.0,
                WorldDepth::ThroughWalls,
            )
        });
        if marker.beam_seconds > 0.0 {
            let _ = draw.beam(&WorldBeam::new(
                [at[0], at[1] - 512.0, at[2]],
                1024,
                MARKER_COLOR,
                WorldDepth::ThroughWalls,
            ));
        }
        let _ = draw.lines(&lines);
        let direction = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        if is_pointed_at(marker.pos, view.camera, direction, distance) {
            let meters = distance as u64;
            if marker.label_distance != Some(meters) {
                let [x, y, z] = marker.pos;
                marker.label.text = format!("x:{x}, y:{y}, z:{z} ({meters}m)");
                marker.label_distance = Some(meters);
            }
            marker.label.at = point(0.0, 19.0);
            marker.label.scale = (scale / 0.025) as f32;
            let _ = draw.text(&marker.label);
        }
    }

    fn status(&self, host: &mut dyn ClientHost, key: &str, args: Vec<Text>) {
        let _ = host.chat_line(Text::translate(format!("oh_my_horizon_client.{key}"), args));
    }
}

fn literal_segment(source: &Text, value: &str) -> Text {
    let mut segment = Text::literal(value);
    segment.style = source.style.clone();
    segment.metadata = source.metadata.clone();
    segment
}

fn transform_text(text: &Text, force: bool) -> Text {
    transform_text_with_inherited(text, force, None, None)
}

fn transform_text_with_inherited(
    text: &Text,
    force: bool,
    inherited_click: Option<&TextClick>,
    inherited_color: Option<&str>,
) -> Text {
    let effective_click = text.style.click.as_ref().or(inherited_click);
    let effective_color = text.style.color.as_deref().or(inherited_color);
    let mut transformed = literal_segment(text, "");
    transformed.content = match &text.content {
        TextContent::Translatable {
            key,
            fallback,
            arguments,
        } => TextContent::Translatable {
            key: key.clone(),
            fallback: fallback.clone(),
            arguments: arguments
                .iter()
                .map(|arg| {
                    transform_text_with_inherited(arg, force, effective_click, effective_color)
                })
                .collect(),
        },
        content => content.clone(),
    };
    transformed.children = text
        .children
        .iter()
        .map(|child| transform_text_with_inherited(child, force, effective_click, effective_color))
        .collect();
    let TextContent::Literal(value) = &text.content else {
        return transformed;
    };
    let spans = find_coordinates(value);
    if spans.is_empty() {
        return transformed;
    }

    let original_children = std::mem::take(&mut transformed.children);
    let mut segments = Vec::with_capacity(spans.len() * 2 + 1);
    let mut cursor = 0;
    for span in spans {
        if span.start > cursor {
            segments.push(literal_segment(text, &value[cursor..span.start]));
        }
        let mut segment = literal_segment(text, &value[span.start..span.end]);
        if force || effective_click.is_none() {
            segment.style.click = Some(TextClick::RunCommand(command_for(span.pos)));
        }
        if effective_color.is_none() {
            segment.style.color = Some("green".to_owned());
        }
        segment.style.hover = Some(TextHover::Text(Box::new(Text::translate(
            "oh_my_horizon_client.waypoints.tooltip",
            vec![],
        ))));
        segments.push(segment);
        cursor = span.end;
    }
    if cursor < value.len() {
        segments.push(literal_segment(text, &value[cursor..]));
    }
    if cursor < value.len() {
        if let Some(last) = segments.last_mut() {
            last.children = original_children;
        }
    } else if !original_children.is_empty() {
        let mut tail = literal_segment(text, "");
        tail.children = original_children;
        segments.push(tail);
    }
    transformed.content = TextContent::Literal(String::new());
    transformed.children = segments;
    transformed
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    start: usize,
    end: usize,
    pos: [i32; 3],
}

fn find_coordinates(value: &str) -> Vec<Span> {
    let bytes = value.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let open = bytes[i];
        if open != b'[' && open != b'(' {
            i += 1;
            continue;
        }
        let close = if open == b'[' { b']' } else { b')' };
        let Some(relative_end) = bytes[i + 1..].iter().position(|&byte| byte == close) else {
            i += 1;
            continue;
        };
        let end = i + 1 + relative_end + 1;
        if let Some(pos) = parse_coordinate_body(&value[i + 1..end - 1]) {
            spans.push(Span { start: i, end, pos });
            i = end;
        } else {
            i += 1;
        }
    }
    spans
}

fn parse_coordinate_body(body: &str) -> Option<[i32; 3]> {
    let count = body.split(',').count();
    let mut pos = [None, Some(64), None];
    for (index, piece) in body.split(',').map(str::trim).enumerate() {
        let (axis, number) = if let Some((label, number)) = piece.split_once(':') {
            let axis = match label.trim().to_ascii_lowercase().as_str() {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                _ => continue,
            };
            (axis, number.trim())
        } else if count == 3 {
            let digits = piece.strip_prefix('-').unwrap_or(piece);
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            (index, piece)
        } else {
            return None;
        };
        pos[axis] = Some(number.parse::<i32>().ok()?);
    }
    Some([pos[0]?, pos[1]?, pos[2]?])
}

fn parse_coords(x: &str, y: &str, z: &str) -> Option<[i32; 3]> {
    Some([x.parse().ok()?, y.parse().ok()?, z.parse().ok()?])
}

fn command_for([x, y, z]: [i32; 3]) -> String {
    format!("/{COMMAND} {x} {y} {z}")
}

fn marker_placement(pos: [i32; 3], camera: [f64; 3], max_distance: f64) -> ([f64; 3], f64, f64) {
    let delta: [f64; 3] = std::array::from_fn(|axis| f64::from(pos[axis]) + 0.5 - camera[axis]);
    let distance = delta.iter().map(|value| value * value).sum::<f64>().sqrt();
    let ratio = if distance > max_distance {
        max_distance / distance
    } else {
        1.0
    };
    (
        std::array::from_fn(|axis| camera[axis] + delta[axis] * ratio),
        distance,
        distance.min(max_distance),
    )
}

fn is_pointed_at(pos: [i32; 3], camera: [f64; 3], direction: [f64; 3], distance: f64) -> bool {
    let size = (5.0 + (5.0 / distance).min(5.0)).to_radians().sin() * distance;
    let center = pos.map(|value| f64::from(value) + 0.5);
    if (0..3).all(|axis| (camera[axis] - center[axis]).abs() < size) {
        return distance >= 1.0;
    }
    let mut near: f64 = 0.0;
    let mut far = distance;
    for axis in 0..3 {
        let low = center[axis] - size - camera[axis];
        let high = center[axis] + size - camera[axis];
        if direction[axis].abs() < f64::EPSILON {
            if low > 0.0 || high < 0.0 {
                return false;
            }
        } else {
            let a = low / direction[axis];
            let b = high / direction[axis];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Text {
        Text::literal(value)
    }

    #[test]
    fn finds_labeled_and_unlabeled_forms() {
        let spans = find_coordinates("[x: -1, y: 2, z: 3] and (4, -5, 6)");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].pos, [-1, 2, 3]);
        assert_eq!(spans[1].pos, [4, -5, 6]);
    }

    #[test]
    fn parses_original_integer_range_and_default_height() {
        assert_eq!(find_coordinates("word[x: 1, z: -2]")[0].pos, [1, 64, -2]);
        assert_eq!(
            find_coordinates("[z: -2, note: home, x: 1]")[0].pos,
            [1, 64, -2]
        );
        assert_eq!(
            find_coordinates("[30000001, 2049, 3]")[0].pos,
            [30000001, 2049, 3]
        );
        assert_eq!(
            parse_coords("-2147483648", "2147483647", "0"),
            Some([i32::MIN, i32::MAX, 0])
        );
        assert!(find_coordinates("[x: 1, y: 2]").is_empty());
        assert!(find_coordinates("[1, nan, 3]").is_empty());
        assert!(find_coordinates("[1, 2.5, 3]").is_empty());
        assert!(find_coordinates("[2147483648, 0, 3]").is_empty());
        assert!(parse_coords("1", "2.5", "3").is_none());
    }

    #[test]
    fn preserves_text_and_existing_click_unless_forced() {
        let mut original = text("go [1, 2, 3] now");
        original.style.click = Some(TextClick::SuggestCommand("/keep".into()));
        let transformed = transform_text(&original, false);
        assert_eq!(transformed.plain(), original.plain());
        assert_eq!(transformed.style.click, original.style.click);
        let transformed = transform_text(&original, true);
        assert!(matches!(
            transformed.children[1].style.click,
            Some(TextClick::RunCommand(_))
        ));
    }

    #[test]
    fn inherited_click_is_preserved_unless_forced() {
        let mut original = text("prefix ");
        original.style.click = Some(TextClick::SuggestCommand("/keep".into()));
        original.children.push(text("[1, 2, 3]"));
        let transformed = transform_text(&original, false);
        assert_eq!(transformed.children[0].style.click, None);
        let transformed = transform_text(&original, true);
        assert!(matches!(
            transformed.children[0].children[0].style.click,
            Some(TextClick::RunCommand(_))
        ));
    }

    #[test]
    fn coordinate_at_start_keeps_remainder_and_metadata_structure() {
        let original = text("[1, 2, 3] rest [4, 5, 6]");
        let transformed = transform_text(&original, false);
        assert_eq!(transformed.content, TextContent::Literal(String::new()));
        assert_eq!(transformed.plain(), original.plain());
        assert_eq!(transformed.children.len(), 3);
        assert!(matches!(
            transformed.children[0].style.click,
            Some(TextClick::RunCommand(_))
        ));
        assert!(transformed.children[1].style.click.is_none());
        assert!(matches!(
            transformed.children[2].style.click,
            Some(TextClick::RunCommand(_))
        ));
        assert_eq!(transformed.metadata, original.metadata);
    }

    #[test]
    fn terminal_coordinate_keeps_original_children_style() {
        let mut original = text("[1, 2, 3]");
        original.children.push(text("tail"));
        let transformed = transform_text(&original, false);
        assert!(matches!(
            transformed.children[0].style.click,
            Some(TextClick::RunCommand(_))
        ));
        assert!(transformed.children[1].style.click.is_none());
        assert_eq!(transformed.children[1].children[0].plain(), "tail");
    }

    #[test]
    fn translated_arguments_and_inherited_styles_keep_coordinate_links() {
        let mut original =
            Text::translate("chat.type.text", vec![text("name"), text("[x: 1, z: 2]")]);
        original.style.color = Some("red".to_owned());
        original.style.click = Some(TextClick::SuggestCommand("/keep".into()));
        let transformed = transform_text(&original, false);
        let TextContent::Translatable { arguments, .. } = transformed.content else {
            panic!("translation lost")
        };
        let link = &arguments[1].children[0];
        assert!(link.style.click.is_none());
        assert!(link.style.color.is_none());
        assert!(matches!(link.style.hover, Some(TextHover::Text(_))));
        let forced = transform_text(&original, true);
        let TextContent::Translatable { arguments, .. } = forced.content else {
            panic!("translation lost")
        };
        assert_eq!(
            arguments[1].children[0].style.click,
            Some(TextClick::RunCommand("/highlightWaypoint 1 64 2".into()))
        );
        let unstyled = transform_text(&text("[1, 2, 3]"), false);
        assert_eq!(unstyled.children[0].style.color.as_deref(), Some("green"));
    }

    #[test]
    fn selecting_twice_shows_a_ten_second_beam_and_new_selection_resets_it() {
        let mut controller = Controller::default();
        controller.select([1, 2, 3]);
        assert_eq!(controller.waypoint.as_ref().unwrap().beam_seconds, 0.0);
        controller.select([1, 2, 3]);
        assert_eq!(controller.waypoint.as_ref().unwrap().beam_seconds, 10.0);
        controller.update(9.5);
        assert_eq!(controller.waypoint.as_ref().unwrap().beam_seconds, 0.5);
        controller.update(1.0);
        assert_eq!(controller.waypoint.as_ref().unwrap().beam_seconds, 0.0);
        controller.select([1, 2, 3]);
        controller.select([4, 5, 6]);
        assert_eq!(controller.waypoint.as_ref().unwrap().pos, [4, 5, 6]);
        assert_eq!(controller.waypoint.as_ref().unwrap().beam_seconds, 0.0);
    }

    #[test]
    fn dimension_changes_convert_nether_coordinates_and_disconnect_clears_state() {
        let mut controller = Controller::default();
        controller.change_dimension("minecraft:overworld");
        controller.select([-81, 70, 161]);
        controller.change_dimension("minecraft:the_nether");
        assert_eq!(controller.waypoint.as_ref().unwrap().pos, [-10, 70, 20]);
        controller.change_dimension("minecraft:the_nether");
        assert_eq!(controller.waypoint.as_ref().unwrap().pos, [-10, 70, 20]);
        controller.change_dimension("minecraft:overworld");
        assert_eq!(controller.waypoint.as_ref().unwrap().pos, [-80, 70, 160]);
        controller.change_dimension("minecraft:the_end");
        assert!(controller.waypoint.is_none());
        controller.select([1, 2, 3]);
        controller.unload();
        assert!(controller.waypoint.is_none());
        assert!(controller.dimension.is_none());
    }

    #[test]
    fn distant_markers_stay_visible_and_labels_require_aiming() {
        let camera = [0.5, 64.5, 0.5];
        let (at, distance, adjusted) = marker_placement([0, 64, 1000], camera, 32.0);
        assert_eq!(at, [0.5, 64.5, 32.5]);
        assert_eq!(distance, 1000.0);
        assert_eq!(adjusted, 32.0);
        assert!(is_pointed_at(
            [0, 64, 1000],
            camera,
            [0.0, 0.0, 1.0],
            distance
        ));
        assert!(!is_pointed_at(
            [0, 64, 1000],
            camera,
            [1.0, 0.0, 0.0],
            distance
        ));
        let (at, distance, adjusted) = marker_placement([0, 64, 10], camera, 32.0);
        assert_eq!(at, [0.5, 64.5, 10.5]);
        assert_eq!(distance, adjusted);
    }

    #[test]
    fn creates_local_command() {
        assert_eq!(command_for([1, -2, 3]), "/highlightWaypoint 1 -2 3");
    }
}
