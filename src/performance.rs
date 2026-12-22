use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Timer, TimerMode};

use crate::logging::{info, warn};
use crate::mpv::{Mpv, WeakMpv};
use crate::video::Timings;
use crate::{AppWindow, Phase, Player};

const TICK: Duration = Duration::from_secs(1);
const SLOW_WORK: Duration = Duration::from_millis(20);
const LATE_FACTOR: f64 = 1.75;
const MAX_SLOW_LINES: usize = 10;

#[derive(Clone, Copy)]
pub struct Frame {
    pub timings: Timings,
    /// All of the drawing, with mpv's render and the lock in it.
    pub drawing: Duration,
    /// Until the event loop ran again, which is mostly the buffer swap.
    pub swap: Duration,
}

#[derive(Default)]
struct Frames {
    new: Vec<Frame>,
    gaps: Vec<Duration>,
    redraws: usize,
    slow: usize,
    interrupted: bool,
    last_shown: Option<Instant>,
    usual_gap: Option<Duration>,
}

impl Frames {
    /// Returns a line for the log when the frame came late or took long.
    fn shown(&mut self, at: Instant, frame: Frame) -> Option<String> {
        self.redraws += 1;
        let gap = if frame.timings.new_frame {
            self.new.push(frame);
            self.last_shown.replace(at).map(|last| at - last)
        } else {
            None
        };
        self.gaps.extend(gap);
        let late = gap.zip(self.usual_gap).is_some_and(|(gap, usual)| gap > usual.mul_f64(LATE_FACTOR));
        if !late && frame.drawing + frame.swap < SLOW_WORK {
            return None;
        }
        self.slow += 1;
        (self.slow <= MAX_SLOW_LINES).then(|| {
            format!(
                "slow {}: {}render {:.1}, lock {:.1}, drawing {:.1}, swap {:.1} ms",
                if frame.timings.new_frame { "frame" } else { "redraw" },
                gap.map(|gap| format!("{:.0} ms after the last, ", ms(gap))).unwrap_or_default(),
                ms(frame.timings.render),
                ms(frame.timings.lock),
                ms(frame.drawing),
                ms(frame.swap),
            )
        })
    }

    /// The next gap spans a pause, a seek or a new file, so it says nothing about speed.
    fn interrupt(&mut self) {
        self.last_shown = None;
        self.interrupted = true;
    }

    fn finish(&mut self, elapsed: Duration) -> String {
        let step = |read: fn(&Frame) -> Duration| typical_and_worst(self.new.iter().map(read).collect());
        let line = format!(
            "{} frames in {:.2} s, gap {}, render {}, lock {}, drawing {}, swap {} ms (typical/worst), {} redraws, {} slow{}",
            self.new.len(),
            elapsed.as_secs_f64(),
            typical_and_worst(self.gaps.clone()),
            step(|frame| frame.timings.render),
            step(|frame| frame.timings.lock),
            step(|frame| frame.drawing),
            step(|frame| frame.swap),
            self.redraws,
            self.slow,
            if self.interrupted { ", interrupted" } else { "" },
        );
        *self = Self {
            last_shown: self.last_shown,
            usual_gap: median(&mut self.gaps).or(self.usual_gap),
            ..Default::default()
        };
        line
    }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn median(values: &mut [Duration]) -> Option<Duration> {
    values.sort();
    values.get(values.len() / 2).copied()
}

fn typical_and_worst(mut values: Vec<Duration>) -> String {
    match median(&mut values) {
        Some(typical) => format!("{:.1}/{:.1}", ms(typical), ms(values[values.len() - 1])),
        None => "-".into(),
    }
}

enum Message {
    Second { frames: String, display: String },
    FocusChanged,
}

struct Recorder {
    app: slint::Weak<AppWindow>,
    sender: Sender<Message>,
    frames: Frames,
    renderer: &'static str,
    since: Instant,
    _timer: Timer,
}

thread_local! {
    static RECORDER: RefCell<Option<Recorder>> = const { RefCell::new(None) };
}

fn with_recorder(run: impl FnOnce(&mut Recorder)) {
    RECORDER.with_borrow_mut(|recorder| recorder.as_mut().map(run));
}

pub fn set_enabled(mpv: &Mpv, app: &AppWindow, on: bool) {
    if is_enabled() == on {
        return;
    }
    info!("performance log {}", if on { "on" } else { "off" });
    if !on {
        stop();
        return;
    }
    let (sender, receiver) = channel();
    let mpv = mpv.downgrade();
    // Reading from mpv waits on its core and GPU counters are slow, so neither runs on the UI thread.
    let spawned = std::thread::Builder::new().name("performance log".into()).spawn(move || write_lines(&receiver, &mpv));
    if let Err(err) = spawned {
        warn!("could not start the performance log: {err}");
        return;
    }
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, TICK, || with_recorder(Recorder::tick));
    let recorder = Recorder {
        app: app.as_weak(),
        sender,
        frames: Frames::default(),
        renderer: "",
        since: Instant::now(),
        _timer: timer,
    };
    RECORDER.set(Some(recorder));
}

pub fn stop() {
    RECORDER.set(None);
}

pub fn is_enabled() -> bool {
    RECORDER.with_borrow(Option::is_some)
}

pub fn frame_shown(frame: Frame) {
    with_recorder(|recorder| {
        recorder.renderer = frame.timings.renderer;
        if let Some(line) = recorder.frames.shown(Instant::now(), frame) {
            info!("{line}");
        }
    });
}

pub fn interrupted() {
    with_recorder(|recorder| recorder.frames.interrupt());
}

pub fn focus_changed() {
    with_recorder(|recorder| {
        let _ = recorder.sender.send(Message::FocusChanged);
    });
}

impl Recorder {
    fn tick(&mut self) {
        let Some(app) = self.app.upgrade() else { return };
        let player = app.global::<Player>();
        let focused = app.window().with_winit_window(|window| window.has_focus()).unwrap_or(false);
        let frames = self.frames.finish(self.since.elapsed());
        self.since = Instant::now();
        let playing_video = player.get_phase() == Phase::Playing
            && !player.get_paused()
            && !player.get_ended()
            && !player.get_audio_only();
        if playing_video {
            let frames = format!("{}: {frames}", if focused { "focused" } else { "not focused" });
            let _ = self.sender.send(Message::Second { frames, display: describe_display(&app, self.renderer) });
        }
    }
}

fn describe_display(app: &AppWindow, renderer: &str) -> String {
    let window = app.window();
    let size = window.size();
    let monitor = window
        .with_winit_window(|window| window.current_monitor())
        .flatten()
        .map(|monitor| {
            format!(
                "screen {} {}x{} at {:.0} Hz, {:.0}% scaling",
                monitor.name().unwrap_or_default(),
                monitor.size().width,
                monitor.size().height,
                f64::from(monitor.refresh_rate_millihertz().unwrap_or(0)) / 1000.0,
                monitor.scale_factor() * 100.0,
            )
        })
        .unwrap_or_else(|| "unknown screen".into());
    format!(
        "{monitor}, window {}x{}{}{}, {renderer}",
        size.width,
        size.height,
        if window.is_fullscreen() { " fullscreen" } else { "" },
        if window.is_minimized() { " minimized" } else { "" },
    )
}

fn write_lines(receiver: &Receiver<Message>, mpv: &WeakMpv) {
    let read = |name: &str| mpv.upgrade().and_then(|mpv| mpv.get_string(name)).unwrap_or_else(|| "unknown".into());
    let mut last_setup = String::new();
    #[cfg(windows)]
    let mut gpu = gpu::Usage::open();
    for message in receiver {
        match message {
            Message::FocusChanged => {
                #[cfg(windows)]
                if let Some(gpu) = &mut gpu {
                    gpu.restart();
                }
            }
            Message::Second { frames, display } => {
                let setup = format!(
                    "{display}, video {}x{} at {} fps, decoder {}",
                    read("video-params/w"),
                    read("video-params/h"),
                    read("container-fps"),
                    read("hwdec-current"),
                );
                if setup != last_setup {
                    info!("setup: {setup}");
                    last_setup = setup;
                }
                info!(
                    "{frames}, mpv dropped {} and delayed {} so far, decoder dropped {}",
                    read("frame-drop-count"),
                    read("vo-delayed-frame-count"),
                    read("decoder-frame-drop-count"),
                );
                #[cfg(windows)]
                if let Some(line) = gpu.as_mut().and_then(gpu::Usage::due_line) {
                    info!("{line}");
                }
            }
        }
    }
}

#[cfg(windows)]
mod gpu {
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW,
        PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };
    use windows::core::{PCWSTR, w};

    use crate::diagnostics::program_name;
    use crate::logging::warn;

    const EVERY: Duration = Duration::from_secs(5);
    const AFTER_FOCUS_CHANGE: Duration = Duration::from_secs(1);
    const SHOWN: usize = 6;
    // PDH_CSTATUS_VALID_DATA and PDH_CSTATUS_NEW_DATA, anything above is an error.
    const LAST_GOOD_STATUS: u32 = 1;

    /// Windows' own GPU counters. Each reading covers the time since the one before.
    pub struct Usage {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        since: Instant,
        due: Instant,
    }

    impl Usage {
        pub fn open() -> Option<Self> {
            let mut query = PDH_HQUERY::default();
            let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
            if status != 0 {
                warn!("GPU use can't be logged, opening the counters failed ({status:#x})");
                return None;
            }
            let mut usage = Self { query, counter: PDH_HCOUNTER::default(), since: Instant::now(), due: Instant::now() };
            let path = w!("\\GPU Engine(*)\\Utilization Percentage");
            let status = unsafe { PdhAddEnglishCounterW(query, path, 0, &mut usage.counter) };
            if status != 0 {
                warn!("GPU use can't be logged, this system has no such counter ({status:#x})");
                return None;
            }
            usage.restart();
            Some(usage)
        }

        pub fn restart(&mut self) {
            unsafe { PdhCollectQueryData(self.query) };
            self.since = Instant::now();
            self.due = self.since + AFTER_FOCUS_CHANGE;
        }

        pub fn due_line(&mut self) -> Option<String> {
            if Instant::now() < self.due {
                return None;
            }
            unsafe { PdhCollectQueryData(self.query) };
            let covered = self.since.elapsed();
            self.since = Instant::now();
            self.due = self.since + EVERY;
            Some(describe(&self.read(), covered))
        }

        fn read(&self) -> Vec<(String, f64)> {
            let (mut size, mut count) = (0, 0);
            let status = unsafe { PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
            if status != PDH_MORE_DATA {
                return Vec::new();
            }
            // u64 for the alignment. The names are stored in the same buffer, after the items.
            let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
            let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let status =
                unsafe { PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) };
            if status != 0 {
                return Vec::new();
            }
            unsafe { std::slice::from_raw_parts(items, count as usize) }
                .iter()
                .filter(|item| item.FmtValue.CStatus <= LAST_GOOD_STATUS)
                .filter_map(|item| Some((unsafe { item.szName.to_string() }.ok()?, unsafe { item.FmtValue.Anonymous.doubleValue })))
                .collect()
        }
    }

    impl Drop for Usage {
        fn drop(&mut self) {
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    #[derive(Debug, PartialEq)]
    pub struct Engine<'a> {
        pub pid: u32,
        pub adapter: &'a str,
        pub number: &'a str,
        pub kind: &'a str,
    }

    pub fn parse_engine(instance: &str) -> Option<Engine<'_>> {
        let (pid, rest) = instance.strip_prefix("pid_")?.split_once('_')?;
        let (adapter, engine) = rest.split_once("_eng_")?;
        let (number, kind) = engine.split_once("_engtype_")?;
        Some(Engine { pid: pid.parse().ok()?, adapter, number, kind })
    }

    fn describe(readings: &[(String, f64)], covered: Duration) -> String {
        let mut users: Vec<(Engine, f64)> =
            readings.iter().filter_map(|(name, percent)| Some((parse_engine(name)?, *percent))).collect();
        users.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut totals: HashMap<(&str, &str, &str), f64> = HashMap::new();
        for (engine, percent) in &users {
            *totals.entry((engine.adapter, engine.number, engine.kind)).or_default() += percent;
        }
        let busiest = totals
            .into_iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|((_, number, kind), percent)| format!("{kind} {number} at {percent:.0}%"))
            .unwrap_or_else(|| "unknown".into());
        let top: Vec<String> = users
            .iter()
            .take(SHOWN)
            .filter(|(_, percent)| *percent >= 1.0)
            .map(|(engine, percent)| {
                let program = program_name(engine.pid).unwrap_or_else(|| "unknown program".into());
                format!("{program} ({}) {} {} {percent:.0}%", engine.pid, engine.kind, engine.number)
            })
            .collect();
        format!("GPU over {:.1} s: busiest engine {busiest}. Top users: {}", covered.as_secs_f64(), top.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(new_frame: bool, drawing_ms: u64) -> Frame {
        Frame {
            timings: Timings { new_frame, ..Default::default() },
            drawing: Duration::from_millis(drawing_ms),
            swap: Duration::ZERO,
        }
    }

    // One second of a 24 fps video, returning when its last frame showed.
    fn play_a_second(frames: &mut Frames, start: Instant) -> Instant {
        let mut at = start;
        for _ in 0..24 {
            at += Duration::from_micros(41_708);
            assert_eq!(frames.shown(at, frame(true, 3)), None);
        }
        frames.finish(TICK);
        at
    }

    #[test]
    fn a_dropped_frame_is_reported() {
        let mut frames = Frames::default();
        let last = play_a_second(&mut frames, Instant::now());
        assert!(frames.shown(last + Duration::from_millis(83), frame(true, 3)).is_some());
    }

    #[test]
    fn a_pause_is_not_reported_as_a_stutter() {
        let mut frames = Frames::default();
        let last = play_a_second(&mut frames, Instant::now());
        frames.interrupt();
        assert_eq!(frames.shown(last + Duration::from_secs(60), frame(true, 3)), None);
    }

    #[test]
    fn a_redraw_that_blocks_the_ui_is_reported() {
        assert!(Frames::default().shown(Instant::now(), frame(false, 56)).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn gpu_counter_names_give_the_program_and_engine() {
        let name = "pid_37784_luid_0x00000000_0x0000dafc_phys_0_eng_7_engtype_video codec engine";
        let engine = gpu::parse_engine(name).unwrap();
        assert_eq!((engine.pid, engine.number, engine.kind), (37784, "7", "video codec engine"));
    }
}
