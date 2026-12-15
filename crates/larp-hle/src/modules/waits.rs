//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
#![allow(non_snake_case)]

use super::apu::workers;
use crate::{HleModule, hle_export, runtime};

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from::<false>)
}

// Choose the entry point when registering imports. Regular Sleep calls
// have no audio bookkeeping, TLS lookups or extra timing checks.
#[unsafe(naked)]
extern "system" fn timed_Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from::<true>)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from<const TIMED: bool>(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image()
        .and_then(|base| caller.checked_sub(base))
        .unwrap_or(0);
    // SAFETY: plain wait.
    let sleep = || unsafe { windows_sys::Win32::System::Threading::Sleep(ms) };
    larp_gpu::framewaits::title_sleep(place, ms, || {
        if TIMED {
            workers::timed_sleep(place, ms, sleep);
        } else {
            sleep();
        }
    });
}

// No substitutions unless this is an instrumented local benchmark. Each
// function calls the corresponding system API once, unmodified. Keep both
// the incoming and the outgoing last-error value across instrumentation.
mod probe {
    use super::{hle_export, runtime, sleep_from};
    use larp_gpu::reflex::update_waits::{self, Kind};
    use windows_sys::Win32::Foundation::{GetLastError, HANDLE, SetLastError};
    use windows_sys::Win32::System::Threading as win;

    pub(super) fn exports(timed_audio: bool) -> Vec<crate::HleExport> {
        let mut sleep = hle_export!(Sleep);
        if timed_audio {
            sleep.address = sleep_timed as *const () as usize;
        }
        vec![
            sleep,
            hle_export!(SleepEx),
            hle_export!(SwitchToThread),
            hle_export!(WaitForSingleObject),
            hle_export!(WaitForSingleObjectEx),
            hle_export!(WaitForMultipleObjects),
            hle_export!(WaitForMultipleObjectsEx),
            hle_export!(SignalObjectAndWait),
            hle_export!(ReleaseSemaphore),
            hle_export!(SetEvent),
        ]
    }

    #[inline]
    fn measured(kind: Kind, key: usize, ms: u32, caller: usize, call: impl FnOnce() -> u32) -> u32 {
        // SAFETY: this thread's own error slot. No pointer is dereferenced.
        let incoming = unsafe { GetLastError() };
        let site = runtime::main_image().and_then(|base| caller.checked_sub(base))
            .filter(|&v| v < 1 << 31).unwrap_or(0);
        let span = update_waits::start(kind, key, ms, site);
        // SAFETY: restore the value visible at import entry.
        unsafe { SetLastError(incoming) };
        let result = call();
        if let Some(span) = span {
            // SAFETY: no intervening host call since the operation returned.
            let outgoing = unsafe { GetLastError() };
            span.finish(result);
            // SAFETY: preserve the operation's own thread-local error.
            unsafe { SetLastError(outgoing) };
        }
        result
    }

    // Same Windows x64 entry scheme as Sleep above. The return address is
    // passed in the first unused integer register. No writes to the stack.
    #[unsafe(naked)]
    extern "system" fn Sleep(_ms: u32) {
        core::arch::naked_asm!("mov rdx, [rsp]", "jmp {f}", f = sym sleep::<false>)
    }

    #[unsafe(naked)]
    extern "system" fn sleep_timed(_ms: u32) {
        core::arch::naked_asm!("mov rdx, [rsp]", "jmp {f}", f = sym sleep::<true>)
    }

    extern "system" fn sleep<const TIMED: bool>(ms: u32, caller: usize) {
        measured(Kind::Sleep, 0, ms, caller, || {
            sleep_from::<TIMED>(ms, caller);
            0
        });
    }

    #[unsafe(naked)]
    extern "system" fn SleepEx(_ms: u32, _alertable: i32) -> u32 {
        core::arch::naked_asm!("mov r8, [rsp]", "jmp {f}", f = sym sleep_ex)
    }

    extern "system" fn sleep_ex(ms: u32, alertable: i32, caller: usize) -> u32 {
        // SAFETY: exact Win32 arguments, including the alertable flag.
        measured(Kind::SleepEx, 0, ms, caller, || unsafe { win::SleepEx(ms, alertable) })
    }

    #[unsafe(naked)]
    extern "system" fn SwitchToThread() -> i32 {
        core::arch::naked_asm!("mov rcx, [rsp]", "jmp {f}", f = sym yield_thread)
    }

    extern "system" fn yield_thread(caller: usize) -> i32 {
        // SAFETY: exact Win32 call, including the returned BOOL bits.
        measured(Kind::Yield, 0, 0, caller, || unsafe { win::SwitchToThread() as u32 }) as i32
    }

    #[unsafe(naked)]
    extern "system" fn WaitForSingleObject(_h: HANDLE, _ms: u32) -> u32 {
        core::arch::naked_asm!("mov r8, [rsp]", "jmp {f}", f = sym wait_single)
    }

    extern "system" fn wait_single(h: HANDLE, ms: u32, caller: usize) -> u32 {
        // SAFETY: same host handle and timeout, no second check or retry.
        measured(Kind::Single, h as usize, ms, caller, || unsafe { win::WaitForSingleObject(h, ms) })
    }

    #[unsafe(naked)]
    extern "system" fn WaitForSingleObjectEx(_h: HANDLE, _ms: u32, _alertable: i32) -> u32 {
        core::arch::naked_asm!("mov r9, [rsp]", "jmp {f}", f = sym wait_single_ex)
    }

    extern "system" fn wait_single_ex(h: HANDLE, ms: u32, alertable: i32, caller: usize) -> u32 {
        // SAFETY: same host handle and timeout, with the original alertability.
        measured(Kind::SingleEx, h as usize, ms, caller, || unsafe { win::WaitForSingleObjectEx(h, ms, alertable) })
    }

    // Four or more arguments: no spare register. Don't inspect the handle
    // array or try to reconstruct a return address. Site and key stay zero.
    extern "system" fn WaitForMultipleObjects(n: u32, handles: *const HANDLE, all: i32, ms: u32) -> u32 {
        // SAFETY: only the system API accesses the caller's handle array.
        measured(Kind::Multi, 0, ms, 0, || unsafe { win::WaitForMultipleObjects(n, handles, all, ms) })
    }

    extern "system" fn WaitForMultipleObjectsEx(n: u32, handles: *const HANDLE, all: i32, ms: u32, alertable: i32) -> u32 {
        // SAFETY: only the system API accesses the caller's handle array.
        measured(Kind::MultiEx, 0, ms, 0, || unsafe { win::WaitForMultipleObjectsEx(n, handles, all, ms, alertable) })
    }

    extern "system" fn SignalObjectAndWait(signal: HANDLE, wait: HANDLE, ms: u32, alertable: i32) -> u32 {
        // SAFETY: the combined operation stays one call with the original arguments.
        measured(Kind::SignalWait, wait as usize, ms, 0, || unsafe { win::SignalObjectAndWait(signal, wait, ms, alertable) })
    }

    #[inline]
    fn attempting(h: HANDLE, semaphore: bool) {
        if update_waits::watching(h as usize) {
            // SAFETY: only the calling thread is queried. This observes the
            // attempt before the signal, never the semaphore count or state.
            unsafe {
                let error = GetLastError();
                update_waits::attempt(h as usize, win::GetCurrentThreadId(), semaphore);
                SetLastError(error);
            }
        }
    }

    extern "system" fn ReleaseSemaphore(h: HANDLE, count: i32, previous: *mut i32) -> i32 {
        attempting(h, true);
        // SAFETY: no access to the caller's output outside the original API.
        unsafe { win::ReleaseSemaphore(h, count, previous) }
    }

    extern "system" fn SetEvent(h: HANDLE) -> i32 {
        attempting(h, false);
        // SAFETY: unchanged handle and output.
        unsafe { win::SetEvent(h) }
    }

    #[test]
    fn rassol_update_wait_forward_once_with_original_error() {
        let mut calls = 0;
        let mut visible = 0;
        // SAFETY: only this test thread's error slot, restored before assertions.
        let (result, outgoing) = unsafe {
            let previous = GetLastError();
            SetLastError(87);
            let result = measured(Kind::Single, 0, 0, 0, || {
                calls += 1;
                visible = GetLastError();
                SetLastError(6);
                u32::MAX
            });
            let outgoing = GetLastError();
            SetLastError(previous);
            (result, outgoing)
        };
        assert_eq!((calls, visible, result, outgoing), (1, 87, u32::MAX, 6));
    }
}

pub(crate) fn module() -> HleModule {
    let mut export = hle_export!(Sleep);
    if workers::timing_enabled() {
        export.address = timed_Sleep as *const () as usize;
    }
    HleModule {
        name: "waits",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports: if larp_gpu::reflex::update_waits::enabled() {
            tracing::info!("RASSOL update waits enabled for title imports");
            probe::exports(workers::timing_enabled())
        } else {
            vec![export]
        },
    }
}
