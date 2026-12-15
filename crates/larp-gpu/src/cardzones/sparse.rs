//! Sparse, fence-completed queue intervals. No query on the copy queue.
//! Titles start arming one present before the sample. Submission IDs, not
//! the recording thread's frame counter, select the lists to account for.
use super::{Cow, D3D12_QUERY_TYPE_TIMESTAMP, HostList, ID3D12GraphicsCommandList, Layer, Mark, OnList,
    OnceLock, Ordering, AtomicU64, START, DRAWS, SPARE, LAYERS, Interface, Sending};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::mpsc::{sync_channel, SyncSender};

static ARM: AtomicU64 = AtomicU64::new(0);
static COLLECT: AtomicU64 = AtomicU64::new(0);
static ERRORS: AtomicU64 = AtomicU64::new(0);
static BASE: AtomicU64 = AtomicU64::new(0);
static LIVE: AtomicU64 = AtomicU64::new(0);
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static CLOSES: AtomicU64 = AtomicU64::new(0);
static QUERIES: AtomicU64 = AtomicU64::new(0);

pub(super) fn note_close(queries: u32) {
    CLOSES.fetch_add(1, Ordering::Relaxed);
    QUERIES.fetch_add(u64::from(queries), Ordering::Relaxed);
}

static TX: OnceLock<Option<SyncSender<Event>>> = OnceLock::new();
const LIMIT: usize = 4095;
const MAX_HEAPS: u64 = 768;
const MAX_SPANS: usize = 32768;

fn selected(frame: u64) -> bool {
    // Stratified sampling. Never the first/last four in the 64-frame block.
    let x = (frame >> 6).wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    frame % 64 == 4 + ((x ^ (x >> 29)) % 56)
}

pub(super) fn enabled() -> bool {
    TX.get_or_init(|| {
        if std::env::var("RASSOL_GPU_SPARSE").as_deref() != Ok("1")
            || !std::env::var_os("RASSOL_BENCH_DIR").is_some_and(|s| !s.is_empty())
        {
            return None;
        }
        if super::on() || !crate::host::late() || cfg!(feature = "replay")
            || std::env::var_os("LARP_SHADER_NAMES").is_some()
            || std::env::var("RASSOL_GPU_FOCUS").as_deref() == Ok("1")
        {
            tracing::warn!("RASSOL GPU010 disabled: incompatible profiling, shader aliases or synchronous execution");
            return None;
        }
        let (tx, rx) = sync_channel(256);
        let spawn = std::thread::Builder::new().name("gpu010".to_string()).spawn(move || {
            let mut active = None;
            while let Ok(event) = rx.recv() {
                process(&mut active, event);
            }
        });
        if spawn.is_err() {
            tracing::warn!("RASSOL GPU010 disabled: cannot start reducer");
            return None;
        }
        tracing::info!("RASSOL GPU010 v=1 period=64 arm=1 cap={MAX_HEAPS}");
        Some(tx)
    }).is_some()
}

#[inline(always)]
pub(crate) fn recording() -> bool {
    ARM.load(Ordering::Relaxed) != 0
}

fn fault(which: &'static str) {
    let n = ERRORS.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if n.is_power_of_two() {
        tracing::warn!("RASSOL GPU010 fault={which} total={n}");
    }
}

fn send(e: Event) {
    if let Some(Some(tx)) = TX.get() && tx.try_send(e).is_err() {
        fault("mailbox");
    }
}

pub(super) struct Lease;
impl Drop for Lease {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

fn allocate(count: u32) -> Option<(Lease, super::Stamps)> {
    LIVE.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < MAX_HEAPS).then_some(n + 1)).ok()?;
    let lease = Lease;
    let stamps = super::stamps(count)?;
    ALLOCS.fetch_add(1, Ordering::Relaxed);
    Some((lease, stamps))
}

pub(super) fn mark(list: &HostList, what: u64, name: impl FnOnce() -> Cow<'static, str>) {
    if what != 0 && list.zones.key.load(Ordering::Relaxed) == what {
        return;
    }
    push(&list.list, &list.zones, what, name(), false);
}

fn push(list: &ID3D12GraphicsCommandList, zones: &OnList, key: u64, name: Cow<'static, str>, layer: bool) {
    let frame = ARM.load(Ordering::Acquire);
    if frame == 0 { return; }
    let mut m = zones.marks();
    if m.marks.is_empty() {
        // Do not infer the beginning of a recording that crossed the gate.
        if !layer && name != START { return; }
        if m.stamps.is_none() {
            let Some((lease, stamps)) = allocate(if layer { 3 } else { LIMIT as u32 + 1 }) else {
                fault("heap");
                return;
            };
            m.sparse_lease = Some(lease);
            m.stamps = Some(stamps);
        }
        m.on = true;
        m.sparse_frame = frame;
    }
    if m.sparse_frame != frame || m.sparse_error { return; }
    let index = m.marks.len() as u32;
    let Some(stamps) = m.stamps.as_ref() else { return };
    if m.closed != 0 || index + 1 >= stamps.count || key == 0 {
        m.sparse_error = true;
        fault("index");
        return;
    }
    // SAFETY: this recording's own heap; one reserved slot for close_on.
    unsafe { list.EndQuery(&stamps.heap, D3D12_QUERY_TYPE_TIMESTAMP, index) };
    m.marks.push(Mark { name, scope: None });
    zones.key.store(key, Ordering::Relaxed);
}

pub(super) fn layer(list: &ID3D12GraphicsCommandList, ahead: bool, name: &'static str) {
    let mut l = SPARE.lock().unwrap_or_else(|e| e.into_inner()).pop().unwrap_or_else(|| Layer {
        list: 0, zones: OnList::default(), queue: 0, ahead: false, prepended: false, at: None,
        sent: Sending::default(),
    });
    l.zones.reset();
    (l.list, l.queue, l.ahead, l.prepended, l.at) =
        (list.as_raw() as usize, crate::queues::GRAPHICS, ahead, false, None);
    push(list, &l.zones, name.as_ptr() as u64, Cow::Borrowed(name), true);
    LAYERS.with(|v| v.borrow_mut().push(l));
}

// Frozen at submit, before the flight can run. "sent" holds indices in
// order, NOT indices into lists: folded/empty/released lists aren't run.
pub(crate) struct Ticket {
    frame: u64,
    pub(crate) sent: Vec<usize>,
    pub(crate) repeated: bool,
    own: bool,
    crossed: bool,
}

impl Ticket {
    // A submission started in this window but still being prepared after
    // the right boundary may have missed late layer marks.
    pub(crate) fn seal(&mut self) {
        self.crossed = COLLECT.load(Ordering::Acquire) != self.frame;
    }
}

#[inline]
pub(crate) fn ticket(own: bool, unique: bool) -> Option<Box<Ticket>> {
    let frame = COLLECT.load(Ordering::Acquire);
    (frame != 0).then(|| Box::new(Ticket { frame, sent: Vec::new(), repeated: !own && !unique, own, crossed: false }))
}

struct Span {
    q: usize,
    first: u64,
    last: u64,
    rows: Vec<(Cow<'static, str>, u64)>,
}

fn read(zones: &OnList, q: usize, frame: u64) -> Result<Span, &'static str> {
    let m = zones.marks();
    if !m.on || m.sparse_error || m.sparse_frame != frame || m.closed < 2 || m.closed != m.marks.len() + 1 || m.probed {
        return Err("unmarked-or-crossing");
    }
    let s = m.stamps.as_ref().ok_or("no-heap")?;
    if m.closed > s.count as usize || s.at.is_null() || q > 1 { return Err("bounds"); }
    // SAFETY: existing Flight::land path after its fence; the list is
    // detached until we return. Never ship this mapped address to a worker.
    let t = unsafe { std::slice::from_raw_parts(s.at, m.closed) };
    if t[0] == 0 || t.windows(2).any(|p| p[0] > p[1]) { return Err("clock"); }
    let rows = m.marks.iter().zip(t.windows(2)).map(|(m, p)| (m.name.clone(), p[1] - p[0])).collect();
    Ok(Span { q, first: t[0], last: t[t.len()-1], rows })
}

pub(crate) fn landed<'a>(
    t: &Ticket, id: u64, queue: usize, list: impl Fn(usize) -> &'a HostList, layers: &[Layer],
) {
    let collect = || {
        if t.crossed { return Err("crossing-submission"); }
        if t.repeated { return Err("repeated"); }
        if t.own && layers.is_empty() { return Err("own-unmarked"); }
        let mut spans = Vec::with_capacity(t.sent.len() + layers.len());
        for &i in &t.sent { spans.push(read(&list(i).zones, queue, t.frame)?); }
        for l in layers { spans.push(read(&l.zones, l.queue, t.frame)?); }
        Ok(spans)
    };
    send(Event::Part(t.frame, id, collect()));
}

enum Event {
    Begin(u64, u64),
    End(u64, u64, u64, u64, [u64; 3]),
    Part(u64, u64, Result<Vec<Span>, &'static str>),
}

// Called even for a missing/failed present. A race during either endpoint,
// a missing synchronous submission or an asynchronous drop cannot turn into
// a success: acceptance needs the exact, contiguous range (lo, hi].
pub(crate) fn boundary(frame: u64, marker: Option<u64>) {
    if !enabled() { return; }
    if selected(frame + 2) {
        BASE.store(ERRORS.load(Ordering::Acquire), Ordering::Release);
        ARM.store(frame + 2, Ordering::Release);
    } else if selected(frame + 1) {
        if marker.is_none() { fault("missing-left-endpoint"); }
        let lo = crate::host::started();
        send(Event::Begin(frame + 1, lo));
        COLLECT.store(frame + 1, Ordering::Release);
        if lo != crate::host::started() { fault("begin-race"); }
    } else if selected(frame) {
        let hi = crate::host::started();
        if COLLECT.swap(0, Ordering::AcqRel) != frame || ARM.swap(0, Ordering::AcqRel) != frame {
            ARM.store(0, Ordering::Release);
            fault("boundary");
        }
        if hi != crate::host::started() { fault("end-race"); }
        if marker.is_none() { fault("no-present"); }
        let errors = ERRORS.load(Ordering::Acquire).wrapping_sub(BASE.load(Ordering::Acquire));
        let totals = [ALLOCS.load(Ordering::Relaxed), CLOSES.load(Ordering::Relaxed), QUERIES.load(Ordering::Relaxed)];
        send(Event::End(frame, hi, marker.unwrap_or(0), errors, totals));
    }
}

#[derive(Default, Debug)]
struct Bucket {
    ticks: u64,
    n: u64,
    longest: u64,
}
impl Bucket {
    fn add(&mut self, ticks: u64) -> Result<(), &'static str> {
        self.ticks = self.ticks.checked_add(ticks).ok_or("overflow")?;
        self.n += 1;
        self.longest = self.longest.max(ticks);
        Ok(())
    }
}

fn category(name: &str) -> &'static str {
    if name == START { "start" }
    else if name == "draws" || name.starts_with(DRAWS) { "draw" }
    else if name == "dispatches" || name.starts_with("compute ") { "dispatch" }
    else if name.starts_with("layer: ") { "layer" }
    else { "other" }
}

#[derive(Default)]
struct Queue {
    ranges: Vec<(u64, u64)>,
    by_name: BTreeMap<Cow<'static, str>, Bucket>,
    covered: u64,
    stretches: u64,
}
impl Queue {
    fn append(&mut self, s: Span) -> Result<(), &'static str> {
        let before = self.covered;
        for (key, ticks) in s.rows {
            self.by_name.entry(key).or_default().add(ticks)?;
            self.covered = self.covered.checked_add(ticks).ok_or("overflow")?;
            self.stretches += 1;
            if self.stretches > MAX_SPANS as u64 { return Err("span-limit"); }
        }
        if s.last.checked_sub(s.first) != Some(self.covered - before) { return Err("timeline"); }
        self.ranges.push((s.first, s.last));
        Ok(())
    }

    fn bounds(&mut self) -> Result<(u64, u64, u64), &'static str> {
        self.ranges.sort_unstable();
        if self.ranges.windows(2).any(|p| p[0].1 > p[1].0) { return Err("overlap"); }
        let first = self.ranges.first().ok_or("empty")?.0;
        let last = self.ranges.last().ok_or("empty")?.1;
        let gap = last.checked_sub(first).and_then(|n| n.checked_sub(self.covered)).ok_or("gap")?;
        Ok((first, last, gap))
    }
}

struct Sample {
    frame: u64,
    lo: u64,
    end: Option<(u64, u64, [u64; 3])>,
    seen: BTreeSet<u64>,
    queues: [Queue; 2],
}

impl Sample {
    fn new(frame: u64, lo: u64) -> Self {
        Self { frame, lo, end: None, seen: BTreeSet::new(), queues: Default::default() }
    }

    fn push(&mut self, e: Event) -> Result<bool, &'static str> {
        match e {
            Event::Part(_, id, result) => {
                if id <= self.lo || !self.seen.insert(id) || self.seen.len() > 4096 { return Err("submission"); }
                for span in result? {
                    self.queues.get_mut(span.q).ok_or("queue")?.append(span)?;
                }
            }
            Event::End(_, hi, marker, faults, allocs) => {
                if hi <= self.lo || self.end.is_some() || faults != 0 { return Err("boundary-or-fault"); }
                self.end = Some((hi, marker, allocs));
            }
            Event::Begin(..) => return Err("begin"),
        }
        let Some((hi, _, _)) = self.end else { return Ok(false) };
        if self.seen.last().is_some_and(|id| *id > hi) { return Err("past-end"); }
        Ok(self.seen.len() as u64 == hi - self.lo)
    }

    fn finish(&mut self) -> Result<(), &'static str> {
        let (hi, marker, [allocs, closes, queries]) = self.end.ok_or("no-end")?;
        let frame = self.frame;
        let mut mask = 0u8;
        for (q, data) in self.queues.iter_mut().enumerate() {
            if data.ranges.is_empty() { continue; }
            let (first, last, gap) = data.bounds()?;
            static HZ: [OnceLock<u64>; 2] = [const { OnceLock::new() }; 2];
            let hz = *HZ[q].get_or_init(|| crate::host::host().and_then(|h| h.queue_clock(q)).map_or(0, |v| v.1));
            if hz == 0 { return Err("frequency"); }
            mask |= 1 << q;
            let mut rows = String::new();
            let mut blocks = 0;
            let mut total = 0;
            // Keep every unique aggregate. No trace of individual commands
            // and no top-K truncation before the offline route-level ranking.
            for (name, b) in &data.by_name {
                if name.contains(['|', ';', '\r', '\n']) || name.len() > 1024 { return Err("name"); }
                let _ = write!(rows, "{}|{}|{}|{}|{};", category(name), b.ticks, b.n, b.longest, name);
                total += 1;
                if rows.len() >= 1800 || total == data.by_name.len() {
                    tracing::info!("RASSOL GPU010 data f={frame} q={q} i={blocks} rows={rows}");
                    blocks += 1;
                    rows.clear();
                }
            }
            tracing::info!(
                "RASSOL GPU010 queue f={frame} q={q} hz={hz} first={first} last={last} gap={gap} timed={} lists={} stretches={} keys={total} blocks={blocks}",
                data.covered, data.ranges.len(), data.stretches
            );
        }
        if mask == 0 { return Err("empty"); }
        tracing::info!("RASSOL GPU010 ok f={frame} ref={marker} lo={} hi={hi} mask={mask} allocs={allocs} closes={closes} queries={queries}", self.lo);
        Ok(())
    }
}

fn process(active: &mut Option<Sample>, event: Event) {
    let frame = match event {
        Event::Begin(id, lo) => {
            if let Some(old) = active.take() {
                tracing::warn!("RASSOL GPU010 reject f={} why=incomplete received={}", old.frame, old.seen.len());
            }
            *active = Some(Sample::new(id, lo));
            tracing::info!("RASSOL GPU010 begin f={id} lo={lo}");
            return;
        }
        Event::Part(f, ..) | Event::End(f, ..) => f,
    };
    let Some(s) = active.as_mut().filter(|s| s.frame == frame) else { return };
    let outcome = match s.push(event) {
        Ok(false) => return,
        Ok(true) => s.finish(),
        Err(why) => Err(why),
    };
    if let Err(why) = outcome {
        tracing::warn!("RASSOL GPU010 reject f={frame} why={why}");
    }
    *active = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    fn part(n: u64) -> Event { Event::Part(7, n, Ok(Vec::new())) }

    #[test]
    fn one_sample_per_stratum_with_guard() {
        for block in 0..500 {
            let frame = block * 64;
            let picks: Vec<_> = (frame..frame+64).filter(|&f| selected(f)).collect();
            assert_eq!(picks.len(), 1);
            assert!((4..60).contains(&(picks[0] - frame)));
        }
    }

    #[test]
    fn fence_before_or_after_boundary_needs_every_submission() {
        let mut s = Sample::new(7, 45);
        assert_eq!(s.push(part(48)), Ok(false));
        assert_eq!(s.push(Event::End(7, 48, 73, 0, [4, 8, 24])), Ok(false));
        assert_eq!(s.push(part(46)), Ok(false));
        assert_eq!(s.push(part(47)), Ok(true));
        assert_eq!(s.end, Some((48, 73, [4, 8, 24])));
        assert!(s.push(part(48)).is_err());
    }

    #[test]
    fn reject_bad_frontier_and_dropped_marks() {
        let mut s = Sample::new(7, 45);
        assert!(s.push(part(45)).is_err());
        assert!(s.push(Event::End(7, 48, 73, 1, [4, 8, 24])).is_err());
        assert!(s.push(Event::Part(7, 47, Err("unmarked-or-crossing"))).is_err());
        assert_eq!(s.push(part(52)), Ok(false));
        assert!(s.push(Event::End(7, 48, 73, 0, [4, 8, 24])).is_err());
    }

    fn span(q: usize, first: u64, last: u64) -> Span {
        Span { q, first, last, rows: vec![(Cow::Borrowed("compute 0123456789abcdef"), last - first)] }
    }

    #[test]
    fn same_queue_overlaps_are_not_cross_queue_overlap() {
        let mut s = Sample::new(7, 0);
        let rows = vec![span(0, 20, 23), span(1, 10, 23), span(0, 10, 15)];
        assert_eq!(s.push(Event::Part(7, 1, Ok(rows))), Ok(false));
        assert_eq!(s.queues[0].bounds(), Ok((10, 23, 5)));
        assert_eq!(s.queues[1].bounds(), Ok((10, 23, 0)));
        assert_eq!(s.queues[0].covered, 8);
        assert_eq!(s.queues[0].by_name.len(), 1);
        assert_eq!(s.queues[0].stretches, 2);
        s.queues[0].append(span(0, 22, 24)).unwrap();
        assert_eq!(s.queues[0].bounds(), Err("overlap"));
    }

    #[test]
    fn no_top40_limit() {
        let mut q = Queue::default();
        for n in 0..101 {
            q.append(Span { q: 0, first: n, last: n + 1,
                rows: vec![(Cow::Owned(format!("draws: vertex {n}")), 1)] }).unwrap();
        }
        assert_eq!(q.by_name.len(), 101);
        assert_eq!(q.covered, 101);
        assert_eq!(category("compute 0123456789abcdef"), "dispatch");
        assert_eq!(category(START), "start");
        assert_eq!(category("layer: abc"), "layer");
        assert_eq!(category("draws: a + b"), "draw");
        assert_eq!(category("unknown"), "other");
    }
}
