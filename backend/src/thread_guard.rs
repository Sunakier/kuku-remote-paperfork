//! Guarded thread factory & ordered shutdown coordinator (`docs/23-OTA-ROLLBACK-AND-CRASH-RESILIENCE-ARCHITECTURE.md`).
//!
//! Prevents non-critical background thread panics from tearing down the main process, provides
//! bounded exponential-backoff restarts for recoverable worker threads, and guarantees deterministic
//! teardown ordering (capture/audio/hooks -> network/KRP -> COM/VideoToolbox -> clean exit mark)
//! during app shutdown or `Core Silent OTA` / rollback relaunches.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadFaultPolicy {
    /// Non-core background worker: contain panic, record diagnostic event, and degrade gracefully.
    DegradeAndContinue,
    /// Recoverable subsystem worker: contain panic and restart up to `max_retries` times with
    /// exponential backoff (`base_delay_ms * 2^(attempt - 1)`, capped at `30_000 ms`).
    RestartWithBackoff {
        max_retries: u32,
        base_delay_ms: u64,
    },
}

fn format_panic_payload(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_owned()
    }
}

/// Spawns a named OS thread running `f` once under [`catch_unwind`], containing panics according
/// to `DegradeAndContinue` semantics so a background helper cannot abort the whole process.
pub fn spawn_guarded_once<F>(name: &str, f: F) -> std::io::Result<JoinHandle<()>>
where
    F: FnOnce() + Send + 'static,
{
    let tname = name.to_owned();
    std::thread::Builder::new().name(tname.clone()).spawn(move || {
        if let Err(payload) = catch_unwind(AssertUnwindSafe(f)) {
            let msg = format_panic_payload(&*payload);
            kuku_proto::record_diag(
                kuku_proto::DiagLevel::Error,
                "thread.panic_contained",
                &format!("guarded thread '{tname}' panicked (degraded cleanly): {msg}"),
            );
        }
    })
}

/// Spawns a named OS thread protected by [`ThreadFaultPolicy`].
pub fn spawn_guarded<F>(
    name: &str,
    policy: ThreadFaultPolicy,
    f: F,
) -> std::io::Result<JoinHandle<()>>
where
    F: Fn() + Send + Sync + 'static,
{
    let tname = name.to_owned();
    std::thread::Builder::new().name(tname.clone()).spawn(move || {
        match policy {
            ThreadFaultPolicy::DegradeAndContinue => {
                if let Err(payload) = catch_unwind(AssertUnwindSafe(&f)) {
                    let msg = format_panic_payload(&*payload);
                    kuku_proto::record_diag(
                        kuku_proto::DiagLevel::Error,
                        "thread.panic_contained",
                        &format!("guarded thread '{tname}' panicked (degraded cleanly): {msg}"),
                    );
                }
            }
            ThreadFaultPolicy::RestartWithBackoff {
                max_retries,
                base_delay_ms,
            } => {
                let mut restarts_used = 0u32;
                loop {
                    match catch_unwind(AssertUnwindSafe(&f)) {
                        Ok(()) => break,
                        Err(payload) => {
                            let msg = format_panic_payload(&*payload);
                            if restarts_used >= max_retries {
                                kuku_proto::record_diag(
                                    kuku_proto::DiagLevel::Error,
                                    "thread.panic_exhausted",
                                    &format!(
                                        "guarded thread '{tname}' exhausted {max_retries} restart(s); degrading: {msg}"
                                    ),
                                );
                                break;
                            }
                            restarts_used = restarts_used.saturating_add(1);
                            let shift = restarts_used.saturating_sub(1).min(16);
                            let delay_ms = base_delay_ms
                                .saturating_mul(1u64.checked_shl(shift).unwrap_or(u64::MAX))
                                .min(30_000);
                            kuku_proto::record_diag(
                                kuku_proto::DiagLevel::Warn,
                                "thread.panic_restart",
                                &format!(
                                    "guarded thread '{tname}' panicked (retry {restarts_used}/{max_retries} in {delay_ms}ms): {msg}"
                                ),
                            );
                            if delay_ms > 0 {
                                std::thread::sleep(Duration::from_millis(delay_ms));
                            }
                        }
                    }
                }
            }
        }
    })
}

/// Ordered shutdown stage priorities (lower runs first).
pub const STAGE_CAPTURE_AUDIO_HOOKS: u16 = 0;
pub const STAGE_NETWORK_AND_SIGNAL: u16 = 10;
pub const STAGE_NATIVE_MEDIA_TEARDOWN: u16 = 20;
pub const STAGE_CLEAN_EXIT_AND_FLUSH: u16 = 30;

type ShutdownHookFn = Box<dyn FnMut() + Send + 'static>;

struct RegisteredShutdownHook {
    name: String,
    priority: u16,
    seq: u64,
    callback: ShutdownHookFn,
}

/// Process-wide ordered shutdown coordinator preventing teardown race crashes (`0xC0000005` /
/// VideoToolbox UAF / VBlank-WASAPI destruction races) during exit and `Core Silent OTA` swaps.
pub struct OrderedShutdownCoordinator {
    in_progress: AtomicBool,
    hooks: Mutex<Vec<RegisteredShutdownHook>>,
    next_seq: Mutex<u64>,
}

impl OrderedShutdownCoordinator {
    pub const fn new() -> Self {
        Self {
            in_progress: AtomicBool::new(false),
            hooks: Mutex::new(Vec::new()),
            next_seq: Mutex::new(0),
        }
    }

    pub fn is_shutting_down(&self) -> bool {
        self.in_progress.load(Ordering::SeqCst)
    }

    pub fn register_hook<F>(&self, name: &str, priority: u16, callback: F)
    where
        F: FnMut() + Send + 'static,
    {
        let seq = if let Ok(mut g) = self.next_seq.lock() {
            let cur = *g;
            *g = g.saturating_add(1);
            cur
        } else {
            0
        };
        if let Ok(mut g) = self.hooks.lock() {
            g.push(RegisteredShutdownHook {
                name: name.to_owned(),
                priority,
                seq,
                callback: Box::new(callback),
            });
        }
    }

    /// Executes all registered hooks in ascending `(priority, seq)` order, wrapping each hook in
    /// `catch_unwind` and logging any hook that exceeds `timeout_per_stage_ms`.
    pub fn execute_ordered_shutdown(&self, timeout_per_stage_ms: u64) -> Vec<String> {
        self.in_progress.store(true, Ordering::SeqCst);
        let mut drained = if let Ok(mut g) = self.hooks.lock() {
            std::mem::take(&mut *g)
        } else {
            Vec::new()
        };
        drained.sort_by_key(|h| (h.priority, h.seq));

        let mut executed = Vec::with_capacity(drained.len());
        for mut hook in drained {
            let started = Instant::now();
            let hook_name = hook.name.clone();
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| (hook.callback)())) {
                let msg = format_panic_payload(&*payload);
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "shutdown.hook_panic",
                    &format!("shutdown hook '{hook_name}' panicked cleanly: {msg}"),
                );
            } else if timeout_per_stage_ms > 0
                && started.elapsed() > Duration::from_millis(timeout_per_stage_ms)
            {
                kuku_proto::record_diag(
                    kuku_proto::DiagLevel::Warn,
                    "shutdown.hook_slow",
                    &format!(
                        "shutdown hook '{hook_name}' took {}ms (> {timeout_per_stage_ms}ms)",
                        started.elapsed().as_millis()
                    ),
                );
            }
            executed.push(hook_name);
        }
        executed
    }
}

impl Default for OrderedShutdownCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

static GLOBAL_SHUTDOWN_COORDINATOR: OnceLock<OrderedShutdownCoordinator> = OnceLock::new();

pub fn global_shutdown_coordinator() -> &'static OrderedShutdownCoordinator {
    GLOBAL_SHUTDOWN_COORDINATOR.get_or_init(OrderedShutdownCoordinator::new)
}

pub fn register_shutdown_hook<F>(name: &str, priority: u16, callback: F)
where
    F: FnMut() + Send + 'static,
{
    global_shutdown_coordinator().register_hook(name, priority, callback);
}

pub fn execute_global_ordered_shutdown(timeout_per_stage_ms: u64) -> Vec<String> {
    global_shutdown_coordinator().execute_ordered_shutdown(timeout_per_stage_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn degrade_and_continue_contains_panic_without_propagating() {
        let ran = Arc::new(AtomicBool::new(false));
        let ran_c = Arc::clone(&ran);
        let jh = spawn_guarded_once("test-degrade-panic", move || {
            ran_c.store(true, Ordering::SeqCst);
            panic!("simulated background panic");
        })
        .expect("spawn_guarded_once must succeed");

        jh.join()
            .expect("guarded thread join must return Ok even after panic");
        assert!(ran.load(Ordering::SeqCst));
    }

    #[test]
    fn restart_with_backoff_retries_exact_count_before_degrading() {
        let attempts = Arc::new(AtomicU32::new(0));
        let att_c = Arc::clone(&attempts);
        let jh = spawn_guarded(
            "test-retry-panic",
            ThreadFaultPolicy::RestartWithBackoff {
                max_retries: 2,
                base_delay_ms: 5,
            },
            move || {
                att_c.fetch_add(1, Ordering::SeqCst);
                panic!("simulated worker failure");
            },
        )
        .expect("spawn_guarded must succeed");

        jh.join()
            .expect("restart_with_backoff join must return Ok after exhausting retries");
        // 1 initial run + 2 retries = 3 total attempts
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn ordered_shutdown_runs_in_priority_order_and_survives_panics() {
        let coord = OrderedShutdownCoordinator::new();
        let order = Arc::new(Mutex::new(Vec::<String>::new()));

        let o3 = Arc::clone(&order);
        coord.register_hook("clean_exit", STAGE_CLEAN_EXIT_AND_FLUSH, move || {
            o3.lock().unwrap().push("clean_exit".into());
        });

        let o1 = Arc::clone(&order);
        coord.register_hook("capture_stop", STAGE_CAPTURE_AUDIO_HOOKS, move || {
            o1.lock().unwrap().push("capture_stop".into());
            panic!("capture cleanup simulated panic");
        });

        let o2 = Arc::clone(&order);
        coord.register_hook("network_stop", STAGE_NETWORK_AND_SIGNAL, move || {
            o2.lock().unwrap().push("network_stop".into());
        });

        let ran = coord.execute_ordered_shutdown(500);
        assert!(coord.is_shutting_down());
        assert_eq!(ran, vec!["capture_stop", "network_stop", "clean_exit"]);
        assert_eq!(
            *order.lock().unwrap(),
            vec!["capture_stop", "network_stop", "clean_exit"]
        );
    }
}
