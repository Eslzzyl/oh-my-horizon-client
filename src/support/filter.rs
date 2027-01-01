use mod_api::ClientHost;

#[derive(Clone, Debug, Default)]
pub struct PatternList {
    patterns: Vec<String>,
    substring: bool,
}

impl PatternList {
    pub fn new(patterns: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self::compile(patterns, false)
    }

    pub fn substrings(patterns: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self::compile(patterns, true)
    }

    fn compile(patterns: impl IntoIterator<Item = impl AsRef<str>>, substring: bool) -> Self {
        let mut compiled = Vec::new();
        for pattern in patterns {
            let pattern = pattern.as_ref().trim();
            if pattern.is_empty() {
                continue;
            }
            let pattern = if substring || pattern.contains(':') || pattern == "*" {
                pattern.to_owned()
            } else {
                format!("minecraft:{pattern}")
            };
            if !compiled.contains(&pattern) {
                compiled.push(pattern);
            }
        }
        Self {
            patterns: compiled,
            substring,
        }
    }

    pub fn matches(&self, id: &str) -> bool {
        self.patterns.iter().any(|pattern| {
            if self.substring && !pattern.contains('*') && !pattern.contains('?') {
                id.contains(pattern)
            } else {
                glob_matches(pattern.as_bytes(), id.as_bytes())
            }
        })
    }

    pub fn matches_named(&self, id: &str, name: impl FnOnce() -> String) -> bool {
        if self.matches(id) {
            return true;
        }
        if !self.substring
            || !self
                .patterns
                .iter()
                .any(|pattern| !pattern.contains('*') && !pattern.contains('?'))
        {
            return false;
        }
        let name = name();
        self.patterns.iter().any(|pattern| {
            !pattern.contains('*') && !pattern.contains('?') && name.contains(pattern)
        })
    }
}

pub fn translated_name(host: &dyn ClientHost, kind: &str, id: &str) -> String {
    let Some((namespace, path)) = id.split_once(':') else {
        return id.to_owned();
    };
    let path = path.replace('/', ".");
    host.translate(&format!("{kind}.{namespace}.{path}"))
        .filter(|name| !name.is_empty())
        .or_else(|| {
            (kind == "item")
                .then(|| host.translate(&format!("block.{namespace}.{path}")))
                .flatten()
        })
        .unwrap_or_else(|| id.to_owned())
}

fn glob_matches(pattern: &[u8], value: &[u8]) -> bool {
    let (mut p, mut v) = (0, 0);
    let (mut star, mut restart) = (None, 0);
    while v < value.len() {
        if p < pattern.len() && (pattern[p] == b'?' || pattern[p] == value[v]) {
            p += 1;
            v += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            restart = v;
        } else if let Some(position) = star {
            restart += 1;
            v = restart;
            p = position + 1;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

#[derive(Clone, Copy, Debug, Default)]
pub enum FilterMode {
    #[default]
    Allowlist,
    Denylist,
    All,
}

#[derive(Clone, Debug, Default)]
pub struct EntityFilter {
    pub mode: FilterMode,
    pub allowlist: PatternList,
    pub denylist: PatternList,
}

impl EntityFilter {
    pub fn matches(&self, id: &str) -> bool {
        match self.mode {
            FilterMode::Allowlist => self.allowlist.matches(id),
            FilterMode::Denylist => !self.denylist.matches(id),
            FilterMode::All => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_filters_match_id_substrings_localized_names_and_added_wildcards() {
        let patterns = PatternList::substrings(["_bud", "紫水晶", "mod:ore_?"]);
        assert!(patterns.matches_named("other:custom_bud", || panic!("unnecessary translation")));
        assert!(patterns.matches_named("minecraft:amethyst_cluster", || "紫水晶簇".to_owned()));
        assert!(patterns.matches("mod:ore_a"));
        assert!(!patterns.matches_named("minecraft:stone", || "石头".to_owned()));
        assert!(PatternList::substrings(["pickaxe"]).matches("minecraft:diamond_pickaxe"));
        assert!(!PatternList::new(["pickaxe"]).matches("minecraft:diamond_pickaxe"));
    }

    #[test]
    fn patterns_match_entire_namespaced_identifiers() {
        let patterns = PatternList::new([
            " budding_amethyst ",
            "minecraft:*_amethyst_bud",
            "mod:ore_?",
        ]);
        assert!(patterns.matches("minecraft:budding_amethyst"));
        assert!(patterns.matches("minecraft:large_amethyst_bud"));
        assert!(patterns.matches("mod:ore_a"));
        assert!(!patterns.matches("mod:budding_amethyst"));
        assert!(!patterns.matches("minecraft:amethyst_block"));
        assert!(!patterns.matches("mod:ore_ab"));
        assert!(!patterns.matches("mod:ore_"));
    }

    #[test]
    fn wildcard_backtracking_handles_multiple_stars_and_empty_segments() {
        let patterns = PatternList::new(["*:a*b*c", "minecraft:ore**"]);
        assert!(patterns.matches("mod:abc"));
        assert!(patterns.matches("mod:axybzzbc"));
        assert!(patterns.matches("minecraft:ore"));
        assert!(!patterns.matches("mod:ab"));
        assert!(!patterns.matches("mod:abcd"));
        assert!(PatternList::new(["*"]).matches("mod:anything"));
        assert!(!PatternList::new(["", "  "]).matches("minecraft:air"));
    }

    #[test]
    fn empty_lists_respect_the_selected_filter_mode() {
        let mut filter = EntityFilter::default();
        assert!(!filter.matches("minecraft:zombie"));
        filter.mode = FilterMode::Denylist;
        assert!(filter.matches("minecraft:zombie"));
        filter.denylist = PatternList::new(["zombie"]);
        assert!(!filter.matches("minecraft:zombie"));
        filter.mode = FilterMode::All;
        assert!(filter.matches("minecraft:zombie"));
    }
}
