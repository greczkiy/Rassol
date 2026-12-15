//! Temporary names for placed buffer views of per-frame memory.
//!
//! A compact descriptor record carries a ring slot and epoch. A slot may
//! be reused after 300 idle frames. Stale records then resolve to no view.
//! Shapes that recur across frames are numbered in the permanent table.

use std::sync::OnceLock;
use std::sync::atomic::{
    AtomicU32, AtomicU64,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
};

use super::{KIND_SHIFT, PLACED, PLACED_ADDRESS_BITS, View};

pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !std::env::var("LARP_VIEW_SHAPES").is_ok_and(|v| matches!(v.trim(), "0" | "off"))
    })
}

pub(super) fn is_name(generation: u32, payload: u64) -> bool {
    generation >> KIND_SHIFT == PLACED
        && (payload >> PLACED_ADDRESS_BITS) as u32 == FRAMED_SHAPE
        && enabled()
}

/// The shape number reserved for records named by the ring (never given to
/// a shape while the switch is set).
pub(super) const FRAMED_SHAPE: u32 = (super::SHAPES - 1) as u32;
const RING_BITS: u32 = 20;
/// The ring starts at 262,144 slots and doubles up to this limit.
const RING: usize = 1 << RING_BITS;
static LIMIT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1 << 18);
const EPOCH_BITS: u32 = PLACED_ADDRESS_BITS - RING_BITS;
const EPOCH_MASK: u64 = (1 << EPOCH_BITS) - 1;
const WRITING: u64 = 1 << EPOCH_BITS;
const FRAME_SHIFT: u32 = EPOCH_BITS + 1;
/// Frames a slot's view must be unused before the slot is taken again.
pub(super) const AGE: u64 = 300;
const PAGE: usize = 1 << 10;
/// A placed view as words: whether unordered, the resource description,
/// the view's description.
const WORDS: usize = 31;

struct Slot {
    /// Last-used frame, write flag, and epoch. Readers update the frame
    /// in the same word that a writer claims when recycling the slot.
    state: AtomicU64,
    words: [AtomicU32; WORDS],
}

impl Slot {
    fn new() -> Self {
        Self {
            state: AtomicU64::new(0),
            words: [const { AtomicU32::new(0) }; WORDS],
        }
    }

    fn write(&self, frame: u64, words: &[u32; WORDS]) -> Option<u64> {
        let state = self.state.load(Acquire);
        let used = state >> FRAME_SHIFT;
        let epoch = (state & EPOCH_MASK) + 1;
        if state & WRITING != 0 || (used != 0 && used + AGE > frame) || epoch > EPOCH_MASK {
            return None;
        }
        self.state
            .compare_exchange(state, state | WRITING, AcqRel, Relaxed)
            .ok()?;
        for (cell, word) in self.words.iter().zip(words) {
            cell.store(*word, Release);
        }
        self.state.store(frame << FRAME_SHIFT | epoch, Release);
        Some(epoch)
    }

    fn read(&self, epoch: u64, frame: u64) -> Option<[u32; WORDS]> {
        if epoch == 0 {
            return None;
        }
        let mut state = self.state.load(Acquire);
        loop {
            if state & (EPOCH_MASK | WRITING) != epoch {
                return None;
            }
            if state >> FRAME_SHIFT >= frame {
                break;
            }
            match self.state.compare_exchange_weak(
                state,
                frame << FRAME_SHIFT | epoch,
                AcqRel,
                Acquire,
            ) {
                Ok(_) => break,
                Err(current) => state = current,
            }
        }
        let words = std::array::from_fn(|i| self.words[i].load(Acquire));
        // A reader can be suspended while a writer recycles the slot.
        // Acquiring any new word also observes that writer's claim.
        (self.state.load(Relaxed) & (EPOCH_MASK | WRITING) == epoch).then_some(words)
    }
}

// RASSOL_PACKED_NAMES=1. A process uses just one table for the entire
// lifetime of its names. Do not mix formats on an allocation failure.
#[inline]
fn packed_names() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("RASSOL_PACKED_NAMES").as_deref() == Ok("1"))
}

const UNORDERED15: u64 = 1 << FRAME_SHIFT;
const FRAME_SHIFT15: u32 = FRAME_SHIFT + 1;
const MAX_FRAME15: u64 = u64::MAX >> FRAME_SHIFT15;
const TAG15: u64 = EPOCH_MASK | WRITING | UNORDERED15;

#[inline]
fn frame15(current: u64) -> Option<u64> {
    // Zero denotes an unused slot. Check before adding to avoid wrapping.
    (current < MAX_FRAME15).then(|| current + 1)
}

// The first cache line holds state and all 14 resource words. The second
// holds the 16 description words. Pair numerically, independent of host
// endianness. Neither field aliases the other or any ordinary memory.
#[repr(C, align(64))]
struct Slot15 {
    state: AtomicU64,
    pairs: [AtomicU64; 15],
}

const _: () = {
    assert!(std::mem::size_of::<Slot15>() == 128);
    assert!(std::mem::align_of::<Slot15>() == 64);
    assert!(FRAME_SHIFT15 == 22 && WORDS == 1 + 2 * 15);
};

impl Slot15 {
    fn new() -> Self {
        Self {
            state: AtomicU64::new(0),
            pairs: [const { AtomicU64::new(0) }; 15],
        }
    }

    fn write(&self, frame: u64, words: &[u32; WORDS]) -> Option<u64> {
        if words[0] > 1 || !(1..=MAX_FRAME15).contains(&frame) {
            return None;
        }
        let state = self.state.load(Acquire);
        let used = state >> FRAME_SHIFT15;
        let epoch = (state & EPOCH_MASK) + 1;
        if state & WRITING != 0 || (used != 0 && used + AGE > frame) || epoch > EPOCH_MASK {
            return None;
        }
        // Claim the full state, including age. A competing reader's newer
        // frame invalidates this exact claim, just as in Slot.
        self.state
            .compare_exchange(state, state | WRITING, AcqRel, Relaxed)
            .ok()?;
        for (pair, &[lo, hi]) in self.pairs.iter().zip(words[1..].as_chunks::<2>().0) {
            pair.store(u64::from(lo) | (u64::from(hi) << 32), Release);
        }
        let tag = epoch | (u64::from(words[0]) << FRAME_SHIFT);
        self.state.store((frame << FRAME_SHIFT15) | tag, Release);
        Some(epoch)
    }

    #[inline]
    fn read(&self, epoch: u64, frame: u64) -> Option<View> {
        // Reject forged epochs before comparing against WRITING or the bit
        // now used for the view type. Neither flag is part of the name.
        if !(1..=EPOCH_MASK).contains(&epoch) || !(1..=MAX_FRAME15).contains(&frame) {
            return None;
        }
        let mut state = self.state.load(Acquire);
        let tag = loop {
            if state & (EPOCH_MASK | WRITING) != epoch {
                return None;
            }
            let tag = state & TAG15;
            if state >> FRAME_SHIFT15 >= frame {
                break tag;
            }
            match self.state.compare_exchange_weak(
                state,
                (frame << FRAME_SHIFT15) | tag,
                AcqRel,
                Acquire,
            ) {
                Ok(_) => break tag,
                Err(current) => state = current,
            }
        };
        let mut resource = [0u32; 14];
        let mut desc = [0u32; 16];
        for (pair, dst) in self.pairs[..7].iter().zip(resource.as_chunks_mut::<2>().0) {
            let bits = pair.load(Acquire);
            *dst = [bits as u32, (bits >> 32) as u32];
        }
        for (pair, dst) in self.pairs[7..].iter().zip(desc.as_chunks_mut::<2>().0) {
            let bits = pair.load(Acquire);
            *dst = [bits as u32, (bits >> 32) as u32];
        }
        // As in Slot, observing even one Release from a later writer via
        // Acquire orders its claim before this final state check. No epoch
        // wraps. Other readers may only advance the frame, never the tag.
        if self.state.load(Relaxed) & TAG15 != tag {
            return None;
        }
        Some(View::Placed(tag & UNORDERED15 != 0, resource, desc))
    }
}

static PAGES15: [OnceLock<Box<[Slot15]>>; RING / PAGE] = [const { OnceLock::new() }; RING / PAGE];

fn page15(n: usize) -> &'static [Slot15] {
    PAGES15[n].get_or_init(|| (0..PAGE).map(|_| Slot15::new()).collect())
}

static PAGES: [OnceLock<Box<[Slot]>>; RING / PAGE] = [const { OnceLock::new() }; RING / PAGE];
static CURSOR: AtomicU64 = AtomicU64::new(0);

fn page(n: usize) -> &'static [Slot] {
    PAGES[n].get_or_init(|| (0..PAGE).map(|_| Slot::new()).collect())
}

fn encode(view: &View) -> Option<[u32; WORDS]> {
    let View::Placed(unordered, resource, desc) = view else {
        return None;
    };
    let mut w = [0u32; WORDS];
    w[0] = u32::from(*unordered);
    w[1..15].copy_from_slice(resource);
    w[15..].copy_from_slice(desc);
    Some(w)
}

fn decode(w: &[u32; WORDS]) -> View {
    let mut resource = [0u32; 14];
    let mut desc = [0u32; 16];
    resource.copy_from_slice(&w[1..15]);
    desc.copy_from_slice(&w[15..]);
    View::Placed(w[0] != 0, resource, desc)
}

fn now() -> u64 {
    crate::frame::current() + 1
}

/// A ring name for `view`:
/// the 40 bits a record holds in the place of the address. None if no slot
/// near the cursor is idle long enough.
pub(super) fn name(view: &View) -> Option<u64> {
    let words = encode(view)?;
    let packed = packed_names();
    // Overflow falls back to normal shape numbering before reserving a slot.
    let now = if packed { frame15(crate::frame::current())? } else { now() };
    for tries in 0..192 {
        // (No idle slot in 64 looks: the ring grows, while it can.)
        if tries > 0 && tries % 64 == 0 {
            let limit = LIMIT.load(Relaxed);
            if limit >= RING {
                break;
            }
            let _ = LIMIT.compare_exchange(limit, limit * 2, Relaxed, Relaxed);
        }
        let idx = CURSOR.fetch_add(1, Relaxed) as usize % LIMIT.load(Relaxed);
        let written = if packed {
            page15(idx / PAGE)[idx % PAGE].write(now, &words)
        } else {
            page(idx / PAGE)[idx % PAGE].write(now, &words)
        };
        if let Some(epoch) = written {
            return Some(epoch << RING_BITS | idx as u64);
        }
    }
    None
}

/// The view ring name `name` (40 bits) names; none if its slot was taken
/// again since.
pub(super) fn view(name: u64) -> Option<View> {
    let idx = (name & (RING as u64 - 1)) as usize;
    let epoch = name >> RING_BITS;
    if packed_names() {
        let slot = PAGES15[idx / PAGE].get()?.get(idx % PAGE)?;
        // Once the counter is exhausted, name() cannot recycle any more
        // slots. Keep existing handles readable without wrapping their age.
        let frame = frame15(crate::frame::current()).unwrap_or(MAX_FRAME15);
        return slot.read(epoch, frame);
    }
    let slot = PAGES[idx / PAGE].get()?.get(idx % PAGE)?;
    Some(decode(&slot.read(epoch, now())?))
}

/// Of each shape hash's place, the top 32 bits of the hash, the number of
/// distinct frames it was seen in (8 bits, saturating) and the low 24 bits
/// of the frame it was last seen in, for [`recurring`].
const SEEN_BITS: u32 = 20;
static SEEN: [AtomicU64; 1 << SEEN_BITS] = [const { AtomicU64::new(0) }; 1 << SEEN_BITS];

/// Distinct frames a shape of per-frame memory must be seen in before it is
/// numbered (`LARP_VIEW_SHAPES_FRAMES`, default 8; 2 was F15's rule). F15:
/// with 2, 15 shapes a frame were numbered, nearly all views of the fed heap
/// whose width and element count vary, seen in two frames and never again.
fn frames_to_number() -> u64 {
    static K: OnceLock<u64> = OnceLock::new();
    *K.get_or_init(|| {
        std::env::var("LARP_VIEW_SHAPES_FRAMES")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|&k| k >= 2)
            .map_or(8, |k| k.min(255))
    })
}

/// Whether the shape whose hash is `h` has been seen in
/// [`frames_to_number`] distinct frames, this one included (and so is
/// numbered as today); notes it seen in this one. A collision of hashes
/// only numbers a shape, or names one more view by the ring.
pub(super) fn recurring(h: u64) -> bool {
    let place = &SEEN[(h >> 8) as usize & ((1 << SEEN_BITS) - 1)];
    let frame = crate::frame::current() & 0xFF_FFFF;
    let mine = h >> 32 << 32;
    let mut was = place.load(Relaxed);
    loop {
        let count = if was >> 32 << 32 != mine {
            1
        } else if was & 0xFF_FFFF == frame {
            (was >> 24) & 0xFF
        } else {
            (((was >> 24) & 0xFF) + 1).min(255)
        };
        match place.compare_exchange_weak(was, mine | count << 24 | frame, Relaxed, Relaxed) {
            Ok(_) => return count >= frames_to_number(),
            Err(now) => was = now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_reads_extend_slot_life_and_recycling_invalidates_the_old_epoch() {
        let slot = Slot::new();
        let first = slot.write(1, &[1; WORDS]).unwrap();
        assert_eq!(slot.read(first, 10), Some([1; WORDS]));
        assert_eq!(slot.write(9 + AGE, &[2; WORDS]), None);
        let second = slot.write(10 + AGE, &[2; WORDS]).unwrap();
        assert_ne!(first, second);
        assert_eq!(slot.read(first, 10 + AGE), None);
        assert_eq!(slot.read(second, 10 + AGE), Some([2; WORDS]));
    }
}

#[cfg(test)]
mod packed_tests {
    use super::*;

    fn pattern(epoch: u64) -> [u32; WORDS] {
        let seed = (epoch as u32).wrapping_mul(0x9e37_79b9);
        let mut words = std::array::from_fn(|i| {
            seed.rotate_left(i as u32) ^ (i as u32).wrapping_mul(0x7f4a_7c15)
        });
        words[0] = (epoch & 1) as u32;
        words
    }

    #[test]
    fn rassol_packed_names_all_bits_and_ages_match_slot() {
        let old = Slot::new();
        let packed = Slot15::new();
        let mut frame = 1;
        for i in 0..(30 * 32 + 64) {
            let mut words = pattern(i as u64);
            if i < 30 * 32 {
                words[1..].fill(0);
                words[1 + i / 32] = 1 << (i % 32);
            } else if i == 30 * 32 {
                words[1..].fill(u32::MAX);
            }
            let view = decode(&words);
            assert_eq!(encode(&view), Some(words));
            let epoch = old.write(frame, &words).unwrap();
            assert_eq!(packed.write(frame, &words), Some(epoch));
            // Touch, refresh, re-read an older frame and check that neither
            // the unordered bit nor the newer age is lost.
            for f in [frame, frame + 11, frame + 7] {
                assert_eq!(old.read(epoch, f), Some(words));
                assert_eq!(packed.read(epoch, f), Some(view.clone()));
            }
            assert_eq!(packed.read(epoch - 1, frame + 50), None);
            assert_eq!(packed.read(epoch | UNORDERED15, frame + 50), None);
            assert_eq!(old.write(frame + 10 + AGE, &words), None);
            assert_eq!(packed.write(frame + 10 + AGE, &words), None);
            frame += 11 + AGE;
        }
    }

    #[test]
    fn rassol_packed_names_bounds_and_exhaustion_never_alias() {
        let slot = Slot15::new();
        assert_eq!(frame15(0), Some(1));
        assert_eq!(frame15(MAX_FRAME15 - 1), Some(MAX_FRAME15));
        assert_eq!(frame15(MAX_FRAME15), None);
        assert_eq!(frame15(u64::MAX), None);
        let words = pattern(1);
        let mut invalid = words;
        invalid[0] = 2;
        assert_eq!(slot.write(1, &invalid), None);
        for bad in [0, MAX_FRAME15 + 1, u64::MAX] {
            assert_eq!(slot.write(bad, &words), None);
        }
        assert_eq!(slot.write(MAX_FRAME15, &words), Some(1));
        assert_eq!(slot.read(1, MAX_FRAME15), Some(decode(&words)));
        for bad in [0, MAX_FRAME15 + 1, u64::MAX] {
            assert_eq!(slot.read(1, bad), None);
        }
        assert_eq!(slot.state.load(Acquire) >> FRAME_SHIFT15, MAX_FRAME15);

        let last = Slot15::new();
        last.state.store((1 << FRAME_SHIFT15) | (EPOCH_MASK - 1), Release);
        assert_eq!(last.write(1 + AGE, &words), Some(EPOCH_MASK));
        assert_eq!(last.write(1 + AGE * 2, &words), None);
        assert_eq!(last.read(EPOCH_MASK, 1 + AGE), Some(decode(&words)));
        let _ = last.state.fetch_or(WRITING, AcqRel);
        for bad in [0, EPOCH_MASK, EPOCH_MASK | WRITING, EPOCH_MASK | UNORDERED15, u64::MAX] {
            assert_eq!(last.read(bad, 1 + AGE), None);
        }
    }

    #[test]
    fn rassol_packed_names_readers_never_accept_a_mixed_epoch() {
        use std::sync::Barrier;
        const READERS: usize = 4;
        const ROUNDS: u64 = 2048;
        let slot = Slot15::new();
        let published = AtomicU64::new(1);
        let start = Barrier::new(READERS + 1);
        let frame = |epoch: u64| 1 + (epoch - 1) * (AGE + 1);
        assert_eq!(slot.write(frame(1), &pattern(1)), Some(1));
        std::thread::scope(|scope| {
            for _ in 0..READERS {
                let _ = scope.spawn(|| {
                    let _ = start.wait();
                    for _ in 0..ROUNDS * 4 {
                        let epoch = published.load(Acquire);
                        if let Some(view) = slot.read(epoch, frame(epoch) + 1) {
                            assert_eq!(encode(&view), Some(pattern(epoch)));
                        }
                    }
                });
            }
            let _ = start.wait();
            for epoch in 2..=ROUNDS {
                let words = pattern(epoch);
                // All readers refresh to exactly one common frame, so only
                // one age CAS can race the writer for this prior epoch.
                let claim = || slot.write(frame(epoch), &words);
                assert_eq!(claim().or_else(claim), Some(epoch));
                published.store(epoch, Release);
                if epoch % 32 == 0 {
                    std::thread::yield_now();
                }
            }
        });
        assert_eq!(slot.read(ROUNDS, frame(ROUNDS) + 1), Some(decode(&pattern(ROUNDS))));
        assert_eq!(slot.read(ROUNDS - 1, frame(ROUNDS)), None);
    }

    #[test]
    #[ignore = "release microbenchmark: --ignored --nocapture --test-threads=1"]
    fn rassol_packed_names_speed() {
        use std::hint::black_box;
        use std::time::Instant;

        #[derive(Clone, Copy, Debug)]
        enum Mode {
            Repeated,
            Refresh,
            Recycle,
        }

        // Same address sequence and returned View for both layouts. Exclude
        // allocation and initialization. Recycle once per eight visits.
        fn timed<const PACKED: bool>(size: usize, mode: Mode) -> f64 {
            const OPS: usize = 1 << 18;
            let old_size = if PACKED { 0 } else { size };
            let new_size = size - old_size;
            let old: Vec<_> = (0..old_size).map(|_| Slot::new()).collect();
            let new: Vec<_> = (0..new_size).map(|_| Slot15::new()).collect();
            let set = |i: usize, f: u64, words: &[u32; WORDS]| {
                if PACKED { new[i].write(f, words) } else { old[i].write(f, words) }
            };
            for i in 0..size {
                assert_eq!(set(i, 1, &pattern(i as u64)), Some(1));
            }
            let changes = [pattern(7), pattern(8)];
            let shift = size.trailing_zeros();
            let start = Instant::now();
            for op in 0..OPS {
                let i = (op * 127) & (size - 1);
                let visit = (op >> shift) as u64;
                let (epoch, f) = match mode {
                    Mode::Repeated => (1, 1),
                    Mode::Refresh => (1, 2 + visit),
                    Mode::Recycle => {
                        let e = 1 + visit / 8;
                        let frame = 1 + (e - 1) * AGE;
                        if visit != 0 && visit % 8 == 0 {
                            assert_eq!(set(i, frame, black_box(&changes[e as usize & 1])), Some(e));
                        }
                        (e, frame)
                    }
                };
                let result = if PACKED {
                    new[i].read(epoch, f)
                } else {
                    old[i].read(epoch, f).map(|words| decode(&words))
                };
                let view = result.expect("live epoch");
                let _ = black_box(&view);
            }
            start.elapsed().as_secs_f64() * 1.0e9 / OPS as f64
        }

        for (size, mode) in [
            (1, Mode::Repeated),
            (256, Mode::Repeated),
            (8192, Mode::Repeated),
            (1024, Mode::Refresh),
            (4096, Mode::Recycle),
        ] {
            let mut old = [0.0; 7];
            let mut new = [0.0; 7];
            for i in 0..old.len() {
                if i % 2 == 0 {
                    old[i] = timed::<false>(size, mode);
                    new[i] = timed::<true>(size, mode);
                } else {
                    new[i] = timed::<true>(size, mode);
                    old[i] = timed::<false>(size, mode);
                }
            }
            old.sort_unstable_by(f64::total_cmp);
            new.sort_unstable_by(f64::total_cmp);
            eprintln!(
                "setnames size={size} mode={mode:?} median_ns original={:.2} packed={:.2} speedup={:.3}x",
                old[3], new[3], old[3] / new[3],
            );
        }
    }
}
