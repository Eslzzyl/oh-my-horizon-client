use mod_api::client::widgets::{Button, Label, Outcome, WidgetId, Widgets};
use mod_api::{ClientHost, Flow, LabelLayout, ScreenRenderPostEvent, Text};

use crate::shortcuts;

const PREFIX: &str = "oh_my_horizon_client.ui.";
const GENERAL_COUNT: usize = 4;
const ROW_HEIGHT: f32 = 28.0;

fn text(key: &str) -> Text {
    Text::translate(format!("{PREFIX}{key}"), vec![])
}

struct Row {
    index: usize,
    label: WidgetId,
    current: WidgetId,
    reset: WidgetId,
}

/// The retained physical hotkey editor shown over the native options screen.
///
/// The editor deliberately has no text field. A binding button starts a capture;
/// physical keyboard and mouse inputs are collected until Escape finishes it.
pub struct Editor {
    widgets: Widgets,
    title: WidgetId,
    general: WidgetId,
    feature: WidgetId,
    status: WidgetId,
    previous: WidgetId,
    next: WidgetId,
    done: WidgetId,
    rows: Vec<Row>,
    values: Vec<String>,
    feature_tab: bool,
    page: usize,
    page_size: usize,
    recording: Option<usize>,
    captured: Vec<String>,
    changed: bool,
    done_flag: bool,
}

impl Editor {
    pub fn new(host: &dyn ClientHost) -> Self {
        let mut widgets = Widgets::new();
        let title = widgets.add_label(Label::new(
            [0.0; 4],
            text("hotkeys.title"),
            LabelLayout::Ellipsis,
        ));
        let general = widgets.add_button(Button::new([0.0; 4], text("hotkeys.general")));
        let feature = widgets.add_button(Button::new([0.0; 4], text("hotkeys.features")));
        let status = widgets.add_label(Label::new(
            [0.0; 4],
            text("hotkeys.help"),
            LabelLayout::Ellipsis,
        ));
        let previous = widgets.add_button(Button::new([0.0; 4], text("hotkeys.previous")));
        let next = widgets.add_button(Button::new([0.0; 4], text("hotkeys.next")));
        let done = widgets.add_button(Button::new([0.0; 4], text("hotkeys.done")));

        let mut rows = Vec::with_capacity(shortcuts::BINDINGS.len());
        let mut values = Vec::with_capacity(shortcuts::BINDINGS.len());
        for (index, binding) in shortcuts::BINDINGS.iter().enumerate() {
            let value = shortcuts::value(host, index);
            values.push(value.clone());
            let label = widgets.add_label(Label::new(
                [0.0; 4],
                Text::translate(binding.label.to_owned(), vec![]),
                LabelLayout::Ellipsis,
            ));
            let current = widgets.add_button(Button::new(
                [0.0; 4],
                Text::literal(shortcuts::display(&value)),
            ));
            let reset = widgets.add_button(Button::new([0.0; 4], text("hotkeys.reset")));
            rows.push(Row {
                index,
                label,
                current,
                reset,
            });
        }

        let mut editor = Self {
            widgets,
            title,
            general,
            feature,
            status,
            previous,
            next,
            done,
            rows,
            values,
            feature_tab: false,
            page: 0,
            page_size: 1,
            recording: None,
            captured: Vec::new(),
            changed: false,
            done_flag: false,
        };
        editor.layout(320.0, 240.0);
        for index in 0..editor.values.len() {
            editor.refresh_current_label(index);
        }
        editor
    }

    pub fn render(&mut self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let [width, height] = event.draw.size();
        self.layout(width, height);
        let _ = self
            .widgets
            .draw(&mut *event.draw, host, event.screen.mouse);
    }

    pub fn key(&mut self, host: &dyn ClientHost, key: &str) -> Flow {
        if self.recording.is_some() {
            if key == "key.keyboard.escape" {
                self.finish_capture(host);
            } else {
                self.capture_key(key);
            }
            return Flow::Cancel;
        }

        if key == "key.keyboard.escape" {
            self.done_flag = true;
            return Flow::Cancel;
        }

        let outcome = self.widgets.key_pressed(host, key, 0);
        self.handle_outcome(host, outcome);
        Flow::Cancel
    }

    pub fn mouse(
        &mut self,
        host: &dyn ClientHost,
        at: [f32; 2],
        button: i32,
        modifiers: u32,
    ) -> Flow {
        if let Some(index) = self.recording {
            let inside = self
                .rows
                .get(index)
                .and_then(|row| self.widgets.button(row.current))
                .is_some_and(|button_widget| {
                    let [x, y, width, height] = button_widget.rect;
                    at[0] >= x && at[1] >= y && at[0] < x + width && at[1] < y + height
                });
            if inside {
                self.capture_key(&shortcuts::mouse_key(button));
                return Flow::Cancel;
            }
            self.commit_capture(host);
        }

        let outcome = self.widgets.mouse_pressed(host, at, button, modifiers);
        self.handle_outcome(host, outcome);
        Flow::Cancel
    }

    pub fn scroll(&mut self, _host: &dyn ClientHost, _at: [f32; 2], scroll: [f64; 2]) -> Flow {
        if self.recording.is_some() {
            return Flow::Cancel;
        }
        if self.feature_tab && scroll[1] != 0.0 {
            let pages = self.page_count();
            if scroll[1] < 0.0 {
                self.page = (self.page + 1).min(pages.saturating_sub(1));
            } else {
                self.page = self.page.saturating_sub(1);
            }
        }
        Flow::Cancel
    }

    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub fn take_done(&mut self) -> bool {
        std::mem::take(&mut self.done_flag)
    }

    fn layout(&mut self, screen_width: f32, height: f32) {
        let screen_width = screen_width.max(1.0);
        let width = (screen_width - 24.0)
            .min(720.0)
            .max(320.0)
            .min(screen_width);
        let x = ((screen_width - width) / 2.0).floor();
        self.widgets.label_mut(self.title).unwrap().rect = [x, 8.0, width, 18.0];

        let tab_width = ((width - 6.0) / 2.0).max(1.0);
        self.widgets.button_mut(self.general).unwrap().rect = [x, 30.0, tab_width, 20.0];
        self.widgets.button_mut(self.feature).unwrap().rect =
            [x + tab_width + 6.0, 30.0, tab_width, 20.0];
        self.widgets.button_mut(self.feature).unwrap().active = GENERAL_COUNT < self.values.len();

        let bottom = height - 30.0;
        let status_y = (bottom - 23.0).max(76.0);
        self.widgets.label_mut(self.status).unwrap().rect = [x, status_y, width, 18.0];

        let nav_y = (height - 52.0).max(status_y + 20.0);
        let third = ((width - 12.0) / 3.0).max(1.0);
        self.widgets.button_mut(self.previous).unwrap().rect = [x, nav_y, third, 20.0];
        self.widgets.button_mut(self.next).unwrap().rect = [x + third + 6.0, nav_y, third, 20.0];
        self.widgets.button_mut(self.done).unwrap().rect =
            [x + (third + 6.0) * 2.0, nav_y, third, 20.0];

        let list_top = 58.0;
        let available = (nav_y - list_top - 6.0).max(ROW_HEIGHT);
        self.page_size = (available / ROW_HEIGHT).floor().max(1.0) as usize;
        let pages = self.page_count();
        self.page = self.page.min(pages.saturating_sub(1));

        for row in &self.rows {
            let label = self.widgets.label_mut(row.label).unwrap();
            label.rect = [0.0; 4];
            self.widgets.button_mut(row.current).unwrap().rect = [0.0; 4];
            self.widgets.button_mut(row.current).unwrap().active = false;
            self.widgets.button_mut(row.reset).unwrap().rect = [0.0; 4];
            self.widgets.button_mut(row.reset).unwrap().active = false;
        }

        let start = if self.feature_tab {
            GENERAL_COUNT.saturating_add(self.page * self.page_size)
        } else {
            self.page * self.page_size
        };
        let end = if self.feature_tab {
            (start + self.page_size).min(self.values.len())
        } else {
            (start + self.page_size).min(GENERAL_COUNT.min(self.values.len()))
        };
        let label_width = (width * 0.37).max(1.0);
        let current_x = x + label_width + 6.0;
        let current_width = (width * 0.39).max(1.0);
        let reset_x = current_x + current_width + 6.0;
        let reset_width = (x + width - reset_x).max(1.0);
        for (row_number, index) in (start..end).enumerate() {
            let row = &self.rows[index];
            let y = list_top + row_number as f32 * ROW_HEIGHT;
            self.widgets.label_mut(row.label).unwrap().rect = [x, y, label_width, 20.0];
            self.widgets.button_mut(row.current).unwrap().rect =
                [current_x, y, current_width, 20.0];
            self.widgets.button_mut(row.current).unwrap().active = true;
            self.widgets.button_mut(row.reset).unwrap().rect = [reset_x, y, reset_width, 20.0];
            self.widgets.button_mut(row.reset).unwrap().active = true;
        }
        self.widgets.button_mut(self.previous).unwrap().active = self.page > 0;
        self.widgets.button_mut(self.next).unwrap().active = self.page + 1 < pages;
    }

    fn page_count(&self) -> usize {
        let count = if self.feature_tab {
            self.values.len().saturating_sub(GENERAL_COUNT)
        } else {
            GENERAL_COUNT.min(self.values.len())
        };
        count.div_ceil(self.page_size.max(1)).max(1)
    }

    fn handle_outcome(&mut self, host: &dyn ClientHost, outcome: Outcome) {
        let Outcome::Pressed(id) = outcome else {
            return;
        };
        if id == self.done {
            self.done_flag = true;
        } else if id == self.general {
            self.feature_tab = false;
            self.page = 0;
            self.widgets.label_mut(self.status).unwrap().text = text("hotkeys.help");
        } else if id == self.feature {
            self.feature_tab = true;
            self.page = 0;
            self.widgets.label_mut(self.status).unwrap().text = text("hotkeys.help");
        } else if id == self.previous {
            self.page = self.page.saturating_sub(1);
        } else if id == self.next {
            self.page = (self.page + 1).min(self.page_count().saturating_sub(1));
        } else if let Some((index, reset)) = self.rows.iter().find_map(|row| {
            (id == row.current || id == row.reset).then_some((row.index, id == row.reset))
        }) {
            if reset {
                self.save_value(host, index, shortcuts::BINDINGS[index].default);
            } else {
                self.recording = Some(index);
                self.captured.clear();
                self.widgets.label_mut(self.status).unwrap().text = text("hotkeys.recording");
                self.refresh_current_label(index);
            }
        }
    }

    fn capture_key(&mut self, key: &str) {
        if self.captured.iter().any(|existing| existing == key) {
            return;
        }
        self.captured.push(key.to_owned());
        self.refresh_current_label(self.recording.unwrap());
    }

    fn finish_capture(&mut self, host: &dyn ClientHost) {
        let Some(index) = self.recording.take() else {
            return;
        };
        let value = self.captured.join("+");
        self.captured.clear();
        self.save_value(host, index, &value);
    }

    fn commit_capture(&mut self, host: &dyn ClientHost) {
        let Some(index) = self.recording.take() else {
            return;
        };
        if self.captured.is_empty() {
            self.captured.clear();
            self.widgets.label_mut(self.status).unwrap().text = text("hotkeys.help");
            self.refresh_current_label(index);
        } else {
            let value = self.captured.join("+");
            self.captured.clear();
            self.save_value(host, index, &value);
        }
    }

    fn save_value(&mut self, host: &dyn ClientHost, index: usize, value: &str) {
        if shortcuts::save(host, index, value) {
            self.values[index] = value.to_owned();
            self.changed = true;
            self.widgets.label_mut(self.status).unwrap().text = text("hotkeys.help");
            self.refresh_current_label(index);
        } else {
            self.widgets.label_mut(self.status).unwrap().text = text("hotkeys.error");
            self.refresh_current_label(index);
        }
    }

    fn refresh_current_label(&mut self, index: usize) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let value = if self.recording == Some(index) && !self.captured.is_empty() {
            self.captured.join("+")
        } else {
            self.values[index].clone()
        };
        let mut label = if value.is_empty() {
            text("hotkeys.unbound")
        } else {
            Text::literal(shortcuts::display(&value))
        };
        if self.recording == Some(index) {
            label = Text::literal("> ")
                .append(label)
                .append(Text::literal(" <"));
        }
        self.widgets.button_mut(row.current).unwrap().label = label;
    }
}
