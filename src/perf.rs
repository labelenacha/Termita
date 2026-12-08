//! DIAGNÓSTICO TEMPORAL del cuelgue (se borra al terminar).
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Stats {
    since: Instant,
    msgs: BTreeMap<String, u32>,
    update: Duration,
    view: Duration,
    views: u32,
    draw: Duration,
    draws: u32,
    max_draw: Duration,
    max_update: Duration,
}

static STATS: Mutex<Option<Stats>> = Mutex::new(None);

fn with(f: impl FnOnce(&mut Stats)) {
    let Ok(mut guard) = STATS.lock() else { return };
    let s = guard.get_or_insert_with(|| Stats {
        since: Instant::now(),
        msgs: BTreeMap::new(),
        update: Duration::ZERO,
        view: Duration::ZERO,
        views: 0,
        draw: Duration::ZERO,
        draws: 0,
        max_draw: Duration::ZERO,
        max_update: Duration::ZERO,
    });
    f(s);
    if s.since.elapsed() >= Duration::from_secs(1) {
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|st| {
                st.lines()
                    .find(|l| l.starts_with("VmRSS"))
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let ticks = std::fs::read_to_string("/proc/thread-self/stat")
            .ok()
            .and_then(|st| {
                let rest = st.rsplit_once(") ")?.1.to_owned();
                let f: Vec<&str> = rest.split(' ').collect();
                Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
            })
            .unwrap_or(0);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let prev = LAST.swap(ticks, std::sync::atomic::Ordering::Relaxed);
        tracing::info!(
            target: "termita::perf",
            "main_cpu={}% msgs={:?} update={:?} (max {:?}) view={:?}x{} draw={:?}x{} (max {:?}) {}",
            ticks.saturating_sub(prev), s.msgs, s.update, s.max_update, s.view, s.views, s.draw, s.draws, s.max_draw, rss
        );
        *s = Stats {
            since: Instant::now(),
            msgs: BTreeMap::new(),
            update: Duration::ZERO,
            view: Duration::ZERO,
            views: 0,
            draw: Duration::ZERO,
            draws: 0,
            max_draw: Duration::ZERO,
            max_update: Duration::ZERO,
        };
    }
}

pub fn message(kind: String, took: Duration) {
    with(|s| {
        *s.msgs.entry(kind).or_default() += 1;
        s.update += took;
        s.max_update = s.max_update.max(took);
    });
}

pub fn view(took: Duration) {
    with(|s| {
        s.view += took;
        s.views += 1;
    });
}

pub fn draw(took: Duration) {
    with(|s| {
        s.draw += took;
        s.draws += 1;
        s.max_draw = s.max_draw.max(took);
    });
}
