//! Event-driven PC/SC hardware presence watchdog (`SCardGetStatusChange`) so physical removal
//! or rapid same-model swap of the PIV security key locks the UI and zeroizes sensitive RAM
//! within `< 300ms` (`docs/22` §4.4).

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
mod watcher_impl {
    use std::ffi::CString;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;

    use super::super::transport::{
        PcscContext, SCARD_STATE_CHANGED, SCARD_STATE_EMPTY, SCARD_STATE_PRESENT,
        SCARD_STATE_UNAWARE, ScardDword, ScardReaderStateA,
    };

    pub struct PivPresenceWatcher {
        ctx: PcscContext,
        stop_flag: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
    }

    fn is_card_absent_or_mismatched(state: &ScardReaderStateA, expected_atr_norm: &str) -> (bool, bool) {
        let ev: ScardDword = state.dw_event_state;
        let empty = (ev & SCARD_STATE_EMPTY) != 0 || (ev & SCARD_STATE_PRESENT) == 0;
        let atr_mismatch = if !empty && !expected_atr_norm.is_empty() && state.cb_atr > 0 {
            let n = (state.cb_atr as usize).min(state.rgb_atr.len());
            let cur_atr = kuku_proto::hex_encode(&state.rgb_atr[..n]);
            cur_atr != expected_atr_norm
        } else {
            false
        };
        (empty, atr_mismatch)
    }

    impl PivPresenceWatcher {
        /// Spawns a background thread watching `reader_name` + optional `expected_atr_hex`.
        /// Fires `on_removed` once if the reader becomes empty, disappears, changes ATR, or
        /// increments its PC/SC card-event counter (`ev >> 16`, catching rapid same-model swaps).
        pub fn spawn<F>(
            reader_name: String,
            expected_atr_hex: String,
            on_removed: F,
        ) -> Result<Self, String>
        where
            F: FnOnce(String) + Send + 'static,
        {
            let c_reader = CString::new(reader_name.clone())
                .map_err(|_| "invalid reader name for watcher".to_owned())?;
            let ctx = PcscContext::establish()?;
            let ctx_bg = ctx.clone();
            let stop_flag = Arc::new(AtomicBool::new(false));
            let stop_bg = Arc::clone(&stop_flag);
            let expected_atr_norm = expected_atr_hex.trim().to_ascii_lowercase();

            let join = std::thread::Builder::new()
                .name("kuku-piv-watch".into())
                .spawn(move || {
                    let mut state = ScardReaderStateA {
                        sz_reader: c_reader.as_ptr(),
                        dw_current_state: SCARD_STATE_UNAWARE,
                        ..Default::default()
                    };
                    let mut cb = Some(on_removed);

                    // Initial probe with SCARD_STATE_UNAWARE: immediately detect pre-removed or swapped key
                    let mut prev_ev_count: ScardDword = 0;
                    match ctx_bg.get_status_change(0, std::slice::from_mut(&mut state)) {
                        Ok(true) => {
                            let (empty, atr_mismatch) =
                                is_card_absent_or_mismatched(&state, &expected_atr_norm);
                            if empty || atr_mismatch {
                                if let Some(f) = cb.take() {
                                    let reason = if empty {
                                        format!("安全密钥已从读卡器拔出 ({reader_name})")
                                    } else {
                                        format!("检测到读卡器内智能卡变更 ({reader_name})")
                                    };
                                    f(reason);
                                }
                                return;
                            }
                            prev_ev_count = state.dw_event_state >> 16;
                            state.dw_current_state = state.dw_event_state & !SCARD_STATE_CHANGED;
                        }
                        Ok(false) => {
                            state.dw_current_state = SCARD_STATE_PRESENT;
                        }
                        Err(_) => {
                            if !stop_bg.load(Ordering::Acquire)
                                && let Some(f) = cb.take()
                            {
                                f(format!("PC/SC 智能卡连接中断 ({reader_name})"));
                            }
                            return;
                        }
                    }

                    while !stop_bg.load(Ordering::Acquire) {
                        match ctx_bg.get_status_change(250, std::slice::from_mut(&mut state)) {
                            Ok(true) => {
                                let ev: ScardDword = state.dw_event_state;
                                let cur_ev_count: ScardDword = ev >> 16;
                                let event_counter_bumped = cur_ev_count != prev_ev_count;
                                let (empty, atr_mismatch) =
                                    is_card_absent_or_mismatched(&state, &expected_atr_norm);
                                if empty || atr_mismatch || event_counter_bumped {
                                    if let Some(f) = cb.take() {
                                        let reason = if empty {
                                            format!("安全密钥已从读卡器拔出 ({reader_name})")
                                        } else {
                                            format!("检测到读卡器内智能卡插拔或变更 ({reader_name})")
                                        };
                                        f(reason);
                                    }
                                    break;
                                }
                                prev_ev_count = cur_ev_count;
                                state.dw_current_state = ev & !SCARD_STATE_CHANGED;
                            }
                            Ok(false) => {
                                // Timeout tick; loop checks `stop_bg`
                            }
                            Err(_) => {
                                if !stop_bg.load(Ordering::Acquire)
                                    && let Some(f) = cb.take()
                                {
                                    f(format!("PC/SC 智能卡连接中断 ({reader_name})"));
                                }
                                break;
                            }
                        }
                    }
                })
                .map_err(|e| format!("failed to spawn PIV watcher thread: {e}"))?;

            Ok(Self {
                ctx,
                stop_flag,
                join: Some(join),
            })
        }

        pub fn stop(&mut self) {
            self.stop_flag.store(true, Ordering::Release);
            self.ctx.cancel();
            if let Some(j) = self.join.take()
                && j.thread().id() != std::thread::current().id()
            {
                let _ = j.join();
            }
        }
    }

    impl Drop for PivPresenceWatcher {
        fn drop(&mut self) {
            self.stop();
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
pub use watcher_impl::PivPresenceWatcher;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
pub struct PivPresenceWatcher;

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
impl PivPresenceWatcher {
    pub fn spawn<F>(
        _reader_name: String,
        _expected_atr_hex: String,
        _on_removed: F,
    ) -> Result<Self, String>
    where
        F: FnOnce(String) + Send + 'static,
    {
        Err("PC/SC 硬件安全密钥监控仅支持 Windows / macOS / Linux 桌面平台".into())
    }

    pub fn stop(&mut self) {}
}
