//! Split a large immediate title submission at dependency-closed list
//! boundaries so the GPU can run one group while the CPU prepares the next.
//! Each group uses the normal late flight path. The title queue and host
//! submission locks keep the groups ordered across concurrent calls.
//!
//! A cut must keep unknown title writes and setup syncs in the first group.
//! Later preparations must neither change what an earlier preparation
//! reads nor consume writes produced by an earlier group's flight. Duplicate
//! title lists use the original batch so they share their detached recording.
//!
//! `LARP_SEND_AS_PREPARED` defaults to live. Set it to `0` or `off` to disable
//! splitting, or `report` to time proposed cuts in a single submission.
//! `LARP_SEND_AS_PREPARED_PARTS` allows two or three groups. The default three
//! target a quarter, a quarter and a half of the batch's preparation weight.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::object::This;

const OFF: u8 = 0;
const REPORT: u8 = 1;
const LIVE: u8 = 2;

static ADAPTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A call below this weight (steps and 64 KiB units of bytes) is not split.
/// Defaults to 512 on <=12T CPUs to avoid over-splitting into 6-8 submits/frame
/// while CPU-bound, and 256 on larger CPUs (`LARP_SEND_AS_PREPARED_MIN_WEIGHT`).
fn min_weight() -> u64 {
    static MIN: OnceLock<u64> = OnceLock::new();
    *MIN.get_or_init(|| {
        std::env::var("LARP_SEND_AS_PREPARED_MIN_WEIGHT")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or_else(|| {
                let logical = crate::host::effective_frame_threads();
                if logical <= 12 { 512 } else { 256 }
            })
    })
}

/// Boundaries looked at and found not closed, at most, in one call.
const MAX_TRIES: usize = 4;

/// The switch's value, read once.
fn mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        let m = match std::env::var("LARP_SEND_AS_PREPARED").unwrap_or_default().trim().to_ascii_lowercase().as_str() {
            "0" | "off" => OFF,
            "report" => REPORT,
            _ => LIVE,
        };
        if m != OFF {
            if m == LIVE && parts() == 3 && std::env::var("RASSOL_ADAPTIVE_SEND").as_deref() == Ok("1") {
                ADAPTIVE.store(true, Relaxed);
            }
            FIRST_FRAME.store(crate::frame::current(), Relaxed);
            tracing::info!(
                mode = name(m),
                parts = parts(),
                min_weight = min_weight(),
                "send as prepared: {}",
                if m == REPORT {
                    "groups planned and timed, behaviour unchanged"
                } else {
                    "each group of a submission goes to the queue once prepared"
                }
            );
        }
        m
    })
}

fn name(m: u8) -> &'static str {
    match m {
        REPORT => "report",
        LIVE => "1",
        _ => "off",
    }
}

/// `LARP_SEND_AS_PREPARED_PARTS`: the most groups a call is split into.
/// Defaults to 2 on <=12T CPUs (cuts extra ExecuteCommandLists overhead while
/// still overlapping GPU work) and 3 on >12T CPUs.
fn parts() -> usize {
    static PARTS: OnceLock<usize> = OnceLock::new();
    *PARTS.get_or_init(|| {
        let default = if crate::host::effective_frame_threads() <= 12 {
            2usize
        } else {
            3usize
        };
        std::env::var("LARP_SEND_AS_PREPARED_PARTS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default)
            .clamp(2, 3)
    })
}

// The counters, since the start.
const CALLS: usize = 0;
const SMALL: usize = 1;
const SPLIT: usize = 2;
const GROUPS: usize = 3;
const EARLY: usize = 4;
const ADVANCE_US: usize = 5;
const SUBMITS: usize = 6;
const OUTSIDE_US: usize = 7;
const PLAN_US: usize = 8;
// Cut-offs: a boundary where a cut was due and could not be made, by the
// first reason found (in this order).
const CUT_TWICE: usize = 9;
const CUT_RUN: usize = 10;
const CUT_TITLE_WRITE: usize = 11;
const CUT_READ_REFRESH: usize = 12;
const CUT_READ_FILL: usize = 13;
const CUT_READ_HOST: usize = 14;
const CUT_READ_COPY: usize = 15;
const MISSED: usize = 16;
const LATER_BLOCKED: usize = 17;
const UNMATCHED: usize = 18;
const ORDER_BAD: usize = 19;
const DEP_UNSENT: usize = 20;
/// Otherwise splittable calls kept whole for a texture readback.
const CUT_READBACK: usize = 21;
/// Live graphics batches whose earlier cut was actually followed by all sends.
const PREFIX_SENT: usize = 22;
const NO_PAIR: usize = 23;
const GUARDED: usize = 24;
const OTHER_BUSY: usize = 25;
const CAUGHT_UP: usize = 26;
const JOINED: usize = 27;
const JOINED_SENT: usize = 28;
const TAIL_SHAPE: usize = 29;
const TAIL_ROOM: usize = 30;
const TAIL_EMPTY: usize = 31;
const TAIL_EVENT: usize = 32;
const TAIL_CANDIDATE: usize = 33;
const TAIL_LOST: usize = 34;
const TAIL_BUSY: usize = 35;
const TAIL_CAUGHT: usize = 36;
const TAIL_VERIFIED: usize = 37;
const TAIL_SELECTED: usize = 38;
const TAIL_DONE: usize = 39;
const N: usize = 40;
const KEEP: usize = usize::MAX;

static TOTAL: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static FIRST_FRAME: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
pub(crate) fn test_group_counts() -> [u64; 4] {
    [SPLIT, GROUPS, ORDER_BAD, DEP_UNSENT].map(|i| TOTAL[i].load(Relaxed))
}

fn add(i: usize, n: u64) {
    TOTAL[i].fetch_add(n, Relaxed);
}

/// Says a must-be-zero event, the first few times.
fn said(counter: &str, what: std::fmt::Arguments) {
    static SAID: AtomicU64 = AtomicU64::new(0);
    if SAID.fetch_add(1, Relaxed) < 40 {
        tracing::warn!("send as prepared (LARP_SEND_AS_PREPARED={}): {counter}: {what}", name(mode()));
    }
}

fn reason_name(r: usize) -> &'static str {
    match r {
        CUT_TWICE => "a list named twice",
        CUT_RUN => "a later list may write unknown title memory or order the submission across queues",
        CUT_TITLE_WRITE => "a later preparation writes what an earlier list reads",
        CUT_READ_REFRESH => "a later refresh of another copy over what an earlier list's shaders write",
        CUT_READ_FILL => "a later fill reads what an earlier list writes",
        CUT_READ_HOST => "a later read on the CPU of what an earlier list writes",
        CUT_READ_COPY => "a later title buffer copy touches what an earlier list writes",
        _ => "?",
    }
}

// Read kinds of a list's steps.
const K_REFRESH: u8 = 0;
const K_FILL: u8 = 1;
const K_HOST: u8 = 2;
const K_COPY: u8 = 3;

/// What a title list's host lists do at submission, as the checks need it.
#[derive(Default)]
struct Summary {
    weight: u64,
    // Observed only for live graphics trials. A state-only list
    // or a foldable barrier batch does not seed a useful first group.
    commands: bool,
    callback: bool,
    observable: bool,
    tail_event: bool,
    /// Host runs for the report path, counted as we walk the parts.
    host_count: usize,
    /// A step that may write title memory anywhere.
    run: bool,
    /// What its steps read: (copy for a refresh, else 0; from; to; kind).
    reads: Vec<(usize, usize, usize, u8)>,
    /// What it writes for later preparation to see: shaders' declared
    /// writes, read-backs, card copies (owner, from, to; owner 0 matches
    /// every copy).
    writes: Vec<(usize, usize, usize)>,
    /// Title memory its buffer copies write (from, to).
    title_writes: Vec<(usize, usize)>,
}

/// Resource keys only, collected across all title lists in the call.
type TextureWrites = smallvec::SmallVec<[usize; 32]>;

/// The summary of `hosts` (one title list's host lists). With `line` (the
/// flights' writes in the air, joined, and by copy), what planning may take
/// to the card is counted among the writes: copies that meet the flights'
/// writes, and the bytes other copies' flights write under a refresh (a
/// refresh followed by card copies closes them as that copy's writes).
fn summary<'a>(
    hosts: impl Iterator<Item = &'a super::HostList>,
    line: Option<(&[(usize, usize)], &[(usize, usize, usize)])>,
    textures: &mut TextureWrites,
    inspect: bool,
) -> Summary {
    use super::Step;
    let mut s = Summary::default();
    for h in hosts {
        s.host_count += 1;
        let d = h.deferred();
        if inspect {
            s.commands |= h.gpu_work.load(Relaxed) >= super::GPU_COMMANDS;
            s.callback |= d.inline_callback;
            let signals = d.ends_at_write || !d.writes.is_empty() || !d.backs.is_empty() || !d.readbacks.is_empty();
            s.observable |= signals || !d.open_uses.is_empty();
            s.tail_event |= signals;
        }
        // HostList::wrote would lock again and clone every host texture.
        textures.extend(d.wrote.keys().copied());
        s.weight += 1;
        for step in &d.copies {
            s.weight += 1;
            match step {
                &Step::Copy(dst, src, len, _) => {
                    s.weight += (len >> 16) as u64;
                    s.reads.push((0, src, src + len, K_COPY));
                    s.reads.push((0, dst, dst + len, K_COPY));
                    s.title_writes.push((dst, dst + len));
                    // A copy may move to the card when it meets a flight.
                    s.writes.push((0, dst, dst + len));
                }
                &Step::Fill(_, src, len, _) => {
                    s.weight += (len >> 16) as u64;
                    s.reads.push((0, src, src + len, K_FILL));
                }
                &Step::HostRead(src, len, _) => s.reads.push((0, src, src + len, K_HOST)),
                Step::Refresh(copy, address, len, _) | Step::Exact(copy, address, len, _) => {
                    let (from, to) = (*address, *address + *len);
                    let mine = std::sync::Arc::as_ptr(copy) as usize;
                    s.reads.push((mine, from, to, K_REFRESH));
                    if matches!(step, Step::Refresh(..))
                        && let Some((w, by)) = line
                        && super::touches_other(w, by, mine, from, to)
                    {
                        // This may update a GPU-visible copy during
                        // preparation, ahead of every list in the group.
                        s.title_writes.push((from, to));
                        for &(o, a, b) in by.iter().filter(|&&(o, a, b)| o != mine && a < to && from < b) {
                            s.writes.push((o, a.max(from), b.min(to)));
                        }
                    }
                }
                Step::GpuWrite(copy, address, len) => {
                    s.writes.push((std::sync::Arc::as_ptr(copy) as usize, *address, *address + *len));
                }
                Step::Run(_) => {
                    s.run = true;
                    s.callback = true;
                }
                Step::Host(_) => s.tail_event = true,
            }
        }
        s.writes.extend(d.writes.iter().map(|&(at, _, len)| (0, at, at.saturating_add(len))));
        for &(_, at, [row, rows, pitch]) in d.backs.iter() {
            if row > 0 && rows > 0 {
                let span = rows.saturating_sub(1).saturating_mul(pitch).saturating_add(row);
                s.writes.push((0, at, at.saturating_add(span)));
            }
        }
    }
    s
}

/// The prefix's writes and reads, joined, for the checks of what follows.
#[derive(Default)]
struct Prefix {
    written: Vec<(usize, usize)>,
    by_copy: Vec<(usize, usize, usize)>,
    read: Vec<(usize, usize)>,
}

impl Prefix {
    /// Include actual writes in the same sort and merge as the planned
    /// writes, filtering empty ranges as both join functions do.
    fn sent_group(
        group: &[Summary],
        rest: &[Summary],
        actual: impl Iterator<Item = (usize, usize, usize)>,
    ) -> Self {
        let mut p = Self::default();
        for (owner, a, b) in actual {
            if a < b {
                p.written.push((a, b));
                p.by_copy.push((owner, a, b));
            }
        }
        p.take_before(group, rest);
        p
    }

    /// Cuts advance left to right. Once the suffix contains no title
    /// writes, neither this cut nor any later cut can query prefix reads.
    /// The post-send check starts with a fresh prefix for each group.
    fn take_before(&mut self, summaries: &[Summary], rest: &[Summary]) {
        self.take(summaries, rest.iter().any(|s| !s.title_writes.is_empty()));
    }

    fn take(&mut self, summaries: &[Summary], need_reads: bool) {
        let writes = || summaries.iter().flat_map(|s| s.writes.iter().copied());
        super::join_ranges(&mut self.written, writes().map(|(_, a, b)| (a, b)));
        super::join_copy_ranges(&mut self.by_copy, writes());
        if need_reads {
            super::join_ranges(
                &mut self.read,
                summaries.iter().flat_map(|s| s.reads.iter().map(|&(_, a, b, _)| (a, b))),
            );
        }
    }
}

/// Whether `copy`'s refresh of `[from, to)` meets a write of another copy
/// (owner 0, a read-back or a card copy of unknown copy, is another to every
/// copy: a copy is never at address 0).
fn meets_other(p: &Prefix, copy: usize, from: usize, to: usize) -> bool {
    super::touches_other(&p.written, &p.by_copy, copy, from, to)
}

/// Why `rest` is not closed against the prefix `p`, if it is not.
fn rest_reason(p: &Prefix, rest: &[Summary]) -> Option<usize> {
    if rest.iter().any(|s| s.run) {
        return Some(CUT_RUN);
    }
    if rest.iter().flat_map(|s| s.title_writes.iter()).any(|&(a, b)| super::touches(&p.read, a, b)) {
        return Some(CUT_TITLE_WRITE);
    }
    if p.written.is_empty() {
        return None;
    }
    for s in rest {
        for &(copy, a, b, kind) in &s.reads {
            let hit = match kind {
                K_REFRESH => meets_other(p, copy, a, b),
                _ => super::touches(&p.written, a, b),
            };
            if hit {
                return Some(match kind {
                    K_REFRESH => CUT_READ_REFRESH,
                    K_FILL => CUT_READ_FILL,
                    K_HOST => CUT_READ_HOST,
                    _ => CUT_READ_COPY,
                });
            }
        }
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
enum Cuts {
    /// No usable cut. Leave the original submission path alone.
    Fallback,
    /// A readback vetoed a usable cut. Submit once under the planning lock.
    Whole,
    /// Title-list boundaries [0, .., n].
    Split(Vec<usize>),
}

// RASSOL_ADAPTIVE_SEND=1 only changes a validated three-way LIVE graphics
// plan. Never invent a cut. In particular, keep the already checked second
// boundary and the complete suffix. The two-way and report modes stay fixed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Original,
    Advanced,
    Joined,
    // Strictly inline. The first cut is already final. The second may
    // be removed, never moved, only after the actual first send.
    Tail,
}

#[derive(Clone, Copy)]
struct Lead {
    older: u64,
    newer: u64,
    lists: usize,
}

// Called inside the existing line snapshot, not under a new lock. Copy
// numbers only. CPU landing lag, empty helper flights, bottom-of-pipe marks
// and queue depth on their own are not evidence of queued graphics work.
fn graphics_lead(line: &super::Line) -> Option<Lead> {
    if line.settling || line.lists >= super::LATE_MOST {
        return None;
    }
    let mut runs = line.line.iter().rev().take(8).filter_map(|entry| match entry {
        super::Late::Run(f) if f.queue == crate::queues::GRAPHICS => Some(f),
        _ => None,
    });
    let newer = runs.next()?;
    let older = runs.next()?;
    for f in [older, newer] {
        // Every detached recording occurs at least once in its flight.
        // Look only at the first few lists. No lease, deferred or touch locks.
        if !f.lists.iter().take(8).any(|l| l.host().gpu_work.load(Relaxed) >= super::GPU_COMMANDS) {
            return None;
        }
    }
    Some(Lead { older: older.fence, newer: newer.fence, lists: line.lists })
}

fn adaptive_host(host: &super::Host, m: u8, queue: usize) -> Option<&super::Host> {
    (m == LIVE && queue == crate::queues::GRAPHICS && ADAPTIVE.load(Relaxed)).then_some(host)
}

// The original submission guard is still held here. No line, registry,
// deferred or waited lock is held. Do not treat a backlog on copy or
// compute as useful graphics work. No polling loops, events or queue waits.
pub(super) fn progress(host: &super::Host) -> Option<u64> {
    use crate::queues::{COMPUTE, GRAPHICS};
    use std::sync::atomic::Ordering::Acquire;
    // SAFETY: all three fences belong to the live host and the calls are
    // read-only queries. A removed device returns u64::MAX.
    unsafe {
        let copy = host.copy_sent.load(Acquire);
        if copy != 0 && !reached(host.copy_fence.GetCompletedValue(), copy) {
            return None;
        }
        let compute = host.signalled[COMPUTE].load(Acquire);
        if compute != 0 && !reached(host.fences[COMPUTE].GetCompletedValue(), compute) {
            return None;
        }
        Some(host.fences[GRAPHICS].GetCompletedValue())
    }
}

fn reached(done: u64, sent: u64) -> bool {
    done != u64::MAX && done >= sent
}

// Only the first two parts are candidates. Keep observable CPU work, setup
// ordering, readbacks, end writes and open CPU uses on the original path.
// Do not merge across a multipart, empty or foldable-only boundary. Keep
// away from the limit where a bigger first flight could force relay_wait.
fn joinable(sums: &[Summary], a: usize, b: usize, flying: usize) -> bool {
    if a == 0 || a >= b || b >= sums.len()
        || ![&sums[a - 1], &sums[a]].into_iter().all(|s| s.host_count == 1 && s.commands)
    {
        return false;
    }
    let mut count = flying;
    for s in &sums[..b] {
        if s.callback || s.run || s.observable || s.host_count == 0 || !s.title_writes.is_empty() {
            return false;
        }
        count = count.saturating_add(s.host_count);
    }
    count < super::LATE_MOST
}

// The older submission's own graphics fence must still be outstanding
// immediately before choosing the grouping. The later one is a distinct
// command-bearing submission behind it. This is a conservative hint, not
// a promise about *time*: the GPU may catch up during CPU preparation.
fn try_join(cuts: &mut Cuts, sums: &[Summary], lead: Option<Lead>, poll: impl FnOnce() -> Option<u64>) -> usize {
    let Cuts::Split(bounds) = cuts else { return KEEP };
    let &[0, a, b, n] = bounds.as_slice() else { return KEEP };
    let Some(lead) = lead else { return NO_PAIR };
    if lead.older == 0 || lead.older >= lead.newer || lead.newer == u64::MAX {
        return NO_PAIR;
    }
    if n != sums.len() || !joinable(sums, a, b, lead.lists) {
        return GUARDED;
    }
    let Some(done) = poll() else { return OTHER_BUSY };
    if done >= lead.older {
        return CAUGHT_UP;
    }
    bounds.remove(1);
    JOINED
}

fn adjust(cuts: &mut Cuts, sums: &[Summary], advanced: bool, host: Option<&super::Host>, lead: Option<Lead>) -> Style {
    if advanced {
        return Style::Advanced;
    }
    let Some(host) = host else { return Style::Original };
    let reason = try_join(cuts, sums, lead, || progress(host));
    if reason != KEEP {
        add(reason, 1);
    }
    if reason == JOINED { Style::Joined } else { Style::Original }
}


/// Pick an existing planner *before* checking dependencies. This does not
/// remove a cut from a plan containing observable reads, setup or callbacks.
/// Both paths run the complete original checks including the readback veto.
fn plan_busy_pair(
    sums: &[Summary], threshold: u64, lead: Option<Lead>,
    poll: impl FnOnce() -> Option<u64>, will_copy: impl FnOnce() -> bool,
) -> (Cuts, Style) {
    let candidate = match lead {
        Some(Lead { older, newer, lists }) if older != 0 && older < newer && newer != u64::MAX => {
            let count = sums.iter().fold(lists, |v,s| v.saturating_add(s.host_count));
            if count >= super::LATE_MOST || sums.len() < 3 {
                GUARDED
            } else {
                match poll() {
                    None => OTHER_BUSY,
                    Some(done) if done >= older => CAUGHT_UP,
                    Some(_) => JOINED,
                }
            }
        }
        _ => NO_PAIR,
    };
    let groups = if candidate == JOINED { 2 } else { 3 };
    let (cuts, _) = planned_cuts(sums, groups, threshold, false, will_copy);
    if candidate == JOINED && matches!(&cuts, Cuts::Split(bounds) if bounds.len() == 3) {
        add(JOINED, 1);
        (cuts, Style::Joined)
    } else {
        add(if candidate == JOINED { GUARDED } else { candidate }, 1);
        (cuts, Style::Original)
    }
}

fn choose_plan(
    sums: &[Summary], threshold: u64, early: bool, adaptive: Option<&super::Host>,
    lead: Option<Lead>, will_copy: impl FnOnce() -> bool,
) -> (Cuts, Style) {
    static PAIR: OnceLock<bool> = OnceLock::new();
    if let Some(host) = adaptive
        && !early && parts() == 3
        && *PAIR.get_or_init(|| std::env::var("RASSOL_PLAN_PAIR").as_deref() == Ok("1"))
    {
        return plan_busy_pair(sums, threshold, lead, || progress(host), will_copy);
    }
    let (mut cuts, advanced) = planned_cuts(sums, parts(), threshold, early, will_copy);
    let style = adjust(&mut cuts, sums, advanced, adaptive, lead);
    (cuts, style)
}

#[cfg(test)]
mod plan_pair_tests {
    use super::*;
    #[test]
    fn rassol_busy_pair_uses_standard_planner_and_obeys_all_vetoes() {
        let lead = Some(Lead { older: 20, newer: 23, lists: 8 });
        for n in 3..41 {
            for mode in 0..7 {
                let mut v: Vec<_> = (0..n).map(|i| Summary {
                    weight: 96+(i*3) as u64, commands: true, host_count: 1,
                    ..Summary::default()
                }).collect();
                match mode {
                    1 => v[n/2].run = true,
                    2 => {
                        v[0].writes.push((0,10,90));
                        v[n-1].reads.push((0,67,103,K_FILL));
                    }
                    3 => {
                        v[0].reads.push((0,10,90,K_HOST));
                        v[n-1].title_writes.push((10,20));
                    }
                    4 => v[n-1].callback = true,
                    5 => v[n-1].observable = true,
                    _ => {}
                }
                for poll in [None, Some(18), Some(20), Some(u64::MAX)] {
                    for veto in [true,false] {
                        let mut calls = 0;
                        let (cuts,style)=plan_busy_pair(&v,256,lead,||poll,||{calls+=1;veto});
                        let two = poll == Some(18) && n + 8 < super::super::LATE_MOST;
                        let mut probes = 0;
                        let expected = planned_cuts(&v, if two {2} else {3}, 256, false, ||{probes+=1;veto}).0;
                        assert_eq!(calls,probes);
                        assert_eq!(cuts,expected);
                        assert_eq!(style==Style::Joined,two && matches!(cuts,Cuts::Split(_)));
                    }
                }
            }
        }
    }
}

// RASSOL_SEND_TAIL=1, or verify to count decisions without changing
// grouping. Applies strictly to the inline three-way graphics path. The
// previous pair policy moved the first cut. Here that cut never changes.
fn tail_mode() -> u8 {
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        if std::env::var_os("RASSOL_BENCH_DIR").is_none() {
            return OFF;
        }
        match std::env::var("RASSOL_SEND_TAIL").as_deref() {
            Ok("1") => LIVE,
            Ok("verify") => REPORT,
            _ => OFF,
        }
    })
}

// Only the original complete [0, a, b, n] plan qualifies. Its original
// first group has been checked against *all* of [a, n], not just [a, b].
// No new boundary or dependence is introduced. There is still a complete
// suffix submission, as when the ordinary planner only finds the first
// valid cut. The ordinary planner keeps the readback veto and every
// duplicate, setup-sync, cross-copy and direction-of-write test.
fn tail_shape(cuts: &Cuts, sums: &[Summary], room: Option<usize>) -> usize {
    let Cuts::Split(bounds) = cuts else { return KEEP };
    let &[0, a, b, n] = bounds.as_slice() else { return KEEP };
    if n != sums.len() || a == 0 || a >= b || b >= n {
        return TAIL_SHAPE;
    }
    let Some(room) = room else { return TAIL_ROOM };
    let mut count = 0usize;
    for s in sums {
        if s.host_count == 0 {
            return TAIL_SHAPE;
        }
        count = count.saturating_add(s.host_count);
    }
    // Leave room for all three original parts, including multipart lists.
    if count >= room {
        return TAIL_ROOM;
    }
    // The first flight must really contain GPU work. A marker, a signal
    // or an otherwise empty list alone cannot justify waiting for a tail.
    if !sums[..a].iter().any(|s| s.commands) {
        return TAIL_EMPTY;
    }
    // No deferred callback, setup dependency or observable CPU operation
    // is allowed to cross the removed cut. In particular don't postpone
    // writeback delivery from the middle group until the final flight.
    // Read-only open uses remain held by their original detached lists,
    // until the combined (later) fence rather than an earlier fence.
    if sums[a..].iter().any(|s| s.callback || s.run || s.tail_event || !s.title_writes.is_empty()) {
        return TAIL_EVENT;
    }
    TAIL_CANDIDATE
}

// Called once, with the original submission guard still held. Only the
// *actual* first submission counts. Neither estimated list weight nor
// a late CPU landing is evidence of a graphics lead. Do not query or
// alter the queue unless the first flight and both boundary copies agree.
fn try_tail(
    call: &mut Call,
    bounds: &mut Vec<usize>,
    mode: u8,
    poll: impl FnOnce() -> Option<u64>,
) -> usize {
    let Some((0, fence)) = call.last_sent else { return TAIL_LOST };
    if mode == OFF || call.mode != LIVE || call.group != 0 || call.sends.len() != 1
        || fence == 0 || fence == u64::MAX || call.bounds.len() != 4
        || call.bounds.as_slice() != bounds.as_slice()
    {
        return TAIL_LOST;
    }
    // progress() also refuses uncompleted copy or compute work, including
    // a copy enqueued while preparing the first group. Exactly one poll.
    let Some(done) = poll() else { return TAIL_BUSY };
    if done == u64::MAX || done >= fence {
        return TAIL_CAUGHT;
    }
    if mode != LIVE {
        return TAIL_VERIFIED;
    }
    // The first flight has already been sent. This is the only mutation:
    // keep the exact [0, a) prefix, take [a, n) in one ordered detach,
    // preserve the same final boundary for tracking actual writes.
    bounds.remove(2);
    call.bounds.remove(2);
    TAIL_SELECTED
}

struct Plan {
    cuts: Cuts,
    style: Style,
    summaries: Vec<Summary>,
}

/// Fast zero-allocation lower-bound weight estimate for `lists` so small
/// submissions (~85%+ of calls) skip `FastSet`, `line()` locking/cloning,
/// and per-list `Summary` heap allocations completely.
fn quick_weight(lists: &[This], threshold: u64) -> u64 {
    host_weight(lists.iter().flat_map(|&l| crate::list::host_lists_of(l)), threshold)
}

fn host_weight<'a>(hosts: impl Iterator<Item = &'a super::HostList>, threshold: u64) -> u64 {
    use super::Step;
    let mut total = 0u64;
    for h in hosts {
        let d = h.deferred();
        total += 1 + d.copies.len() as u64;
        if total >= threshold {
            return total;
        }
        for step in &d.copies {
            match step {
                &Step::Copy(_, _, len, _) | &Step::Fill(_, _, len, _) => {
                    total += (len >> 16) as u64;
                    if total >= threshold {
                        return total;
                    }
                }
                _ => {}
            }
        }
    }
    total
}

/// Plans the cuts of `lists` (the call's lists that run at once).
#[cfg(test)]
fn plan(lists: &[This]) -> Plan {
    plan_with(lists, min_weight(), false, None, false)
}

// Read once, before taking the submission lock. Report mode always
// describes the original plan; off and compute calls never opt in.
fn early_prefix_on(queue: usize) -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    queue == crate::queues::GRAPHICS
        && *ON.get_or_init(|| std::env::var("RASSOL_EARLY_PREFIX").as_deref() == Ok("1"))
}

fn plan_with(lists: &[This], threshold: u64, early: bool, adaptive: Option<&super::Host>, tail: bool) -> Plan {
    let mut seen = super::FastSet::<This>::default();
    if lists.iter().copied().filter(|list| !list.is_null()).any(|list| !seen.insert(list)) {
        add(CUT_TWICE, 1);
        return Plan { cuts: Cuts::Fallback, style: Style::Original, summaries: Vec::new() };
    }
    let (written, by_copy, lead, room) = {
        let line = super::line();
        let room = (tail && !line.settling).then(|| super::LATE_MOST.saturating_sub(line.lists));
        (line.written.clone(), line.by_copy.clone(), adaptive.and_then(|_| graphics_lead(&line)), room)
    };
    let mut textures = TextureWrites::new();
    let sums: Vec<Summary> = lists.iter().map(|&list| {
        let mut summary = summary(
            crate::list::host_lists_of(list), Some((&written, &by_copy)), &mut textures, early || lead.is_some() || tail,
        );
        // Keep setup syncs in the first group because they order the whole
        // submission behind earlier work on the other queue.
        summary.run |= crate::list::has_setup_sync(list);
        summary
    }).collect();
    // Check at the last planning step under host.submitted, after releasing
    // line and every deferred lock. Never hold the registry across submit.
    let (cuts, style) = choose_plan(&sums, threshold, early, adaptive, lead, || {
        crate::copyback::buffers::will_copy(&textures)
    });
    let style = if tail && style == Style::Original {
        let reason = tail_shape(&cuts, &sums, room);
        if reason != KEEP {
            add(reason, 1);
        }
        if reason == TAIL_CANDIDATE { Style::Tail } else { style }
    } else {
        style
    };
    Plan { cuts, style, summaries: sums }
}

#[cfg(test)]
fn cut_bounds(sums: &[Summary], groups: usize) -> Vec<usize> {
    match cut_bounds_with(sums, groups, 256, || false) {
        Cuts::Split(bounds) => bounds,
        Cuts::Fallback => vec![0, sums.len()],
        Cuts::Whole => unreachable!(),
    }
}

#[cfg(test)]
fn cut_bounds_with(
    sums: &[Summary],
    groups: usize,
    threshold: u64,
    will_copy: impl FnOnce() -> bool,
) -> Cuts {
    planned_cuts(sums, groups, threshold, false, will_copy).0
}

// Try exactly one earlier title boundary, and only for a normal three-way
// split. Neither later boundary moves. The new first group must be closed
// against the entire suffix, including the lists leaving the old prefix.
// No detachment, execution, calls into the title or registry changes here.
fn earlier_cut(sums: &[Summary], old: usize, total: u64) -> Option<usize> {
    if sums.len() < 16 || old <= 2 || sums.iter().any(|s| s.callback || s.host_count == 0) {
        return None;
    }
    let target = total.div_ceil(8).max(128);
    let mut weight = 0;
    let mut working = 0;
    for (i, s) in sums.iter().take(old - 1).enumerate() {
        weight += s.weight;
        working += usize::from(s.commands);
        if weight >= target && working >= 2 {
            let at = i + 1;
            let (first, rest) = sums.split_at(at);
            let mut prefix = Prefix::default();
            prefix.take_before(first, rest);
            return rest_reason(&prefix, rest).is_none().then_some(at);
        }
    }
    None
}

fn planned_cuts(
    sums: &[Summary],
    groups: usize,
    threshold: u64,
    early: bool,
    will_copy: impl FnOnce() -> bool,
) -> (Cuts, bool) {
    let n = sums.len();
    let total: u64 = sums.iter().map(|s| s.weight).sum();
    if total < threshold {
        add(SMALL, 1);
        return (Cuts::Fallback, false);
    }
    // The remaining cut count is also the shift for the next target:
    // one quarter then one half for three groups, just half for two.
    let mut remaining = groups - 1;
    let mut bounds = Vec::with_capacity(groups + 1);
    bounds.push(0);
    let mut weight = 0u64;
    let mut prefix = Prefix::default();
    let mut covered = 0;
    let mut tries = 0;
    for j in 1..n {
        weight += sums[j - 1].weight;
        if remaining == 0 {
            break;
        }
        if weight < total >> remaining {
            continue;
        }
        prefix.take_before(&sums[covered..j], &sums[j..]);
        covered = j;
        match rest_reason(&prefix, &sums[j..]) {
            None => {
                bounds.push(j);
                while remaining != 0 && weight >= total >> remaining {
                    remaining -= 1;
                }
            }
            Some(why) => {
                add(why, 1);
                // Each look scans what follows: a few, then the rest goes
                // as one group.
                tries += 1;
                if tries >= MAX_TRIES {
                    break;
                }
            }
        }
    }
    add(MISSED, remaining as u64);
    // CUWF #1048: the title reads exposure targets without waiting. Keep
    // their copies behind the whole call, as with send-as-prepared off.
    if bounds.len() == 1 {
        return (Cuts::Fallback, false);
    }
    // The second prefix is still the exact same sequence of lists.
    // Keep will_copy as the final registry query, once and under the
    // original ordering locks. Its veto cancels both old and new cuts.
    let mut advanced = false;
    if early && groups == 3 && bounds.len() == 3
        && let Some(at) = earlier_cut(sums, bounds[1], total)
    {
        bounds[1] = at;
        advanced = true;
    }
    if will_copy() {
        add(CUT_READBACK, 1);
        return (Cuts::Whole, false);
    }
    bounds.push(n);
    (Cuts::Split(bounds), advanced)
}

/// The call this thread is sending, for the hooks in `Host::submit`.
struct Call {
    mode: u8,
    bounds: Vec<usize>,
    summaries: Vec<Summary>,
    /// Report: where each group's runs end in the one submission.
    run_ends: Vec<usize>,
    /// Live: the group being submitted.
    group: usize,
    /// The last group sent, and the fence value behind it.
    last_sent: Option<(usize, u64)>,
    /// Live: when each group was sent.
    sends: Vec<Instant>,
    /// The submission under way: its start, and each run's preparation's end.
    begun: Option<Instant>,
    prepared: Vec<Instant>,
}

thread_local! {
    static CALL: RefCell<Option<Call>> = const { RefCell::new(None) };
}

/// Clears this thread's call when the send is over, however it ends.
struct Clear;
impl Drop for Clear {
    fn drop(&mut self) {
        CALL.with(|c| *c.borrow_mut() = None);
    }
}

/// From `crate::queue`'s `submit_cut`, for the lists of a call that run at
/// once, sent ahead ([`super::late`]): `false` with the switch off (the
/// caller sends them as before), else they are sent here.
pub(crate) fn execute(host: &super::Host, lists: &[This], queue: usize) -> bool {
    let m = mode();
    if m == OFF {
        return false;
    }
    line_due();
    add(CALLS, 1);
    if lists.len() < 2 {
        add(SMALL, 1);
        return false;
    }
    let threshold = min_weight();
    if quick_weight(lists, threshold) < threshold {
        add(SMALL, 1);
        return false;
    }
    let early = m == LIVE && early_prefix_on(queue) && lists.len() >= 16;
    let adaptive = adaptive_host(host, m, queue);
    // Evaluate environment switches before taking the host submission guard.
    // The detached worker path has precomputed host lengths. It never uses
    // this policy, nor do report, compute, two-part or previous experiments.
    let tail = m == LIVE && queue == crate::queues::GRAPHICS && tail_mode() != OFF
        && parts() == 3 && !early_prefix_on(queue) && adaptive.is_none() && !crate::submitahead::on();
    let planning = Instant::now();
    let submitted = Some(host.submitted.lock().unwrap_or_else(|e| e.into_inner()));
    let plan = plan_with(lists, threshold, early, adaptive, tail);
    add(PLAN_US, planning.elapsed().as_micros() as u64);
    let bounds = match plan.cuts {
        Cuts::Fallback => return false,
        Cuts::Whole => {
            // Returning false here would release both ordering locks. A
            // signal could pass us or another call could take the owed copy.
            let (taken, order) = crate::list::detach(lists);
            drop(host.execute_late_group(taken, order, queue, [0; 2], submitted));
            return true;
        }
        Cuts::Split(bounds) => bounds,
    };
    let groups = bounds.len() - 1;
    let _clear = Clear;
    if m == REPORT {
        let (taken, order) = crate::list::detach(lists);
        let mut run_ends = Vec::with_capacity(groups);
        let mut at = 0;
        for g in 0..groups {
            at += plan.summaries[bounds[g]..bounds[g + 1]].iter().map(|s| s.host_count).sum::<usize>();
            run_ends.push(at);
        }
        if at == order.len() && order.iter().enumerate().all(|(i, &o)| i == o) {
            CALL.with(|c| {
                *c.borrow_mut() = Some(Call {
                    mode: m,
                    bounds,
                    summaries: Vec::new(),
                    run_ends,
                    group: 0,
                    last_sent: None,
                    sends: Vec::new(),
                    begun: None,
                    prepared: Vec::new(),
                })
            });
        } else {
            add(UNMATCHED, 1);
        }
        drop(host.execute_late_group(taken, order, queue, [0; 2], submitted));
        return true;
    }
    send_groups(host, queue, submitted, bounds, plan.summaries, plan.style, |range| {
        crate::list::detach(&lists[range])
    });
    true
}

type DetachedBatch = (Vec<crate::list::Detached>, Vec<usize>);

/// Only a one-to-one recording is safe to partition. Repeated title lists
/// must share their recording and are always submitted as one batch.
fn straight_order(count: usize, order: &[usize]) -> bool {
    order.len() == count && order.iter().enumerate().all(|(i, &v)| i == v)
}

/// Turn title boundaries into host-list counts. Earlier parts and the
/// final part owning their uploads must stay together, even across a cut.
fn group_lengths(ends: &[usize], bounds: &[usize]) -> Vec<usize> {
    bounds.windows(2).map(|w| ends[w[1]] - ends[w[0]]).collect()
}

/// Plan only after all older FIFO entries have run. The title may already
/// have reused its lists: use only the detached recordings and the setup
/// flags captured by list::taking. Held lists bypass this function.
pub(crate) fn execute_detached(
    host: &super::Host,
    taken: Vec<crate::list::Detached>,
    order: Vec<usize>,
    queue: usize,
) {
    if mode() != LIVE {
        return host.execute_late(taken, order, queue, [0; 2]);
    }
    line_due();
    add(CALLS, 1);
    let threshold = min_weight();
    if taken.len() < 2 || !straight_order(taken.len(), &order)
        || !taken.last().is_some_and(|d| d.ends_title())
        || host_weight(taken.iter().map(|d| d.host()), threshold) < threshold
    {
        add(SMALL, 1);
        return host.execute_late(taken, order, queue, [0; 2]);
    }

    let early = early_prefix_on(queue) && taken.len() >= 16;
    let adaptive = adaptive_host(host, LIVE, queue);
    let planning = Instant::now();
    let submitted = Some(host.submitted.lock().unwrap_or_else(|e| e.into_inner()));
    let (written, by_copy, lead) = {
        let line = super::line();
        (line.written.clone(), line.by_copy.clone(), adaptive.and_then(|_| graphics_lead(&line)))
    };
    let mut textures = TextureWrites::new();
    let mut sums = Vec::with_capacity(taken.len());
    let mut ends = Vec::with_capacity(taken.len() + 1);
    ends.push(0);
    for title in taken.split_inclusive(|d| d.ends_title()) {
        let mut s = summary(
            title.iter().map(|d| d.host()), Some((&written, &by_copy)), &mut textures, early || lead.is_some(),
        );
        s.run |= title[0].host().repeat().syncs;
        sums.push(s);
        ends.push(ends.last().copied().unwrap_or(0) + title.len());
    }
    let (cuts, style) = choose_plan(&sums, threshold, early, adaptive, lead, || {
        crate::copyback::buffers::will_copy(&textures)
    });
    add(PLAN_US, planning.elapsed().as_micros() as u64);
    let Cuts::Split(bounds) = cuts else {
        drop(host.execute_late_group(taken, order, queue, [0; 2], submitted));
        return;
    };
    let lengths = group_lengths(&ends, &bounds);
    let mut detached = taken.into_iter();
    let mut lengths = lengths.into_iter();
    let _clear = Clear;
    send_groups(host, queue, submitted, bounds, sums, style, |_| {
        let n = lengths.next().expect("one length per validated cut");
        (detached.by_ref().take(n).collect(), (0..n).collect())
    });
    debug_assert_eq!(detached.len(), 0);
}

/// Identical serial ordering, flight validation and readback veto for
/// inline and worker submissions. Keep the same host lock across all cuts.
fn send_groups<'a>(
    host: &'a super::Host, queue: usize,
    mut submitted: Option<std::sync::MutexGuard<'a, [u64; 2]>>,
    mut bounds: Vec<usize>, summaries: Vec<Summary>, style: Style,
    mut take: impl FnMut(std::ops::Range<usize>) -> DetachedBatch,
) {
    CALL.with(|c| {
        *c.borrow_mut() = Some(Call {
            mode: LIVE,
            bounds: bounds.clone(),
            summaries,
            run_ends: Vec::new(),
            group: 0,
            last_sent: None,
            sends: Vec::new(),
            begun: None,
            prepared: Vec::new(),
        })
    });
    let mut g = 0;
    while g + 1 < bounds.len() {
        CALL.with(|c| {
            if let Some(call) = c.borrow_mut().as_mut() {
                call.group = g;
            }
        });
        let (taken, order) = take(bounds[g]..bounds[g + 1]);
        submitted = host.execute_late_group(taken, order, queue, [0; 2], submitted);
        // A live send consumes its lists and may already have reached the
        // card. Never retry the original batch or run a suffix out of order.
        if matches!(style, Style::Advanced | Style::Joined) && submitted.is_none() {
            let what = if style == Style::Advanced { "early prefix" } else { "adaptive send" };
            super::fail(format_args!("{what} lost submission ownership after group {g}"));
        }
        if style == Style::Tail && g == 0 {
            let decision = if submitted.is_some() && TOTAL[ORDER_BAD].load(Relaxed) == 0
                && TOTAL[DEP_UNSENT].load(Relaxed) == 0
            {
                CALL.with(|c| {
                    let mut current = c.borrow_mut();
                    let Some(call) = current.as_mut() else { return TAIL_LOST };
                    try_tail(call, &mut bounds, tail_mode(), || progress(host))
                })
            } else {
                TAIL_LOST
            };
            add(decision, 1);
        }
        g += 1;
    }
    let groups = bounds.len() - 1;
    drop(submitted);
    let sends = CALL.with(|c| c.borrow_mut().as_mut().map(|call| std::mem::take(&mut call.sends))).unwrap_or_default();
    if sends.len() == groups {
        match style {
            Style::Advanced => add(PREFIX_SENT, 1),
            Style::Joined => add(JOINED_SENT, 1),
            Style::Tail if groups == 2 => add(TAIL_DONE, 1),
            Style::Original | Style::Tail => {}
        }
    }
    add(GROUPS, sends.len() as u64);
    if sends.len() > 1 {
        add(SPLIT, 1);
        add(EARLY, (sends.len() - 1) as u64);
        let last = sends[sends.len() - 1];
        let advance: u64 = sends[..sends.len() - 1].iter().map(|&t| last.duration_since(t).as_micros() as u64).sum();
        add(ADVANCE_US, advance);
    }
}

/// `Host::submit`, on entry.
pub(super) fn begin() {
    if mode() == OFF {
        return;
    }
    CALL.with(|c| {
        if let Some(call) = c.borrow_mut().as_mut() {
            call.begun = Some(Instant::now());
            call.prepared.clear();
        }
    });
}

/// `Host::submit`: a run's steps have run.
pub(super) fn prepared() {
    if mode() == OFF {
        return;
    }
    CALL.with(|c| {
        if let Some(call) = c.borrow_mut().as_mut() {
            call.prepared.push(Instant::now());
        }
    });
}

/// `Host::submit`: the submission's preparing waits for flights or settles
/// them (a read of what they write, a step that may write title memory, a
/// stale refresh under their writes, a fill's wait, the card's compare
/// results low). Counted for the later groups of a split call: the cost the
/// checks did not foresee.
pub(super) fn blocked() {
    if mode() != LIVE {
        return;
    }
    CALL.with(|c| {
        if let Some(call) = c.borrow().as_ref()
            && call.group > 0
        {
            add(LATER_BLOCKED, 1);
        }
    });
}

/// `Host::submit`: the group was sent with its fence signalled behind it.
pub(super) fn sent(sent: &super::Sent, runs: usize) {
    if mode() == OFF {
        return;
    }
    let super::Sent { queue, fence, back, backs, closed, .. } = sent;
    CALL.with(|c| {
        let mut c = c.borrow_mut();
        let Some(call) = c.as_mut() else { return };
        let now = Instant::now();
        if let Some(begun) = call.begun.take() {
            let outside = match (call.prepared.first(), call.prepared.last()) {
                (Some(&first), Some(&last)) => first.duration_since(begun) + now.duration_since(last),
                _ => now.duration_since(begun),
            };
            add(SUBMITS, 1);
            add(OUTSIDE_US, outside.as_micros() as u64);
        }
        if call.mode == REPORT {
            let groups = call.run_ends.len();
            add(GROUPS, groups as u64);
            if groups > 1 {
                add(SPLIT, 1);
                add(EARLY, (groups - 1) as u64);
            }
            if call.prepared.len() != runs || call.run_ends.last() != Some(&runs) {
                add(UNMATCHED, 1);
                return;
            }
            let advance: u64 = call.run_ends[..groups - 1]
                .iter()
                .filter(|&&end| end > 0)
                .map(|&end| now.duration_since(call.prepared[end - 1]).as_micros() as u64)
                .sum();
            add(ADVANCE_US, advance);
            return;
        }
        // Live: in order, above the group before.
        let g = call.group;
        if let Some((before, value)) = call.last_sent
            && (g <= before || *fence <= value)
        {
            add(ORDER_BAD, 1);
            said(
                "order_violations",
                format_args!("group {g} sent after group {before} (fence {fence} after {value}) on host queue {queue}"),
            );
        }
        call.last_sent = Some((g, *fence));
        call.sends.push(now);
        let end = call.bounds[g + 1];
        let rest = &call.summaries[end..];
        if rest.is_empty() {
            return;
        }
        // Check against this group's actual write ranges, including
        // the card copies that preparation added.
        let more = back
            .iter()
            .flat_map(|(s, r)| {
                let o = std::sync::Arc::as_ptr(s) as usize;
                r.iter().map(move |&(a, b)| (o, a, b))
            })
            .chain(backs.iter().map(|&(a, b)| (0, a, b)))
            .chain(super::closed_in_line(closed));
        let p = Prefix::sent_group(&call.summaries[call.bounds[g]..end], rest, more);
        if let Some(why) = rest_reason(&p, rest) {
            add(DEP_UNSENT, 1);
            said("sent_with_unsent_dependency", format_args!("group {g} of {}: {}", call.bounds.len() - 1, reason_name(why)));
        }
        add(PLAN_US, now.elapsed().as_micros() as u64);
    });
}

/// The interval's line every 5 s; called at each call with the switch on.
fn line_due() {
    static LINE_MS: AtomicU64 = AtomicU64::new(0);
    static SHOWN: Mutex<([u64; N], u64, u64)> = Mutex::new(([0; N], 0, 0));
    let now = super::now_ms();
    let last = LINE_MS.load(Relaxed);
    if now < last + 5_000 || LINE_MS.compare_exchange(last, now, Relaxed, Relaxed).is_err() {
        return;
    }
    let total: [u64; N] = std::array::from_fn(|i| TOTAL[i].load(Relaxed));
    let frame = crate::frame::current();
    let (d, frames, secs) = {
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        let d: [u64; N] = std::array::from_fn(|i| total[i].saturating_sub(shown.0[i]));
        let since = if shown.2 == 0 { FIRST_FRAME.load(Relaxed) } else { shown.1 };
        let secs = (if shown.2 == 0 { 0 } else { now.saturating_sub(shown.2) }) as f64 / 1e3;
        *shown = (total, frame, now.max(1));
        (d, frame.saturating_sub(since).max(1) as f64, secs)
    };
    say(&d, frames, &format!("last {secs:.0} s"));
}

fn say(d: &[u64; N], frames: f64, when: &str) {
    if tail_mode() != OFF {
        tracing::info!(
            "RASSOL send tail {when} frames={frames:.0} shape={} capacity={} empty={} events={} candidates={} lost={} other_busy={} caught_up={} verify={} selected={} completed={}",
            d[TAIL_SHAPE], d[TAIL_ROOM], d[TAIL_EMPTY], d[TAIL_EVENT], d[TAIL_CANDIDATE], d[TAIL_LOST],
            d[TAIL_BUSY], d[TAIL_CAUGHT], d[TAIL_VERIFIED], d[TAIL_SELECTED], d[TAIL_DONE]
        );
    }
    if ADAPTIVE.load(Relaxed) {
        tracing::info!(
            "RASSOL adaptive send {when} frames={frames:.0} no_pair={} guarded={} other_busy={} caught_up={} selected={} changed={}",
            d[NO_PAIR], d[GUARDED], d[OTHER_BUSY], d[CAUGHT_UP], d[JOINED], d[JOINED_SENT]
        );
    }
    if d[PREFIX_SENT] != 0 {
        tracing::info!("RASSOL early prefix {when} frames={frames:.0} changed={} splits={}", d[PREFIX_SENT], d[SPLIT]);
    }
    let per = |n: u64| n as f64 / frames;
    let ms = |us: u64| us as f64 / 1e3 / frames;
    let outside = if d[SUBMITS] == 0 { 0.0 } else { d[OUTSIDE_US] as f64 / 1e3 / d[SUBMITS] as f64 };
    tracing::info!(
        "send as prepared (LARP_SEND_AS_PREPARED={}) {when}: frames={frames:.0} calls={} split_calls={} small_calls={} \
         groups_per_frame={:.2} sent_early_per_frame={:.2} ms_gained_per_frame={:.2} ({}) \
         outside_steps_ms_per_submission={outside:.3} submissions={} plan_check_ms_per_frame={:.3} \
         later_groups_waited_for_flights={} unmatched={}; cut-offs: named_twice={} run={} title_write={} read_refresh={} \
         read_fill={} read_host={} read_copy={} targets_missed={} readback={}; must be zero: order_violations={} \
         sent_with_unsent_dependency={}",
        name(mode()),
        d[CALLS],
        d[SPLIT],
        d[SMALL],
        per(d[GROUPS]),
        per(d[EARLY]),
        ms(d[ADVANCE_US]),
        if mode() == REPORT {
            "upper bound: planned groups' last list prepared to the send"
        } else {
            "early groups on the queue ahead of their call's last"
        },
        d[SUBMITS],
        ms(d[PLAN_US]),
        d[LATER_BLOCKED],
        d[UNMATCHED],
        d[CUT_TWICE],
        d[CUT_RUN],
        d[CUT_TITLE_WRITE],
        d[CUT_READ_REFRESH],
        d[CUT_READ_FILL],
        d[CUT_READ_HOST],
        d[CUT_READ_COPY],
        d[MISSED],
        d[CUT_READBACK],
        d[ORDER_BAD],
        d[DEP_UNSENT],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefix_batch() -> Vec<Summary> {
        (0..32).map(|_| Summary {
            weight: 64, commands: true, host_count: 1, ..Summary::default()
        }).collect()
    }

    #[test]
    fn rassol_send_tail_preserves_prefix_and_order_after_first_actual_fence() {
        let v = prefix_batch();
        let (cuts, _) = planned_cuts(&v, 3, 256, false, || false);
        assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_CANDIDATE);
        let Cuts::Split(mut bounds) = cuts else { unreachable!() };
        assert_eq!(bounds, [0, 8, 16, 32]);
        let mut call = Call {
            mode: LIVE, bounds: bounds.clone(), summaries: v, run_ends: Vec::new(), group: 0,
            last_sent: Some((0, 125)), sends: vec![Instant::now()], begun: None, prepared: Vec::new(),
        };
        let original = bounds.clone();
        let prefix: Vec<_> = (0..bounds[1]).collect();
        for (done, expected) in [(None, TAIL_BUSY), (Some(125), TAIL_CAUGHT), (Some(126), TAIL_CAUGHT),
            (Some(u64::MAX), TAIL_CAUGHT)]
        {
            assert_eq!(try_tail(&mut call, &mut bounds, LIVE, || done), expected);
            assert_eq!(bounds, original);
            assert_eq!(call.bounds, original);
        }
        assert_eq!(try_tail(&mut call, &mut bounds, REPORT, || Some(124)), TAIL_VERIFIED);
        assert_eq!(bounds, original);
        assert_eq!(call.bounds, original);
        for bad in [None, Some((1, 125)), Some((0, 0)), Some((0, u64::MAX))] {
            call.last_sent = bad;
            assert_eq!(try_tail(&mut call, &mut bounds, LIVE, || panic!("invalid first send")), TAIL_LOST);
        }
        call.last_sent = Some((0, 125));
        call.bounds[1] = 9;
        assert_eq!(try_tail(&mut call, &mut bounds, LIVE, || panic!("mismatched plan")), TAIL_LOST);
        call.bounds = original;
        assert_eq!(try_tail(&mut call, &mut bounds, LIVE, || Some(124)), TAIL_SELECTED);
        assert_eq!(bounds, [0, 8, 32]);
        assert_eq!(bounds, call.bounds);
        let order: Vec<_> = prefix.into_iter().chain(bounds[1]..bounds[2]).collect();
        assert_eq!(order, (0..32).collect::<Vec<_>>());
        assert_eq!(try_tail(&mut call, &mut bounds, LIVE, || panic!("no repeated collapse")), TAIL_LOST);
    }

    #[test]
    fn rassol_send_tail_keeps_vetoes_callbacks_and_flight_limit() {
        let mut v = prefix_batch();
        let cuts = Cuts::Split(vec![0, 8, 16, 32]);
        assert_eq!(tail_shape(&cuts, &v, None), TAIL_ROOM);
        assert_eq!(tail_shape(&cuts, &v, Some(32)), TAIL_ROOM);
        assert_eq!(tail_shape(&cuts, &v, Some(33)), TAIL_CANDIDATE);
        for other in [Cuts::Whole, Cuts::Fallback, Cuts::Split(vec![0, 16, 32])] {
            assert_eq!(tail_shape(&other, &v, Some(100)), KEEP);
        }
        let (veto, _) = planned_cuts(&v, 3, 256, false, || true);
        assert_eq!(veto, Cuts::Whole);
        assert_eq!(tail_shape(&veto, &v, Some(100)), KEEP);
        for idx in [8, 15, 16, 31] {
            v[idx].callback = true;
            assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_EVENT);
            v[idx].callback = false;
            v[idx].run = true;
            assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_EVENT);
            v[idx].run = false;
            v[idx].tail_event = true;
            assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_EVENT);
            v[idx].tail_event = false;
            v[idx].title_writes.push((1, 12));
            assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_EVENT);
            v[idx].title_writes.clear();
        }
        v[8].host_count = usize::MAX;
        assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_ROOM);
        v[8].host_count = 0;
        assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_SHAPE);
        v[8].host_count = 1;
        v[..8].iter_mut().for_each(|s| s.commands = false);
        assert_eq!(tail_shape(&cuts, &v, Some(100)), TAIL_EMPTY);
    }

    #[test]
    fn rassol_send_tail_synthetic_plans_preserve_exact_guest_partition() {
        for n in 3..96 {
            for seed in 0..27 {
                let v: Vec<_> = (0..n).map(|i| Summary {
                    weight: 1 + ((i * 193 + n * 79 + seed * 101) % 521) as u64,
                    host_count: 1 + usize::from(i % 11 == 2),
                    commands: true,
                    ..Summary::default()
                }).collect();
                let (cuts, _) = planned_cuts(&v, 3, 256, false, || false);
                if tail_shape(&cuts, &v, Some(1000)) != TAIL_CANDIDATE {
                    continue;
                }
                let Cuts::Split(b) = cuts else { unreachable!() };
                let mut ends = vec![0usize];
                for s in &v {
                    ends.push(ends.last().copied().unwrap() + s.host_count);
                }
                let original = group_lengths(&ends, &b);
                let merged = group_lengths(&ends, &[0, b[1], n]);
                assert_eq!(original[0], merged[0]);
                assert_eq!(original[1] + original[2], merged[1]);
                assert_eq!(merged.iter().sum::<usize>(), *ends.last().unwrap());
            }
        }
    }

    #[test]
    fn rassol_adaptive_limits_to_validated_three_way_splits() {
        let v = prefix_batch();
        let lead = Some(Lead { older: 20, newer: 23, lists: 8 });
        let (mut original, early) = planned_cuts(&v, 3, 256, false, || false);
        assert!(!early);
        assert_eq!(original, Cuts::Split(vec![0, 8, 16, 32]));
        assert_eq!(try_join(&mut original, &v, lead, || Some(19)), JOINED);
        assert_eq!(original, Cuts::Split(vec![0, 16, 32]));
        let Cuts::Split(ref bounds) = original else { unreachable!() };
        let mut ends = vec![0usize];
        for i in 0..v.len() {
            ends.push(ends[i] + 1 + usize::from(i == 12));
        }
        assert_eq!(group_lengths(&ends, bounds), [17, 16]);
        for mut c in [Cuts::Fallback, Cuts::Whole, Cuts::Split(vec![0, 16, 32])] {
            let before = format!("{c:?}");
            assert_eq!(try_join(&mut c, &v, lead, || panic!("no query")), KEEP);
            assert_eq!(format!("{c:?}"), before);
        }
        let (mut early_cuts, advanced) = planned_cuts(&v, 3, 256, true, || false);
        assert!(adjust(&mut early_cuts, &v, advanced, None, lead) == Style::Advanced);
        assert_eq!(early_cuts, Cuts::Split(vec![0, 4, 16, 32]));
        let (mut veto, _) = planned_cuts(&v, 3, 256, false, || true);
        assert_eq!(try_join(&mut veto, &v, lead, || panic!("readback")), KEEP);
        assert_eq!(veto, Cuts::Whole);
    }

    #[test]
    fn rassol_adaptive_cpu_landing_lag_and_other_queues_never_trigger_join() {
        let v = prefix_batch();
        let lead = Lead { older: 41, newer: 44, lists: 9 };
        let mut c = Cuts::Split(vec![0, 8, 16, 32]);
        for seen in [None, Some(Lead { older: 0, ..lead }), Some(Lead { newer: 41, ..lead }),
                     Some(Lead { older: 45, ..lead }), Some(Lead { newer: u64::MAX, ..lead })] {
            assert_eq!(try_join(&mut c, &v, seen, || panic!("no pair")), NO_PAIR);
        }
        for completed in [41, 43, 44, 99, u64::MAX] {
            assert_eq!(try_join(&mut c, &v, Some(lead), || Some(completed)), CAUGHT_UP);
        }
        assert!(!reached(9, 10));
        assert!(reached(10, 10));
        assert!(!reached(u64::MAX, 10));
        assert_eq!(try_join(&mut c, &v, Some(lead), || None), OTHER_BUSY);
        assert_eq!(c, Cuts::Split(vec![0, 8, 16, 32]));
    }

    #[test]
    fn rassol_adaptive_guards_visible_work_and_flight_limit_before_querying() {
        let mut v = prefix_batch();
        let lead = Lead { older: 1, newer: 2, lists: 7 };
        let check = |v: &[Summary], pair| {
            let mut c = Cuts::Split(vec![0, 8, 16, 32]);
            assert_eq!(try_join(&mut c, v, Some(pair), || panic!("no query")), GUARDED);
            assert_eq!(c, Cuts::Split(vec![0, 8, 16, 32]));
        };
        check(&v, Lead { lists: super::super::LATE_MOST - 16, ..lead });
        for i in [7, 8] {
            v[i].commands = false;
            check(&v, lead);
            v[i].commands = true;
            v[i].host_count = 2;
            check(&v, lead);
            v[i].host_count = 1;
        }
        v[0].callback = true;
        check(&v, lead);
        v[0].callback = false;
        v[0].run = true;
        check(&v, lead);
        v[0].run = false;
        v[13].observable = true;
        check(&v, lead);
        v[13].observable = false;
        v[3].title_writes.push((400, 408));
        check(&v, lead);
    }

    #[test]
    fn rassol_prefix_moves_only_the_first_boundary_of_three() {
        let v = prefix_batch();
        let base = Cuts::Split(vec![0, 8, 16, 32]);
        assert_eq!(planned_cuts(&v, 3, 256, false, || false), (base, false));
        let (cuts, changed) = planned_cuts(&v, 3, 256, true, || false);
        assert!(changed);
        let Cuts::Split(bounds) = cuts else { panic!("split expected") };
        assert_eq!(bounds, [0, 4, 16, 32]);
        // Parts before a title's final list share its upload lifetime.
        let mut ends = vec![0];
        for i in 0..32 {
            ends.push(ends[i] + 1 + (i % 3));
        }
        let lengths = group_lengths(&ends, &bounds);
        let mut cursor = 0;
        for (n, pair) in lengths.into_iter().zip(bounds.windows(2)) {
            assert_eq!(cursor, ends[pair[0]]);
            cursor += n;
            assert_eq!(cursor, ends[pair[1]]);
        }
        assert_eq!(cursor, ends[32]);
        assert_eq!(planned_cuts(&v, 2, 256, true, || false), (Cuts::Split(vec![0, 16, 32]), false));
        assert_eq!(planned_cuts(&v[..15], 3, 256, true, || false).1, false);
        assert_eq!(planned_cuts(&v, 3, 4096, true, || unreachable!()), (Cuts::Fallback, false));
        let mut checks = 0;
        assert_eq!(planned_cuts(&v, 3, 256, true, || { checks += 1; true }), (Cuts::Whole, false));
        assert_eq!(checks, 1);
    }

    #[test]
    fn rassol_prefix_no_empty_or_callback_groups() {
        let mut v = prefix_batch();
        for s in &mut v[..8] {
            s.commands = false;
        }
        v[0].commands = true;
        assert!(!planned_cuts(&v, 3, 256, true, || false).1);
        v[5].commands = true;
        assert_eq!(planned_cuts(&v, 3, 256, true, || false), (Cuts::Split(vec![0, 6, 16, 32]), true));
        v[31].callback = true;
        assert!(!planned_cuts(&v, 3, 256, true, || false).1);
        v[31].callback = false;
        v[13].host_count = 0;
        assert!(!planned_cuts(&v, 3, 256, true, || false).1);
        let mut light = prefix_batch();
        for s in &mut light {
            s.weight = 16;
        }
        assert!(!planned_cuts(&light, 3, 256, true, || false).1);
    }

    #[test]
    fn rassol_prefix_checks_the_moved_lists_in_both_directions() {
        let unchanged = |v: &[Summary]| {
            assert_eq!(planned_cuts(v, 3, 256, true, || false), (Cuts::Split(vec![0, 8, 16, 32]), false));
        };
        let mut v = prefix_batch();
        v[5].run = true;
        unchanged(&v);
        v[5].run = false;
        v[0].reads.push((0, 32, 96, K_HOST));
        v[6].title_writes.push((64, 112));
        unchanged(&v);
        for kind in [K_COPY, K_HOST, K_FILL, K_REFRESH] {
            let mut s = prefix_batch();
            s[1].writes.push((1, 200, 300));
            s[4].reads.push((2, 250, 275, kind));
            unchanged(&s);
        }
    }

    #[test]
    fn rassol_city_detached_parts_keep_uploads_and_order() {
        assert!(straight_order(4, &[0, 1, 2, 3]));
        assert!(!straight_order(3, &[0, 1, 2, 1]));
        assert!(!straight_order(3, &[1, 0, 2]));
        assert!(!straight_order(2, &[0, 0]));
        // Every possible partition of a small multipart submission. Never
        // separate earlier parts from their owning title list.
        for mask in 0..128 {
            let ends = [0, 1, 3, 6, 8, 11, 12, 16, 20];
            let mut bounds = vec![0];
            bounds.extend((1..8).filter(|i| mask & (1 << (i - 1)) != 0));
            bounds.push(8);
            let mut runs = 0..20;
            for (n, cut) in group_lengths(&ends, &bounds).into_iter().zip(bounds.windows(2)) {
                let part = runs.by_ref().take(n).collect::<Vec<_>>();
                assert_eq!(part, (ends[cut[0]]..ends[cut[1]]).collect::<Vec<_>>());
            }
            assert!(runs.next().is_none());
        }
    }

    #[test]
    fn rassol_city_worker_sync_and_readback_barriers() {
        let mut sums = [128, 128, 128, 128].map(|weight| Summary { weight, ..Summary::default() });
        sums[1].run = true;
        let Cuts::Split(bounds) = cut_bounds_with(&sums, 3, 256, || false) else { panic!("no safe split") };
        assert!(bounds[1] >= 2);
        assert_eq!(cut_bounds_with(&sums, 3, 256, || true), Cuts::Whole);
        sums[3].run = true;
        assert_eq!(cut_bounds_with(&sums, 3, 256, || false), Cuts::Fallback);
    }

    #[test]
    fn only_heavy_batches_are_split_at_title_list_boundaries() {
        let mut lists = [63, 64, 128].map(|weight| Summary { weight, ..Summary::default() });
        assert_eq!(cut_bounds(&lists, 3), [0, 3]);
        lists[0].weight += 1;
        assert_eq!(cut_bounds(&lists, 3), [0, 1, 2, 3]);
        assert_eq!(cut_bounds(&lists, 2), [0, 2, 3]);
    }

    #[test]
    fn readback_cancels_every_cut_but_only_checks_splittable_calls() {
        let lists = [64, 64, 128].map(|weight| Summary { weight, ..Summary::default() });
        for groups in [2, 3] {
            assert_eq!(cut_bounds_with(&lists, groups, 256, || true), Cuts::Whole);
            assert_eq!(cut_bounds_with(&lists, groups, 512, || unreachable!()), Cuts::Fallback);
        }
        let blocked = [128, 128].map(|weight| Summary { weight, run: true, ..Summary::default() });
        assert_eq!(cut_bounds_with(&blocked, 2, 256, || unreachable!()), Cuts::Fallback);
    }

    #[test]
    fn readback_veto_retains_the_submission_instead_of_returning_it_to_the_caller() {
        let lists = [128, 128].map(|weight| Summary { weight, ..Summary::default() });
        assert_eq!(cut_bounds_with(&lists, 2, 256, || false), Cuts::Split(vec![0, 1, 2]));
        assert_eq!(cut_bounds_with(&lists, 2, 256, || true), Cuts::Whole);
        assert_eq!(cut_bounds_with(&lists, 2, 257, || unreachable!()), Cuts::Fallback);
    }

    #[test]
    fn delayed_cut_consumes_all_targets_already_reached() {
        let mut lists = [65, 64, 64, 66].map(|weight| Summary {
            weight,
            ..Summary::default()
        });
        // The first boundary reaches the quarter but a setup sync blocks it.
        // The next reaches half (rounded down), satisfying both targets.
        lists[1].run = true;
        assert_eq!(cut_bounds(&lists, 3), [0, 2, 4]);
        assert_eq!(cut_bounds(&lists, 2), [0, 2, 4]);
        lists[1].run = false;
        assert_eq!(cut_bounds(&lists, 3), [0, 1, 2, 4]);
    }

    #[test]
    fn duplicate_title_lists_keep_their_single_submission() {
        // The duplicate guard returns before the title lists are inspected.
        let list: This = std::ptr::dangling();
        assert_eq!(plan(&[list, list]).cuts, Cuts::Fallback);
    }

    #[test]
    fn rassol_null_list_has_no_host_runs() {
        let hosts = crate::list::host_lists_of(std::ptr::null());
        let sums = summary(hosts, None, &mut TextureWrites::new(), false);
        assert_eq!((sums.host_count, sums.weight), (0, 0));
    }

    // Same ranges deliberately overlap across distinct owners. Include
    // gaps, empty intervals, and varying numbers of late title writes.
    fn sample_batch(lists: usize, reads: usize, last_write: Option<usize>) -> Vec<Summary> {
        (0..lists).map(|i| {
            let mut s = Summary { weight: 64, ..Summary::default() };
            for j in 0..reads {
                let a = (i * 733 + j * 103) % 4096;
                s.reads.push((1 + i % 4, a, a + j % 8, (j % 4) as u8));
            }
            s.writes.push((i % 5, i * 31, i * 31 + i % 17));
            if last_write.is_some_and(|last| i <= last && (i == last || i % 3 == 0)) {
                s.title_writes.push((i * 11, i * 11 + 12));
            }
            s
        }).collect()
    }

    #[test]
    fn rassol_submission_matches_eager_prefix_at_every_cut() {
        let actual = [(3, 0, 62), (0, 50, 90), (3, 62, 70), (2, 1, 1), (1, 50, 20), (3, 0, 62)];
        for last in std::iter::once(None).chain((0..17).map(Some)) {
            let batch = sample_batch(17, 47, last);
            for stride in [1, 2, 5] {
                let mut eager = Prefix::default();
                let mut planned = Prefix::default();
                let mut start = 0;
                for end in (stride..batch.len()).step_by(stride) {
                    let group = &batch[start..end];
                    let rest = &batch[end..];
                    eager.take(group, true);
                    planned.take_before(group, rest);
                    assert_eq!(rest_reason(&planned, rest), rest_reason(&eager, rest));
                    if rest.iter().any(|s| !s.title_writes.is_empty()) {
                        assert_eq!(planned.read, eager.read);
                    } else if last.is_none() {
                        assert_eq!(planned.read.capacity(), 0);
                    }
                    let mut old = Prefix::default();
                    old.take(group, true);
                    super::super::join_ranges(&mut old.written, actual.iter().map(|&(_, a, b)| (a, b)));
                    super::super::join_copy_ranges(&mut old.by_copy, actual);
                    let sent = Prefix::sent_group(group, rest, actual.into_iter());
                    assert_eq!(sent.written, old.written);
                    assert_eq!(sent.by_copy, old.by_copy);
                    assert_eq!(rest_reason(&sent, rest), rest_reason(&old, rest));
                    start = end;
                }
            }
        }
    }

    #[test]
    #[ignore = "CPU microbenchmark only; run in release with --ignored --nocapture"]
    fn rassol_bench_submission_prefix() {
        use std::hint::black_box;
        // Isolate the read index. Both paths use the same write merging,
        // the same two cut points and identical dependency queries.
        for last in [None, Some(11), Some(31)] {
            let batch = sample_batch(32, 48, last);
            let sample = |eager: bool| {
                let begin = Instant::now();
                for _ in 0..400 {
                    let mut p = Prefix::default();
                    let b = black_box(batch.as_slice());
                    for (start, end) in [(0, 8), (8, 16)] {
                        if eager {
                            p.take(&b[start..end], true);
                        } else {
                            p.take_before(&b[start..end], &b[end..]);
                        }
                        let _ = black_box(rest_reason(&p, &b[end..]));
                        let _ = black_box(&p);
                    }
                }
                begin.elapsed().as_nanos() / 400
            };
            let mut old = [0; 9];
            let mut new = [0; 9];
            for i in 0..9 {
                if i % 2 == 0 {
                    old[i] = sample(true);
                    new[i] = sample(false);
                } else {
                    new[i] = sample(false);
                    old[i] = sample(true);
                }
            }
            old.sort_unstable();
            new.sort_unstable();
            eprintln!("submission prefix last title write {last:?}, eager {} ns, lazy {} ns", old[4], new[4]);
        }
    }

    #[test]
    fn rejects_a_cut_with_a_dependency_in_either_direction() {
        let mut prefix = Prefix::default();
        prefix.take(&[Summary {
            reads: vec![(1, 10, 20, K_REFRESH)],
            writes: vec![(1, 30, 40)],
            ..Summary::default()
        }], true);
        assert_eq!(rest_reason(&prefix, &[Summary { run: true, ..Summary::default() }]), Some(CUT_RUN));
        let write = Summary { title_writes: vec![(19, 22)], ..Summary::default() };
        assert_eq!(rest_reason(&prefix, &[write]), Some(CUT_TITLE_WRITE));
        for (kind, reason) in [(K_REFRESH, CUT_READ_REFRESH), (K_FILL, CUT_READ_FILL), (K_HOST, CUT_READ_HOST), (K_COPY, CUT_READ_COPY)] {
            let read = Summary { reads: vec![(2, 35, 45, kind)], ..Summary::default() };
            assert_eq!(rest_reason(&prefix, &[read]), Some(reason));
        }
        let read = Summary { reads: vec![(1, 35, 45, K_REFRESH), (0, 40, 50, K_HOST)], ..Summary::default() };
        assert_eq!(rest_reason(&prefix, &[read]), None);
    }
}

#[cfg(test)]
pub(crate) fn test_prefix_sent() -> u64 {
    TOTAL[PREFIX_SENT].load(Relaxed)
}
