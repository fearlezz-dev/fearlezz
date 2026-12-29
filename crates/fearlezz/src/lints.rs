//! Lint levels: one table per tool, `[lints.<tool>]`, saying for each rule what a finding of
//! it means. The meaning is the same for every tool:
//!
//! - `gate`: this must never happen; the check fails.
//! - `flag`: there is little or no reason for it; shown, and fixed unless there is a reason.
//! - `hint`: there can be a good reason; an agent looks at it again.
//! - `off`: the rule does not run.
//!
//! Fearlezz turns the rules on or off in each tool's own file (see `settings`) and gives
//! every finding its level from this table by rule name, so a tool with fewer levels (or
//! none) still reports all four.

use std::collections::BTreeMap;

use anyhow::{Result, anyhow, bail};
use fearlezz_proof::floor::Change;
use serde::Deserialize;

use crate::findings::{self, Finding};
use crate::names::Named;

/// What a finding of one rule means: a finding level, or `None` for a rule that is off, which
/// orders below every level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(try_from = "String")]
pub(crate) struct Level(Option<findings::Level>);

impl TryFrom<String> for Level {
    type Error = String;

    fn try_from(word: String) -> Result<Level, String> {
        use findings::Level::{Flag, Gate, Hint};
        [Hint, Flag, Gate]
            .into_iter()
            .find(|l| l.name() == word)
            .map(|l| Level(Some(l)))
            .or_else(|| (word == "off").then_some(Level(None)))
            .ok_or_else(|| {
                format!("unknown variant `{word}`, expected one of `off`, `hint`, `flag`, `gate`")
            })
    }
}

impl Level {
    /// The finding level, or `None` for a rule that is off.
    pub(crate) fn finding(self) -> Option<findings::Level> {
        self.0
    }

    pub(crate) fn is_on(self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn name(self) -> &'static str {
        self.0.map_or("off", findings::Level::name)
    }
}

/// A linter whose rules Fearlezz knows how to name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tool {
    Clippy,
    Rustc,
    Dart,
    /// Rules named `group/rule`, as `linter.rules` in biome.json groups them.
    Biome,
    /// Core rules by name, plugin rules with their prefix (`@typescript-eslint/no-explicit-any`).
    Eslint,
    /// Rule codes such as `F401`.
    Ruff,
    /// Rule ids such as `standard:no-wildcard-imports`.
    Ktlint,
    /// Rules named `ruleset/Rule`, such as `style/MagicNumber`.
    Detekt,
    /// One row per linter, such as `errcheck`.
    Golangci,
    /// Rules named `plugin/rule` as .oxlintrc.json names them, such as `eslint/no-debugger`.
    Oxlint,
    /// Fearlezz's own reading of a coverage report: the rule `uncovered`.
    Coverage,
    /// Fearlezz's own rules: what a project could prove but does not yet (`grow`):
    /// `pictures`, `texts`, `readme-media`, hints of the settings check, only ever off or a
    /// hint; and `names`, a picture whose name does not fit its check's `names` pattern.
    Fearlezz,
}

impl Named for Tool {
    const NAMES: &'static [(&'static str, Tool)] = &[
        ("clippy", Tool::Clippy),
        ("rustc", Tool::Rustc),
        ("dart", Tool::Dart),
        ("biome", Tool::Biome),
        ("eslint", Tool::Eslint),
        ("ruff", Tool::Ruff),
        ("ktlint", Tool::Ktlint),
        ("detekt", Tool::Detekt),
        ("golangci", Tool::Golangci),
        ("oxlint", Tool::Oxlint),
        ("coverage", Tool::Coverage),
        ("fearlezz", Tool::Fearlezz),
    ];
}

/// Whether Ruff's selector `family` selects `rule`: its letters are a linter's whole name, so `B`
/// selects `B006` and not `BLE001`, but for Pylint's, whose `PL` holds `PLC`, `PLE` and others.
pub(crate) fn ruff_selects(family: &str, rule: &str) -> bool {
    family == "ALL"
        || rule.strip_prefix(family).is_some_and(|rest| {
            let digit = |c: Option<char>| c.is_none_or(|c| c.is_ascii_digit());
            family == "PL" || digit(rest.chars().next())
        })
}

impl Tool {
    pub(crate) fn parse(name: &str) -> Result<Tool> {
        Tool::named(name).map_err(|names| anyhow!("no lint tool \"{name}\"; tools are {names}"))
    }

    /// Whether a rule the tool's table does not name may still report, given the `rules` it
    /// names. Not for a tool whose file, as Fearlezz writes it, runs the listed rules alone, but
    /// for a rule of a family the table turns on whole, and what the tool always says.
    fn runs_unlisted(self, rule: &str, rules: &BTreeMap<String, Level>) -> bool {
        let on = |name: &str| rules.get(name).is_some_and(|level| level.is_on());
        match self {
            Tool::Ruff => {
                matches!(rule, "invalid-syntax" | "E999")
                    || rules
                        .iter()
                        .any(|(family, level)| level.is_on() && ruff_selects(family, rule))
            }
            Tool::Golangci => rule == "typecheck",
            Tool::Biome => rule.split_once('/').is_some_and(|(group, _)| {
                on(&format!("{group}/recommended")) || on(&format!("{group}/all"))
            }),
            Tool::Oxlint => false,
            // They run what they turn on by default, or what the project's own file does.
            Tool::Clippy
            | Tool::Rustc
            | Tool::Dart
            | Tool::Eslint
            | Tool::Ktlint
            | Tool::Detekt
            | Tool::Coverage
            | Tool::Fearlezz => true,
        }
    }

    /// Whether a finding whose rule this tool's table names may be named by `other`'s too: two
    /// tables of tools that report a rule by its bare name.
    fn names_rules_as(self, other: Tool) -> bool {
        let bare = |tool| !matches!(tool, Tool::Clippy | Tool::Oxlint);
        self == other || bare(self) && bare(other)
    }

    /// The rule's name in this tool's table, when a reported rule id belongs to this tool.
    fn rule(self, reported: &str) -> Option<String> {
        let name = match self {
            Tool::Clippy => reported.strip_prefix("clippy::")?.to_string(),
            Tool::Rustc if reported.is_empty() || reported.contains("::") => return None,
            // Biome reports `lint/style/useConst`.
            Tool::Biome => reported
                .strip_prefix("lint/")
                .unwrap_or(reported)
                .to_string(),
            // detekt reports `detekt.style.MagicNumber`.
            Tool::Detekt => reported
                .strip_prefix("detekt.")
                .unwrap_or(reported)
                .replacen('.', "/", 1),
            // oxlint reports `eslint(no-debugger)`, `jsx_a11y(alt-text)` and, for its nextjs
            // plugin, `next(no-img-element)`.
            Tool::Oxlint => {
                let (plugin, rule) = reported.strip_suffix(')')?.split_once('(')?;
                let plugin = if plugin == "next" { "nextjs" } else { plugin };
                format!("{}/{rule}", plugin.replace('_', "-"))
            }
            Tool::Rustc
            | Tool::Dart
            | Tool::Eslint
            | Tool::Ruff
            | Tool::Ktlint
            | Tool::Golangci
            | Tool::Coverage
            | Tool::Fearlezz => reported.to_string(),
        };
        Some(name)
    }
}

/// An entry of a lint table that gives a rule's findings a lower level than they could have
/// without it.
pub(crate) struct Exception {
    pub tool: Tool,
    pub rule: String,
    pub now: Level,
    was: Level,
    /// The check did not read the tool's table before, or there was none.
    pub table_is_new: bool,
    /// The table had it, but another one decided.
    moved: bool,
}

impl Exception {
    /// How it weakens its rule.
    pub(crate) fn how(&self) -> Change {
        let (now, was) = (self.now.name(), self.was.name());
        if self.moved {
            format!("it now decides at {now}, before the table that said {was}").into()
        } else {
            format!("it is added at {now}, and without it a finding may be a {was}").into()
        }
    }
}

/// Every tool's table, after merging pieces and overrides.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lints(BTreeMap<Tool, BTreeMap<String, Level>>);

impl Lints {
    pub(crate) fn parse(raw: BTreeMap<String, BTreeMap<String, Level>>) -> Result<Lints> {
        let mut tools = BTreeMap::new();
        for (name, rules) in raw {
            let tool = Tool::parse(&name).map_err(|e| anyhow::anyhow!("[lints.{name}]: {e}"))?;
            // Their files list each rule under its group, so a bare name would turn nothing on.
            let example = match tool {
                Tool::Biome => Some("style/useConst"),
                Tool::Detekt => Some("style/MagicNumber"),
                Tool::Oxlint => Some("eslint/no-debugger"),
                Tool::Clippy
                | Tool::Rustc
                | Tool::Dart
                | Tool::Eslint
                | Tool::Ruff
                | Tool::Ktlint
                | Tool::Golangci
                | Tool::Coverage
                | Tool::Fearlezz => None,
            };
            if let Some(example) = example
                && let Some(bare) = rules.keys().find(|r| !r.contains('/'))
            {
                bail!("[lints.{name}] {bare}: name the rule with its group, such as {example}");
            }
            tools.insert(tool, rules);
        }
        Ok(Lints(tools))
    }

    /// Only the tables of `tools`.
    pub(crate) fn only(&self, tools: &[Tool]) -> Lints {
        Lints(
            self.0
                .iter()
                .filter(|(t, _)| tools.contains(t))
                .map(|(t, r)| (*t, r.clone()))
                .collect(),
        )
    }

    /// The rules of one tool, by name.
    pub(crate) fn of(&self, tool: Tool) -> Option<&BTreeMap<String, Level>> {
        self.0.get(&tool)
    }

    /// Whether a finding of `written`, a rule of `tool` as a comment that silences it names it,
    /// blocks.
    pub(crate) fn blocks(&self, tool: Tool, written: &str) -> bool {
        let last = |name: &str| name.rsplit(['/', ':', '.']).next().map(str::to_owned);
        self.of(tool).into_iter().flatten().any(|(rule, level)| {
            level.finding() == Some(findings::Level::Gate)
                && match tool {
                    // Its comments name a rule without its group, or with ESLint's prefix.
                    Tool::Oxlint | Tool::Detekt => last(rule) == last(written),
                    Tool::Ktlint => written.strip_prefix("ktlint:").unwrap_or(written) == rule,
                    Tool::Clippy
                    | Tool::Rustc
                    | Tool::Dart
                    | Tool::Biome
                    | Tool::Eslint
                    | Tool::Ruff
                    | Tool::Golangci
                    | Tool::Coverage
                    | Tool::Fearlezz => tool.rule(written).as_ref() == Some(rule),
                }
        })
    }

    /// How `head` judges the rules of `tool` more mildly than these tables: a rule at a lower
    /// level, or no longer set. Each as `lints.<tool>.<rule>` and how it weakened.
    pub(crate) fn weakenings(&self, head: &Lints, tool: Tool) -> Vec<(String, Change)> {
        let Some(base) = self.of(tool) else {
            return Vec::new();
        };
        let head = head.of(tool);
        base.iter()
            .filter_map(|(rule, &was)| {
                let how: Change = match head.and_then(|h| h.get(rule)) {
                    None => "it is no longer set".into(),
                    Some(&now) if now < was => Change::Lowered {
                        how: "it goes".into(),
                        from: was.name().into(),
                        to: now.name().into(),
                    },
                    Some(_) => return None,
                };
                Some((format!("lints.{}.{rule}", tool.name()), how))
            })
            .collect()
    }

    /// The entries `head`, whose tables `read` names in order, has beyond these, of the tables
    /// `tools` names in order, that give findings a level below what they could have here: what
    /// another table said, else `unset`, the highest level a finding no table names can have.
    /// `turned_on` says whether the settings here turn on a tool's rule beside its table. One this
    /// table names itself is for [`Lints::weakenings`].
    pub(crate) fn exceptions(
        &self,
        tools: &[Tool],
        unset: findings::Level,
        (head, read): (&Lints, &[Tool]),
        turned_on: impl Fn(Tool, &str) -> bool,
    ) -> Vec<Exception> {
        let entry = |lints: &Lints, tools: &[Tool], of: Tool, rule: &str| {
            tools
                .iter()
                .filter(|t| t.names_rules_as(of))
                .find_map(|t| Some((*t, *lints.of(*t)?.get(rule)?)))
        };
        let mut found = Vec::new();
        for &tool in read {
            let had = tools.contains(&tool).then(|| self.of(tool)).flatten();
            for (rule, &now) in head.of(tool).into_iter().flatten() {
                // A table read before this one decides.
                if entry(head, read, tool, rule).is_none_or(|(t, _)| t != tool) {
                    continue;
                }
                let was = match entry(self, tools, tool, rule) {
                    Some((_, was)) => was,
                    None if had.is_some_and(|rules| {
                        !turned_on(tool, rule) && !tool.runs_unlisted(rule, rules)
                    }) =>
                    {
                        continue;
                    }
                    None => Level(Some(unset)),
                };
                let named = had.and_then(|rules| rules.get(rule));
                if now < was && named.is_none_or(|own| *own <= now) {
                    found.push(Exception {
                        tool,
                        rule: rule.clone(),
                        now,
                        was,
                        table_is_new: had.is_none(),
                        moved: named.is_some(),
                    });
                }
            }
        }
        found
    }

    /// A stable text of the tables, part of the inputs of checks that read them.
    pub(crate) fn fingerprint(&self, tools: &[Tool]) -> String {
        let mut out = String::new();
        for t in tools {
            out = out + t.name() + &format!("{:?}\0", self.0.get(t));
        }
        out
    }

    /// Gives each finding the level its rule has in the first of `tools` that names it, and
    /// drops findings of rules that are off. Findings of rules no table names keep the level
    /// the tool gave them.
    pub(crate) fn apply(&self, tools: &[Tool], found: Vec<Finding>) -> Vec<Finding> {
        found
            .into_iter()
            .filter_map(|mut f| {
                let level = tools.iter().find_map(|t| {
                    let name = t.rule(&f.rule)?;
                    self.0.get(t)?.get(&name).copied()
                });
                match level {
                    None => Some(f),
                    Some(l) => {
                        f.level = l.0?;
                        Some(f)
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(rule: &str) -> Finding {
        Finding {
            file: "src/a.rs".into(),
            line: 1,
            end_line: None,
            level: findings::Level::Flag,
            rule: rule.into(),
            message: String::new(),
            fix: None,
            why: None,
            anywhere: false,
        }
    }

    #[test]
    fn findings_take_the_table_level_and_off_rules_vanish() {
        let raw = toml::from_str(
            "[clippy]\nwildcard_imports = \"hint\"\nneedless_continue = \"off\"\n[rustc]\nmissing_docs = \"gate\"\n",
        )
        .unwrap();
        let lints = Lints::parse(raw).unwrap();
        let found = vec![
            finding("clippy::wildcard_imports"),
            finding("clippy::needless_continue"),
            finding("missing_docs"),
            finding("clippy::not_in_the_table"),
            finding("E0308"),
        ];
        let levels: Vec<(String, findings::Level)> = lints
            .apply(&[Tool::Clippy, Tool::Rustc], found)
            .into_iter()
            .map(|f| (f.rule, f.level))
            .collect();
        assert_eq!(
            levels,
            vec![
                ("clippy::wildcard_imports".into(), findings::Level::Hint),
                ("missing_docs".into(), findings::Level::Gate),
                ("clippy::not_in_the_table".into(), findings::Level::Flag),
                ("E0308".into(), findings::Level::Flag),
            ]
        );
    }

    #[test]
    fn an_unknown_tool_says_which_exist() {
        let raw = toml::from_str("[clipy]\nx = \"gate\"\n").unwrap();
        let e = Lints::parse(raw).unwrap_err().to_string();
        assert!(e.contains("tools are clippy, rustc, dart, biome"), "{e}");
    }

    #[test]
    fn reported_rule_ids_map_to_table_names() {
        assert_eq!(
            Tool::Biome.rule("lint/suspicious/noDebugger").as_deref(),
            Some("suspicious/noDebugger")
        );
        assert_eq!(
            Tool::Detekt
                .rule("detekt.potential-bugs.UnsafeCast")
                .as_deref(),
            Some("potential-bugs/UnsafeCast")
        );
        assert_eq!(Tool::Rustc.rule("clippy::x"), None);
        assert_eq!(Tool::Clippy.rule("dead_code"), None);
    }

    #[test]
    fn oxlint_rules_are_named_as_its_config_names_them() {
        for (reported, name) in [
            ("eslint(no-debugger)", "eslint/no-debugger"),
            ("jsx_a11y(alt-text)", "jsx-a11y/alt-text"),
            (
                "react_perf(jsx-no-new-object-as-prop)",
                "react-perf/jsx-no-new-object-as-prop",
            ),
            ("next(no-img-element)", "nextjs/no-img-element"),
        ] {
            assert_eq!(Tool::Oxlint.rule(reported).as_deref(), Some(name));
        }
    }
}
