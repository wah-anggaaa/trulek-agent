//! Backend-only one-shot authorization lifecycle for one accepted proposal.
//! Review acceptance/preflight alone cannot construct write authority.
use super::{review_store::Roots, workspace_tool::ReviewProposal};
use crate::{
    error::{AppError, Result},
    workspace::staging::StagedReplacement,
};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApplyRequest {
    pub request_id: String,
    pub proposal_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub project_id: String,
    pub path: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    pub request_id: String,
    pub proposal_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub project_id: String,
    pub path: String,
    pub applied: bool,
}

/// Owned solely by a resident proposal. Eviction/expiry/drop revokes detached
/// authorizations too. Reads and requests must never extend its lifetime.
pub(crate) struct Residency(pub(crate) Arc<AtomicBool>);
impl Default for Residency {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
}
impl Drop for Residency {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
pub(crate) struct ApplySlot {
    pub(crate) request: ApplyRequest,
    pub(crate) expires: Instant,
    pub(crate) decided: bool,
}

/// Non-clonable, non-serializable, in-memory, one-shot Apply permission.
/// No constructor accepts renderer/history bytes. Dropping without use burns
/// the decision; errors must not mint a replacement.
pub struct AuthorizedCandidate {
    roots: Roots,
    project_id: String,
    proposal: Arc<ReviewProposal>,
    resident: Arc<AtomicBool>,
    expires: Instant,
}
impl AuthorizedCandidate {
    pub(crate) fn new(
        roots: Roots,
        project_id: String,
        proposal: Arc<ReviewProposal>,
        resident: Arc<AtomicBool>,
        expires: Instant,
    ) -> Self {
        Self {
            roots,
            project_id,
            proposal,
            resident,
            expires,
        }
    }
    fn check(&self, roots: &Roots, now: Instant) -> Result<()> {
        if !self.resident.load(Ordering::Acquire) || now >= self.expires {
            return Err(AppError::new("not_found"));
        }
        if !Arc::ptr_eq(&self.roots, roots) {
            return Err(AppError::new("outside_workspace"));
        }
        Ok(())
    }
    /// Consumes self BEFORE any filesystem operation, including failure. Must
    /// run on a bounded filesystem worker without cache/Service locks.
    /// Candidate staging stays read-only with respect to the original file.
    pub fn stage(self, roots: &Roots) -> Result<StagedReplacement> {
        self.stage_at(roots, Instant::now(), Instant::now)
    }

    /// Consumes the authorization, stages the backend snapshot, then checks
    /// proposal residency/root/TTL and host activation immediately before publish.
    pub fn apply_guarded(
        self,
        roots: &Roots,
        before_publish: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        self.check(roots, Instant::now())?;
        let workspace = roots
            .get(&self.project_id)
            .ok_or_else(|| AppError::new("outside_workspace"))?;
        let candidate = self.proposal.stage_candidate(workspace)?;
        self.check(roots, Instant::now())?;
        candidate.publish_guarded(|| {
            self.check(roots, Instant::now())?;
            before_publish()
        })
    }
    fn stage_at(
        self,
        roots: &Roots,
        now: Instant,
        after: impl FnOnce() -> Instant,
    ) -> Result<StagedReplacement> {
        self.check(roots, now)?;
        let workspace = roots
            .get(&self.project_id)
            .ok_or_else(|| AppError::new("outside_workspace"))?;
        // stage_candidate re-reads and compares the ENTIRE backend snapshot.
        let candidate = self.proposal.stage_candidate(workspace)?;
        self.check(roots, after())?;
        Ok(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chat::review_store::ReviewStore, workspace::Workspace};
    use std::{collections::HashMap, time::Duration};
    fn fixture() -> (tempfile::TempDir, Roots, ReviewStore, String, Instant) {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("a.txt"), "old\n").unwrap();
        let roots = Arc::new(HashMap::from([(
            "p".into(),
            Workspace::open(temp.path()).unwrap(),
        )]));
        let proposal = ReviewProposal::from_approved_read(
            roots["p"].read("a.txt").unwrap(),
            br#"{"before":"old","after":"new"}"#,
        )
        .unwrap();
        let mut store = ReviewStore::default();
        let now = Instant::now();
        let view = store.insert("s", "t", "p", roots.clone(), proposal, now);
        store
            .decide("s", "t", &view.proposal_id, true, &roots, now)
            .unwrap();
        (temp, roots, store, view.proposal_id, now)
    }
    #[test]
    fn approval_is_separate_scoped_once_only_and_stages_without_commit() {
        let (temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        for field in ["session", "turn", "proposal", "request", "project", "path"] {
            let mut invalid = request.clone();
            match field {
                "session" => invalid.session_id = "wrong".into(),
                "turn" => invalid.turn_id = "wrong".into(),
                "proposal" => invalid.proposal_id = "wrong".into(),
                "request" => invalid.request_id = "wrong".into(),
                "project" => invalid.project_id = "wrong".into(),
                _ => invalid.path = "wrong".into(),
            }
            assert!(store.decide_apply(&invalid, true, &roots, now).is_err());
        }
        let permit = store
            .decide_apply(&request, true, &roots, now)
            .unwrap()
            .unwrap();
        assert!(store.decide_apply(&request, true, &roots, now).is_err());
        assert!(store.request_apply("s", "t", &id, &roots, now).is_err());
        let candidate = permit.stage_at(&roots, now, || now).unwrap();
        assert_eq!(
            std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "old\n"
        );
        candidate.discard().unwrap();
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    }
    #[test]
    fn authorized_apply_publishes_only_after_host_guard_and_burns_permission() {
        let (temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        let permit = store
            .decide_apply(&request, true, &roots, now)
            .unwrap()
            .unwrap();
        permit.apply_guarded(&roots, || Ok(())).unwrap();
        assert_eq!(
            std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "new\n"
        );
        assert!(store.request_apply("s", "t", &id, &roots, now).is_err());
    }
    #[test]
    fn rejected_host_guard_discards_candidate_before_publish() {
        let (temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        let permit = store
            .decide_apply(&request, true, &roots, now)
            .unwrap()
            .unwrap();
        assert_eq!(
            permit
                .apply_guarded(&roots, || Err(AppError::new("outside_workspace")))
                .err()
                .unwrap()
                .code,
            "outside_workspace"
        );
        assert_eq!(
            std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "old\n"
        );
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
        assert!(store.request_apply("s", "t", &id, &roots, now).is_err());
    }
    #[test]
    fn errors_drift_and_root_changes_burn_permission_without_reissue() {
        for drift in [false, true] {
            let (temp, roots, mut store, id, now) = fixture();
            let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
            let permit = store
                .decide_apply(&request, true, &roots, now)
                .unwrap()
                .unwrap();
            let other = Arc::new(HashMap::from([(
                "p".into(),
                Workspace::open(temp.path()).unwrap(),
            )]));
            if drift {
                std::fs::write(temp.path().join("a.txt"), "external").unwrap();
            }
            let code = permit
                .stage_at(if drift { &roots } else { &other }, now, || now)
                .err()
                .unwrap()
                .code;
            assert_eq!(
                code,
                if drift {
                    "file_changed"
                } else {
                    "outside_workspace"
                }
            );
            assert!(store.request_apply("s", "t", &id, &roots, now).is_err());
            assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
        }
    }
    #[test]
    fn expiry_or_store_drop_revokes_detached_permission() {
        for revoke in [false, true] {
            let (temp, roots, mut store, id, now) = fixture();
            let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
            let permit = store
                .decide_apply(&request, true, &roots, now)
                .unwrap()
                .unwrap();
            if revoke {
                drop(store);
            }
            let when = if revoke {
                now
            } else {
                now + Duration::from_secs(60)
            };
            assert_eq!(
                permit.stage_at(&roots, when, || when).err().unwrap().code,
                "not_found"
            );
            assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
        }
    }
    #[test]
    fn expiry_during_staging_discards_candidate_without_replacing_original() {
        let (temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        let permit = store
            .decide_apply(&request, true, &roots, now)
            .unwrap()
            .unwrap();
        assert_eq!(
            permit
                .stage_at(&roots, now, || now + Duration::from_secs(60))
                .err()
                .unwrap()
                .code,
            "not_found"
        );
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
        assert_eq!(
            std::fs::read_to_string(temp.path().join("a.txt")).unwrap(),
            "old\n"
        );
    }
    #[test]
    fn repeated_request_does_not_renew_ttl_and_expired_decision_cannot_reissue() {
        let (_temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        let repeated = store
            .request_apply("s", "t", &id, &roots, now + Duration::from_secs(59))
            .unwrap();
        assert_eq!(request.request_id, repeated.request_id);
        let expired = now + Duration::from_secs(60);
        assert!(store.decide_apply(&request, true, &roots, expired).is_err());
        assert!(store.request_apply("s", "t", &id, &roots, expired).is_err());
    }
    #[test]
    fn denial_after_root_switch_is_final_without_a_permission() {
        let (_temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        let changed = Arc::new(HashMap::new());
        assert!(store.decide_apply(&request, true, &changed, now).is_err());
        assert!(store
            .decide_apply(&request, false, &changed, now)
            .unwrap()
            .is_none());
        assert!(store.decide_apply(&request, true, &roots, now).is_err());
        assert!(store.request_apply("s", "t", &id, &roots, now).is_err());
    }
    #[test]
    fn proposal_eviction_revokes_already_approved_permission() {
        let (temp, roots, mut store, id, now) = fixture();
        let request = store.request_apply("s", "t", &id, &roots, now).unwrap();
        let permit = store
            .decide_apply(&request, true, &roots, now)
            .unwrap()
            .unwrap();
        for i in 0..4 {
            let proposal = ReviewProposal::from_approved_read(
                roots["p"].read("a.txt").unwrap(),
                br#"{"before":"old","after":"other"}"#,
            )
            .unwrap();
            store.insert("s", &format!("other{i}"), "p", roots.clone(), proposal, now);
        }
        assert!(permit.stage_at(&roots, now, || now).is_err());
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    }
    #[test]
    fn proposal_expiry_caps_permission_lifetime() {
        let (temp, roots, mut store, id, now) = fixture();
        let late = now + Duration::from_secs(290);
        let request = store.request_apply("s", "t", &id, &roots, late).unwrap();
        let permit = store
            .decide_apply(&request, true, &roots, late)
            .unwrap()
            .unwrap();
        let expired = now + Duration::from_secs(300);
        assert!(permit.stage_at(&roots, expired, || expired).is_err());
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
    }
}
