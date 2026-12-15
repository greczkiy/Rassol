//! GPU-016. Bench-only DXGI present queue. The original graphics queue
//! still produces every image and records *all* volatile SL tags. No title
//! list, engine fence, barrier, buffer count or priority is changed.
//!
//! graphics: previous-done wait | tags + final copy | ready | next world ... | next done wait
//! display:                                   wait ready | Present | done
//!
//! This bridge protects every actual Present, including paused and plain
//! frames. It never uses the Vulkan-only nonblocking DLSS-G mode.
use super::{D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE,
            ID3D12CommandQueue, ID3D12Device, ID3D12Fence};
use crate::dlssfg::Generator;
use std::time::{Duration, Instant};

pub(super) fn requested() -> bool {
    // A standalone build must not enter the fixed-profile research path.
    // The test build still requires both explicit runtime switches below.
    option_env!("RASSOL_LOCAL_ROAD_TEST_ROOT").is_some_and(|s| !s.is_empty())
        && std::env::var("RASSOL_DISPLAY_LANE").as_deref() == Ok("1")
        && std::env::var_os("RASSOL_BENCH_DIR").is_some_and(|s| !s.is_empty())
}

fn profile(target: (Generator, u32), sl: bool, intel: bool, warp: bool, owned: bool) -> bool {
    target == (Generator::Dlss, 2) && sl && !intel && !warp && !owned
}

pub(super) fn fits(target: (Generator, u32)) -> bool {
    let owned = ["RASSOL_SL_GUIDES_RESIDENT", "RASSOL_SL_HUDLESS_RESIDENT"]
        .iter().any(|k| std::env::var_os(k).is_some());
    profile(target, crate::streamline::active(), crate::xefg::on() || crate::xefg::presents(),
            crate::framewarp::active(), owned)
}

#[derive(Default)]
struct Sequence {
    sent: u64,
    joined: u64,
    failed: bool,
}

impl Sequence {
    // All operations run under Host::presenter's mutex. Never publish a
    // fence value just because it was reserved.
    fn show(&mut self, signal: impl FnOnce(u64) -> bool, wait: impl FnOnce(u64) -> bool,
            present: impl FnOnce() -> bool, mark: impl FnOnce(u64) -> bool) -> bool {
        if self.failed || self.sent != self.joined || self.sent >= u64::MAX - 1 {
            self.failed = true;
            return false;
        }
        let n = self.sent + 1;
        self.failed = true;
        if !signal(n) || !wait(n) { return false; }
        let ok = present();
        if !mark(n) { return false; }
        self.sent = n;
        self.failed = !ok;
        ok
    }

    fn join(&mut self, completed: u64, wait: impl FnOnce(u64) -> bool) -> bool {
        if self.failed || completed == u64::MAX || completed > self.sent {
            self.failed = true;
            return false;
        }
        if self.joined == self.sent { return true; }
        if completed < self.sent && !wait(self.sent) {
            self.failed = true;
            return false;
        }
        self.joined = self.sent;
        true
    }
}

pub(super) struct Lane {
    pub(super) queue: ID3D12CommandQueue,
    ready: ID3D12Fence,
    done: ID3D12Fence,
    serial: Sequence,
    pending: u64,
}

impl Lane {
    pub(super) fn new(device: &ID3D12Device) -> windows::core::Result<Self> {
        // SAFETY: two dedicated timelines, each signaled by one direct
        // queue. No reuse of application or borrowed Streamline fences.
        unsafe {
            let queue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
            })?;
            let ready = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            let done = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            Ok(Self { queue, ready, done, serial: Sequence::default(), pending: 0 })
        }
    }

    pub(super) fn enter(&mut self, graphics: &ID3D12CommandQueue) -> bool {
        // SAFETY: only wait on a value already enqueued on the other
        // queue. Completed frames need no GPU wait.
        unsafe {
            let completed = self.done.GetCompletedValue();
            if completed < self.serial.sent && self.serial.joined != self.serial.sent {
                self.pending += 1;
            }
            self.serial.join(completed, |n| graphics.Wait(&self.done, n).is_ok())
        }
    }

    pub(super) fn present(&mut self, graphics: &ID3D12CommandQueue, call: impl FnOnce() -> bool) -> bool {
        // SAFETY: all final copy commands have been enqueued on graphics.
        // On failed signal, never wait on the unsubmitted value.
        let ok = unsafe {
            self.serial.show(|n| graphics.Signal(&self.ready, n).is_ok(),
                             |n| self.queue.Wait(&self.ready, n).is_ok(),
                             call, |n| self.queue.Signal(&self.done, n).is_ok())
        };
        let sent = self.serial.sent;
        if ok && (sent == 1 || sent % 120 == 0) {
            tracing::info!(sent, joined = self.serial.joined, pending = self.pending,
                "RASSOL display lane");
        }
        ok
    }

    // Only on a size/format change and shutdown. An incomplete or removed
    // device must not trigger a resize or wait forever.
    pub(super) fn drain(&self) -> bool {
        let start = Instant::now();
        loop {
            // SAFETY: owned fence is still live.
            let n = unsafe { self.done.GetCompletedValue() };
            if n == u64::MAX { return false; }
            if n == self.serial.sent { return true; }
            if n > self.serial.sent || start.elapsed() >= Duration::from_secs(3) { return false; }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        if !self.drain() {
            tracing::error!("RASSOL display lane drain failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn fixed_profile_only() {
        let yes = (Generator::Dlss, 2);
        assert!(profile(yes, true, false, false, false));
        for other in [(Generator::Fsr, 2), (Generator::Dlss, 0), (Generator::Dlss, 1), (Generator::Dlss, 3)] {
            assert!(!profile(other, true, false, false, false));
        }
        for i in 0..4 {
            assert!(!profile(yes, i != 0, i == 1, i == 2, i == 3));
        }
    }

    #[test]
    fn ordered_edges_and_one_join() {
        let seq = RefCell::new(Vec::new());
        let push = |label, n| { seq.borrow_mut().push((label, n)); true };
        let mut s = Sequence::default();
        for n in 1..=4 {
            assert!(s.join(n-1, |_| unreachable!()));
            assert!(s.show(|v|push(1,v), |v|push(2,v), ||push(3,n), |v|push(4,v)));
            assert!(s.join(n-1, |v|push(5,v)));
            assert!(s.join(n-1, |_| unreachable!()));
        }
        assert_eq!(seq.into_inner(), (1..=4).flat_map(|n| (1..=5).map(move |i| (i,n))).collect::<Vec<_>>());
    }

    #[test]
    fn never_wait_for_unsent_value() {
        for failed in 1..=4 {
            let calls = RefCell::new(Vec::new());
            let do_it = |k| { calls.borrow_mut().push(k); failed != k };
            let mut s = Sequence::default();
            assert!(!s.show(|_|do_it(1), |_|do_it(2), ||do_it(3), |_|do_it(4)));
            assert_eq!(s.sent, u64::from(failed == 3));
            assert_eq!(calls.into_inner(), (1..=if failed == 3 { 4 } else { failed }).collect::<Vec<_>>());
            assert!(!s.join(0, |_| unreachable!()));
        }
    }

    #[test]
    fn missing_join_and_device_loss_are_terminal() {
        let good = |s: &mut Sequence| s.show(|_| true, |_| true, || true, |_| true);
        let mut s = Sequence::default();
        assert!(good(&mut s));
        assert!(!good(&mut s));
        assert!(s.failed);
        for n in [0, 2, u64::MAX] {
            let mut s = Sequence::default();
            assert!(good(&mut s));
            assert!(!s.join(n, |_| false));
            assert!(!good(&mut s));
        }
        let mut s = Sequence { sent: u64::MAX-1, joined: u64::MAX-1, failed: false };
        assert!(!good(&mut s));
    }

    #[test]
    fn completed_previous_frame_needs_no_wait() {
        let mut s = Sequence::default();
        for i in 1..=4096 {
            assert!(s.show(|n| n == i, |n| n == i, || true, |n| n == i));
            assert!(s.join(i, |_| unreachable!()));
        }
    }
}

pub(super) static STOPPING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Host is static and normal process shutdown does not run its destructor.
/// Refuse new presents, snapshot the last actually signaled fence, then
/// wait outside the presenter lock. Never create a device on shutdown.
pub(super) fn shutdown() {
    if !requested() { return; }
    STOPPING.store(true, std::sync::atomic::Ordering::Release);
    let Some(Ok(host)) = super::HOST.get() else { return };
    let start = Instant::now();
    let (done, n) = loop {
        if let Ok(p) = host.presenter.try_lock() {
            let Some(lane) = p.as_ref().and_then(|v| v.display.as_ref()) else { return };
            break (lane.done.clone(), lane.serial.sent);
        }
        if start.elapsed() > Duration::from_millis(450) {
            tracing::warn!("RASSOL display lane shutdown lock timeout");
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    loop {
        // SAFETY: the snapshot holds the last display fence.
        let completed = unsafe { done.GetCompletedValue() };
        if completed == n {
            tracing::info!(n, "RASSOL display lane drained");
            return;
        }
        if completed > n || start.elapsed() >= Duration::from_millis(900) {
            tracing::warn!(n, completed, "RASSOL display lane incomplete shutdown");
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}
