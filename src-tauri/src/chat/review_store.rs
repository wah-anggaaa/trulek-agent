//! Process-local, bounded review decisions. Acceptance is NOT write authority.
use super::{
    apply_authorization::{ApplyRequest, ApplySlot, AuthorizedCandidate, Residency},
    workspace_tool::ReviewProposal,
};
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
/// A point-in-time observation, never a write permit or compare-and-swap token.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePreflight {
    pub proposal_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub project_id: String,
    pub path: String,
    pub current_bytes: usize,
    pub proposed_bytes: usize,
}
/// Detached from the cache lock so filesystem work cannot block review/Stop.
pub(crate) struct PreflightJob {
    view: ChangeReview,
    roots: Roots,
    proposal: Arc<ReviewProposal>,
}
impl PreflightJob {
    pub(crate) fn run(&self) -> Result<ChangePreflight> {
        let workspace = self
            .roots
            .get(&self.view.project_id)
            .ok_or_else(|| AppError::new("outside_workspace"))?;
        let (current_bytes, proposed_bytes) = self.proposal.preflight(workspace)?;
        Ok(ChangePreflight {
            proposal_id: self.view.proposal_id.clone(),
            session_id: self.view.session_id.clone(),
            turn_id: self.view.turn_id.clone(),
            project_id: self.view.project_id.clone(),
            path: self.view.path.clone(),
            current_bytes,
            proposed_bytes,
        })
    }
}
struct Entry {
    view: ChangeReview,
    roots: Roots,
    // Never serialized or reconstructed from renderer/history text.
    proposal: Option<Arc<ReviewProposal>>,
    expires: Instant,
    residency: Residency,
    apply: Option<ApplySlot>,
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
            proposal: Some(Arc::new(proposal)),
            expires: now + TTL,
            residency: Residency::default(),
            apply: None,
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
    pub(crate) fn preflight_job(
        &mut self,
        session_id: &str,
        turn_id: &str,
        proposal_id: &str,
        roots: &Roots,
        now: Instant,
    ) -> Result<PreflightJob> {
        self.prune(now);
        let entry = self
            .entries
            .iter()
            .find(|entry| {
                entry.view.session_id == session_id
                    && entry.view.turn_id == turn_id
                    && entry.view.proposal_id == proposal_id
            })
            .ok_or_else(|| AppError::new("not_found"))?;
        if entry.view.status != ReviewStatus::Accepted {
            return Err(AppError::new("invalid_state"));
        }
        if !Arc::ptr_eq(&entry.roots, roots) {
            return Err(AppError::new("outside_workspace"));
        }
        Ok(PreflightJob {
            view: entry.view.clone(),
            roots: roots.clone(),
            proposal: entry
                .proposal
                .clone()
                .ok_or_else(|| AppError::new("invalid_state"))?,
        })
    }
    /// Internal host API only: no IPC until the commit executor is ready.
    /// A proposal receives at most one request, even on denial/timeout/error.
    pub fn request_apply(
        &mut self,
        session_id: &str,
        turn_id: &str,
        proposal_id: &str,
        roots: &Roots,
        now: Instant,
    ) -> Result<ApplyRequest> {
        self.prune(now);
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| {
                entry.view.session_id == session_id
                    && entry.view.turn_id == turn_id
                    && entry.view.proposal_id == proposal_id
            })
            .ok_or_else(|| AppError::new("not_found"))?;
        if entry.view.status != ReviewStatus::Accepted {
            return Err(AppError::new("invalid_state"));
        }
        if !Arc::ptr_eq(&entry.roots, roots) {
            return Err(AppError::new("outside_workspace"));
        }
        if let Some(slot) = &entry.apply {
            if now >= slot.expires {
                return Err(AppError::new("not_found"));
            }
            if slot.decided {
                return Err(AppError::new("invalid_state"));
            }
            return Ok(slot.request.clone());
        }
        let request = ApplyRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            proposal_id: entry.view.proposal_id.clone(),
            session_id: entry.view.session_id.clone(),
            turn_id: entry.view.turn_id.clone(),
            project_id: entry.view.project_id.clone(),
            path: entry.view.path.clone(),
        };
        entry.apply = Some(ApplySlot {
            request: request.clone(),
            expires: entry.expires.min(now + Duration::from_secs(60)),
            decided: false,
        });
        Ok(request)
    }
    /// Decisions are separate from review acceptance. IDs are checked against
    /// the resident entry; no renderer path/content becomes filesystem authority.
    pub fn decide_apply(
        &mut self,
        request: &ApplyRequest,
        approve: bool,
        roots: &Roots,
        now: Instant,
    ) -> Result<Option<AuthorizedCandidate>> {
        self.prune(now);
        let entry = self
            .entries
            .iter_mut()
            .find(|entry| {
                entry.view.session_id == request.session_id
                    && entry.view.turn_id == request.turn_id
                    && entry.view.proposal_id == request.proposal_id
            })
            .ok_or_else(|| AppError::new("not_found"))?;
        let slot = entry
            .apply
            .as_mut()
            .filter(|slot| slot.request.request_id == request.request_id)
            .ok_or_else(|| AppError::new("not_found"))?;
        if now >= slot.expires {
            return Err(AppError::new("not_found"));
        }
        if slot.decided || entry.view.status != ReviewStatus::Accepted {
            return Err(AppError::new("invalid_state"));
        }
        // A denied request can still be retired after switching projects.
        if approve && !Arc::ptr_eq(&entry.roots, roots) {
            return Err(AppError::new("outside_workspace"));
        }
        slot.decided = true;
        if !approve {
            return Ok(None);
        }
        Ok(Some(AuthorizedCandidate::new(
            entry.roots.clone(),
            entry.view.project_id.clone(),
            entry
                .proposal
                .clone()
                .ok_or_else(|| AppError::new("invalid_state"))?,
            entry.residency.0.clone(),
            slot.expires,
        )))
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
    #[test]
    fn preflight_requires_accepted_scoped_live_proposal_and_never_renews_ttl() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("a.txt"), "before\n").unwrap();
        let roots = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots.clone(), proposal(), now);
        assert!(store
            .preflight_job("s", "t", &view.proposal_id, &roots, now)
            .is_err());
        store
            .decide("s", "t", &view.proposal_id, true, &roots, now)
            .unwrap();
        assert!(store
            .preflight_job("wrong", "t", &view.proposal_id, &roots, now)
            .is_err());
        assert!(store
            .preflight_job("s", "wrong", &view.proposal_id, &roots, now)
            .is_err());
        assert!(store.preflight_job("s", "t", "wrong", &roots, now).is_err());
        let changed = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        assert!(store
            .preflight_job("s", "t", &view.proposal_id, &changed, now)
            .is_err());
        let result = store
            .preflight_job(
                "s",
                "t",
                &view.proposal_id,
                &roots,
                now + TTL - Duration::from_secs(1),
            )
            .unwrap()
            .run()
            .unwrap();
        assert_eq!(result.current_bytes, 7);
        assert_eq!(result.proposed_bytes, 6);
        assert_eq!(result.proposal_id, view.proposal_id);
        assert_eq!(
            store.get("s", "t", now).unwrap().status,
            ReviewStatus::Accepted
        );
        assert!(store
            .preflight_job("s", "t", &view.proposal_id, &roots, now + TTL)
            .is_err());
        assert_eq!(
            std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "before\n"
        );
    }
    #[test]
    fn preflight_detects_full_snapshot_drift_missing_binary_oversize_and_directory() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("a.txt");
        std::fs::write(&path, "before\n").unwrap();
        let roots = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots.clone(), proposal(), now);
        store
            .decide("s", "t", &view.proposal_id, true, &roots, now)
            .unwrap();
        let job = store
            .preflight_job("s", "t", &view.proposal_id, &roots, now)
            .unwrap();
        // The literal replacement still matches: the ENTIRE snapshot must match.
        std::fs::write(&path, "before\nexternal change").unwrap();
        assert_eq!(job.run().unwrap_err().code, "file_changed");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "before\nexternal change"
        );
        std::fs::write(&path, [0_u8]).unwrap();
        assert_eq!(job.run().unwrap_err().code, "binary_file");
        std::fs::write(&path, vec![b'a'; 16 * 1024 + 1]).unwrap();
        assert_eq!(job.run().unwrap_err().code, "too_large");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(job.run().unwrap_err().code, "not_found");
        std::fs::create_dir(&path).unwrap();
        assert_eq!(job.run().unwrap_err().code, "not_file");
    }
    #[test]
    fn rejected_and_evicted_proposals_cannot_preflight() {
        let roots = Arc::new(HashMap::new());
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots.clone(), proposal(), now);
        store
            .decide("s", "t", &view.proposal_id, false, &roots, now)
            .unwrap();
        assert!(store
            .preflight_job("s", "t", &view.proposal_id, &roots, now)
            .is_err());
        for i in 0..CAP {
            store.insert("s", &format!("t{i}"), "p", roots.clone(), proposal(), now);
        }
        assert!(store
            .preflight_job("s", "t", &view.proposal_id, &roots, now)
            .is_err());
    }
    #[cfg(unix)]
    #[test]
    fn preflight_rejects_symlink_swap_without_modifying_either_file() {
        let temp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let path = temp.path().join("a.txt");
        let target = outside.path().join("secret.txt");
        std::fs::write(&path, "before\n").unwrap();
        std::fs::write(&target, "before\n").unwrap();
        let roots = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots.clone(), proposal(), now);
        store
            .decide("s", "t", &view.proposal_id, true, &roots, now)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        assert_eq!(
            store
                .preflight_job("s", "t", &view.proposal_id, &roots, now)
                .unwrap()
                .run()
                .unwrap_err()
                .code,
            "outside_workspace"
        );
        assert_eq!(std::fs::read_to_string(target).unwrap(), "before\n");
        assert!(std::fs::symlink_metadata(path)
            .unwrap()
            .file_type()
            .is_symlink());
    }
    #[test]
    fn apply_request_needs_an_accepted_review_and_matching_root() {
        let roots = Arc::new(HashMap::new());
        let changed = Arc::new(HashMap::new());
        let now = Instant::now();
        let mut store = ReviewStore::default();
        let view = store.insert("s", "t", "p", roots.clone(), proposal(), now);
        assert!(store
            .request_apply("s", "t", &view.proposal_id, &roots, now)
            .is_err());
        store
            .decide("s", "t", &view.proposal_id, true, &roots, now)
            .unwrap();
        assert!(store
            .request_apply("wrong", "t", &view.proposal_id, &roots, now)
            .is_err());
        assert!(store
            .request_apply("s", "wrong", &view.proposal_id, &roots, now)
            .is_err());
        assert!(store.request_apply("s", "t", "wrong", &roots, now).is_err());
        assert!(store
            .request_apply("s", "t", &view.proposal_id, &changed, now)
            .is_err());
        assert!(store
            .request_apply("s", "t", &view.proposal_id, &roots, now)
            .is_ok());
    }
}
