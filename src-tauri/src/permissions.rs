//! Permission rules, command risk classification and terminal line tracking.
//! Policy is LOOSE + AUDIT: rules allow/ask/deny, last-match-wins, project rules
//! override global ones, built-in risky commands default to Ask, everything else
//! to Allow. Pure logic only in this module: no file, process, network or storage
//! access. Line reconstruction is input-based; edits made with tab completion or
//! history recall mark the line dirty (uncertain) so it is resolved conservatively.

use serde::{Deserialize, Serialize};

const MAX_RULES: usize = 256;
const MAX_PATTERN_CHARS: usize = 256;
const MAX_ID_CHARS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Ask,
    Deny,
}

impl Decision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Ask => "ask",
            Self::Deny => "deny",
        }
    }
    pub fn from_stored(value: &str) -> Option<Self> {
        match value {
            "allow" => Some(Self::Allow),
            "ask" => Some(Self::Ask),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    Command,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Risk {
    Delete,
    GitPublish,
    Install,
    Network,
    Privilege,
    OutsideWrite,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Delete => "delete",
            Self::GitPublish => "git_publish",
            Self::Install => "install",
            Self::Network => "network",
            Self::Privilege => "privilege",
            Self::OutsideWrite => "outside_write",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rule {
    pub id: String,
    pub action: ActionKind,
    pub pattern: String,
    pub decision: Decision,
}

/// Ordered rules; later entries win. Global rules load before project rules so a
/// project can override a global decision for the same target.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuleSet {
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution {
    pub decision: Decision,
    /// Rule id that decided, or None when the built-in default decided.
    pub rule_id: Option<String>,
    pub risk: Option<Risk>,
}

impl RuleSet {
    /// Parses untrusted rule file bytes, then validates bounds and field lengths.
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        let set: Self =
            serde_json::from_slice(json).map_err(|error| format!("invalid rules: {error}"))?;
        set.validate()?;
        Ok(set)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("rules serialize")
    }
    /// Appends a remembered decision (dialog "remember" action).
    pub fn remember(&mut self, action: ActionKind, pattern: String, decision: Decision) -> String {
        let id = format!("rule-{}", self.rules.len() + 1);
        self.rules.push(Rule {
            id: id.clone(),
            action,
            pattern,
            decision,
        });
        id
    }
    /// Last matching rule wins; then inherent risk asks; otherwise allow.
    pub fn resolve(&self, action: ActionKind, target: &str, risk: Option<Risk>) -> Resolution {
        let normalized = normalize(target);
        let mut winner: Option<&Rule> = None;
        for rule in &self.rules {
            if rule.action == action && pattern_matches(&rule.pattern, &normalized) {
                winner = Some(rule);
            }
        }
        if let Some(rule) = winner {
            return Resolution {
                decision: rule.decision,
                rule_id: Some(rule.id.clone()),
                risk,
            };
        }
        match risk {
            Some(risk) => Resolution {
                decision: Decision::Ask,
                rule_id: None,
                risk: Some(risk),
            },
            None => Resolution {
                decision: Decision::Allow,
                rule_id: None,
                risk: None,
            },
        }
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.rules.len() > MAX_RULES {
            return Err("too many rules".into());
        }
        for rule in &self.rules {
            if rule.id.is_empty()
                || rule.id.chars().count() > MAX_ID_CHARS
                || rule.pattern.is_empty()
                || rule.pattern.chars().count() > MAX_PATTERN_CHARS
                || rule.pattern.contains('\0')
            {
                return Err("invalid rule".into());
            }
        }
        Ok(())
    }
}

/// Case-insensitive glob with `*` (any run of characters) and no other syntax.
pub fn pattern_matches(pattern: &str, text: &str) -> bool {
    let pattern = pattern.to_lowercase();
    let text = text.to_lowercase();
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    if !text.starts_with(parts[0]) {
        return false;
    }
    let last = parts[parts.len() - 1];
    if !text.ends_with(last) {
        return false;
    }
    // Prefix and suffix anchors may not overlap.
    if parts[0].len() + last.len() > text.len() {
        return false;
    }
    let tail = text.len() - last.len();
    let mut cursor = parts[0].len();
    for part in &parts[1..parts.len() - 1] {
        if part.is_empty() {
            continue;
        }
        let window = &text[cursor..tail.max(cursor)];
        match window.find(part) {
            Some(offset) => cursor += offset + part.len(),
            None => return false,
        }
    }
    true
}

fn normalize(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Classifies shell command lines against the documented risky set: delete,
/// git publish, dependency install, network and privilege commands. Conservative:
/// every `&&`, `||`, `;`, `|` or `&` segment is checked on its own.
pub fn classify_command(line: &str) -> Option<Risk> {
    for segment in split_segments(line) {
        if let Some(risk) = classify_segment(&segment) {
            return Some(risk);
        }
    }
    None
}

fn split_segments(line: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '&' | '|' | ';' => {
                if chars.peek() == Some(&ch) && ch != ';' {
                    chars.next();
                }
                segments.push(current.clone());
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    segments.push(current);
    segments
}

fn classify_segment(segment: &str) -> Option<Risk> {
    let mut words = segment.split_whitespace().peekable();
    // Skip environment assignments such as `FOO=1 cmd`.
    while let Some(word) = words.peek() {
        let is_assignment = word.contains('=')
            && word
                .split('=')
                .next()
                .unwrap_or("")
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !word.starts_with('=');
        if is_assignment {
            words.next();
        } else {
            break;
        }
    }
    let first = words.next().unwrap_or("").to_lowercase();
    let base = first
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(first.as_str())
        .to_lowercase();
    let second = words.next().unwrap_or("").to_lowercase();
    match base.as_str() {
        "rm" | "rmdir" | "del" | "erase" | "rd" | "shred" | "unlink" => Some(Risk::Delete),
        "git" if matches!(second.as_str(), "push" | "merge") => Some(Risk::GitPublish),
        "npm" | "pnpm" | "yarn" if matches!(second.as_str(), "install" | "i" | "add") => {
            Some(Risk::Install)
        }
        "pip" | "pip3" | "cargo" | "go" | "brew" | "apt" | "apt-get" | "dnf" | "yum" | "pacman"
            if matches!(second.as_str(), "install" | "add") =>
        {
            Some(Risk::Install)
        }
        "curl" | "wget" | "ssh" | "scp" | "nc" | "ncat" | "netcat" | "telnet" | "ftp" => {
            Some(Risk::Network)
        }
        "sudo" | "su" | "doas" | "runas" => Some(Risk::Privilege),
        _ => None,
    }
}

/// One submitted command line plus whether its reconstruction is uncertain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submit {
    pub line: String,
    pub dirty: bool,
}

#[derive(Clone, Copy)]
enum Escape {
    Normal,
    AfterEsc,
    Csi,
}

/// Reconstructs typed command lines from raw PTY input chunks. Handles printable
/// text, backspace, Enter (CR or LF) and Ctrl-C; tab, escape sequences and other
/// control bytes mark the line dirty so the gate resolves it conservatively.
pub struct LineTracker {
    buffer: String,
    dirty: bool,
    last_was_cr: bool,
    escape: Escape,
}

impl LineTracker {
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
            dirty: false,
            last_was_cr: false,
            escape: Escape::Normal,
        }
    }
    pub fn pending(&self) -> &str {
        &self.buffer
    }
    pub fn feed(&mut self, data: &str) -> Vec<Submit> {
        let mut submits = Vec::new();
        for ch in data.chars() {
            match self.escape {
                Escape::AfterEsc => {
                    self.escape = if ch == '[' || ch == 'O' {
                        Escape::Csi
                    } else {
                        Escape::Normal
                    };
                    self.dirty = true;
                    continue;
                }
                Escape::Csi => {
                    if ('\u{40}'..='\u{7e}').contains(&ch) {
                        self.escape = Escape::Normal;
                    }
                    self.dirty = true;
                    continue;
                }
                Escape::Normal => {}
            }
            match ch {
                '\r' => {
                    submits.extend(self.submit());
                    self.last_was_cr = true;
                }
                '\n' => {
                    if !self.last_was_cr {
                        submits.extend(self.submit());
                    }
                    self.last_was_cr = false;
                }
                '\u{8}' | '\u{7f}' => {
                    self.buffer.pop();
                    self.last_was_cr = false;
                }
                '\u{3}' => {
                    self.buffer.clear();
                    self.dirty = false;
                    self.last_was_cr = false;
                }
                '\u{1b}' => {
                    self.escape = Escape::AfterEsc;
                    self.last_was_cr = false;
                }
                '\u{0}'..='\u{1f}' => {
                    self.dirty = true;
                    self.last_was_cr = false;
                }
                _ => {
                    self.buffer.push(ch);
                    self.last_was_cr = false;
                }
            }
        }
        submits
    }
    fn submit(&mut self) -> Option<Submit> {
        let line = std::mem::take(&mut self.buffer);
        let dirty = std::mem::take(&mut self.dirty);
        if line.is_empty() {
            None
        } else {
            Some(Submit { line, dirty })
        }
    }
}

impl Default for LineTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(entries: &[(ActionKind, &str, Decision)]) -> RuleSet {
        RuleSet {
            rules: entries
                .iter()
                .enumerate()
                .map(|(index, (action, pattern, decision))| Rule {
                    id: format!("r{index}"),
                    action: *action,
                    pattern: (*pattern).into(),
                    decision: *decision,
                })
                .collect(),
        }
    }

    #[test]
    fn ordinary_commands_default_to_allow() {
        let set = RuleSet::default();
        for line in ["ls", "git status", "npm test", "cat file.txt", "make build"] {
            let hit = set.resolve(ActionKind::Command, line, classify_command(line));
            assert_eq!(hit.decision, Decision::Allow, "{line}");
            assert_eq!(hit.rule_id, None, "{line}");
        }
    }

    #[test]
    fn documented_risky_commands_default_to_ask() {
        let set = RuleSet::default();
        for (line, risk) in [
            ("rm -rf build", Risk::Delete),
            ("rmdir tmp", Risk::Delete),
            ("del /f file", Risk::Delete),
            ("shred secret", Risk::Delete),
            ("git push origin main", Risk::GitPublish),
            ("git merge feature", Risk::GitPublish),
            ("npm install left-pad", Risk::Install),
            ("pip install requests", Risk::Install),
            ("cargo install ripgrep", Risk::Install),
            ("yarn add react", Risk::Install),
            ("apt-get install nginx", Risk::Install),
            ("curl https://example.com", Risk::Network),
            ("wget https://example.com", Risk::Network),
            ("ssh host", Risk::Network),
            ("sudo rm x", Risk::Privilege),
            ("/bin/rm x", Risk::Delete),
        ] {
            let hit = set.resolve(ActionKind::Command, line, classify_command(line));
            assert_eq!(hit.decision, Decision::Ask, "{line}");
            assert_eq!(hit.risk, Some(risk), "{line}");
            assert_eq!(hit.rule_id, None, "{line}");
        }
    }

    #[test]
    fn benign_lookalikes_stay_allow() {
        let set = RuleSet::default();
        for line in [
            "git status",
            "git log --oneline",
            "npm test",
            "cargo build",
            "echo rm -rf",
            "cat rm.txt",
            "ls | grep x",
            "cargo build &",
        ] {
            let hit = set.resolve(ActionKind::Command, line, classify_command(line));
            assert_eq!(hit.decision, Decision::Allow, "{line}");
        }
    }

    #[test]
    fn every_shell_segment_is_classified() {
        let set = RuleSet::default();
        for line in [
            "make && rm -rf build",
            "rm -rf / ; ls",
            "ls ; git push",
            "ls & curl x",
        ] {
            let hit = set.resolve(ActionKind::Command, line, classify_command(line));
            assert_eq!(hit.decision, Decision::Ask, "{line}");
        }
    }

    #[test]
    fn environment_assignments_are_skipped() {
        let set = RuleSet::default();
        let assign = "FOO=1 BAR=2 rm x";
        let hit = set.resolve(ActionKind::Command, assign, classify_command(assign));
        assert_eq!(hit.decision, Decision::Ask);
        let plain = "DEBUG=1 npm test";
        let hit = set.resolve(ActionKind::Command, plain, classify_command(plain));
        assert_eq!(hit.decision, Decision::Allow);
    }

    #[test]
    fn last_matching_rule_wins_and_project_overrides_global() {
        let set = rules(&[
            (ActionKind::Command, "rm *", Decision::Deny),
            (ActionKind::Command, "rm node_modules *", Decision::Allow),
        ]);
        let kept = set.resolve(ActionKind::Command, "rm node_modules cache", None);
        assert_eq!(kept.decision, Decision::Allow);
        assert_eq!(kept.rule_id.as_deref(), Some("r1"));
        let denied = set.resolve(ActionKind::Command, "rm -rf /", None);
        assert_eq!(denied.decision, Decision::Deny);
        assert_eq!(denied.rule_id.as_deref(), Some("r0"));
    }

    #[test]
    fn explicit_rules_override_builtin_risk_in_both_directions() {
        let allow = rules(&[(ActionKind::Command, "git push *", Decision::Allow)]);
        let line = "git push origin";
        let hit = allow.resolve(ActionKind::Command, line, classify_command(line));
        assert_eq!(hit.decision, Decision::Allow);
        let ask = rules(&[(ActionKind::Command, "deploy *", Decision::Ask)]);
        let hit = ask.resolve(ActionKind::Command, "deploy prod", None);
        assert_eq!(hit.decision, Decision::Ask);
        assert_eq!(hit.rule_id.as_deref(), Some("r0"));
    }

    #[test]
    fn write_rules_match_paths_and_outside_write_asks() {
        let set = rules(&[(ActionKind::Write, "*/secrets/*", Decision::Deny)]);
        let denied = set.resolve(ActionKind::Write, "/home/secrets/key.txt", None);
        assert_eq!(denied.decision, Decision::Deny);
        let outside = set.resolve(ActionKind::Write, "/etc/hosts", Some(Risk::OutsideWrite));
        assert_eq!(outside.decision, Decision::Ask);
        assert_eq!(outside.risk, Some(Risk::OutsideWrite));
        let inside = set.resolve(ActionKind::Write, "/work/src/main.rs", None);
        assert_eq!(inside.decision, Decision::Allow);
    }

    #[test]
    fn rule_files_are_validated_and_remember_appends() {
        assert!(RuleSet::parse(b"{\"rules\":[]}").is_ok());
        assert!(RuleSet::parse(b"not json").is_err());
        assert!(RuleSet::parse(b"{\"extra\":true}").is_err());
        let mut empty_id = rules(&[(ActionKind::Command, "x", Decision::Allow)]);
        empty_id.rules[0].id = String::new();
        assert!(empty_id.validate().is_err());
        let mut long = rules(&[(ActionKind::Command, "x", Decision::Allow)]);
        long.rules[0].pattern = "y".repeat(300);
        assert!(long.validate().is_err());
        let mut set = RuleSet::default();
        let id = set.remember(ActionKind::Command, "rm *".into(), Decision::Deny);
        assert_eq!(id, "rule-1");
        assert_eq!(set.rules.len(), 1);
        assert!(set.to_json().contains("rm *"));
    }

    #[test]
    fn pattern_matching_is_star_glob_and_case_insensitive() {
        assert!(pattern_matches("rm *", "rm -rf /"));
        assert!(pattern_matches("rm*", "rm"));
        assert!(pattern_matches("*push*", "git push origin"));
        assert!(pattern_matches("RM *", "rm x"));
        assert!(pattern_matches("exact", "EXACT"));
        assert!(!pattern_matches("rm *", "ls"));
        assert!(!pattern_matches("a*b", "bxa"));
        assert!(!pattern_matches("a*ab", "ab"));
    }

    #[test]
    fn tracker_reconstructs_typed_lines_with_editing() {
        let mut tracker = LineTracker::new();
        let submits = tracker.feed("lsx\u{7f}\r");
        let expected = Submit {
            line: "ls".into(),
            dirty: false,
        };
        assert_eq!(submits, vec![expected]);
        assert_eq!(tracker.pending(), "");
        let paste = tracker.feed("one\rtwo\r");
        assert_eq!(paste.len(), 2);
        assert_eq!(paste[1].line, "two");
        let crlf = tracker.feed("three\r\n");
        assert_eq!(crlf.len(), 1);
        assert_eq!(crlf[0].line, "three");
        let empty = tracker.feed("\r");
        assert!(empty.is_empty());
    }

    #[test]
    fn tracker_marks_uncertain_edits_dirty_and_ctrl_c_clears() {
        let mut tracker = LineTracker::new();
        let tab = tracker.feed("ls\t\r");
        assert!(tab[0].dirty);
        let history = tracker.feed("up\u{1b}[A\r");
        assert!(history[0].dirty);
        let arrow = tracker.feed("a\u{1b}[C\r");
        assert!(arrow[0].dirty);
        let control = tracker.feed("a\u{1}b\r");
        assert!(control[0].dirty);
        let cancelled = tracker.feed("rm -rf\u{3}\r");
        assert!(cancelled.is_empty());
        assert_eq!(tracker.pending(), "");
    }
}
