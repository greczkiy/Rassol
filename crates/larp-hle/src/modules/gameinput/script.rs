//! Scripted gamepad input, `LARP_INPUT_SCRIPT=<path>`: timed steps that
//! press host pad slot 0's buttons, sticks and triggers, for runs nobody
//! plays. Slot 0 is then always connected: the script's state on top of the
//! host pad there (buttons added, a stick or trigger the script sets taking
//! its value), or the script's alone with none there. The steps run in the
//! poll thread, so a reading is made per change of the merged state.
//!
//! One step a line, `#` starts a comment:
//!
//! ```text
//! <when> <what>
//! <when>: <seconds>s since the process started | f<frame> (frames begun)
//! <what>: press <button> [<ms>]   down, held <ms> (150), up
//!         down <button> | up <button>
//!         stick <l|r> <x> <y>     -1 to 1, up positive; held until the
//!                                 next; 0 0 hands it back to the host
//!         trigger <l|r> <v>       0 to 1; 0 hands it back to the host
//! ```
//!
//! Buttons: A, B, X, Y, MENU, VIEW, UP, DOWN, LEFT, RIGHT, LEFT_SHOULDER,
//! RIGHT_SHOULDER, LEFT_STICK, RIGHT_STICK (any case). Each step happens
//! once, at the first poll at or after its moment; steps due at the same
//! poll happen in file order. A bad line refuses the whole script.

use std::fmt;
use std::time::{Duration, Instant};

use super::{
    A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, MENU, PadState, RIGHT, RIGHT_SHOULDER,
    RIGHT_STICK, Source, UP, VIEW, X, Y,
};

const BUTTONS: [(&str, u32); 14] = [
    ("A", A),
    ("B", B),
    ("X", X),
    ("Y", Y),
    ("MENU", MENU),
    ("VIEW", VIEW),
    ("UP", UP),
    ("DOWN", DOWN),
    ("LEFT", LEFT),
    ("RIGHT", RIGHT),
    ("LEFT_SHOULDER", LEFT_SHOULDER),
    ("RIGHT_SHOULDER", RIGHT_SHOULDER),
    ("LEFT_STICK", LEFT_STICK),
    ("RIGHT_STICK", RIGHT_STICK),
];

const PRESS: Duration = Duration::from_millis(150);

#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    Seconds(Duration),
    Frame(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Press(u32, Duration),
    Down(u32),
    Up(u32),
    /// Left (0) or right (1), x, y.
    Stick(usize, f32, f32),
    Trigger(usize, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Step {
    when: When,
    what: What,
}

fn button_name(bit: u32) -> &'static str {
    BUTTONS.iter().find(|b| b.1 == bit).map_or("?", |b| b.0)
}

fn side_name(side: usize) -> &'static str {
    if side == 0 { "l" } else { "r" }
}

impl fmt::Display for What {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            What::Press(b, held) => write!(f, "press {} {} ms", button_name(b), held.as_millis()),
            What::Down(b) => write!(f, "down {}", button_name(b)),
            What::Up(b) => write!(f, "up {}", button_name(b)),
            What::Stick(s, x, y) => write!(f, "stick {} {x} {y}", side_name(s)),
            What::Trigger(s, v) => write!(f, "trigger {} {v}", side_name(s)),
        }
    }
}

fn when(word: &str) -> Result<When, String> {
    if let Some(frame) = word.strip_prefix('f') {
        frame
            .parse()
            .map(When::Frame)
            .map_err(|_| format!("bad frame `{word}`"))
    } else if let Some(seconds) = word.strip_suffix('s') {
        seconds
            .parse::<f64>()
            .ok()
            .filter(|s| *s >= 0.0)
            .and_then(|s| Duration::try_from_secs_f64(s).ok())
            .map(When::Seconds)
            .ok_or_else(|| format!("bad time `{word}`"))
    } else {
        Err(format!("`{word}` is no time (`<seconds>s` or `f<frame>`)"))
    }
}

fn button(word: &str) -> Result<u32, String> {
    BUTTONS
        .iter()
        .find(|b| b.0.eq_ignore_ascii_case(word))
        .map(|b| b.1)
        .ok_or_else(|| format!("unknown button `{word}`"))
}

fn side(word: &str) -> Result<usize, String> {
    match word {
        "l" | "L" => Ok(0),
        "r" | "R" => Ok(1),
        _ => Err(format!("`{word}` is neither l nor r")),
    }
}

fn level(word: &str, low: f32) -> Result<f32, String> {
    word.parse::<f32>()
        .ok()
        .filter(|v| (low..=1.0).contains(v))
        .ok_or_else(|| format!("`{word}` is not a number from {low} to 1"))
}

fn what(words: &[&str]) -> Result<What, String> {
    Ok(match words {
        ["press", b] => What::Press(button(b)?, PRESS),
        ["press", b, ms] => {
            let ms = ms
                .parse::<u64>()
                .ok()
                .filter(|&ms| ms > 0)
                .ok_or_else(|| format!("`{ms}` is no hold in milliseconds"))?;
            What::Press(button(b)?, Duration::from_millis(ms))
        }
        ["down", b] => What::Down(button(b)?),
        ["up", b] => What::Up(button(b)?),
        ["stick", s, x, y] => What::Stick(side(s)?, level(x, -1.0)?, level(y, -1.0)?),
        ["trigger", s, v] => What::Trigger(side(s)?, level(v, 0.0)?),
        _ => return Err("not a step (press, down, up, stick, trigger)".into()),
    })
}

/// The steps of a script, or the first bad line (from 1) and what is wrong.
fn parse(text: &str) -> Result<Vec<Step>, (usize, String)> {
    let mut steps = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default();
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        let step = when(first).and_then(|when| what(rest).map(|what| Step { when, what }));
        steps.push(step.map_err(|e| (i + 1, e))?);
    }
    Ok(steps)
}

// Only active for a new, empty control directory and an explicit script.
// The host creates the start flag after the renderer has reported the world.
// Only the isolated v5 road test feeds these events. A position marker
// arms a right-stick gesture. All phases use the first real input poll as
// origin, never an assumed position on the common wall-clock timeline.
const ROAD_TURNS: u8 = 12;
const ROAD_PHASES: [u64; 4] = [0, 590, 1200, 1790];

#[derive(Default)]
struct RoadTurns {
    index: u8,
    next_phase: usize,
    origin: Option<Instant>,
}

impl RoadTurns {
    fn poll(&mut self, now: Instant, markers: u8) -> Option<(u8, usize, f32)> {
        if self.index >= ROAD_TURNS || markers <= self.index || markers > ROAD_TURNS {
            return None;
        }
        let origin = *self.origin.get_or_insert(now);
        let phase = self.next_phase;
        if now.saturating_duration_since(origin) < Duration::from_millis(ROAD_PHASES[phase]) {
            return None;
        }
        let index = self.index;
        let sign = if index % 2 == 0 { -1.0 } else { 1.0 };
        let x = match phase {
            0 => sign,
            2 => -sign,
            _ => 0.0,
        };
        // At most one step per poll. A late step is still recorded and the
        // benchmark's timing audit will reject a delayed or clipped gesture.
        self.next_phase += 1;
        if self.next_phase == ROAD_PHASES.len() {
            self.next_phase = 0;
            self.origin = None;
            self.index += 1;
        }
        Some((index, phase, x))
    }
}

#[cfg(test)]
mod road_turn_tests {
    use super::*;

    #[test]
    fn only_a_new_marker_begins_a_turn_and_every_phase_has_its_own_poll() {
        let start = Instant::now();
        let mut turns = RoadTurns::default();
        for index in 0..ROAD_TURNS {
            let time = start + Duration::from_secs(u64::from(index) * 5);
            assert_eq!(turns.poll(time, index), None);
            let dir = if index % 2 == 0 { -1.0 } else { 1.0 };
            for (p, x) in [dir, 0.0, -dir, 0.0].into_iter().enumerate() {
                let t = time + Duration::from_millis(ROAD_PHASES[p]);
                if p > 0 {
                    assert_eq!(turns.poll(t - Duration::from_millis(1), index + 1), None);
                }
                assert_eq!(turns.poll(t, index + 1), Some((index, p, x)));
                assert_eq!(turns.poll(t, index + 1), None);
            }
        }
        assert_eq!(turns.poll(start + Duration::from_secs(90), 13), None);
    }

    #[test]
    fn waiting_for_a_marker_never_consumes_the_gesture() {
        let mut turns = RoadTurns::default();
        let t = Instant::now();
        assert_eq!(turns.poll(t, 0), None);
        let late = t + Duration::from_secs(500);
        assert_eq!(turns.poll(late, 1), Some((0, 0, -1.0)));
        assert_eq!(turns.poll(late + Duration::from_secs(2), 1), Some((0, 1, 0.0)));
        assert_eq!(turns.poll(late + Duration::from_secs(3), u8::MAX), None);
    }
}

// Keep filesystem operations and the lifetime watchdog off the poll thread.
struct Bench {
    road: Option<(std::sync::Arc<std::sync::atomic::AtomicU8>, RoadTurns)>,
    signal: std::sync::Arc<std::sync::atomic::AtomicU8>,
    begun: bool,
    continued: bool,
}

impl Bench {
    fn new() -> Option<Self> {
        use std::sync::atomic::{AtomicU8, Ordering::Release};
        let dir = std::path::PathBuf::from(std::env::var_os("RASSOL_BENCH_DIR")?);
        if !dir.is_absolute() || !dir.is_dir() || ["start", "continue", "stop"].iter().any(|k| dir.join(k).exists()) {
            return None;
        }
        let road = std::env::var("RASSOL_V5_TURNS").as_deref() == Ok("1");
        if road && (!option_env!("RASSOL_LOCAL_ROAD_TEST_ROOT")
            .is_some_and(|p| !p.is_empty() && std::path::Path::new(p).is_absolute() && dir.starts_with(p))
            || !dir.join("world").is_file()
            || (0..ROAD_TURNS).any(|i| dir.join(format!("turn-{i}")).exists()))
        {
            return None;
        }
        let markers = road.then(|| std::sync::Arc::new(AtomicU8::new(0)));
        let control = markers.clone();
        let signal = std::sync::Arc::new(AtomicU8::new(0));
        let send = signal.clone();
        std::thread::Builder::new().name("benchmark controls".into()).spawn(move || {
            let since = Instant::now();
            let mut active = false;
            let mut seen = 0u8;
            let paths = if control.is_some() {
                (0..ROAD_TURNS).map(|i| dir.join(format!("turn-{i}"))).collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            while since.elapsed() < Duration::from_secs(720) && !dir.join("stop").is_file() {
                if !active {
                    if dir.join("start").is_file() {
                        active = true;
                        send.store(2, Release);
                    } else if dir.join("continue").is_file() {
                        send.store(1, Release);
                    }
                }
                if active && let Some(control) = &control
                    && paths.get(usize::from(seen)).is_some_and(|p| p.is_file())
                {
                    seen += 1;
                    control.store(seen, Release);
                }
                std::thread::sleep(Duration::from_millis(if active && control.is_some() { 35 } else { 100 }));
            }
            if let Some(control) = control {
                control.store(u8::MAX, Release);
            }
            crate::modules::lifecycle::end_title("benchmark finished", Box::new(|| {}));
        }).ok()?;
        tracing::info!("RASSOL bench armed");
        let road = markers.map(|marker| (marker, RoadTurns::default()));
        Some(Self { road, signal, begun: false, continued: false })
    }
}

/// The host's input with the script's pad on host slot 0.
struct Scripted {
    host: Box<dyn Source>,
    started: Instant,
    bench: Option<Bench>,
    /// Steps still to happen, in file order.
    pending: Vec<Step>,
    buttons: u32,
    /// A press's release: when, and the button.
    releases: Vec<(Instant, u32)>,
    sticks: [Option<(f32, f32)>; 2],
    triggers: [Option<f32>; 2],
}

impl Scripted {
    /// Brings the script up to now: releases first, so a press made in this
    /// poll is seen down by at least one reading.
    fn advance(&mut self) {
        let now = Instant::now();
        let buttons = &mut self.buttons;
        self.releases.retain(|&(at, bit)| {
            let due = at <= now;
            if due {
                *buttons &= !bit;
            }
            !due
        });
        if let Some(b) = self.bench.as_mut().filter(|b| !b.begun) {
            match b.signal.load(std::sync::atomic::Ordering::Acquire) {
                2 => {
                    self.started = now;
                    b.begun = true;
                    tracing::info!("RASSOL bench started");
                }
                1 if !b.continued => {
                    b.continued = true;
                    self.buttons |= A;
                    self.releases.push((now + PRESS, A));
                    tracing::info!("RASSOL bench continue");
                    return;
                }
                _ => return,
            }
        }
        if let Some((markers, road)) = self.bench.as_mut().and_then(|b| b.road.as_mut()) {
            let count = markers.load(std::sync::atomic::Ordering::Acquire);
            if count == u8::MAX {
                self.sticks[1] = None;
                return;
            }
            if let Some((index, phase, x)) = road.poll(now, count) {
                self.sticks[1] = (x != 0.0).then_some((x, 0.0));
                let frame = larp_gpu::frame::current();
                let elapsed = now.saturating_duration_since(self.started).as_millis();
                tracing::info!(
                    "RASSOL bench step stick r {x} 0 frame={frame} elapsed_ms={elapsed} road_turn={index} phase={phase}"
                );
            }
        }
        if self.pending.is_empty() {
            return;
        }
        let elapsed = now.saturating_duration_since(self.started);
        let frame = larp_gpu::frame::current();
        let due = |s: &Step| match s.when {
            When::Seconds(at) => elapsed >= at,
            When::Frame(at) => frame >= at,
        };
        let (due, left): (Vec<Step>, Vec<Step>) =
            std::mem::take(&mut self.pending).into_iter().partition(due);
        self.pending = left;
        for step in due {
            if self.bench.is_some() {
                tracing::info!(frame, elapsed_ms = elapsed.as_millis() as u64, "RASSOL bench step {}", step.what);
            }
            tracing::debug!(
                "input script: frame {frame}, {:.1} s: {}",
                elapsed.as_secs_f64(),
                step.what
            );
            match step.what {
                What::Press(bit, held) => {
                    self.buttons |= bit;
                    self.releases.push((now + held, bit));
                }
                What::Down(bit) => self.buttons |= bit,
                What::Up(bit) => self.buttons &= !bit,
                What::Stick(s, x, y) => self.sticks[s] = (x != 0.0 || y != 0.0).then_some((x, y)),
                What::Trigger(s, v) => self.triggers[s] = (v != 0.0).then_some(v),
            }
        }
    }

    /// The host pad with the script's state on top.
    fn over(&self, pad: PadState) -> PadState {
        let [(left_x, left_y), (right_x, right_y)] = [
            self.sticks[0].unwrap_or((pad.left_x, pad.left_y)),
            self.sticks[1].unwrap_or((pad.right_x, pad.right_y)),
        ];
        PadState {
            buttons: pad.buttons | self.buttons,
            left_trigger: self.triggers[0].unwrap_or(pad.left_trigger),
            right_trigger: self.triggers[1].unwrap_or(pad.right_trigger),
            left_x,
            left_y,
            right_x,
            right_y,
        }
    }
}

impl Source for Scripted {
    fn pad(&mut self, slot: usize) -> Option<(PadState, u32)> {
        self.host.pad(slot)
    }
    fn pad_is_playstation(&self, slot: usize) -> bool {
        self.host.pad_is_playstation(slot)
    }
    fn apply_script(&mut self, slot_zero: &mut Option<PadState>) -> bool {
        self.advance();
        let physical = if self.bench.is_some() { PadState::default() } else { slot_zero.unwrap_or_default() };
        *slot_zero = Some(self.over(physical));
        self.buttons & B != 0
    }
    fn keys(&mut self) -> Vec<super::KeyState> {
        self.host.keys()
    }
    fn rumbler(&self) -> super::Rumbler {
        self.host.rumbler()
    }
}

/// When the process was created; the script's seconds count from it.
fn process_start() -> Instant {
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    let now = Instant::now();
    // FILETIME: 100 ns units since 1601, 11,644,473,600 s before 1970.
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    let created = Duration::from_nanos(created.saturating_mul(100));
    let since_1601 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        + Duration::from_secs(11_644_473_600);
    let start = since_1601
        .checked_sub(created)
        .filter(|_| ok != 0 && created != Duration::ZERO)
        .and_then(|age| now.checked_sub(age));
    match start {
        Some(start) => start,
        None => {
            tracing::warn!("input script: no process start time; seconds count from now");
            now
        }
    }
}

/// The host's input, with the script `LARP_INPUT_SCRIPT` names played on
/// slot 0; the host's alone when it is unset, unreadable or has a bad line.
pub(super) fn wrap(host: Box<dyn Source>) -> Box<dyn Source> {
    let Some(path) = std::env::var_os("LARP_INPUT_SCRIPT").filter(|p| !p.is_empty()) else {
        return host;
    };
    let path = std::path::PathBuf::from(path);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            tracing::warn!(path = %path.display(), %e, "input script: not read, none is played");
            return host;
        }
    };
    match parse(&text) {
        Ok(steps) => {
            let started = process_start();
            tracing::info!(
                path = %path.display(),
                steps = steps.len(),
                process_age_s = format_args!("{:.1}", started.elapsed().as_secs_f64()),
                "input script: played on pad slot 0, which is connected from now on"
            );
            let bench = Bench::new();
            if std::env::var_os("RASSOL_BENCH_DIR").is_some() && bench.is_none() {
                tracing::warn!("RASSOL bench refused invalid or reused control directory");
                return host;
            }
            Box::new(Scripted {
                host,
                started,
                bench,
                pending: steps,
                buttons: 0,
                releases: Vec::new(),
                sticks: [None; 2],
                triggers: [None; 2],
            })
        }
        Err((line, e)) => {
            tracing::warn!(path = %path.display(), line, "input script: refused, none is played: {e}");
            host
        }
    }
}
