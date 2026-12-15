//! Voice answers, engine-neutral: cpal captures the default microphone, each 20 ms block is
//! mixed to mono and decimated to 16 kHz, and a worker thread feeds a `SpeechEngine` and
//! sends the notes it decides back to the main thread.
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, Sample, SampleFormat, SizedSample};

use crate::db::warn;

use std::path::Path;
#[cfg(test)]
use std::{fmt, time::Instant};

/// The engines' sample rate (mono).
pub const RATE: u32 = 16_000;
/// 20 ms at `RATE`: every slice an engine is fed.
pub const CHUNK: usize = 320;

pub trait SpeechEngine {
    /// `pcm` is exactly `CHUNK` samples (20 ms, 16 kHz, mono). Returns a note button index
    /// 0..=6 (Do … Si), at most once per spoken word.
    fn feed(&mut self, pcm: &[i16]) -> Option<usize>;
    /// Forgets all audio and decision state; called each time listening starts.
    fn reset(&mut self);
}

/// Builds the engine. Runs on the worker thread, since a model can take a second to load.
pub type MakeEngine = fn() -> Result<Box<dyn SpeechEngine>, String>;
type Make = Box<dyn FnOnce() -> Result<Box<dyn SpeechEngine>, String> + Send>;

pub enum VoiceState {
    Loading,
    Ready,
    Unavailable(String),
}

enum ToWorker {
    Audio(Vec<i16>),
    Reset,
    /// From the capture callback: the microphone is gone (unplugged, stream invalidated).
    MicFailed(String),
}

enum FromWorker {
    State(VoiceState),
    Note(usize),
    /// A `Reset` was applied: the notes after it come from the new listening period.
    ResetDone,
}

pub struct Voice {
    stream: Option<cpal::Stream>,
    to_worker: Sender<ToWorker>,
    from_worker: Receiver<FromWorker>,
    state: VoiceState,
    listening: bool,
    /// Resets sent but not yet applied: the worker's notes until then are stale.
    resets_pending: usize,
    /// The stream was dropped because the device cannot pause: reopen it to listen again.
    closed: bool,
}

impl Voice {
    /// Opens the default microphone, paused, then loads the engine. Never fails: a missing
    /// microphone or engine shows in `state()`.
    pub fn start(make: impl FnOnce() -> Result<Box<dyn SpeechEngine>, String> + Send + 'static) -> Voice {
        let (to_worker, inbox) = channel();
        match open_microphone(to_worker.clone()) {
            Ok(stream) => Voice::run(Box::new(make), Some(stream), to_worker, inbox),
            Err(e) => Voice::unavailable(e),
        }
    }

    /// A voice without a microphone, fed through `to_worker`.
    #[cfg(test)]
    fn spawn(make: MakeEngine) -> Voice {
        let (to_worker, inbox) = channel();
        Voice::run(Box::new(make), None, to_worker, inbox)
    }

    fn run(make: Make, stream: Option<cpal::Stream>, to_worker: Sender<ToWorker>, inbox: Receiver<ToWorker>) -> Voice {
        let (outbox, from_worker) = channel();
        std::thread::spawn(move || {
            let mut engine = match make() {
                Ok(e) => e,
                Err(e) => {
                    let _ = outbox.send(FromWorker::State(VoiceState::Unavailable(e)));
                    return;
                }
            };
            let _ = outbox.send(FromWorker::State(VoiceState::Ready));
            let mut pending = Vec::new();
            for msg in inbox {
                match msg {
                    ToWorker::Reset => {
                        engine.reset();
                        pending.clear();
                        let _ = outbox.send(FromWorker::ResetDone);
                    }
                    ToWorker::Audio(pcm) => {
                        pending.extend(pcm);
                        let (chunks, _) = pending.as_chunks::<CHUNK>();
                        for c in chunks {
                            if let Some(n) = engine.feed(c) {
                                let _ = outbox.send(FromWorker::Note(n));
                            }
                        }
                        let whole = chunks.len() * CHUNK;
                        pending.drain(..whole);
                    }
                    ToWorker::MicFailed(e) => {
                        let _ = outbox.send(FromWorker::State(VoiceState::Unavailable(e)));
                        return;
                    }
                }
            }
        });
        Voice { stream, to_worker, from_worker, state: VoiceState::Loading, listening: false, resets_pending: 0, closed: false }
    }

    fn unavailable(reason: String) -> Voice {
        let (to_worker, _) = channel();
        let (_, from_worker) = channel();
        let mut v = Voice { stream: None, to_worker, from_worker, state: VoiceState::Loading, listening: false, resets_pending: 0, closed: false };
        v.set_state(VoiceState::Unavailable(reason));
        v
    }

    /// Captures only while `on`. Starting to listen resets the engine.
    pub fn set_listening(&mut self, on: bool) {
        if on == self.listening {
            return;
        }
        self.listening = on;
        if on && self.to_worker.send(ToWorker::Reset).is_ok() {
            self.resets_pending += 1;
        }
        if on && self.closed {
            match open_microphone(self.to_worker.clone()) {
                Ok(s) => (self.stream, self.closed) = (Some(s), false),
                Err(e) => return self.set_state(VoiceState::Unavailable(e)),
            }
        }
        let Some(s) = &self.stream else { return };
        if on {
            if let Err(e) = s.play() {
                self.set_state(VoiceState::Unavailable(format!("microphone: {e}")));
            }
        } else if s.pause().is_err() {
            // A device that cannot pause is closed instead, and reopened to listen again.
            (self.stream, self.closed) = (None, true);
        }
    }

    /// The note decided since the last call, if listening (the last one wins).
    pub fn update(&mut self) -> Option<usize> {
        let mut note = None;
        loop {
            match self.from_worker.try_recv() {
                Ok(FromWorker::State(s)) => self.set_state(s),
                Ok(FromWorker::Note(n)) if self.listening && self.resets_pending == 0 => note = Some(n),
                Ok(FromWorker::Note(_)) => {}
                Ok(FromWorker::ResetDone) => self.resets_pending = self.resets_pending.saturating_sub(1),
                Err(TryRecvError::Empty) => return note,
                Err(TryRecvError::Disconnected) => {
                    self.set_state(VoiceState::Unavailable("the voice engine stopped".into()));
                    return note;
                }
            }
        }
    }

    pub fn state(&self) -> &VoiceState {
        &self.state
    }

    /// `Unavailable` is final: it frees the microphone and is logged once.
    fn set_state(&mut self, s: VoiceState) {
        if matches!(self.state, VoiceState::Unavailable(_)) {
            return;
        }
        if let VoiceState::Unavailable(reason) = &s {
            warn(format!("voice answers unavailable: {reason}"));
            (self.stream, self.closed) = (None, false);
        }
        self.state = s;
    }
}

fn open_microphone(tx: Sender<ToWorker>) -> Result<cpal::Stream, String> {
    // cpal on Android needs ndk-context and RECORD_AUDIO, which come with the voice phase.
    if cfg!(target_os = "android") {
        return Err("voice answers are not available on Android".into());
    }
    let dev = cpal::default_host().default_input_device().ok_or("no microphone")?;
    let cfg = dev.default_input_config().map_err(|e| format!("microphone: {e}"))?;
    let rate = cfg.sample_rate();
    let block = block_len(rate).ok_or_else(|| format!("unsupported microphone rate {rate} Hz"))?;
    let stream = match cfg.sample_format() {
        SampleFormat::I8 => build::<i8>(&dev, &cfg, block, tx),
        SampleFormat::I16 => build::<i16>(&dev, &cfg, block, tx),
        SampleFormat::I24 => build::<cpal::I24>(&dev, &cfg, block, tx),
        SampleFormat::I32 => build::<i32>(&dev, &cfg, block, tx),
        SampleFormat::I64 => build::<i64>(&dev, &cfg, block, tx),
        SampleFormat::U8 => build::<u8>(&dev, &cfg, block, tx),
        SampleFormat::U16 => build::<u16>(&dev, &cfg, block, tx),
        SampleFormat::U24 => build::<cpal::U24>(&dev, &cfg, block, tx),
        SampleFormat::U32 => build::<u32>(&dev, &cfg, block, tx),
        SampleFormat::U64 => build::<u64>(&dev, &cfg, block, tx),
        SampleFormat::F32 => build::<f32>(&dev, &cfg, block, tx),
        SampleFormat::F64 => build::<f64>(&dev, &cfg, block, tx),
        f => return Err(format!("unsupported microphone format {f}")),
    }
    .map_err(|e| format!("microphone: {e}"))?;
    // cpal returns streams paused; pausing a never-started ALSA capture fails on hardware devices.
    Ok(stream)
}

/// The callback mixes to mono, cuts 20 ms blocks and sends them decimated to 16 kHz.
fn build<T: SizedSample + Send + 'static>(
    dev: &cpal::Device,
    cfg: &cpal::SupportedStreamConfig,
    block: usize,
    tx: Sender<ToWorker>,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let (channels, rate) = (cfg.channels() as usize, cfg.sample_rate());
    let mut mono = Vec::with_capacity(2 * block);
    let failed = tx.clone();
    let on_error = move |e: cpal::Error| match e.kind() {
        ErrorKind::DeviceNotAvailable | ErrorKind::DeviceChanged | ErrorKind::StreamInvalidated => {
            let _ = failed.send(ToWorker::MicFailed(format!("microphone: {e}")));
        }
        _ => warn(format!("microphone: {e}")),
    };
    dev.build_input_stream(
        cfg.config(),
        move |data: &[T], _: &_| {
            let samples: Vec<f32> = data.iter().map(|&s| f32::from_sample(s)).collect();
            mono.extend(to_mono(&samples, channels));
            while mono.len() >= block {
                let _ = tx.send(ToWorker::Audio(to_pcm16k(&mono[..block], rate)));
                mono.drain(..block);
            }
        },
        on_error,
        None,
    )
}

/// Samples in 20 ms at a capture rate; `None` below 16 kHz or when 20 ms is not whole samples.
fn block_len(rate: u32) -> Option<usize> {
    (rate >= RATE && rate.is_multiple_of(50)).then_some(rate as usize / 50)
}

/// The average of each interleaved frame.
fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    interleaved.chunks(channels).map(|f| f.iter().sum::<f32>() / channels as f32).collect()
}

/// Box-filter decimation to 16 kHz (identity at 16 kHz), as when the corpus was recorded.
/// shortcut: crude filter, fine for speech; use a real low-pass if an engine ever needs cleaner audio.
fn to_pcm16k(block: &[f32], rate: u32) -> Vec<i16> {
    let (rate, out) = (rate as usize, RATE as usize);
    (0..block.len() * out / rate)
        .map(|j| {
            let a = j * rate / out;
            let b = ((j + 1) * rate / out).clamp(a + 1, block.len());
            let m = block[a..b].iter().sum::<f32>() / (b - a) as f32;
            (m.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
        })
        .collect()
}

pub(crate) fn rms(pcm: &[i16]) -> f64 {
    (pcm.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / pcm.len().max(1) as f64).sqrt()
}

/// From recent chunk levels: 3 × their 10th percentile (the background between words, even in a
/// class's babble), never below 50 (about -56 dBFS).
#[cfg_attr(target_os = "android", allow(dead_code))] // only the desktop speech engine calls it
pub(crate) fn speech_threshold(levels: &mut [f64]) -> f64 {
    levels.sort_by(f64::total_cmp);
    let floor = levels.get(levels.len() / 10).copied().unwrap_or(0.0);
    (3.0 * floor).max(50.0)
}

/// Corpus file names (`sol_03.wav`), in note button order.
pub(crate) const NAMES: [&str; 7] = ["do", "re", "mi", "fa", "sol", "la", "si"];

/// Writes a 16 kHz mono 16-bit PCM WAV file, as `read_wav` reads.
pub(crate) fn write_wav(path: &Path, pcm: &[i16]) -> std::io::Result<()> {
    std::fs::write(path, wav_bytes(pcm, RATE))
}

/// A mono 16-bit PCM WAV file at `rate` Hz.
pub(crate) fn wav_bytes(pcm: &[i16], rate: u32) -> Vec<u8> {
    let data: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes()); // mono
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}

/// Reads a 16 kHz mono 16-bit PCM WAV file.
#[cfg(test)]
pub(crate) fn read_wav(path: &Path) -> Vec<i16> {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WAVE", "{}: not a WAV file", path.display());
    let u16_at = |s: &[u8], i: usize| u16::from_le_bytes([s[i], s[i + 1]]);
    let (mut i, mut format_ok, mut data) = (12, false, None);
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &b[i + 8..(i + 8 + len).min(b.len())];
        match &b[i..i + 4] {
            b"fmt " => {
                format_ok = body.len() >= 16
                    && u16_at(body, 0) == 1
                    && u16_at(body, 2) == 1
                    && u32::from_le_bytes(body[4..8].try_into().unwrap()) == RATE
                    && u16_at(body, 14) == 16;
            }
            b"data" => data = Some(body),
            _ => {}
        }
        i += 8 + len + len % 2; // chunks are padded to an even length
    }
    assert!(format_ok, "{}: expected 16 kHz mono 16-bit PCM", path.display());
    let data = data.unwrap_or_else(|| panic!("{}: no data chunk", path.display()));
    data.as_chunks::<2>().0.iter().map(|&s| i16::from_le_bytes(s)).collect()
}

/// 1 s after each clip, so late decisions still count: room noise (cycling through `noise.wav`),
/// since a game never hears digital silence.
#[cfg(test)]
pub(crate) fn tail(noise: &[[i16; CHUNK]], clip: usize) -> impl Iterator<Item = &[i16; CHUNK]> {
    noise.iter().cycle().skip(clip * 50).take(50)
}

/// Where the word starts, for the delay: from the clip's loudest chunk (the speaker, closest to
/// the microphone) back to the start of its run above the midpoint, in dB, between the clip's
/// background (10th percentile) and that peak. Background speech before the word does not count.
#[cfg(test)]
fn onset(pcm: &[i16]) -> Option<usize> {
    let levels: Vec<f64> = pcm.as_chunks::<CHUNK>().0.iter().map(|c| rms(c)).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f64::total_cmp);
    let (floor, peak) = (*sorted.get(sorted.len() / 10)?, *sorted.last()?);
    let mid = (floor * peak).sqrt();
    let top = levels.iter().position(|&l| l == peak)?;
    Some(levels[..top].iter().rposition(|&l| l <= mid).map_or(0, |i| i + 1))
}

#[cfg(test)]
pub(crate) struct Score {
    pub total: usize,
    pub correct: usize,
    /// `confusion[said][decided]`, column 7 = no decision.
    pub confusion: [[usize; 8]; 7],
    pub noise_fp: usize,
    /// Median of (decision - speech onset) on the audio clock.
    pub median_delay_ms: Option<i64>,
    pub feed_ms_p99: f64,
}

/// Replays a corpus (`<note>_<NN>.wav` clips and `noise.wav`) through `engine` in 20 ms chunks.
#[cfg(test)]
pub(crate) fn score(engine: &mut dyn SpeechEngine, corpus: &Path) -> Score {
    const CALIBRATION_CHUNKS: usize = 25; // the 500 ms engines listen to after reset()
    let noise = read_wav(&corpus.join("noise.wav"));
    let noise = noise.as_chunks::<CHUNK>().0;
    let mut paths: Vec<_> = std::fs::read_dir(corpus).unwrap_or_else(|e| panic!("{}: {e}", corpus.display())).map(|e| e.unwrap().path()).collect();
    paths.sort();
    let clips: Vec<(usize, Vec<i16>)> = paths
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "wav"))
        .filter_map(|p| {
            let (name, _) = p.file_stem()?.to_str()?.split_once('_')?;
            Some((NAMES.iter().position(|&n| n == name)?, read_wav(p)))
        })
        .collect();

    engine.reset();
    let mut feed_ms = Vec::new();
    let mut feed = |c: &[i16]| {
        let t = Instant::now();
        let n = engine.feed(c);
        feed_ms.push(t.elapsed().as_secs_f64() * 1e3);
        n
    };
    for c in noise.iter().take(CALIBRATION_CHUNKS) {
        feed(c);
    }
    let mut s = Score { total: 0, correct: 0, confusion: [[0; 8]; 7], noise_fp: 0, median_delay_ms: None, feed_ms_p99: 0.0 };
    let mut delays = Vec::new();
    for (k, (note, pcm)) in clips.iter().enumerate() {
        let mut decision = None; // (note, chunk index)
        for (i, c) in pcm.as_chunks::<CHUNK>().0.iter().chain(tail(noise, k)).enumerate() {
            if let Some(n) = feed(c) {
                decision.get_or_insert((n, i));
            }
        }
        s.total += 1;
        s.confusion[*note][decision.map_or(7, |d| d.0)] += 1;
        s.correct += usize::from(decision.map(|d| d.0) == Some(*note));
        if let (Some((_, i)), Some(o)) = (decision, onset(pcm)) {
            delays.push((i as i64 + 1 - o as i64) * 20);
        }
    }
    for c in noise {
        s.noise_fp += usize::from(feed(c).is_some());
    }
    delays.sort();
    s.median_delay_ms = delays.get(delays.len() / 2).copied(); // the upper median for even counts
    feed_ms.sort_by(f64::total_cmp);
    s.feed_ms_p99 = feed_ms.get(feed_ms.len() * 99 / 100).copied().unwrap_or(0.0);
    s
}

#[cfg(test)]
impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let pct = 100.0 * self.correct as f64 / self.total.max(1) as f64;
        writeln!(f, "accuracy: {}/{} = {pct:.1} %", self.correct, self.total)?;
        writeln!(f, "confusion (rows = said, columns = decided):")?;
        write!(f, "{:>5}", "")?;
        for n in NAMES.iter().chain(&["none"]) {
            write!(f, "{n:>5}")?;
        }
        writeln!(f)?;
        for (n, row) in NAMES.iter().zip(&self.confusion) {
            write!(f, "{n:>5}")?;
            for v in row {
                write!(f, "{v:>5}")?;
            }
            writeln!(f)?;
        }
        writeln!(f, "false positives on noise: {}", self.noise_fp)?;
        match self.median_delay_ms {
            Some(d) => writeln!(f, "median delay onset -> decision: {d} ms")?,
            None => writeln!(f, "median delay onset -> decision: n/a")?,
        }
        write!(f, "feed time p99: {:.1} ms", self.feed_ms_p99)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    struct Counter(usize);
    impl SpeechEngine for Counter {
        fn feed(&mut self, _: &[i16]) -> Option<usize> {
            self.0 += 1;
            (self.0 == 2).then_some(3)
        }
        fn reset(&mut self) {
            self.0 = 0;
        }
    }
    fn says_three_on_second_chunk() -> Result<Box<dyn SpeechEngine>, String> {
        Ok(Box::new(Counter(0)))
    }

    struct Panics;
    impl SpeechEngine for Panics {
        fn feed(&mut self, _: &[i16]) -> Option<usize> {
            panic!("engine bug")
        }
        fn reset(&mut self) {}
    }
    fn panics_on_feed() -> Result<Box<dyn SpeechEngine>, String> {
        Ok(Box::new(Panics))
    }

    /// Answers Do on the 3rd consecutive loud chunk.
    struct LoudCount(usize);
    impl SpeechEngine for LoudCount {
        fn feed(&mut self, pcm: &[i16]) -> Option<usize> {
            self.0 = if rms(pcm) < 1000.0 { 0 } else { self.0 + 1 };
            (self.0 == 3).then_some(0)
        }
        fn reset(&mut self) {
            self.0 = 0;
        }
    }
    fn answers_do_on_third_loud_chunk() -> LoudCount {
        LoudCount(0)
    }

    /// Calls `v.update()` every 5 ms until `pred` holds, and returns that update's note.
    fn wait_for(v: &mut Voice, pred: impl Fn(Option<usize>, &VoiceState) -> bool) -> Option<usize> {
        let start = Instant::now();
        loop {
            let n = v.update();
            if pred(n, v.state()) {
                return n;
            }
            assert!(start.elapsed() < Duration::from_secs(2), "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }


    #[test]
    fn block_len_per_rate() {
        assert_eq!(block_len(48_000), Some(960));
        assert_eq!(block_len(44_100), Some(882));
        assert_eq!(block_len(16_000), Some(320));
        assert_eq!(block_len(8_000), None); // below 16 kHz
        assert_eq!(block_len(11_025), None);
    }

    #[test]
    fn mono_mix_and_box_decimation() {
        assert_eq!(to_mono(&[1.0, -1.0, 0.5, 0.5], 2), vec![0.0, 0.5]);
        let out = to_pcm16k(&[0.5; 960], 48_000);
        assert_eq!(out.len(), CHUNK);
        assert!(out.iter().all(|&s| s == (0.5 * i16::MAX as f32) as i16));
        assert_eq!(to_pcm16k(&[0.25; 320], 16_000).len(), CHUNK); // identity rate
        assert_eq!(to_pcm16k(&[0.25; 882], 44_100).len(), CHUNK); // non-integer ratio
    }

    #[test]
    fn voice_reports_ready_and_forwards_notes() {
        let mut v = Voice::spawn(says_three_on_second_chunk);
        v.set_listening(true);
        v.to_worker.send(ToWorker::Audio(vec![0; 2 * CHUNK])).unwrap();
        assert_eq!(wait_for(&mut v, |n, _| n.is_some()), Some(3));
        assert!(matches!(v.state(), VoiceState::Ready));
    }

    #[test]
    fn engine_error_makes_voice_unavailable() {
        let mut v = Voice::spawn(|| Err("no model".into()));
        wait_for(&mut v, |_, s| matches!(s, VoiceState::Unavailable(_)));
        assert!(matches!(v.state(), VoiceState::Unavailable(r) if r == "no model"));
    }

    #[test]
    fn notes_are_dropped_when_not_listening() {
        let mut v = Voice::spawn(says_three_on_second_chunk);
        v.to_worker.send(ToWorker::Audio(vec![0; 2 * CHUNK])).unwrap(); // not listening
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(v.update(), None);
        v.set_listening(true);
        assert_eq!(v.update(), None); // nothing left over from before
    }

    #[test]
    fn notes_decided_before_listening_never_answer() {
        let mut v = Voice::spawn(says_three_on_second_chunk);
        v.to_worker.send(ToWorker::Audio(vec![0; 2 * CHUNK])).unwrap(); // the end of the last game
        v.set_listening(true); // the next game starts before the worker caught up
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            assert_eq!(v.update(), None);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn microphone_failure_makes_voice_unavailable() {
        let mut v = Voice::spawn(says_three_on_second_chunk);
        v.to_worker.send(ToWorker::MicFailed("microphone: unplugged".into())).unwrap();
        wait_for(&mut v, |_, s| matches!(s, VoiceState::Unavailable(_)));
        assert!(matches!(v.state(), VoiceState::Unavailable(r) if r == "microphone: unplugged"));
    }

    #[test]
    fn panicking_engine_makes_voice_unavailable() {
        let mut v = Voice::spawn(panics_on_feed);
        v.set_listening(true);
        v.to_worker.send(ToWorker::Audio(vec![0; CHUNK])).unwrap();
        wait_for(&mut v, |_, s| matches!(s, VoiceState::Unavailable(_)));
    }

    #[test]
    fn scores_a_fake_engine() {
        // 300 ms of amplitude 20, then 400 ms of amplitude 8000; noise.wav: 2 s of amplitude 20.
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-voice-corpus");
        std::fs::create_dir_all(&dir).unwrap();
        let faint = |ms: usize| (0..ms * 16).map(|i| if i % 2 == 0 { 20 } else { -20 });
        let clip: Vec<i16> = faint(300).chain(std::iter::repeat_n(8000, 400 * 16)).collect();
        write_wav(&dir.join("do_01.wav"), &clip).unwrap();
        write_wav(&dir.join("re_01.wav"), &clip).unwrap();
        write_wav(&dir.join("noise.wav"), &faint(2000).collect::<Vec<_>>()).unwrap();
        let s = score(&mut answers_do_on_third_loud_chunk(), &dir);
        assert_eq!((s.total, s.correct, s.noise_fp), (2, 1, 0));
        assert_eq!(s.median_delay_ms, Some(60));
    }
}
