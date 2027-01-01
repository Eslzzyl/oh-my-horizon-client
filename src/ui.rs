use mod_api::client::widgets::{
    Button, CycleButton, Label, Outcome, SelectionList, TextField, WidgetId, Widgets,
};
use mod_api::{
    ClientHost, CrosshairTarget, Flow, LabelLayout, ScreenRenderPostEvent, ScreenWidget,
    ScreenWidgetClickEvent, ScreenWidgetsEvent, Text,
};

use crate::config::MOD_ID;
use crate::picker::{self, EditResult, Entry, TargetList};

const PREFIX: &str = "oh_my_horizon_client.ui.";

fn lists_entry_visible(page: Option<&str>, own_settings: bool) -> bool {
    page == Some("mods") || (own_settings && page == Some("other"))
}

fn selection_actions(selected: bool, existing: bool, count: usize) -> [bool; 2] {
    [selected && !existing && count < 64, selected && existing]
}

fn text(key: &str) -> Text {
    Text::translate(format!("{PREFIX}{key}"), vec![])
}
fn translated(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key.to_owned())
}

struct Open {
    targets: Vec<TargetList>,
    target: TargetList,
    query: String,
    status: &'static str,
}

impl Open {
    fn list(target: TargetList) -> Self {
        Self {
            targets: TargetList::ALL.to_vec(),
            target,
            query: String::new(),
            status: "help",
        }
    }

    fn captured(block: bool, id: String) -> Self {
        let targets = if block {
            vec![TargetList::ProtectedBlocks]
        } else {
            vec![TargetList::EntityAllowlist, TargetList::EntityDenylist]
        };
        Self {
            target: targets[0],
            targets,
            query: id,
            status: "captured",
        }
    }
}

#[derive(Default)]
pub struct Ui {
    screen: Option<Selector>,
    pending: Option<Open>,
    back: bool,
    changed: bool,
    own_settings: bool,
    hotkeys: Option<crate::hotkeys::Editor>,
    hotkeys_page: Option<String>,
}

impl Ui {
    pub fn open_settings(&mut self, host: &mut dyn ClientHost) {
        self.own_settings = host.open_mod_settings(MOD_ID);
    }

    pub fn capture(&mut self, host: &dyn ClientHost) {
        self.pending = Some(match host.crosshair_target() {
            Some(CrosshairTarget::Block { state, .. }) => {
                Open::captured(true, state.block().id(host))
            }
            Some(CrosshairTarget::Entity { entity, .. }) => Open::captured(
                false,
                entity
                    .kind(host)
                    .map(|key| key.id(host))
                    .unwrap_or_default(),
            ),
            _ => Open {
                status: "no_target",
                ..Open::list(TargetList::ProtectedBlocks)
            },
        });
    }

    /// Returns true after a verified settings write, so the mod refreshes its compiled filters.
    pub fn update(&mut self, host: &mut dyn ClientHost) -> bool {
        if let Some(editor) = &mut self.hotkeys {
            self.changed |= editor.take_changed();
            if editor.take_done() || host.options_page() != self.hotkeys_page {
                self.hotkeys = None;
                self.hotkeys_page = None;
            }
        }
        if self.back {
            self.back = false;
            host.mod_screen_close(MOD_ID);
            self.open_settings(host);
            self.screen = None;
        }
        if let Some(open) = self.pending.take() {
            // Make the stock page a direct-to-world page before switching screens.
            if host.options_page().is_some() && host.open_mod_settings(MOD_ID) {
                host.close_screen();
            }
            if host.mod_screen_open(MOD_ID) {
                self.screen = Some(Selector::new(host, open));
                self.own_settings = false;
            }
        }
        if host.mod_screen() != Some(MOD_ID) {
            self.screen = None;
        }
        std::mem::take(&mut self.changed)
    }

    /// The SDK exposes no owner or heading labels for native mod-settings pages.
    /// Track our direct page explicitly; the Mods overview is a stable public entry point.
    pub fn widgets(&mut self, host: &dyn ClientHost, event: &mut ScreenWidgetsEvent<'_>) {
        let page = host.options_page();
        if page.as_deref() != Some("other") {
            self.own_settings = false;
        }
        if event.screen.id != "options" || self.hotkeys.is_some() {
            return;
        }
        if host.local_player().is_some() && lists_entry_visible(page.as_deref(), self.own_settings)
        {
            event.widgets.push(ScreenWidget::button(
                "picker.open",
                text("open_lists"),
                [8.0, 6.0, 96.0, 20.0],
            ));
        }
        if matches!(page.as_deref(), Some("key_binds" | "controls" | "mods"))
            || (self.own_settings && page.as_deref() == Some("other"))
        {
            event.widgets.push(ScreenWidget::button(
                "hotkeys.open",
                text("open_hotkeys"),
                [
                    event.screen.rect[0] + event.screen.rect[2] - 104.0,
                    6.0,
                    96.0,
                    20.0,
                ],
            ));
        }
    }

    pub fn click(
        &mut self,
        host: &dyn ClientHost,
        event: &ScreenWidgetClickEvent<'_>,
    ) -> Option<bool> {
        if event.owner != MOD_ID || event.screen.id != "options" {
            return None;
        }
        if event.id == "hotkeys.open" {
            self.hotkeys = Some(crate::hotkeys::Editor::new(host));
            self.hotkeys_page = host.options_page();
            return Some(true);
        }
        if event.id == "picker.open"
            && lists_entry_visible(host.options_page().as_deref(), self.own_settings)
        {
            self.pending = Some(Open::list(TargetList::ProtectedBlocks));
            return Some(true);
        }
        None
    }

    pub fn render(&mut self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if let Some(editor) = &mut self.hotkeys {
            let [w, h] = event.draw.size();
            event.draw.draw_menu_background([0.0, 0.0, w, h], true);
            editor.render(host, event);
            return;
        }
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        let Some(screen) = &mut self.screen else {
            return;
        };
        let [w, h] = event.draw.size();
        screen.resize(w, h);
        event.draw.draw_menu_background([0.0, 0.0, w, h], true);
        let _ = screen
            .widgets
            .draw(&mut *event.draw, host, event.screen.mouse);
    }

    pub fn editing_hotkeys(&self) -> bool {
        self.hotkeys.is_some()
    }

    pub fn hotkey_key(&mut self, host: &dyn ClientHost, key: &str) -> Option<Flow> {
        self.hotkeys.as_mut().map(|editor| editor.key(host, key))
    }

    pub fn hotkey_mouse(
        &mut self,
        host: &dyn ClientHost,
        at: [f32; 2],
        button: i32,
        modifiers: u32,
    ) -> Option<Flow> {
        self.hotkeys
            .as_mut()
            .map(|editor| editor.mouse(host, at, button, modifiers))
    }

    pub fn hotkey_scroll(
        &mut self,
        host: &dyn ClientHost,
        at: [f32; 2],
        scroll: [f64; 2],
    ) -> Option<Flow> {
        self.hotkeys
            .as_mut()
            .map(|editor| editor.scroll(host, at, scroll))
    }

    pub fn escape(&mut self, host: &dyn ClientHost, key: &str) -> bool {
        if host.mod_screen() == Some(MOD_ID) && key == "key.keyboard.escape" {
            self.back = true;
            return true;
        }
        false
    }

    pub fn input(
        &mut self,
        host: &dyn ClientHost,
        input: impl FnOnce(&mut Widgets) -> Outcome,
    ) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        let Some(screen) = &mut self.screen else {
            return Flow::Continue;
        };
        let outcome = input(&mut screen.widgets);
        match outcome {
            Outcome::Pressed(id) if id == screen.done => self.back = true,
            Outcome::Changed(id) if id == screen.query => {
                screen.widgets.label_mut(screen.status).unwrap().text = text("help");
                screen.rebuild_rows(host);
            }
            Outcome::Changed(id) if id == screen.destination => screen.switch_target(host),
            Outcome::Changed(id) if id == screen.list => screen.update_buttons(),
            Outcome::Pressed(id) if id == screen.add => self.changed |= screen.add_selected(host),
            Outcome::Submitted(id) if id == screen.list => {
                self.changed |= screen.add_selected(host)
            }
            Outcome::Pressed(id) if id == screen.manual => self.changed |= screen.add_manual(host),
            Outcome::Submitted(id) if id == screen.query => {
                screen.widgets.set_focus(host, Some(screen.list));
                screen
                    .widgets
                    .selection_list_mut(screen.list)
                    .unwrap()
                    .select(Some(0));
                screen.update_buttons();
            }
            Outcome::Pressed(id) if id == screen.remove => {
                self.changed |= screen.remove_selected(host)
            }
            _ => {}
        }
        if outcome.handled() {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

struct Selector {
    widgets: Widgets,
    title: WidgetId,
    destination: WidgetId,
    query: WidgetId,
    list: WidgetId,
    add: WidgetId,
    manual: WidgetId,
    remove: WidgetId,
    done: WidgetId,
    status: WidgetId,
    targets: Vec<TargetList>,
    target: TargetList,
    entries: Vec<Entry>,
    matches: Vec<usize>,
    saved: Vec<String>,
    list_rect: [f32; 4],
}

impl Selector {
    fn new(host: &dyn ClientHost, open: Open) -> Self {
        let mut widgets = Widgets::new();
        let title = widgets.add_label(Label::new([0.0; 4], text("title"), LabelLayout::Ellipsis));
        let index = open
            .targets
            .iter()
            .position(|target| *target == open.target)
            .unwrap();
        let destination = widgets.add_cycle_button(
            CycleButton::new(
                [0.0; 4],
                open.targets
                    .iter()
                    .map(|target| Text::translate(target.title_key(), vec![]))
                    .collect(),
                index,
            )
            .unwrap(),
        );
        widgets.cycle_button_mut(destination).unwrap().active = open.targets.len() > 1;
        let query = widgets.add_text_field(TextField::new([0.0; 4], 256));
        let field = widgets.text_field_mut(query).unwrap();
        field.set_value(&open.query);
        field.message = translated(host, &format!("{PREFIX}search"));
        let list = widgets.add_selection_list(SelectionList::new([0.0; 4], vec![], 18.0));
        let add = widgets.add_button(Button::new([0.0; 4], text("add")));
        let manual = widgets.add_button(Button::new([0.0; 4], text("manual")));
        let remove = widgets.add_button(Button::new([0.0; 4], text("remove")));
        let done = widgets.add_button(Button::new([0.0; 4], text("done")));
        let status = widgets.add_label(Label::new(
            [0.0; 4],
            text(open.status),
            LabelLayout::Ellipsis,
        ));
        let entries = picker::catalog(host, open.target);
        let saved = picker::read_list(host, open.target);
        widgets.set_focus(host, Some(query));
        let mut result = Self {
            widgets,
            title,
            destination,
            query,
            list,
            add,
            manual,
            remove,
            done,
            status,
            targets: open.targets,
            target: open.target,
            entries,
            matches: vec![],
            saved,
            list_rect: [0.0; 4],
        };
        result.rebuild_rows(host);
        if !open.query.is_empty() {
            let selected = result
                .matches
                .iter()
                .position(|&index| result.entries[index].id == open.query);
            result
                .widgets
                .selection_list_mut(result.list)
                .unwrap()
                .select(selected);
            result.update_buttons();
        }
        result
    }

    fn resize(&mut self, w: f32, h: f32) {
        let width = (w - 32.0).min(640.0);
        let x = ((w - width) / 2.0).floor();
        let half = (width - 6.0) / 2.0;
        self.widgets.label_mut(self.title).unwrap().rect = [x, 8.0, width, 18.0];
        self.widgets
            .cycle_button_mut(self.destination)
            .unwrap()
            .rect = [x, 30.0, width, 20.0];
        self.widgets.text_field_mut(self.query).unwrap().rect = [x, 58.0, width, 20.0];
        self.list_rect = [x, 84.0, width, (h - 166.0).max(18.0)];
        self.widgets
            .selection_list_mut(self.list)
            .unwrap()
            .set_rect(self.list_rect);
        for (id, right, y) in [
            (self.add, false, h - 76.0),
            (self.manual, true, h - 76.0),
            (self.remove, false, h - 52.0),
            (self.done, true, h - 52.0),
        ] {
            self.widgets.button_mut(id).unwrap().rect =
                [x + if right { half + 6.0 } else { 0.0 }, y, half, 20.0];
        }
        self.widgets.label_mut(self.status).unwrap().rect = [x, h - 26.0, width, 18.0];
    }

    fn switch_target(&mut self, host: &dyn ClientHost) {
        let index = self.widgets.cycle_button(self.destination).unwrap().index();
        let target = self.targets[index];
        if target.is_blocks() != self.target.is_blocks() {
            self.entries = picker::catalog(host, target);
        }
        self.target = target;
        self.saved = picker::read_list(host, target);
        self.widgets.label_mut(self.status).unwrap().text = text("help");
        self.rebuild_rows(host);
    }

    fn rebuild_rows(&mut self, host: &dyn ClientHost) {
        self.matches = picker::search(
            &self.entries,
            self.widgets.text_field(self.query).unwrap().value(),
        );
        let added = translated(host, &format!("{PREFIX}selected"));
        let rows = self
            .matches
            .iter()
            .map(|&index| {
                let entry = &self.entries[index];
                let marker = if picker::contains(&self.saved, &entry.id) {
                    added.as_str()
                } else {
                    ""
                };
                Text::literal(format!("{} — {} {}", entry.name, entry.id, marker))
            })
            .collect();
        let mut list = SelectionList::new(self.list_rect, rows, 18.0);
        list.set_active(!self.matches.is_empty());
        *self.widgets.selection_list_mut(self.list).unwrap() = list;
        if self.matches.is_empty() {
            self.widgets.label_mut(self.status).unwrap().text = text("empty");
        }
        self.update_buttons();
    }

    fn selected_id(&self) -> Option<&str> {
        let row = self.widgets.selection_list(self.list)?.selected()?;
        self.matches
            .get(row)
            .map(|&index| self.entries[index].id.as_str())
    }

    fn saved_index(&self) -> Option<usize> {
        let id = self.selected_id()?;
        self.saved
            .iter()
            .position(|value| picker::contains(std::slice::from_ref(value), id))
    }

    fn update_buttons(&mut self) {
        let selected = self.selected_id().is_some();
        let existing = self.saved_index().is_some();
        let [add, remove] = selection_actions(selected, existing, self.saved.len());
        self.widgets.button_mut(self.add).unwrap().active = add;
        self.widgets.button_mut(self.remove).unwrap().active = remove;
        self.widgets.button_mut(self.manual).unwrap().active = self.saved.len() < 64
            && !self
                .widgets
                .text_field(self.query)
                .unwrap()
                .value()
                .trim()
                .is_empty();
    }

    fn edit_result(&mut self, host: &dyn ClientHost, result: EditResult) -> bool {
        let changed = matches!(result, EditResult::Added | EditResult::Removed);
        self.widgets.label_mut(self.status).unwrap().text = text(match result {
            EditResult::Added => "added",
            EditResult::Removed => "removed",
            EditResult::Duplicate => "duplicate",
            EditResult::Full => "full",
            EditResult::Invalid => "invalid",
            EditResult::Failed => "failed",
        });
        if changed {
            self.saved = picker::read_list(host, self.target);
            self.rebuild_rows(host);
        }
        changed
    }

    fn add_selected(&mut self, host: &dyn ClientHost) -> bool {
        let Some(id) = self.selected_id() else {
            return false;
        };
        let result = picker::add(host, self.target, id);
        self.edit_result(host, result)
    }
    fn add_manual(&mut self, host: &dyn ClientHost) -> bool {
        let result = picker::add(
            host,
            self.target,
            self.widgets.text_field(self.query).unwrap().value(),
        );
        self.edit_result(host, result)
    }
    fn remove_selected(&mut self, host: &dyn ClientHost) -> bool {
        let Some(index) = self.saved_index() else {
            return false;
        };
        let result = picker::remove(host, self.target, index);
        self.edit_result(host, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_entry_does_not_appear_on_unrelated_native_pages() {
        assert!(lists_entry_visible(Some("mods"), false));
        assert!(lists_entry_visible(Some("other"), true));
        assert!(!lists_entry_visible(Some("other"), false));
        assert!(!lists_entry_visible(Some("main"), true));
        assert!(!lists_entry_visible(None, true));
    }

    #[test]
    fn captures_route_only_to_lists_of_the_same_registry() {
        let block = Open::captured(true, "minecraft:stone".into());
        assert_eq!(block.targets, [TargetList::ProtectedBlocks]);
        assert_eq!(block.target, TargetList::ProtectedBlocks);
        let entity = Open::captured(false, "minecraft:zombie".into());
        assert_eq!(
            entity.targets,
            [TargetList::EntityAllowlist, TargetList::EntityDenylist]
        );
        assert_eq!(entity.target, TargetList::EntityAllowlist);
        assert!(entity.targets.iter().all(|target| !target.is_blocks()));
    }

    #[test]
    fn duplicate_and_full_lists_keep_removal_available() {
        assert_eq!(selection_actions(false, false, 0), [false, false]);
        assert_eq!(selection_actions(true, false, 63), [true, false]);
        assert_eq!(selection_actions(true, false, 64), [false, false]);
        assert_eq!(selection_actions(true, true, 64), [false, true]);
        assert_eq!(selection_actions(true, true, 1), [false, true]);
    }
}
