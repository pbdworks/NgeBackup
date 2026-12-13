use crate::backup::{run_backup, BackupJob, BackupProgress, BackupReport};
use crate::card::CardStatus;
use crate::index::IndexDb;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use uuid::Uuid;

pub trait QueueEventHandler: Send + Sync + 'static {
    fn on_card_status(&self, card_id: Uuid, status: CardStatus);
    fn on_progress(&self, progress: BackupProgress);
    fn on_finished(&self, report: BackupReport);
    fn on_error(&self, job_id: Uuid, card_id: Uuid, error: String);
}

struct QueueState {
    pending: VecDeque<BackupJob>,
    active_cancel: Option<Arc<AtomicBool>>,
    active_job_id: Option<Uuid>,
    reports: HashMap<Uuid, BackupReport>,
    shutdown: bool,
}

pub struct BackupQueue {
    inner: Arc<(Mutex<QueueState>, Condvar)>,
}

impl BackupQueue {
    pub fn new(index: Arc<IndexDb>, handler: Arc<dyn QueueEventHandler>) -> Self {
        let inner = Arc::new((
            Mutex::new(QueueState {
                pending: VecDeque::new(),
                active_cancel: None,
                active_job_id: None,
                reports: HashMap::new(),
                shutdown: false,
            }),
            Condvar::new(),
        ));

        let worker_inner = Arc::clone(&inner);
        thread::spawn(move || {
            let (lock, cvar) = &*worker_inner;
            loop {
                let job = {
                    let mut state = lock.lock().expect("queue mutex poisoned");
                    while state.pending.is_empty() && !state.shutdown {
                        state = cvar.wait(state).expect("queue condvar poisoned");
                    }
                    if state.shutdown {
                        return;
                    }
                    let job = state.pending.pop_front().expect("checked non-empty");
                    let cancel = Arc::new(AtomicBool::new(false));
                    state.active_cancel = Some(Arc::clone(&cancel));
                    state.active_job_id = Some(job.id);
                    (job, cancel)
                };

                let (job, cancel) = job;
                handler.on_card_status(job.card_id, CardStatus::Running);

                let h_progress = Arc::clone(&handler);
                let result = run_backup(
                    &job,
                    &index,
                    move |p| h_progress.on_progress(p),
                    Arc::clone(&cancel),
                );

                {
                    let mut state = lock.lock().expect("queue mutex poisoned");
                    state.active_cancel = None;
                    state.active_job_id = None;
                    if let Ok(ref rep) = result {
                        state.reports.insert(rep.job_id, rep.clone());
                    }
                }

                match result {
                    Ok(report) => {
                        let status = if report.all_verified {
                            CardStatus::Done
                        } else {
                            CardStatus::Failed
                        };
                        handler.on_card_status(job.card_id, status);
                        handler.on_finished(report);
                    }
                    Err(e) => {
                        handler.on_card_status(job.card_id, CardStatus::Failed);
                        handler.on_error(job.id, job.card_id, e.to_string());
                    }
                }
            }
        });

        Self { inner }
    }

    pub fn enqueue(&self, job: BackupJob, handler: &dyn QueueEventHandler) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().expect("queue mutex poisoned");
        handler.on_card_status(job.card_id, CardStatus::Queued);
        state.pending.push_back(job);
        cvar.notify_one();
    }

    pub fn cancel_current(&self) -> bool {
        let (lock, _) = &*self.inner;
        let state = lock.lock().expect("queue mutex poisoned");
        if let Some(ref flag) = state.active_cancel {
            flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    pub fn get_report(&self, job_id: Uuid) -> Option<BackupReport> {
        let (lock, _) = &*self.inner;
        let state = lock.lock().expect("queue mutex poisoned");
        state.reports.get(&job_id).cloned()
    }
}

impl Drop for BackupQueue {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.inner;
        let mut state = lock.lock().expect("queue mutex poisoned");
        state.shutdown = true;
        cvar.notify_all();
    }
}
