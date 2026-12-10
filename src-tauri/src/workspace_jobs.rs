//! Admission for blocking filesystem work. A timed-out or detached caller must
//! not release capacity while its worker is still alive.
use crate::error::{AppError, Result};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

const LIMIT: usize = 4;
#[derive(Clone, Default)]
pub struct WorkspaceJobs {
    active: Arc<AtomicUsize>,
}
pub struct WorkspacePermit(Arc<AtomicUsize>);
impl WorkspaceJobs {
    pub fn acquire(&self) -> Result<WorkspacePermit> {
        self.active
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < LIMIT).then_some(count + 1)
            })
            .map_err(|_| AppError::new("busy"))?;
        Ok(WorkspacePermit(self.active.clone()))
    }
}
impl Drop for WorkspacePermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds_admission_and_releases_only_when_worker_drops_permit() {
        let jobs = WorkspaceJobs::default();
        let clone = jobs.clone();
        let mut permits: Vec<_> = (0..LIMIT).map(|_| jobs.acquire().unwrap()).collect();
        assert!(clone.acquire().is_err());
        let held = permits.pop().unwrap();
        let (release, wait) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _permit = held;
            wait.recv().unwrap();
        });
        assert!(jobs.acquire().is_err());
        release.send(()).unwrap();
        worker.join().unwrap();
        assert!(jobs.acquire().is_ok());
        drop(permits);
        assert_eq!(jobs.active.load(Ordering::Acquire), 0);
    }
    #[test]
    fn panic_releases_capacity() {
        let jobs = WorkspaceJobs::default();
        let worker_jobs = jobs.clone();
        assert!(std::thread::spawn(move || {
            let _permit = worker_jobs.acquire().unwrap();
            panic!("synthetic worker fault");
        })
        .join()
        .is_err());
        assert_eq!(jobs.active.load(Ordering::Acquire), 0);
    }
}
