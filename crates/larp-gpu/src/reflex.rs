//! Reflex (NVIDIA's low latency mode): the driver holds the title's update
//! thread at the start of a game tick until the card can take the frame that
//! tick makes, so the frame's input is read as late as it can be and no
//! frame waits in the queue behind another.
//!
//! The driver needs two things from an application: a call in which it may
//! sleep, just before a frame's simulation reads its input, and markers that
//! say where a frame's simulation, its submission and its present begin and
//! end, each with the frame's number. The title has neither (a console has
//! no such driver), so the layer gives both from what it knows of the
//! title's frame:
//!
//! - The sleep and the simulation's markers stand around the title's
//!   in-game tick (`larp_game::hooks::Hooks::ingame_tick`), on its update
//!   thread: the tick runs the job graph that reads the pads, updates the
//!   game, then waits for the render thread and builds the frame's draws.
//! - The submission begins where the title's submit thread begins a frame
//!   (the origin event, [`crate::frame`]) and ends at its present; the
//!   present's markers stand around the layer's present of it. With frame
//!   generation that is where the frame is handed over: the driver puts the
//!   number on the swap chain's next present, whichever picture that shows.
//!
//! A frame's number is given at its tick and has to stand on its present,
//! which another thread makes a tick or two later. It goes there with the
//! frame, by the three places where the title hands a frame on:
//!
//! - The update thread flips the frame heaps once in the tick, when the
//!   render thread has finished the frame before and before it is let into
//!   this one ([`frame_built`]): the tick's number waits there for the
//!   render thread. A number still waiting from an earlier flip is of a
//!   frame the render thread never began.
//! - The render thread begins a frame by posting its token item to the
//!   submit thread ([`frame_posted`], `Hooks::post_frame_token`): the
//!   number joins a queue in the items' order, or with no number waiting
//!   (a frame no tick built: the loading screen) a new one does.
//! - The submit thread runs that item as the origin event and takes the
//!   queue's oldest number; the present that follows carries it.
//!
//! A tick that builds no frame (a change of the game's state) marks a
//! simulation whose number no present takes.
//!
//! The calls are NVAPI's (`nvapi64.dll`): the driver's own on Windows, and
//! under Proton dxvk-nvapi's, which hands them to vkd3d-proton's low latency
//! device (`VK_NV_low_latency2`). dxvk-nvapi numbers the frames anew in the
//! order it first sees each; vkd3d-proton takes the number 0 as none,
//! expects the presents' numbers to rise, and gives each submission the
//! lowest number of a simulation start above the last present's end. Numbers
//! from one counter, first marked at their ticks and presented in the ticks'
//! order, meet all of it; where frames of ticks and frames of none mix (into
//! and out of the loading screen) a present can come out of order, and
//! vkd3d-proton then leaves it without a number.
//!
//! The mode is asked for ([`set`]: off, on, or on with boost, which also
//! holds the card at its highest clock whatever the load) by the layer's
//! settings, at the start and from its menu while the title runs. What is
//! asked for is given to the driver by the title's thread that next comes
//! to a tick, an origin event or a present, so these calls are first made
//! where the host device is sure to be there. Under Proton NVAPI is not
//! loaded at all while the mode stays off; on Windows the driver profile
//! has loaded it before the device (`crate::nvprofile`).

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

use windows::core::Interface;

/// NVAPI's functions, by their numbers for `nvapi_QueryInterface`.
const INITIALIZE: u32 = 0x0150_E828;
const SET_SLEEP_MODE: u32 = 0xAC1C_A9E0;
const SLEEP: u32 = 0x852C_D1D2;
const SET_LATENCY_MARKER: u32 = 0xD998_4C05;

/// `NV_SET_SLEEP_MODE_PARAMS_V1`.
#[repr(C)]
struct SleepMode {
    version: u32,
    low_latency: u8,
    boost: u8,
    /// The shortest frame the driver's sleep allows, 0 for no limit.
    minimum_interval_us: u32,
    use_markers: u8,
    use_min_queue_time: u8,
    reserved: [u8; 30],
}

/// `NV_LATENCY_MARKER_PARAMS_V1`.
#[repr(C)]
struct Marker {
    version: u32,
    frame: u64,
    kind: u32,
    reserved0: u64,
    reserved: [u8; 56],
}

const _: () = assert!(size_of::<SleepMode>() == 44 && size_of::<Marker>() == 88);

/// A structure's version word: its size, and version 1 above it.
pub(crate) const fn version<T>() -> u32 {
    size_of::<T>() as u32 | 1 << 16
}

/// `NV_LATENCY_MARKER_TYPE`.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    SimulationStart = 0,
    SimulationEnd = 1,
    SubmitStart = 2,
    SubmitEnd = 3,
    PresentStart = 4,
    PresentEnd = 5,
}

struct Api {
    /// The host device (it lives as long as the process), as NVAPI takes it.
    device: usize,
    set_sleep_mode: unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32,
    sleep: unsafe extern "C" fn(*mut c_void) -> i32,
    marker: unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32,
}

/// What the driver's low latency mode is asked to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    On = 1,
    /// On, and the card held at its highest clock.
    Boost = 2,
}

/// NVAPI's calls, or why there are none; looked for when the mode is first
/// asked to be on.
static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// The mode asked for, the one last given to the driver (`NONE` before the
/// first), and whether the driver has the mode on.
static WANTED: AtomicU8 = AtomicU8::new(Mode::On as u8);
static GIVEN: AtomicU8 = AtomicU8::new(NONE);
static ACTIVE: AtomicBool = AtomicBool::new(false);
const NONE: u8 = u8::MAX;

/// Asks for `mode`, from any thread at any time.
pub fn set(mode: Mode) {
    WANTED.store(mode as u8, Relaxed);
}

/// For the settings menu: how the mode stands now.
pub fn status() -> String {
    let wanted = WANTED.load(Relaxed);
    if crate::xefg::on() && !reflex_with_xefg() {
        return if wanted != Mode::Off as u8 {
            "Paused while XeSS frame generation uses Intel XeLL.".to_owned()
        } else {
            String::new()
        };
    }
    if GIVEN.load(Relaxed) != wanted {
        return "Given to the driver at the title's next frame.".to_owned();
    }
    match API.get() {
        Some(Err(why)) if wanted != Mode::Off as u8 => format!("Not there: {why}."),
        _ if wanted != Mode::Off as u8 && !ACTIVE.load(Relaxed) => "The driver refused the mode.".to_owned(),
        _ => String::new(),
    }
}

/// `LARP_REFLEX_WITH_XEFG=1` overrides the automatic pause of NVAPI Reflex while
/// Intel XeSS Frame Generation (which runs its own XeLL pacer and doubles DXGI
/// presents) is active.
fn reflex_with_xefg() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_REFLEX_WITH_XEFG").is_some_and(|v| v == "1"))
}

/// Where the calls go: Streamline's where it is set up
/// (`crate::streamline`: DLSS frame generation needs Reflex to go through
/// it), else NVAPI's.
#[derive(Clone, Copy)]
enum Backend {
    Nvapi(&'static Api),
    Streamline,
}

/// Effective Reflex mode:
/// - While Intel XeSS FG is active (running its own XeLL pacer on a proxy swap
///   chain), pause raw NVAPI Reflex so the two sleepers do not fight over
///   mismatched DXGI present counts (#224).
/// - While NVIDIA DLSS Frame Generation through Streamline is enabled, promote
///   `Off` to `On` because DLSS-G requires Reflex.
fn wanted_now() -> u8 {
    let wanted = WANTED.load(Relaxed);
    if crate::xefg::on() && !reflex_with_xefg() {
        if wanted != Mode::Off as u8 {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::info!(
                    "Reflex: paused while XeSS frame generation uses Intel XeLL (set LARP_REFLEX_WITH_XEFG=1 to force both)"
                );
            }
        }
        return Mode::Off as u8;
    }
    if wanted == Mode::Off as u8 && crate::streamline::active() && crate::dlssfg::dlss_wanted() {
        Mode::On as u8
    } else {
        wanted
    }
}

/// The calls while the mode is on. A change of what is asked for is given
/// to the driver first.
fn api() -> Option<Backend> {
    let wanted = wanted_now();
    if GIVEN.load(Relaxed) != wanted {
        give(wanted);
    }
    if !ACTIVE.load(Relaxed) {
        return None;
    }
    if crate::streamline::active() {
        return Some(Backend::Streamline);
    }
    API.get()?.as_ref().ok().map(Backend::Nvapi)
}

/// The frame the present being made carries (0: none), for its constants
/// (`crate::dlssfg`, with Streamline).
static PRESENTING: AtomicU64 = AtomicU64::new(0);

pub(crate) fn presenting_frame() -> u64 {
    PRESENTING.load(Relaxed)
}

/// Gives the mode asked for to the driver: one thread at a time.
#[cold]
fn give(wanted: u8) {
    static GIVING: Mutex<()> = Mutex::new(());
    let _one = GIVING.lock().unwrap_or_else(PoisonError::into_inner);
    if GIVEN.load(Relaxed) == wanted {
        return;
    }
    let on = wanted != Mode::Off as u8;
    if crate::streamline::active() {
        // Through Streamline, whose markers DLSS-G needs whatever the mode:
        // they are given with the mode off too.
        let given = crate::streamline::reflex_mode(u32::from(wanted));
        if given {
            tracing::info!(
                mode = ?[Mode::Off, Mode::On, Mode::Boost][usize::from(wanted.min(2))],
                "Reflex: through Streamline; the update thread sleeps before each game tick as it says"
            );
        } else {
            tracing::warn!("Reflex: Streamline refused the mode; no sleep and no markers");
        }
        ACTIVE.store(given, Relaxed);
        GIVEN.store(wanted, Relaxed);
        return;
    }
    // Off with NVAPI never loaded: nothing to tell the driver.
    let api = if on { Some(API.get_or_init(load)) } else { API.get() };
    let active = match api {
        None => false,
        Some(Err(why)) => {
            if on {
                tracing::info!("Reflex: not available: {why}");
            }
            false
        }
        Some(Ok(api)) => {
            let boost = wanted == Mode::Boost as u8;
            let mut mode = SleepMode {
                version: version::<SleepMode>(),
                low_latency: u8::from(on),
                boost: u8::from(boost),
                minimum_interval_us: 0,
                use_markers: 1,
                use_min_queue_time: 0,
                reserved: [0; 30],
            };
            // SAFETY: the host device and a structure of the version it
            // names. The mode is the device's: a swap chain made later
            // takes it.
            let status = unsafe { (api.set_sleep_mode)(api.device as *mut c_void, &mut mode) };
            if status != 0 {
                tracing::warn!(status, "Reflex: NvAPI_D3D_SetSleepMode refused the low latency mode (status -3: the driver has none)");
                false
            } else if on {
                tracing::info!(
                    boost,
                    "Reflex: low latency mode on; the update thread sleeps before each game tick for as long as the driver says"
                );
                true
            } else {
                tracing::info!("Reflex: low latency mode off");
                false
            }
        }
    };
    ACTIVE.store(active, Relaxed);
    GIVEN.store(wanted, Relaxed);
}

/// NVAPI's one export, which takes a function's number and returns the
/// function or null.
pub(crate) type Query = unsafe extern "C" fn(u32) -> *mut c_void;

/// NVAPI (`nvapi64.dll`), loaded and initialised: its export, for this
/// module's calls and the driver profile's (`crate::nvprofile`). `Err`
/// where the library or its driver is not there.
pub(crate) fn interface() -> Result<Query, String> {
    static QUERY: OnceLock<Result<Query, String>> = OnceLock::new();
    QUERY
        .get_or_init(|| {
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
            // SAFETY: a terminated name.
            let module = unsafe { LoadLibraryW(name.as_ptr()) };
            if module.is_null() {
                return Err("no nvapi64.dll: the card's driver is not NVIDIA's".into());
            }
            // SAFETY: a loaded module and a terminated name.
            let query = unsafe { GetProcAddress(module, c"nvapi_QueryInterface".as_ptr().cast()) }
                .ok_or("nvapi64.dll has no nvapi_QueryInterface")?;
            // SAFETY: the export is of that signature.
            let query: Query = unsafe { std::mem::transmute(query) };
            // SAFETY: as above.
            let initialize = unsafe { query(INITIALIZE) };
            if initialize.is_null() {
                return Err("NVAPI has no NvAPI_Initialize".into());
            }
            // SAFETY: NVAPI's initialisation, which takes nothing.
            let status = unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn() -> i32>(initialize)() };
            if status != 0 {
                return Err(format!("NvAPI_Initialize: status {status}"));
            }
            Ok(query)
        })
        .clone()
}

fn load() -> Result<Api, String> {
    let host = crate::host::host().ok_or("no host device")?;
    if !larp_shader::emit::host_nvidia() {
        return Err("Reflex requires an NVIDIA adapter".to_owned());
    }
    let query = interface()?;
    let find = |id: u32, name: &str| {
        // SAFETY: NVAPI's export ([`Query`]).
        let f = unsafe { query(id) };
        if f.is_null() { Err(format!("NVAPI has no {name}")) } else { Ok(f) }
    };
    // SAFETY: each is NVAPI's function of that number, with its signature
    // from NVAPI's header.
    let (set_sleep_mode, sleep, marker) = unsafe {
        (
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut SleepMode) -> i32>(find(
                SET_SLEEP_MODE,
                "NvAPI_D3D_SetSleepMode",
            )?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(find(SLEEP, "NvAPI_D3D_Sleep")?),
            std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Marker) -> i32>(find(
                SET_LATENCY_MARKER,
                "NvAPI_D3D_SetLatencyMarker",
            )?),
        )
    };
    Ok(Api { device: host.device.as_raw() as usize, set_sleep_mode, sleep, marker })
}

/// The counter the frames' numbers come from (the first is 1).
static LAST: AtomicU64 = AtomicU64::new(0);

fn number() -> u64 {
    LAST.fetch_add(1, Relaxed) + 1
}

/// The frame of the tick being run (only the update thread ticks), and the
/// last one whose heaps flipped.
static TICK: AtomicU64 = AtomicU64::new(0);
static FLIPPED: AtomicU64 = AtomicU64::new(0);

/// The frame the update thread has built and the render thread has not
/// begun, 0 for none.
static BUILT: AtomicU64 = AtomicU64::new(0);

/// A frame's number, and whether a tick gave it.
type Frame = (u64, bool);

/// Frames whose token item the render thread has posted and the submit
/// thread has not run, oldest first, and the frame the submit thread is in.
#[derive(Default)]
struct Submitting {
    posted: VecDeque<Frame>,
    current: Option<Frame>,
}

/// The render thread ends a frame only when the submit thread has made the
/// present before last (one present is in flight), so more posted frames
/// than this are of items that did not come to the origin event.
const POSTED: usize = 4;

fn submitting() -> std::sync::MutexGuard<'static, Submitting> {
    static SUBMITTING: OnceLock<Mutex<Submitting>> = OnceLock::new();
    SUBMITTING.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Since the last line: sleeps, their microseconds and the longest; presents
/// that carried a tick's number and those that carried their own; built
/// frames the render thread did not begin and posted ones the submit thread
/// did not; calls NVAPI refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static OF_A_TICK: AtomicU64 = AtomicU64::new(0);
static OF_THEIR_OWN: AtomicU64 = AtomicU64::new(0);
static NOT_BEGUN: AtomicU64 = AtomicU64::new(0);
static NOT_RUN: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn mark(api: Backend, frame: u64, kind: Kind) {
    let given = match api {
        Backend::Streamline => crate::streamline::marker(kind as u32, frame),
        Backend::Nvapi(api) => {
            let mut marker = Marker { version: version::<Marker>(), frame, kind: kind as u32, reserved0: 0, reserved: [0; 56] };
            // SAFETY: the host device and a structure of the version it names.
            unsafe { (api.marker)(api.device as *mut c_void, &mut marker) == 0 }
        }
    };
    if !given {
        REFUSED.fetch_add(1, Relaxed);
    }
}

// A tick contains a rendezvous with the renderer. Separate its two sides
// and sample this thread only. Thread times can be quantized, and cycle
// counts are not wall times. Never turn either into estimated wait times.
#[derive(Clone, Copy)]
struct ThreadUse {
    cycles: Option<u64>,
    cpu: Option<u64>,
}

impl ThreadUse {
    fn sample() -> Self {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryThreadCycleTime(thread: windows_sys::Win32::Foundation::HANDLE, cycles: *mut u64) -> i32;
        }
        let mut count = 0u64;
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        let ticks = |v: FILETIME| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime);
        // SAFETY: pseudo-handle for this thread. All outputs live through the calls.
        unsafe {
            let thread = GetCurrentThread();
            let cycles = (QueryThreadCycleTime(thread, &mut count) != 0).then_some(count);
            let success = GetThreadTimes(thread, &mut created, &mut exited, &mut kernel, &mut user);
            let cpu = (success != 0).then(|| (ticks(kernel) + ticks(user)) / 10);
            Self { cycles, cpu }
        }
    }

    fn delta(self, earlier: Self) -> (i64, i64) {
        let diff = |a: Option<u64>, b: Option<u64>| {
            a.zip(b).and_then(|(a, b)| a.checked_sub(b)).map_or(-1, |v| v as i64)
        };
        (diff(self.cycles, earlier.cycles), diff(self.cpu, earlier.cpu))
    }
}

#[derive(Clone, Copy)]
struct TickSample {
    id: u64,
    start: Instant,
    slept_us: u64,
    first: Option<ThreadUse>,
    flip: Option<(u64, ThreadUse)>,
}

impl TickSample {
    fn report(self, elapsed_us: u64, last: ThreadUse) {
        let Some(first) = self.first else { return };
        let (cycles, cpu_us) = last.delta(first);
        let (before_us, after_us, before_cycles, before_cpu_us) = match self.flip {
            Some((time, middle)) if time <= elapsed_us => {
                let (c, us) = middle.delta(first);
                (time as i64, (elapsed_us - time) as i64, c, us)
            }
            _ => (-1, -1, -1, -1),
        };
        tracing::info!(
            "RASSOL tick split tick={} sleep_us={} elapsed_us={elapsed_us} before_us={before_us} after_us={after_us} cycles={cycles} cpu_us={cpu_us} before_cycles={before_cycles} before_cpu_us={before_cpu_us}",
            self.id, self.slept_us
        );
    }
}

#[test]
fn thread_use_does_not_invent_missing_cycles() {
    let a = ThreadUse { cycles: Some(11), cpu: Some(23) };
    let b = ThreadUse { cycles: None, cpu: Some(25) };
    let c = ThreadUse { cycles: Some(41), cpu: Some(23) };
    assert_eq!(b.delta(a), (-1, 2));
    assert_eq!(c.delta(a), (30, 0));
    assert_eq!(a.delta(c), (-1, 0));
    assert_eq!(a.delta(b), (-1, -1));
}

thread_local! {
    static TICK_CLOCK: std::cell::Cell<Option<TickSample>> = const { std::cell::Cell::new(None) };
}

/// Benchmark-only attribution of imported Windows waits in the update tick.
/// No stack walking, title-memory reads, timeouts, retries or locks across
/// host calls. The matching signal is an attempt, not proof of a wake:
/// handles can be shared, auto-reset or signalled by another API.
pub mod update_waits {
    use super::{Instant, TICK_CLOCK};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering::{Acquire, Release}};
    use std::sync::{Mutex, OnceLock};

    pub fn enabled() -> bool {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        *ENABLED.get_or_init(|| super::split_ticks()
            && std::env::var("RASSOL_UPDATE_WAITS").as_deref() == Ok("1"))
    }

    #[derive(Copy, Clone, Debug, Default)]
    pub enum Kind {
        #[default]
        None,
        Sleep,
        SleepEx,
        Yield,
        Single,
        SingleEx,
        Multi,
        MultiEx,
        SignalWait,
    }

    #[derive(Clone, Copy, Default)]
    struct Signal {
        us: u64,
        tid: u32,
        semaphore: bool,
        count: u32,
    }

    struct Watch {
        handle: usize,
        start: Instant,
        attempts: Signal,
    }

    impl Watch {
        fn note(&mut self, now: Instant, handle: usize, tid: u32, semaphore: bool) {
            if handle != self.handle || now < self.start {
                return;
            }
            if self.attempts.count == 0 {
                self.attempts.us = now.duration_since(self.start).as_micros() as u64;
                self.attempts.tid = tid;
                self.attempts.semaphore = semaphore;
            }
            self.attempts.count = self.attempts.count.saturating_add(1);
        }
    }

    // One update thread. Only matching producers try the lock. Dropping
    // instrumentation on contention is always preferable to blocking them.
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

    pub fn watching(handle: usize) -> bool {
        handle != 0 && LIVE.load(Acquire) == handle
    }

    pub fn attempt(handle: usize, tid: u32, semaphore: bool) {
        let now = Instant::now();
        if let Ok(mut slot) = WATCH.try_lock()
            && let Some(watch) = slot.as_mut()
            && watching(handle)
        {
            watch.note(now, handle, tid, semaphore);
        }
    }

    #[derive(Clone, Copy, Default)]
    struct Sample {
        kind: Kind,
        offset: u64,
        us: u64,
        key: usize,
        site: usize,
        ms: u32,
        result: u32,
        signal: Signal,
    }

    #[derive(Clone, Copy, Default)]
    struct Split {
        frame: u64,
        calls: u32,
        before: u64,
        after: u64,
        sleep: u64,
        single: u64,
        multi: u64,
        longest: Sample,
    }

    impl Split {
        fn add(&mut self, frame: u64, before: bool, sample: Sample) {
            if self.frame != frame {
                *self = Self { frame, ..Default::default() };
            }
            self.calls = self.calls.saturating_add(1);
            if !before {
                self.after = self.after.saturating_add(sample.us);
                return;
            }
            self.before = self.before.saturating_add(sample.us);
            match sample.kind {
                Kind::Sleep | Kind::SleepEx | Kind::Yield => self.sleep += sample.us,
                Kind::Single | Kind::SingleEx | Kind::SignalWait => self.single += sample.us,
                Kind::Multi | Kind::MultiEx => self.multi += sample.us,
                Kind::None => (),
            }
            if sample.us > self.longest.us {
                self.longest = sample;
            }
        }
    }

    thread_local! {
        static NESTED: Cell<bool> = const { Cell::new(false) };
        static TOTAL: Cell<Split> = Cell::new(Split::default());
    }

    pub struct Span {
        frame: u64,
        before: bool,
        start: Instant,
        watching: bool,
        sample: Sample,
    }

    pub fn start(kind: Kind, handle: usize, ms: u32, site: usize) -> Option<Span> {
        // Only installed by the HLE module when enabled. Parent waits
        // include any alertable callbacks. Never count them a second time.
        let tick = TICK_CLOCK.get()?;
        if tick.first.is_none() || NESTED.replace(true) {
            return None;
        }
        let start = Instant::now();
        let before = tick.flip.is_none();
        let mut watching = false;
        if before && handle != 0 && handle != usize::MAX && ms != 0
            && let Ok(mut slot) = WATCH.try_lock()
        {
            *slot = Some(Watch { handle, start, attempts: Signal::default() });
            LIVE.store(handle, Release);
            watching = true;
        }
        Some(Span {
            frame: tick.id, before, start, watching,
            sample: Sample {
                kind, key: handle, ms, site,
                offset: start.saturating_duration_since(tick.start).as_micros() as u64,
                ..Default::default()
            },
        })
    }

    impl Span {
        pub fn finish(mut self, result: u32) {
            self.sample.us = self.start.elapsed().as_micros() as u64;
            self.sample.result = result;
            if self.watching {
                LIVE.store(0, Release);
                if let Ok(mut slot) = WATCH.try_lock()
                    && let Some(watch) = slot.take()
                    && watch.start == self.start && watch.handle == self.sample.key
                    && watch.attempts.us <= self.sample.us
                {
                    self.sample.signal = watch.attempts;
                }
            }
            let mut split = TOTAL.get();
            split.add(self.frame, self.before, self.sample);
            TOTAL.set(split);
            NESTED.set(false);
        }
    }

    pub(super) fn report(frame: u64) {
        let s = TOTAL.take();
        if s.frame != frame || s.before + s.after < 100 {
            if frame % 120 == 0 {
                tracing::info!(tick = frame, calls = if s.frame == frame { s.calls } else { 0 },
                    "RASSOL update waits below 100 us");
            }
            return;
        }
        let m = s.longest;
        tracing::info!(
            tick = frame, calls = s.calls, before_us = s.before, after_us = s.after,
            sleep_us = s.sleep, single_us = s.single, multi_us = s.multi,
            longest_us = m.us, offset_us = m.offset, kind = ?m.kind, handle = m.key, site = m.site,
            timeout_ms = m.ms, result = m.result, attempts = m.signal.count,
            first_attempt_us = m.signal.us, producer_tid = m.signal.tid,
            semaphore = m.signal.semaphore,
            "RASSOL update waits"
        );
    }

    #[test]
    fn rassol_update_wait_buckets_and_frame_change() {
        let mut s = Split::default();
        for (before, us, kind) in [(true, 13, Kind::Yield), (true, 18, Kind::SingleEx),
            (false, 700, Kind::Sleep), (true, 16, Kind::Multi)] {
            s.add(4, before, Sample { us, kind, ..Default::default() });
        }
        assert_eq!((s.before, s.after, s.calls), (47, 700, 4));
        assert_eq!((s.sleep, s.single, s.multi, s.longest.us), (13, 18, 16, 18));
        s.add(5, true, Sample { us: 2, kind: Kind::SleepEx, ..Default::default() });
        assert_eq!((s.frame, s.calls, s.before, s.longest.us), (5, 1, 2, 2));
    }

    #[test]
    fn rassol_update_wait_signal_is_only_a_matching_attempt() {
        let now = Instant::now();
        let later = |us| now + std::time::Duration::from_micros(us);
        let mut w = Watch { handle: 10, start: later(20), attempts: Signal::default() };
        w.note(now, 10, 4, false);
        w.note(later(24), 11, 5, true);
        assert_eq!(w.attempts.count, 0);
        w.note(later(25), 10, 6, true);
        w.note(later(28), 10, 7, false);
        assert_eq!((w.attempts.count, w.attempts.tid, w.attempts.us), (2, 6, 5));
        assert!(w.attempts.semaphore);
    }
}

fn split_ticks() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| time_benchmark_ticks() && std::env::var("RASSOL_TICK_TRACE").as_deref() == Ok("1"))
}

fn time_benchmark_ticks() -> bool {
    static BENCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BENCH.get_or_init(|| std::env::var_os("RASSOL_BENCH_DIR").is_some())
}

/// The title's update thread is about to run a game tick: the driver's
/// sleep, then the simulation of a new frame begins.
pub fn tick_begin() {
    crate::host::frame_hint16(0);
    let Some(api) = api() else { return };
    // Numbered first: Streamline's sleep is for the frame about to begin.
    let frame = number();
    let slept;
    {
        let _zone = larp_tracy::zone!("Reflex: the driver's sleep before the game tick");
        let before = Instant::now();
        let slept_ok = match api {
            Backend::Streamline => crate::streamline::reflex_sleep(frame),
            // SAFETY: the host device.
            Backend::Nvapi(api) => unsafe { (api.sleep)(api.device as *mut c_void) == 0 },
        };
        if !slept_ok {
            REFUSED.fetch_add(1, Relaxed);
        }
        slept = before.elapsed().as_micros() as u64;
        crate::host::note_hitch_us(crate::host::HITCH_REFLEX, slept);
        SLEEPS.fetch_add(1, Relaxed);
        SLEPT_US.fetch_add(slept, Relaxed);
        LONGEST_US.fetch_max(slept, Relaxed);
        frame_path::span(frame_path::SLEEP, frame, before, slept);
    }
    TICK.store(frame, Relaxed);
    mark(api, frame, Kind::SimulationStart);
    if time_benchmark_ticks() {
        let first = split_ticks().then(ThreadUse::sample);
        let start = Instant::now();
        TICK_CLOCK.set(Some(TickSample { id: frame, start, slept_us: slept, first, flip: None }));
        frame_path::span(frame_path::TICK, frame, start, 0);
    }
}

/// The game tick [`tick_begin`] opened has returned.
pub fn tick_end() {
    let frame = TICK.swap(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        let sample = if time_benchmark_ticks() { TICK_CLOCK.take() } else { None };
        let sample = sample.filter(|s| s.id == frame);
        let duration = sample.map(|s| s.start.elapsed().as_micros() as u64);
        let last = sample.and_then(|s| s.first).map(|_| ThreadUse::sample());
        mark(api, frame, Kind::SimulationEnd);
        if let (Some(s), Some(us)) = (sample, duration) {
            frame_path::span(frame_path::END, frame, s.start, us);
        }
        if let (Some(s), Some(us), Some(last)) = (sample, duration, last) {
            s.report(us, last);
            if update_waits::enabled() {
                update_waits::report(frame);
            }
        }
        if let Some(us) = duration.filter(|&us| us >= 24_000) {
            tracing::info!(tick = frame, elapsed_us = us, "RASSOL long simulation");
        }
    }
}

/// The update thread flips the frame heaps: the tick it is in has a frame
/// for the render thread. Outside a tick (the title's start and end) and at
/// a tick's second flip, nothing.
pub fn frame_built() {
    let frame = TICK.load(Relaxed);
    if frame != 0 {
        if FLIPPED.swap(frame, Relaxed) != frame {
            if BUILT.swap(frame, Relaxed) != 0 {
                NOT_BEGUN.fetch_add(1, Relaxed);
            }
            frame_path::point(frame_path::BUILT, frame);
            if split_ticks() && let Some(mut sample) = TICK_CLOCK.get().filter(|s| s.id == frame && s.first.is_some()) {
                sample.flip = Some((sample.start.elapsed().as_micros() as u64, ThreadUse::sample()));
                TICK_CLOCK.set(Some(sample));
            }
        }
    }
}

/// The render thread posts a frame's token item, with the token the frame's
/// record has: 0 for a new frame, whose item the submit thread runs as the
/// origin event. A record that has its token is shown again with no origin
/// event; its present takes a number of its own.
pub fn frame_posted(token: u64) {
    crate::host::frame_hint16(1);
    let built = BUILT.swap(0, Relaxed);
    if token != 0 {
        NOT_BEGUN.fetch_add(u64::from(built != 0), Relaxed);
        frame_path::point(frame_path::REPEAT, built);
        return;
    }
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let frame = if built != 0 { (built, true) } else { (number(), false) };
    frame_path::point(if frame.1 { frame_path::POST } else { frame_path::EXTRA }, frame.0);
    let mut submitting = submitting();
    submitting.posted.push_back(frame);
    while submitting.posted.len() > POSTED {
        submitting.posted.pop_front();
        NOT_RUN.fetch_add(1, Relaxed);
    }
}

/// The title's submit thread begins a frame at the origin event: the oldest
/// posted one, or with none posted one of its own.
pub(crate) fn submit_begin() {
    crate::host::frame_hint16(2);
    let Some(api) = api() else { return };
    let frame = {
        let mut submitting = submitting();
        let frame = submitting.posted.pop_front().unwrap_or_else(|| (number(), false));
        submitting.current = Some(frame);
        frame.0
    };
    frame_path::point(frame_path::SUBMIT, frame);
    mark(api, frame, Kind::SubmitStart);
}

/// The title presents: the frame its submission ends and its present
/// begins with, for [`present_end`]; 0 without the mode.
pub(crate) fn present_begin() -> u64 {
    let Some(api) = api() else { return 0 };
    let (frame, ticked) = submitting().current.take().unwrap_or_else(|| (number(), false));
    if ticked { &OF_A_TICK } else { &OF_THEIR_OWN }.fetch_add(1, Relaxed);
    mark(api, frame, Kind::SubmitEnd);
    mark(api, frame, Kind::PresentStart);
    PRESENTING.store(frame, Relaxed);
    frame_path::point(if ticked { frame_path::PRESENT } else { frame_path::UNTICKED }, frame);
    frame
}

/// The present [`present_begin`] opened has been made.
pub(crate) fn present_end(frame: u64) {
    frame_path::point(frame_path::RETURN, frame);
    PRESENTING.store(0, Relaxed);
    if frame != 0
        && let Some(api) = api()
    {
        mark(api, frame, Kind::PresentEnd);
    }
}

/// The log's line of what was counted since the last, while the mode is on.
pub(crate) fn line() {
    if !ACTIVE.load(Relaxed) {
        return;
    }
    let sleeps = SLEEPS.swap(0, Relaxed);
    let slept = SLEPT_US.swap(0, Relaxed);
    if crate::cardzones::times() {
        tracing::info!(
            "RASSOL reflex sleeps={} mean_ms={:.3} peak_ms={:.3} tick={} other={} not_begun={} not_run={} refused={}",
            sleeps, slept as f64 / 1e3 / sleeps.max(1) as f64, LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
            OF_A_TICK.swap(0, Relaxed), OF_THEIR_OWN.swap(0, Relaxed), NOT_BEGUN.swap(0, Relaxed),
            NOT_RUN.swap(0, Relaxed), REFUSED.swap(0, Relaxed),
        );
        return;
    }
    tracing::debug!(
        "Reflex since the last line: {} sleeps before a game tick, {:.1} ms on average, the longest {:.1} ms; presents with a tick's frame number {} and with one of their own {}; built frames the render thread did not begin {} and posted ones the submit thread did not {}; calls refused {}",
        sleeps,
        slept as f64 / 1e3 / sleeps.max(1) as f64,
        LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
        OF_A_TICK.swap(0, Relaxed),
        OF_THEIR_OWN.swap(0, Relaxed),
        NOT_BEGUN.swap(0, Relaxed),
        NOT_RUN.swap(0, Relaxed),
        REFUSED.swap(0, Relaxed),
    );
}

/// Optional, bounded timeline of the title's CPU hand-offs. Only the existing
/// stall watchdog logs it. Producers never wait, allocate, format or call the
/// logger, even if a waiter runs under an unrelated engine lock.
pub mod frame_path {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::{Acquire, Relaxed, Release}};
    use std::time::Instant;

    static CLOCK: OnceLock<Instant> = OnceLock::new();
    const N: usize = 1024;
    static SLOTS: [Slot; N] = [const { Slot::empty() }; N];
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    static LOST: AtomicU64 = AtomicU64::new(0);

    // Called at hook installation, before running the title. No getenv or
    // lazy initialisation from hot paths. No change to a disabled watchdog.
    pub fn configure() {
        if std::env::var_os("RASSOL_BENCH_DIR").is_none()
            || std::env::var("RASSOL_FRAME_PATH").as_deref() != Ok("1")
        {
            return;
        }
        if std::env::var("LARP_STALL_S").ok().and_then(|v| v.parse::<u64>().ok()) == Some(0) {
            tracing::warn!("RASSOL frame path disabled: LARP_STALL_S=0 turns off its background reader");
            return;
        }
        if CLOCK.set(Instant::now()).is_ok() {
            tracing::info!("RASSOL frame path armed (watchdog export, title waits >=2 ms)");
        }
    }

    pub(super) const TICK: u64 = 1;
    pub(super) const BUILT: u64 = 2;
    pub(super) const END: u64 = 3;
    const FLIP: u64 = 4;
    pub(super) const POST: u64 = 5;
    pub(super) const EXTRA: u64 = 6;
    pub(super) const REPEAT: u64 = 7;
    pub(super) const SUBMIT: u64 = 8;
    pub(super) const PRESENT: u64 = 9;
    pub(super) const UNTICKED: u64 = 10;
    pub(super) const RETURN: u64 = 11;
    const WOKE: u64 = 12;
    const TIMEOUT: u64 = 13;
    const INVALID: u64 = 14;
    const HITCH: u64 = 15;
    pub(super) const SLEEP: u64 = 16;
    const NAMES: [&str; 17] = ["-", "tick", "built", "tick_end", "flip", "post", "post_extra",
        "repeat", "submit", "present", "unticked", "present_end", "woke", "timeout", "invalid", "hitch", "sleep"];

    // 'at' is the end of the event in microseconds on the recorder clock.
    // Upper 32 bits of meta: OS thread id. Lower 32: kind, never 0 or MAX.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct Event {
        meta: u64,
        at: u64,
        us: u64,
        id: u64,
        guest: u64,
        a: u64,
        b: u64,
    }

    impl Event {
        fn kind(self) -> u64 { self.meta & u64::from(u32::MAX) }
        fn in_window(self, hitch: Self) -> bool {
            let from = hitch.at.saturating_sub(hitch.us).saturating_sub(80_000);
            self.kind() != HITCH && self.at >= from
                && self.at.saturating_sub(self.us) <= hitch.at.saturating_add(20_000)
        }
    }

    // One nonblocking attempt to reserve an empty slot. The producer's
    // release publishes all six fields. The sole consumer releases the cell
    // only after copying them, so reuse cannot mix two samples.
    struct Slot {
        meta: AtomicU64,
        data: [AtomicU64; 6],
    }

    impl Slot {
        const fn empty() -> Self {
            Self { meta: AtomicU64::new(0), data: [const { AtomicU64::new(0) }; 6] }
        }

        fn put(&self, e: Event) -> bool {
            if self.meta.compare_exchange(0, u64::MAX, Acquire, Relaxed).is_err() {
                return false;
            }
            for (p, value) in self.data.iter().zip([e.at, e.us, e.id, e.guest, e.a, e.b]) {
                p.store(value, Relaxed);
            }
            self.meta.store(e.meta, Release);
            true
        }

        fn take(&self) -> Option<Event> {
            let meta = self.meta.load(Acquire);
            if meta == 0 || meta == u64::MAX {
                return None;
            }
            let [at, us, id, guest, a, b] = self.data.each_ref().map(|p| p.load(Relaxed));
            self.meta.store(0, Release);
            Some(Event { meta, at, us, id, guest, a, b })
        }
    }

    fn emit(clock: &Instant, now: Instant, kind: u64, id: u64, us: u64, a: u64, b: u64) {
        // SAFETY: this reads the calling thread's ID, with no pointer arguments.
        let tid = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        let event = Event {
            meta: (u64::from(tid) << 32) | kind,
            at: now.saturating_duration_since(*clock).as_micros() as u64,
            us, id, guest: crate::frame::current(), a, b,
        };
        if !SLOTS[NEXT.fetch_add(1, Relaxed) % N].put(event) {
            LOST.fetch_add(1, Relaxed);
        }
    }

    #[inline]
    pub(super) fn point(kind: u64, id: u64) {
        if let Some(clock) = CLOCK.get() {
            emit(clock, Instant::now(), kind, id, 0, 0, 0);
        }
    }

    #[inline]
    pub(super) fn span(kind: u64, id: u64, start: Instant, us: u64) {
        if let Some(clock) = CLOCK.get() {
            emit(clock, start + std::time::Duration::from_micros(us), kind, id, us, 0, 0);
        }
    }

    // Invoked at the original call boundary, after flip_ranges. The datestamp
    // is its return. 'built' precedes the HLE part of the same flip.
    #[inline]
    pub fn flip(original: extern "system" fn() -> u64) -> u64 {
        let Some(clock) = CLOCK.get() else { return original() };
        let id = super::TICK.load(Relaxed);
        let start = Instant::now();
        let value = original();
        let end = Instant::now();
        emit(clock, end, FLIP, id, (end - start).as_micros() as u64, 0, 0);
        value
    }

    // Only the actual blocking path, after the 64 spins. Keep one span
    // across retries. A false wait result includes an OS timeout, API failure
    // or the platform fallback sleep, exactly as with the original counters.
    pub struct Fence {
        clock: &'static Instant,
        tick: u64,
        start: Instant,
        misses: u64,
    }

    #[inline]
    pub fn blocking() -> Option<Fence> {
        CLOCK.get().map(|clock| Fence {
            clock, tick: super::TICK.load(Relaxed), start: Instant::now(), misses: 0,
        })
    }

    fn classify(us: u64, woken: bool, invalid: bool, misses: u64) -> Option<(u64, u64)> {
        let kind = if invalid { INVALID } else if woken { WOKE } else { TIMEOUT };
        (us >= 2_000).then(|| (kind, misses.saturating_add(u64::from(!woken))))
    }

    impl Fence {
        #[inline]
        pub fn missed(&mut self) {
            self.misses = self.misses.saturating_add(1);
        }

        pub fn finish(self, expected: u64, woken: bool, invalid: bool) {
            let now = Instant::now();
            let elapsed = (now - self.start).as_micros() as u64;
            if let Some((kind, misses)) = classify(elapsed, woken, invalid, self.misses) {
                emit(self.clock, now, kind, self.tick, elapsed, expected, misses);
            }
        }
    }

    // Use the very instant and interval that produced the hitch warning.
    pub(crate) fn hitch(now: Instant, sequence: u64, epoch_us: u64, dt_us: u32) {
        if let Some(clock) = CLOCK.get() {
            emit(clock, now, HITCH, super::PRESENTING.load(Relaxed), u64::from(dt_us), sequence, epoch_us);
        }
    }

    // Owned by the sole watchdog thread. An extra poll includes work that
    // completed just after Present. The fixed history excludes startup floods.
    #[derive(Default)]
    pub(crate) struct Reader {
        recent: Vec<Event>,
        pending: Vec<Event>,
        evicted: u64,
    }

    impl Reader {
        pub(crate) fn poll(&mut self) {
            let Some(clock) = CLOCK.get() else { return };
            let now = clock.elapsed().as_micros() as u64;
            for e in SLOTS.iter().filter_map(Slot::take) {
                if e.kind() == HITCH {
                    if self.pending.len() < N {
                        self.pending.push(e);
                    } else {
                        LOST.fetch_add(1, Relaxed);
                    }
                } else {
                    self.recent.push(e);
                }
            }
            if !self.pending.is_empty() {
                self.recent.sort_unstable_by_key(|e| e.at);
                let mut i = 0;
                while i < self.pending.len() {
                    let h = self.pending[i];
                    if now.saturating_sub(h.at) < 120_000 {
                        i += 1;
                        continue;
                    }
                    report(&self.recent, h, self.evicted);
                    self.pending.swap_remove(i);
                }
            }
            // Bound retained samples even if the logger is slow. An old
            // context or a dropped sample is explicitly visible in reports.
            let keep = now.saturating_sub(2_000_000);
            self.recent.retain(|e| e.at >= keep);
            if self.recent.len() > N {
                let trim = self.recent.len() - N;
                self.recent.sort_unstable_by_key(|e| e.at);
                drop(self.recent.drain(..trim));
                self.evicted = self.evicted.saturating_add(trim as u64);
            }
        }
    }

    fn report(recent: &[Event], h: Event, evicted: u64) {
        let lost = LOST.load(Relaxed);
        let seq = h.a;
        let oldest = recent.first().map_or(0, |e| h.at.saturating_sub(e.at));
        tracing::info!(
            "RASSOL frame path seq={seq} epoch_us={} dt_us={} id={} guest={} tid={} lost_total={lost} evicted_total={evicted} history_us={oldest}",
            h.b, h.us, h.id, h.guest, h.meta >> 32
        );
        for &e in recent.iter().filter(|e| e.in_window(h)) {
            let rel = i128::from(e.at) - i128::from(h.at);
            let name = NAMES[e.kind() as usize];
            if matches!(e.kind(), WOKE | TIMEOUT | INVALID) {
                tracing::info!(
                    "RASSOL frame wait seq={seq} rel_us={rel} dur_us={} result={name} tick_seen={} guest={} tid={} expected={} timeouts_or_errors={}",
                    e.us, e.id, e.guest, e.meta >> 32, e.a, e.b
                );
            } else {
                tracing::info!(
                    "RASSOL frame stage seq={seq} rel_us={rel} dur_us={} stage={name} id={} guest={} tid={}",
                    e.us, e.id, e.guest, e.meta >> 32
                );
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn event(kind: u64, at: u64, us: u64) -> Event {
            Event { meta: 37 << 32 | kind, at, us, id: 713, guest: 88, a: 12, b: 34 }
        }

        #[test]
        fn frame_path_never_overwrites_an_unread_or_partly_written_event() {
            let s = Slot::empty();
            let first = event(WOKE, 200_000, 20_000);
            let next = event(POST, 250_000, 0);
            s.meta.store(u64::MAX, Relaxed);
            assert_eq!(s.take(), None);
            assert!(!s.put(next));
            s.meta.store(0, Relaxed);
            assert!(s.put(first));
            assert!(!s.put(next));
            assert_eq!(s.take(), Some(first));
            assert_eq!(s.take(), None);
            assert!(s.put(next));
            assert_eq!(s.take(), Some(next));
        }

        #[test]
        fn frame_path_wait_threshold_counts_intermediate_and_last_false_returns() {
            assert_eq!(classify(1999, false, false, 0), None);
            assert_eq!(classify(2000, true, false, 2), Some((WOKE, 2)));
            assert_eq!(classify(75000, false, false, 2), Some((TIMEOUT, 3)));
            assert_eq!(classify(51000, true, true, 2), Some((INVALID, 2)));
            assert_eq!(classify(25000, false, true, 0), Some((INVALID, 1)));
        }

        #[test]
        fn frame_path_window_keeps_overlapping_waits_and_excludes_other_hitches() {
            let h = event(HITCH, 400_000, 125_000);
            assert!(!h.in_window(h));
            assert!(event(SUBMIT, 195_000, 0).in_window(h));
            assert!(!event(TICK, 194_999, 0).in_window(h));
            assert!(event(WOKE, 435_000, 80_000).in_window(h));
            assert!(!event(WOKE, 435_000, 14_999).in_window(h));
            assert!(event(POST, 0, 0).in_window(event(HITCH, 50, 150)));
        }
    }
}
