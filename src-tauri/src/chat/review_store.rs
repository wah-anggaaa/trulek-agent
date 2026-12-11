//! Process-local, bounded review decisions. Acceptance is NOT write authority.
use super::workspace_tool::ReviewProposal;
use crate::{
    error::{AppError, Result},
    workspace::Workspace,
};
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

pub type Roots = Arc<HashMap<String, Workspace>>;
const CAP: usize = 4;
const TTL: Duration = Duration::from_secs(300);
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Pending,
    Accepted,
    Rejected,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeReview {
    pub proposal_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub project_id: String,
    pub path: String,
    pub before: String,
    pub after: String,
    pub status: ReviewStatus,
}
pub(crate) struct PreparedReview {
    pub project_id: String,
    pub roots: Roots,
    pub proposal: ReviewProposal,
}
struct Entry {
    view: ChangeReview,
    roots: Roots,
    // Never serialized or reconstructed from renderer/history text.
    proposal: Option<ReviewProposal>,
    expires: Instant,
}
#[derive(Default)]
pub struct ReviewStore {
    entries: VecDeque<Entry>,
}
impl ReviewStore {
    fn prune(&mut self, now: Instant) {
        self.entries.retain(|e| e.expires > now);
    }
    pub fn insert(
        &mut self,
        session_id: &str,
        turn_id: &str,
        project_id: &str,
        roots: Roots,
        proposal: ReviewProposal,
        now: Instant,
    ) -> ChangeReview {
        self.prune(now);
        // Repeated polling must not mint a fresh consent ID or renew its TTL.
        if let Some(e) = self
            .entries
            .iter()
            .find(|e| e.view.session_id == session_id && e.view.turn_id == turn_id)
        {
            return e.view.clone();
        }
        if self.entries.len() == CAP {
            self.entries.pop_front();
        }
        let view = ChangeReview {
            proposal_id: uuid::Uuid::new_v4().to_string(),
            session_id: session_id.into(),
            turn_id: turn_id.into(),
            project_id: project_id.into(),
            path: proposal.path.clone(),
            before: proposal.before.clone(),
            after: proposal.after.clone(),
            status: ReviewStatus::Pending,
        };
        self.entries.push_back(Entry {
            view: view.clone(),
            roots,
            proposal: Some(proposal),
            expires: now + TTL,
        });
        view
    }
    pub fn get(&mut self, session_id: &str, turn_id: &str, now: Instant) -> Option<ChangeReview> {
        self.prune(now);
        self.entries
            .iter()
            .find(|e| e.view.session_id == session_id && e.view.turn_id == turn_id)
            .map(|e| e.view.clone())
    }
    pub fn decide(
        &mut self,
        session_id: &str,
        turn_id: &str,
        proposal_id: &str,
        accept: bool,
        roots: &Roots,
        now: Instant,
    ) -> Result<ChangeReview> {
        self.prune(now);
        let entry = self
            .entries
            .iter_mut()
            .find(|e| {
                e.view.session_id == session_id
                    && e.view.turn_id == turn_id
                    && e.view.proposal_id == proposal_id
            })
            .ok_or_else(|| AppError::new("not_found"))?;
        if entry.view.status != ReviewStatus::Pending {
            return Err(AppError::new("invalid_state"));
        }
        // Denial remains possible after a project switch; acceptance does not.
        if accept && !Arc::ptr_eq(&entry.roots, roots) {
            return Err(AppError::new("outside_workspace"));
        }
        entry.view.status = if accept {
            ReviewStatus::Accepted
        } else {
            ReviewStatus::Rejected
        };
        if !accept {
            entry.proposal.take();
        }
        Ok(entry.view.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::TextFile;
    fn proposal() -> ReviewProposal {
        ReviewProposal::from_approved_read(
            TextFile {
                path: "a.txt".into(),
                content: "before\n".into(),
                bytes: 7,
            },
            br#"{"before":"before","after":"after"}"#,
        )
        .unwrap()
    }
    #[test]
    fn decisions_are_one_shot_scoped_and_do_not_write() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("a.txt"), "before\n").unwrap();
        let roots = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots.clone(), proposal(), now);
        assert!(store.get("wrong", "t", now).is_none());
        assert_eq!(
            store
                .decide("s", "other", &view.proposal_id, true, &roots, now)
                .unwrap_err()
                .code,
            "not_found"
        );
        assert_eq!(
            store
                .decide("s", "t", "wrong", true, &roots, now)
                .unwrap_err()
                .code,
            "not_found"
        );
        let changed = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        assert_eq!(
            store
                .decide("s", "t", &view.proposal_id, true, &changed, now)
                .unwrap_err()
                .code,
            "outside_workspace"
        );
        let accepted = store
            .decide("s", "t", &view.proposal_id, true, &roots, now)
            .unwrap();
        assert_eq!(accepted.status, ReviewStatus::Accepted);
        assert_eq!(
            store
                .decide("s", "t", &view.proposal_id, true, &roots, now)
                .unwrap_err()
                .code,
            "invalid_state"
        );
        assert_eq!(
            store
                .decide("s", "t", &view.proposal_id, false, &roots, now)
                .unwrap_err()
                .code,
            "invalid_state"
        );
        let json = serde_json::to_value(&accepted).unwrap();
        assert!(json.get("base").is_none());
        assert!(json.get("updated").is_none());
        assert_eq!(
            std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "before\n"
        );
    }
    #[test]
    fn bounded_expiring_cache_does_not_renew_on_reads_or_duplicate_polling() {
        let roots = Arc::new(HashMap::new());
        let mut store = ReviewStore::default();
        let now = Instant::now();
        let first = store.insert("s", "t0", "p", roots.clone(), proposal(), now);
        let duplicate = store.insert(
            "s",
            "t0",
            "p",
            roots.clone(),
            proposal(),
            now + Duration::from_secs(1),
        );
        assert_eq!(first.proposal_id, duplicate.proposal_id);
        assert!(store.get("s", "t0", now + TTL).is_none());
        for i in 0..5 {
            store.insert(
                "s",
                &format!("t{i}"),
                "p",
                roots.clone(),
                proposal(),
                now + TTL,
            );
        }
        assert_eq!(store.entries.len(), CAP);
        assert!(store.get("s", "t0", now + TTL).is_none());
        let last = store.get("s", "t4", now + TTL).unwrap();
        assert!(store
            .decide("s", "t4", &last.proposal_id, true, &roots, now + TTL + TTL)
            .is_err());
        assert!(ReviewStore::default().get("s", "t4", now).is_none());
    }
    #[test]
    fn rejection_works_after_project_change_and_discards_private_snapshot() {
        let roots = Arc::new(HashMap::new());
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots, proposal(), now);
        let changed = Arc::new(HashMap::new());
        assert_eq!(
            store
                .decide("s", "t", &view.proposal_id, false, &changed, now)
                .unwrap()
                .status,
            ReviewStatus::Rejected
        );
        assert!(store.entries[0].proposal.is_none());
        assert!(store
            .decide("s", "t", &view.proposal_id, true, &changed, now)
            .is_err());
    }
}
