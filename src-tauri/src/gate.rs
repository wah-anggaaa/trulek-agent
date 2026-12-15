//! Command gate: evaluates typed terminal lines and write paths before they run.
//!
//! Every terminal input chunk flows through [`CommandGate`], which reconstructs
//! command lines (via [`crate::permissions::LineTracker`]) and resolves them
//! against the merged global-then-project rule set. Risky or dirty lines become
//! a pending approval: the Enter is held back until the user decides, so a
//! rejected command is never executed.

use crate::permissions::{classify_command, ActionKind, Decision, LineTracker, RuleSet};
use std::collections::HashMap;

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingCommand {
    pub id: String,
    pub terminal_id: String,
    pub command: String,
    pub rule_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedLine {
    pub command: String,
    pub decision: Decision,
    pub rule_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct DeniedCommand {
    pub command: String,
    pub rule_id: Option<String>,
}

#[derive(Debug, Default)]
pub struct FeedOutcome {
    /// Bytes to forward to the PTY, in order. Echo first, then either the
    /// Enter (`\r`) on allow or Ctrl-C (`\x03`) on deny. An ask forwards the
    /// echo only and holds the Enter.
    pub forward: Vec<String>,
    pub pending: Option<PendingCommand>,
    pub denied: Vec<DeniedCommand>,
    /// Every evaluated line with its decision; audit fodder.
    pub resolved: Vec<ResolvedLine>,
}

#[derive(Clone, Debug)]
pub struct DecideOutcome {
    pub terminal_id: String,
    pub command: String,
    pub rule_id: Option<String>,
    pub approve: bool,
    /// What to send the PTY: Enter on approve, Ctrl-C on reject.
    pub response: String,
    /// Input typed while the decision was pending; replay it through `feed`.
    pub replay: String,
}

#[derive(Default)]
struct TerminalState {
    tracker: LineTracker,
    last_cr: bool,
}

/// Per-terminal gate. One pending decision per terminal at a time; input that
/// arrives while a decision is pending is held and replayed afterwards so it
/// still goes through its own gate check.
#[derive(Default)]
pub struct CommandGate {
    terminals: HashMap<String, TerminalState>,
    pending: HashMap<String, PendingCommand>,
    pending_by_terminal: HashMap<String, String>,
    held: HashMap<String, String>,
    next_id: u64,
}

impl CommandGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pending(&self) -> Vec<PendingCommand> {
        let mut entries: Vec<PendingCommand> = self.pending.values().cloned().collect();
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        entries
    }

    pub fn feed(
        &mut self,
        terminal_id: &str,
        data: &str,
        global: &RuleSet,
        project: Option<&RuleSet>,
    ) -> FeedOutcome {
        let mut out = FeedOutcome::default();
        if self.pending_by_terminal.contains_key(terminal_id) {
            self.held
                .entry(terminal_id.to_string())
                .or_default()
                .push_str(data);
            return out;
        }
        let state = self.terminals.entry(terminal_id.to_string()).or_default();
        let chars: Vec<char> = data.chars().collect();
        let mut echo = String::new();
        let mut index = 0;
        while index < chars.len() {
            let ch = chars[index];
            index += 1;
            if ch == '\n' && state.last_cr {
                // CRLF is one Enter; the CR already submitted the line.
                state.last_cr = false;
                continue;
            }
            state.last_cr = ch == '\r';
            let submits = state.tracker.feed(&ch.to_string());
            if submits.is_empty() {
                echo.push(ch);
                continue;
            }
            for submit in submits {
                let (decision, rule_id) = resolve_line(&submit.line, submit.dirty, global, project);
                out.resolved.push(ResolvedLine {
                    command: submit.line.clone(),
                    decision,
                    rule_id: rule_id.clone(),
                });
                if !echo.is_empty() {
                    out.forward.push(std::mem::take(&mut echo));
                }
                match decision {
                    Decision::Allow => out.forward.push("\r".into()),
                    Decision::Deny => {
                        out.forward.push("\u{3}".into());
                        out.denied.push(DeniedCommand {
                            command: submit.line,
                            rule_id,
                        });
                    }
                    Decision::Ask => {
                        self.next_id += 1;
                        let pending = PendingCommand {
                            id: format!("cmd-{}", self.next_id),
                            terminal_id: terminal_id.to_string(),
                            command: submit.line,
                            rule_id,
                        };
                        self.pending_by_terminal
                            .insert(terminal_id.into(), pending.id.clone());
                        self.pending.insert(pending.id.clone(), pending.clone());
                        out.pending = Some(pending);
                        // Hold the rest of the chunk until the decision.
                        let rest: String = chars[index..].iter().collect();
                        if !rest.is_empty() {
                            self.held
                                .entry(terminal_id.to_string())
                                .or_default()
                                .push_str(&rest);
                        }
                        return out;
                    }
                }
            }
        }
        if !echo.is_empty() {
            out.forward.push(echo);
        }
        out
    }

    pub fn decide(&mut self, request_id: &str, approve: bool) -> Option<DecideOutcome> {
        let pending = self.pending.remove(request_id)?;
        self.pending_by_terminal.remove(&pending.terminal_id);
        let replay = self.held.remove(&pending.terminal_id).unwrap_or_default();
        Some(DecideOutcome {
            terminal_id: pending.terminal_id,
            command: pending.command,
            rule_id: pending.rule_id,
            approve,
            response: if approve { "\r" } else { "\u{3}" }.to_string(),
            replay,
        })
    }
}

/// A dirty line (tab, arrows, or any control byte) cannot be reconstructed
/// faithfully, so it always asks regardless of matching rules. Clean lines
/// resolve against the merged rule set: project rules append after global ones
/// so the project wins the last match, then inherent risk asks, then allow.
fn resolve_line(
    line: &str,
    dirty: bool,
    global: &RuleSet,
    project: Option<&RuleSet>,
) -> (Decision, Option<String>) {
    if dirty {
        return (Decision::Ask, None);
    }
    let risk = classify_command(line);
    let mut merged = global.clone();
    if let Some(project) = project {
        merged.rules.extend(project.rules.iter().cloned());
    }
    let resolution = merged.resolve(ActionKind::Command, line, risk);
    (resolution.decision, resolution.rule_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(entries: &[(&str, Decision)]) -> RuleSet {
        RuleSet {
            rules: entries
                .iter()
                .enumerate()
                .map(|(index, (pattern, decision))| crate::permissions::Rule {
                    id: format!("r{index}"),
                    action: ActionKind::Command,
                    pattern: (*pattern).into(),
                    decision: *decision,
                })
                .collect(),
        }
    }

    #[test]
    fn ordinary_commands_pass_through() {
        let mut gate = CommandGate::new();
        let out = gate.feed("t1", "git status\r", &RuleSet::default(), None);
        assert_eq!(out.forward, ["git status", "\r"]);
        assert!(out.pending.is_none());
        assert_eq!(out.resolved.len(), 1);
        assert_eq!(out.resolved[0].decision, Decision::Allow);
    }

    #[test]
    fn risky_commands_ask_and_hold_the_enter() {
        let mut gate = CommandGate::new();
        let out = gate.feed("t1", "rm -rf build\r", &RuleSet::default(), None);
        assert_eq!(out.forward, ["rm -rf build"]);
        let pending = out.pending.expect("ask creates a pending");
        assert_eq!(pending.command, "rm -rf build");
        assert_eq!(gate.pending().len(), 1);
    }

    #[test]
    fn deny_rule_sends_ctrl_c_and_never_runs() {
        let mut gate = CommandGate::new();
        let set = rules(&[("rm *", Decision::Deny)]);
        let out = gate.feed("t1", "rm -rf build\r", &set, None);
        assert_eq!(out.forward, ["rm -rf build", "\u{3}"]);
        assert!(out.pending.is_none());
        assert_eq!(out.denied.len(), 1);
        assert_eq!(out.denied[0].command, "rm -rf build");
        assert_eq!(out.denied[0].rule_id.as_deref(), Some("r0"));
    }

    #[test]
    fn dirty_lines_always_ask() {
        let mut gate = CommandGate::new();
        // Tab marks the line dirty even though `ls` is harmless.
        let out = gate.feed("t1", "ls\t\r", &RuleSet::default(), None);
        assert!(out.pending.is_some());
        assert_eq!(out.resolved[0].decision, Decision::Ask);
    }

    #[test]
    fn decide_approve_replays_held_input() {
        let mut gate = CommandGate::new();
        let out = gate.feed("t1", "rm -rf build\r", &RuleSet::default(), None);
        let id = out.pending.unwrap().id;
        let held = gate.feed("t1", "ls\r", &RuleSet::default(), None);
        assert!(held.forward.is_empty());
        assert!(held.resolved.is_empty());
        let decided = gate.decide(&id, true).expect("decide");
        assert_eq!(decided.response, "\r");
        assert_eq!(decided.replay, "ls\r");
        // Replaying still gets its own gate check.
        let replayed = gate.feed("t1", &decided.replay, &RuleSet::default(), None);
        assert_eq!(replayed.forward, ["ls", "\r"]);
    }

    #[test]
    fn decide_reject_cancels_the_line() {
        let mut gate = CommandGate::new();
        let out = gate.feed("t1", "rm -rf build\r", &RuleSet::default(), None);
        let id = out.pending.unwrap().id;
        let decided = gate.decide(&id, false).expect("decide");
        assert_eq!(decided.response, "\u{3}");
        assert_eq!(decided.replay, "");
    }

    #[test]
    fn deny_beats_inherent_risk() {
        let mut gate = CommandGate::new();
        let set = rules(&[("git *", Decision::Deny)]);
        let out = gate.feed("t1", "git push origin main\r", &set, None);
        assert!(out.pending.is_none());
        assert_eq!(out.denied.len(), 1);
    }

    #[test]
    fn project_rules_override_global_rules() {
        let mut gate = CommandGate::new();
        let global = rules(&[("git push*", Decision::Allow)]);
        let project = rules(&[("git push*", Decision::Deny)]);
        let out = gate.feed("t1", "git push origin main\r", &global, Some(&project));
        assert_eq!(out.denied.len(), 1);
    }

    #[test]
    fn multi_line_paste_evaluates_each_line() {
        let mut gate = CommandGate::new();
        let set = rules(&[("rm *", Decision::Deny)]);
        let out = gate.feed("t1", "echo a\rrm -rf /\r", &set, None);
        assert_eq!(out.forward, ["echo a", "\r", "rm -rf /", "\u{3}"]);
        assert_eq!(out.denied.len(), 1);
    }

    #[test]
    fn crlf_submits_once_and_bare_enter_echoes() {
        let mut gate = CommandGate::new();
        let out = gate.feed("t1", "ls\r\n", &RuleSet::default(), None);
        assert_eq!(out.forward, ["ls", "\r"]);
        let out = gate.feed("t1", "\r", &RuleSet::default(), None);
        assert_eq!(out.forward, ["\r"]);
    }

    #[test]
    fn ctrl_c_clears_the_reconstructed_line() {
        let mut gate = CommandGate::new();
        let out = gate.feed("t1", "rm -rf\u{3}ls\r", &RuleSet::default(), None);
        assert!(out.pending.is_none());
        assert!(out.denied.is_empty());
        // The reconstructed line is just `ls`; echo carries the Ctrl-C.
        assert_eq!(out.resolved[0].command, "ls");
        assert!(out.forward.join("").contains('\u{3}'));
    }
}
