//! Work the server does on its own every minute (karar 0039): scheduled messages,
//! reminders, finished polls, account deletions after their waiting period, old audit
//! log entries.
//!
//! Smoothness rules (karar 0050 §I, docs/PERFORMANS.md): the minute job runs on a blocking
//! thread, never two at a time; work that can take long (backups, script timers, feeds,
//! the directory) runs on its own, guarded so a slow run is skipped instead of piling
//! up; every step that goes over its time budget is written to the log.

use crate::App;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Long work that takes the database lock again and again holds it for about this long at
/// a time, then lets go for [`LOCK_PAUSE`] so that waiting requests get their turn.
pub const LOCK_SLICE: Duration = Duration::from_millis(5);
pub const LOCK_PAUSE: Duration = Duration::from_micros(200);

/// A step of the minute job that takes longer than this is logged (a warning).
const STEP_BUDGET: Duration = Duration::from_millis(500);

/// Retention positions: when they were last forgotten, and per conversation (`None`:
/// private conversations) the `(ts, id)` up to which every row still there is one that is
/// kept.
pub(crate) type RetentionCursors = (Option<Instant>, HashMap<Option<i64>, (i64, i64)>);

/// Per-server state of the periodic jobs.
#[derive(Default)]
pub struct JobState {
    minute: Flag,
    pub(crate) due: Flag,
    pub(crate) backup: Flag,
    pub(crate) scripts: Flag,
    pub(crate) directory: Flag,
    /// Retention (api_privacy), see [`RetentionCursors`].
    pub(crate) retention: Mutex<RetentionCursors>,
}

/// "This job is running." Cloned into the job; see [`Flag::start`].
#[derive(Clone, Default)]
pub struct Flag(Arc<AtomicBool>);

/// Held while a job runs; dropping it (also on a panic) marks the job finished.
pub struct Running(Arc<AtomicBool>);

impl Flag {
    /// `None` when the job is still running from before: skip this round.
    pub fn start(&self) -> Option<Running> {
        if self.0.swap(true, Ordering::AcqRel) {
            None
        } else {
            Some(Running(self.0.clone()))
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Runs `f` and logs it when it went over `budget`.
pub fn timed<T>(name: &str, budget: Duration, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    let took = t.elapsed();
    if took > budget {
        tracing::warn!("{name} {} ms sürdü (sınır {} ms)", took.as_millis(), budget.as_millis());
    }
    r
}

/// Runs `f` on a blocking thread unless the previous run behind `flag` is still going.
pub fn spawn_guarded(app: &Arc<App>, flag: &Flag, name: &'static str, f: impl FnOnce(&Arc<App>) + Send + 'static) {
    let Some(running) = flag.start() else {
        tracing::debug!("{name}: önceki çalışma sürüyor, bu tur atlandı");
        return;
    };
    let a = app.clone();
    match tokio::runtime::Handle::try_current() {
        Ok(rt) => {
            rt.spawn_blocking(move || {
                let _running = running;
                f(&a);
            });
        }
        // No runtime (a test calling the job directly): run here.
        Err(_) => {
            let _running = running;
            f(&a);
        }
    }
}

pub fn tick(app: &Arc<App>, minute: u64) {
    let Some(_running) = app.jobs.minute.start() else {
        tracing::warn!("dakika işi hâlâ sürüyor; bu dakika atlandı");
        return;
    };
    let step = |name: &str, f: &dyn Fn()| timed(name, STEP_BUDGET, f);
    step("bildirim cihazları", &|| crate::api::push::forget_gone(&app.db.lock().unwrap()));
    step("push ağ geçidi", &|| crate::api::push::check_gateway(app));
    let days = app.settings().audit_days;
    if minute.is_multiple_of(60) {
        step("saatlik temizlik", &|| {
            let c = app.db.lock().unwrap();
            if let Err(e) = crate::audit::prune(&c, days) {
                tracing::warn!("denetim kaydı temizlenemedi: {e}");
            }
            crate::api::push::prune(&c);
            crate::api::bridges::prune(&c);
        });
        // Avatar files no account uses, IRC pictures past their days (4.1).
        step("eski resimler", &|| crate::http::sweep_pictures(app));
        // Data exports are kept for a day (file system work, without the database).
        step("dışa aktarma dosyaları", &|| {
            if let Ok(dir) = std::fs::read_dir(app.data_dir().join("exports")) {
                for e in dir.flatten() {
                    let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 86_400);
                    if old && e.path().extension().is_some_and(|x| x == "zip") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        });
    }
    if minute.is_multiple_of(10) {
        // A backup of a big database takes a while: on its own thread.
        spawn_guarded(app, &app.jobs.backup, "otomatik yedek", crate::admin::auto_backup);
    }
    step("zamanı gelen işler", &|| crate::api::run_due(app));
    step("topluluk", &|| crate::community::tick(app, minute));
    step("hazır botlar", &|| crate::api::store::tick(app, minute));
    step("ses oturumları", &|| crate::voice::flush_sessions(app));
}
