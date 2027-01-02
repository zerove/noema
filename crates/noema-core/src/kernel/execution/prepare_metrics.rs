//! prepare 缓存可观测性计数（从 execution.rs 拆分）。

static PREPARE_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PREPARE_REPEAT_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PREPARE_SEEN: std::sync::OnceLock<parking_lot::Mutex<std::collections::VecDeque<String>>> =
    std::sync::OnceLock::new();
static PREPARE_MODE_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PREPARE_MODE_REPEAT_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static PREPARE_MODE_SEEN: std::sync::OnceLock<
    parking_lot::Mutex<std::collections::VecDeque<String>>,
> = std::sync::OnceLock::new();
pub(super) static PREPARE_STRICT_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static PREPARE_STRICT_REPEAT_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub(super) static PREPARE_STRICT_SEEN: std::sync::OnceLock<
    parking_lot::Mutex<std::collections::VecDeque<String>>,
> = std::sync::OnceLock::new();
const PREPARE_SEEN_CAP: usize = 256;

pub(super) fn record_prepare_seen(
    seen_key: &str,
    calls: &std::sync::atomic::AtomicU64,
    repeat_calls: &std::sync::atomic::AtomicU64,
    seen: &std::sync::OnceLock<parking_lot::Mutex<std::collections::VecDeque<String>>>,
) -> (u64, bool, u64) {
    let total = calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let repeated = {
        let guard = seen.get_or_init(|| {
            parking_lot::Mutex::new(std::collections::VecDeque::with_capacity(PREPARE_SEEN_CAP))
        });
        let mut q = guard.lock();
        let is_repeat = q.iter().any(|k| k == seen_key);
        if !is_repeat {
            if q.len() == PREPARE_SEEN_CAP {
                q.pop_front();
            }
            q.push_back(seen_key.to_owned());
        }
        is_repeat
    };
    let repeats = if repeated {
        repeat_calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    } else {
        repeat_calls.load(std::sync::atomic::Ordering::Relaxed)
    };
    (total, repeated, repeats)
}

pub(super) fn record_prepare_call(seen_key: &str) -> (u64, bool, u64) {
    record_prepare_seen(
        seen_key,
        &PREPARE_CALLS,
        &PREPARE_REPEAT_CALLS,
        &PREPARE_SEEN,
    )
}

pub(super) fn record_prepare_mode_call(seen_key: &str) -> (u64, bool, u64) {
    record_prepare_seen(
        seen_key,
        &PREPARE_MODE_CALLS,
        &PREPARE_MODE_REPEAT_CALLS,
        &PREPARE_MODE_SEEN,
    )
}

#[cfg(test)]
mod prepare_cache_observe_tests {
    use super::record_prepare_seen;

    #[test]
    fn observe_only_counter_marks_repeats_with_bounded_window() {
        static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static REPEATS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static SEEN: std::sync::OnceLock<parking_lot::Mutex<std::collections::VecDeque<String>>> =
            std::sync::OnceLock::new();

        let (t1, r1, rr1) = record_prepare_seen("k1", &CALLS, &REPEATS, &SEEN);
        let (t2, r2, rr2) = record_prepare_seen("k1", &CALLS, &REPEATS, &SEEN);
        let (t3, r3, rr3) = record_prepare_seen("k2", &CALLS, &REPEATS, &SEEN);

        assert_eq!((t1, r1, rr1), (1, false, 0));
        assert_eq!((t2, r2, rr2), (2, true, 1));
        assert_eq!((t3, r3, rr3), (3, false, 1));
    }
}
