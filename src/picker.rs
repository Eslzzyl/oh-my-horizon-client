use crate::support::filter::translated_name;
use mod_api::ClientHost;

const MOD_ID: &str = "oh_my_horizon_client";
const MAX_ENTRIES: usize = 64;
const MAX_UTF16: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetList {
    ProtectedBlocks,
    EntityAllowlist,
    EntityDenylist,
}

impl TargetList {
    pub const ALL: [Self; 3] = [
        Self::ProtectedBlocks,
        Self::EntityAllowlist,
        Self::EntityDenylist,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::ProtectedBlocks => "mining.break_blocks",
            Self::EntityAllowlist => "highlight.allowlist",
            Self::EntityDenylist => "highlight.denylist",
        }
    }

    pub const fn title_key(self) -> &'static str {
        match self {
            Self::ProtectedBlocks => "oh_my_horizon_client.setting.mining.break_blocks",
            Self::EntityAllowlist => "oh_my_horizon_client.setting.highlight.allowlist",
            Self::EntityDenylist => "oh_my_horizon_client.setting.highlight.denylist",
        }
    }

    pub const fn is_blocks(self) -> bool {
        matches!(self, Self::ProtectedBlocks)
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    search_text: String,
}

impl Entry {
    pub fn new(id: String, name: String) -> Self {
        let mut search_text = id.to_lowercase();
        search_text.push('\0');
        search_text.push_str(&name.to_lowercase());
        Self {
            id,
            name,
            search_text,
        }
    }
}

/// Enumerate the currently loaded registry and use the player's language for names.
pub fn catalog(host: &dyn ClientHost, target: TargetList) -> Vec<Entry> {
    let mut entries: Vec<Entry> = if target.is_blocks() {
        host.block_keys()
            .into_iter()
            .map(|key| {
                let id = key.id(host);
                Entry::new(id.clone(), translated_name(host, "block", &id))
            })
            .collect()
    } else {
        host.entity_type_keys()
            .into_iter()
            .map(|key| {
                let id = key.id(host);
                Entry::new(id.clone(), translated_name(host, "entity", &id))
            })
            .collect()
    };
    entries.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.id.cmp(&right.id))
    });
    entries
}

/// Return catalog indexes whose ID or localized name contains the query.
pub fn search(entries: &[Entry], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..entries.len()).collect();
    }
    entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| entry.search_text.contains(&query).then_some(index))
        .collect()
}

/// Test exact entries only; wildcard patterns never count as an exact selection.
pub fn contains(entries: &[String], id: &str) -> bool {
    let id = id.trim();
    if id.is_empty() || has_wildcard(id) {
        return false;
    }
    let expected = identifier_parts(id);
    entries.iter().any(|entry| {
        let entry = entry.trim();
        !has_wildcard(entry) && identifier_parts(entry) == expected
    })
}

fn identifier_parts(value: &str) -> (&str, &str) {
    value.split_once(':').unwrap_or(("minecraft", value))
}

pub fn read_list(host: &dyn ClientHost, target: TargetList) -> Vec<String> {
    host.setting_text_list(target.key()).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditResult {
    Added,
    Removed,
    Duplicate,
    Full,
    Invalid,
    Failed,
}

pub fn add(host: &dyn ClientHost, target: TargetList, id_or_pattern: &str) -> EditResult {
    let Some(value) = entry_value(target, id_or_pattern) else {
        return EditResult::Invalid;
    };
    if value.encode_utf16().count() > MAX_UTF16 {
        return EditResult::Invalid;
    }

    let mut entries = read_list(host, target);
    if let Err(result) = append_entry(target, &mut entries, value) {
        return result;
    }
    write_and_verify(host, target, &entries, EditResult::Added)
}

fn append_entry(
    target: TargetList,
    entries: &mut Vec<String>,
    value: String,
) -> Result<(), EditResult> {
    let duplicate = if target == TargetList::ProtectedBlocks {
        entries.iter().any(|entry| entry.trim() == value)
    } else {
        contains(entries, &value)
            || entries
                .iter()
                .any(|entry| canonical_pattern(entry).as_deref() == Some(value.as_str()))
    };
    if duplicate {
        return Err(EditResult::Duplicate);
    }
    if entries.len() >= MAX_ENTRIES {
        return Err(EditResult::Full);
    }
    entries.push(value);
    Ok(())
}

pub fn remove(host: &dyn ClientHost, target: TargetList, index: usize) -> EditResult {
    let mut entries = read_list(host, target);
    if index >= entries.len() {
        return EditResult::Invalid;
    }
    entries.remove(index);
    write_and_verify(host, target, &entries, EditResult::Removed)
}

fn write_and_verify(
    host: &dyn ClientHost,
    target: TargetList,
    entries: &[String],
    success: EditResult,
) -> EditResult {
    let mut encoded = String::new();
    for entry in entries {
        encoded.push_str(entry);
        encoded.push(char::from(10));
    }
    host.set_setting(MOD_ID, target.key(), &encoded);
    if read_list(host, target) == entries {
        success
    } else {
        EditResult::Failed
    }
}

fn entry_value(target: TargetList, value: &str) -> Option<String> {
    if target == TargetList::ProtectedBlocks {
        let trimmed = value.trim();
        (!trimmed.is_empty() && !value.chars().any(char::is_control)).then(|| trimmed.to_owned())
    } else {
        canonical_pattern(value)
    }
}

fn canonical_pattern(value: &str) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }
    let value = value.trim();
    if value.is_empty() || !value.is_ascii() || value.chars().any(|ch| !allowed(ch)) {
        return None;
    }
    if value == "*" {
        return Some(value.to_owned());
    }
    let (namespace, path) = match value.split_once(':') {
        Some((namespace, path)) if !namespace.is_empty() && !path.is_empty() => {
            if namespace.contains(':') || !valid_namespace(namespace) || !valid_path(path) {
                return None;
            }
            (namespace, path)
        }
        Some(_) => return None,
        None if valid_path(value) => ("minecraft", value),
        None => return None,
    };
    Some(format!("{namespace}:{path}"))
}

fn allowed(ch: char) -> bool {
    matches!(ch, 'a'..='z' | '0'..='9' | '_' | '.' | ':' | '/' | '?' | '*' | '-')
}

fn valid_namespace(value: &str) -> bool {
    value
        .chars()
        .all(|ch| matches!(ch, 'a'..='z' | '0'..='9' | '_' | '.' | '-' | '*' | '?'))
}

fn valid_path(value: &str) -> bool {
    value
        .chars()
        .all(|ch| matches!(ch, 'a'..='z' | '0'..='9' | '_' | '.' | '/' | '-' | '*' | '?'))
}

fn has_wildcard(value: &str) -> bool {
    value.contains('*') || value.contains('?')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_ids_and_localized_names_case_insensitively() {
        let entries = vec![
            Entry::new("minecraft:zombie".into(), "Zombie".into()),
            Entry::new("mod:amethyst".into(), "紫水晶".into()),
        ];
        assert_eq!(search(&entries, " ZOMB "), vec![0]);
        assert_eq!(search(&entries, "水晶"), vec![1]);
        assert_eq!(search(&entries, ""), vec![0, 1]);
    }

    #[test]
    fn contains_canonicalizes_omitted_minecraft_namespace_but_not_wildcards() {
        assert!(contains(&["zombie".into()], "minecraft:zombie"));
        assert!(contains(&["minecraft:zombie".into()], "zombie"));
        assert!(!contains(&["minecraft:zom*".into()], "minecraft:zombie"));
        assert!(!contains(&["*".into()], "minecraft:zombie"));
    }

    #[test]
    fn patterns_are_canonicalized_and_invalid_identifiers_rejected() {
        assert_eq!(
            canonical_pattern(" ore/stone? "),
            Some("minecraft:ore/stone?".into())
        );
        assert_eq!(canonical_pattern("mod:ore-*"), Some("mod:ore-*".into()));
        assert_eq!(canonical_pattern("MOD:ore"), None);
        assert_eq!(canonical_pattern("mod:"), None);
        assert_eq!(canonical_pattern("mod:ore\n"), None);
        assert_eq!(canonical_pattern("mod:ore extra"), None);
    }

    #[test]
    fn protected_block_entries_preserve_substrings_and_localized_names() {
        assert_eq!(
            entry_value(TargetList::ProtectedBlocks, " amethyst "),
            Some("amethyst".into())
        );
        assert_eq!(
            entry_value(TargetList::ProtectedBlocks, "紫水晶"),
            Some("紫水晶".into())
        );
        assert_eq!(entry_value(TargetList::ProtectedBlocks, "bad\nname"), None);
        assert_eq!(
            entry_value(TargetList::EntityAllowlist, "zombie"),
            Some("minecraft:zombie".into())
        );
        assert_eq!(entry_value(TargetList::EntityAllowlist, "僵尸"), None);
        let mut entries = vec!["minecraft:stone".to_owned()];
        assert_eq!(
            append_entry(TargetList::ProtectedBlocks, &mut entries, "stone".into()),
            Ok(())
        );
        assert_eq!(
            append_entry(TargetList::ProtectedBlocks, &mut entries, "stone".into()),
            Err(EditResult::Duplicate)
        );
    }

    #[test]
    fn append_preserves_existing_order_and_reports_duplicate_or_full() {
        let existing = vec!["minecraft:stone".to_owned()];
        let mut entries = existing.clone();
        assert_eq!(
            append_entry(
                TargetList::EntityAllowlist,
                &mut entries,
                "minecraft:dirt".into()
            ),
            Ok(())
        );
        assert_eq!(existing, vec!["minecraft:stone"]);
        assert_eq!(entries, vec!["minecraft:stone", "minecraft:dirt"]);
        assert_eq!(
            append_entry(TargetList::EntityAllowlist, &mut entries, "dirt".into()),
            Err(EditResult::Duplicate)
        );
        let mut wildcard = vec!["ore/*".to_owned()];
        assert_eq!(
            append_entry(
                TargetList::EntityAllowlist,
                &mut wildcard,
                "minecraft:ore/*".into()
            ),
            Err(EditResult::Duplicate)
        );

        let mut full = (0..MAX_ENTRIES).map(|n| format!("mod:block{n}")).collect();
        assert_eq!(
            append_entry(TargetList::EntityAllowlist, &mut full, "mod:extra".into()),
            Err(EditResult::Full)
        );
        assert_eq!(full.len(), MAX_ENTRIES);
    }
}
