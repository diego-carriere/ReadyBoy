//! The Vosk speech engine (`vosk-model-small-fr-0.22`, closed grammar) and its decision rule:
//! re-decode a growing window from just before the speech onset, answer when two decodes agree.
use std::collections::VecDeque;
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use vosk::{CompleteResult, DecodingState, LogLevel, Model, Recognizer};

use crate::db;
use crate::voice::{CHUNK, RATE, SpeechEngine, rms, speech_threshold};

/// The model's words, in note button order, then "anything else".
pub const GRAMMAR: [&str; 8] = ["do", "ré", "mi", "fa", "sol", "la", "si", "[unk]"];

const MODEL_DIR: &str = "vosk-model-small-fr-0.22";
/// 500 ms of room noise after `reset()` before listening.
const CALIBRATION_CHUNKS: usize = 25;
/// The speech threshold follows the last 2 s of chunk levels.
const HISTORY_CHUNKS: usize = 100;
/// 300 ms before the onset go into each decode, so the word's start is never cut.
const PRE_ROLL_CHUNKS: usize = 15;
/// Re-decode every 40 ms: the measured rule used 20 ms, but at 20.6 ms per re-decode one core falls behind.
const REDECODE_EVERY: usize = 2;
/// 200 ms of quiet after an answer before listening for the next word.
const QUIET_TO_REARM: usize = 10;
/// 1.5 s after the onset without two equal decodes, give up on that word.
const GIVE_UP_CHUNKS: usize = 75;

enum State {
    Calibrating,
    Idle,
    /// `since_onset` counts chunks, the onset chunk being 1; `prev` is the last decode; `quiet`
    /// counts the quiet chunks in a row.
    Listening { window: Vec<i16>, since_onset: usize, prev: Option<usize>, quiet: usize },
    Lockout { quiet: usize },
}

/// The decision rule, engine-independent: `D` decodes a window of 16 kHz samples.
pub(crate) struct GrowingWindow<D: FnMut(&[i16]) -> Option<usize>> {
    decode: D,
    state: State,
    /// The last chunk levels, from which the speech threshold follows the background.
    levels: VecDeque<f64>,
    prev_loud: bool,
    /// The pre-roll plus a possible onset chunk, kept in every state.
    ring: VecDeque<i16>,
}

impl<D: FnMut(&[i16]) -> Option<usize>> GrowingWindow<D> {
    pub(crate) fn new(decode: D) -> Self {
        let mut w = GrowingWindow { decode, state: State::Idle, levels: VecDeque::new(), prev_loud: false, ring: VecDeque::new() };
        w.reset();
        w
    }

    pub(crate) fn reset(&mut self) {
        self.state = State::Calibrating;
        self.levels.clear();
        self.prev_loud = false;
        self.ring.clear();
    }

    /// `pcm` is one `CHUNK`; returns a note at most once per word.
    pub(crate) fn feed(&mut self, pcm: &[i16]) -> Option<usize> {
        let level = rms(pcm);
        let calibrating = matches!(self.state, State::Calibrating);
        let loud = !calibrating && level > speech_threshold(&mut self.levels.iter().copied().collect::<Vec<_>>());
        if self.levels.len() == HISTORY_CHUNKS {
            self.levels.pop_front();
        }
        self.levels.push_back(level);
        match &mut self.state {
            State::Calibrating => {
                if self.levels.len() == CALIBRATION_CHUNKS {
                    self.state = State::Idle;
                }
            }
            State::Idle if loud && self.prev_loud => {
                let window = self.ring.iter().chain(pcm).copied().collect();
                self.state = State::Listening { window, since_onset: 2, prev: None, quiet: 0 };
            }
            State::Idle => {}
            State::Listening { window, since_onset, quiet, .. } => {
                window.extend_from_slice(pcm);
                *since_onset += 1;
                *quiet = if loud { 0 } else { *quiet + 1 };
            }
            State::Lockout { quiet } => {
                *quiet = if loud { 0 } else { *quiet + 1 };
                if *quiet == QUIET_TO_REARM {
                    self.state = State::Idle;
                }
            }
        }
        let mut note = None;
        if let State::Listening { window, since_onset, prev, quiet } = &mut self.state {
            if prev.is_none() && *quiet >= QUIET_TO_REARM {
                // A false start (noise, or a word the decoder cannot name), over: listen again at once.
                self.state = State::Idle;
            } else if *since_onset > GIVE_UP_CHUNKS {
                self.state = State::Lockout { quiet: 0 };
            } else if (*since_onset - 2).is_multiple_of(REDECODE_EVERY) {
                let n = (self.decode)(window);
                if n.is_some() && n == *prev {
                    note = n;
                    self.state = State::Lockout { quiet: 0 };
                } else {
                    *prev = n;
                }
            }
        }
        self.prev_loud = loud;
        self.ring.extend(pcm);
        let excess = self.ring.len().saturating_sub((PRE_ROLL_CHUNKS + 1) * CHUNK);
        self.ring.drain(..excess);
        note
    }
}

type Decoder = Box<dyn FnMut(&[i16]) -> Option<usize>>;

pub struct VoskEngine {
    _model: Model,
    /// Its decoder owns the recognizer.
    rule: GrowingWindow<Decoder>,
}

impl VoskEngine {
    fn load_from(dir: &Path) -> Result<VoskEngine, String> {
        vosk::set_log_level(LogLevel::Error);
        let mut model = Model::new(dir.to_string_lossy()).ok_or_else(|| format!("cannot load the speech model {}", dir.display()))?;
        // Vosk silently drops grammar words the model does not know.
        for w in &GRAMMAR[..7] {
            model.find_word(w).ok_or_else(|| format!("the speech model {} lacks the word {w:?}", dir.display()))?;
        }
        let mut rec = Recognizer::new_with_grammar(&model, RATE as f32, &GRAMMAR).ok_or("cannot create the speech recognizer")?;
        Ok(VoskEngine { _model: model, rule: GrowingWindow::new(Box::new(move |window| decode(&mut rec, window))) })
    }
}

impl SpeechEngine for VoskEngine {
    fn feed(&mut self, pcm: &[i16]) -> Option<usize> {
        self.rule.feed(pcm)
    }

    fn reset(&mut self) {
        self.rule.reset()
    }
}

/// Runs the whole window and forces a final result, which also resets the recognizer.
fn decode(rec: &mut Recognizer, window: &[i16]) -> Option<usize> {
    let mut note = None;
    for c in window.chunks(CHUNK) {
        if let Ok(DecodingState::Finalized) = rec.accept_waveform(c) {
            note = note.or(note_of(rec.result()));
        }
    }
    let last = note_of(rec.final_result());
    note.or(last)
}

/// The first grammar word in a result that names a note.
fn note_of(r: CompleteResult) -> Option<usize> {
    r.single()?.text.split_whitespace().find_map(|w| GRAMMAR[..7].iter().position(|&g| g == w))
}

/// `$READYBOY_VOSK_MODEL` if set, else the model folder next to the database.
fn model_path_from(env: Option<OsString>, xdg_data_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    match env.filter(|p| !p.is_empty()) {
        Some(p) => Some(PathBuf::from(p)),
        None => Some(db::data_path(xdg_data_home, home)?.with_file_name(MODEL_DIR)),
    }
}

/// The engine `voice::Voice` runs (a `voice::MakeEngine`).
pub fn load() -> Result<Box<dyn SpeechEngine>, String> {
    let dir = model_path_from(env::var_os("READYBOY_VOSK_MODEL"), env::var_os("XDG_DATA_HOME"), env::var_os("HOME"))
        .ok_or("no speech model path: set READYBOY_VOSK_MODEL or HOME")?;
    Ok(Box::new(VoskEngine::load_from(&dir)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice;
    use std::{cell::RefCell, rc::Rc};

    /// A `GrowingWindow` whose decoder pops scripted answers and records each window length.
    struct Scripted {
        w: GrowingWindow<Decoder>,
        lens: Rc<RefCell<Vec<usize>>>,
    }

    impl Scripted {
        fn feed(&mut self, pcm: &[i16]) -> Option<usize> {
            self.w.feed(pcm)
        }
        fn reset(&mut self) {
            self.w.reset()
        }
        fn calls(&self) -> usize {
            self.lens.borrow().len()
        }
        fn window_lens(&self) -> Vec<usize> {
            self.lens.borrow().clone()
        }
    }

    fn scripted(answers: Vec<Option<usize>>) -> Scripted {
        let lens = Rc::new(RefCell::new(Vec::new()));
        let (log, mut answers) = (lens.clone(), answers.into_iter());
        let decode = move |window: &[i16]| {
            log.borrow_mut().push(window.len());
            answers.next().flatten()
        };
        Scripted { w: GrowingWindow::new(Box::new(decode)), lens }
    }

    fn quiet() -> [i16; CHUNK] {
        [10; CHUNK]
    }

    fn loud() -> [i16; CHUNK] {
        [5000; CHUNK]
    }

    fn calibrate(w: &mut Scripted) {
        for _ in 0..25 {
            w.feed(&quiet());
        }
    }

    /// The dev corpus (tune on it) and the test corpus (held out): READYBOY_VOICE_DEV and
    /// READYBOY_VOICE_TEST, default recordings/dev and recordings/test.
    fn corpus_dirs() -> [(&'static str, PathBuf); 2] {
        let dir = |var, default| std::env::var_os(var).map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(default), PathBuf::from);
        [("dev", dir("READYBOY_VOICE_DEV", "recordings/dev")), ("test", dir("READYBOY_VOICE_TEST", "recordings/test"))]
    }

    #[test]
    fn decodes_from_300_ms_before_onset_once_two_chunks_are_loud() {
        let mut w = scripted(vec![None; 10]);
        calibrate(&mut w);
        assert_eq!(w.feed(&loud()), None);
        assert_eq!(w.calls(), 0); // one loud chunk is not an onset
        w.feed(&loud()); // confirms the onset: first decode
        assert_eq!(w.window_lens(), vec![(15 + 2) * CHUNK]); // pre-roll filled during calibration
    }

    #[test]
    fn same_note_twice_emits_once_then_waits_for_quiet() {
        let mut w = scripted(vec![None, Some(2), Some(2), Some(2), Some(5), Some(5)]);
        calibrate(&mut w);
        let out: Vec<_> = (0..12 * REDECODE_EVERY).filter_map(|_| w.feed(&loud())).collect();
        assert_eq!(out, vec![2]); // locked out after the answer
        for _ in 0..10 {
            w.feed(&quiet()); // 200 ms of quiet re-arms
        }
        let again: Vec<_> = (0..8 * REDECODE_EVERY).filter_map(|_| w.feed(&loud())).collect();
        assert_eq!(again, vec![5]);
    }

    #[test]
    fn flip_flop_never_emits() {
        let mut w = scripted([Some(4), Some(6)].repeat(10));
        calibrate(&mut w);
        assert!((0..20 * REDECODE_EVERY).all(|_| w.feed(&loud()).is_none()));
    }

    #[test]
    fn gives_up_1_5_s_after_onset() {
        let mut w = scripted(vec![None; 200]);
        calibrate(&mut w);
        for _ in 0..100 {
            w.feed(&loud());
        }
        assert_eq!(w.calls(), (75 - 2) / REDECODE_EVERY + 1); // decodes at chunks 2, 2+R, … ≤ 75
    }

    #[test]
    fn threshold_follows_the_background() {
        let mut w = scripted(vec![None; 10]);
        calibrate(&mut w);
        for _ in 0..2 * HISTORY_CHUNKS {
            w.feed(&[300; CHUNK]); // the babble rises (a false start, then 3 × 300 is the threshold)
        }
        let decodes = w.calls();
        w.feed(&[600; CHUNK]);
        w.feed(&[600; CHUNK]);
        assert_eq!(w.calls(), decodes); // twice the babble is not speech
        w.feed(&loud());
        w.feed(&loud());
        assert_eq!(w.calls(), decodes + 1);
    }

    #[test]
    fn a_start_that_names_nothing_is_dropped_after_200_ms_of_quiet() {
        let mut w = scripted(vec![None; 10]);
        calibrate(&mut w);
        for _ in 0..4 {
            w.feed(&loud()); // a noise: two decodes, both name nothing
        }
        for _ in 0..QUIET_TO_REARM {
            w.feed(&quiet());
        }
        let decodes = w.calls();
        w.feed(&loud());
        w.feed(&loud()); // a new onset, decoded from its own pre-roll
        assert_eq!(w.calls(), decodes + 1);
        assert_eq!(w.window_lens().last(), Some(&((PRE_ROLL_CHUNKS + 2) * CHUNK)));
    }

    #[test]
    fn reset_recalibrates() {
        let mut w = scripted(vec![None; 10]);
        calibrate(&mut w);
        w.reset();
        w.feed(&loud());
        w.feed(&loud());
        assert_eq!(w.calls(), 0); // still calibrating
    }

    #[test]
    fn model_path_prefers_the_environment() {
        assert_eq!(model_path_from(Some("/m".into()), None, Some("/h".into())), Some(PathBuf::from("/m")));
        assert_eq!(
            model_path_from(None, None, Some("/h".into())),
            Some(PathBuf::from("/h/.local/share/readyboy/vosk-model-small-fr-0.22"))
        );
    }

    #[test]
    fn load_fails_cleanly_without_a_model() {
        let e = VoskEngine::load_from(Path::new("/nonexistent/model")).err().unwrap();
        assert!(e.contains("/nonexistent/model"));
    }

    /// Needs the model (READYBOY_VOSK_MODEL or the default path) and both corpora (`corpus_dirs`).
    /// Each corpus is scored from the same seed, so neither score depends on the other.
    #[test]
    #[ignore]
    fn corpus_meets_the_criteria() {
        let mut engine = load().unwrap(); // loading draws from rand() too
        let scores = corpus_dirs().map(|(name, dir)| {
            unsafe { srand(1) }; // a fresh process's seed, so the score does not depend on other tests
            let s = voice::score(&mut *engine, &dir);
            println!("{name} ({}):\n{s}\n", dir.display());
            (name, s)
        });
        for (name, s) in scores {
            assert!(s.correct * 100 >= s.total * 90, "{name}: accuracy below 90 %");
            assert_eq!(s.noise_fp, 0, "{name}: false positives on noise");
            assert!(s.median_delay_ms.unwrap() <= 250, "{name}: median delay above 250 ms");
            assert!(s.feed_ms_p99 <= 20.0 * REDECODE_EVERY as f64, "{name}: decoding cannot keep up");
        }
    }

    /// Like `decode`, but keeps every word with its confidence. The first note word is what
    /// `decode` returns, since it takes the first result that names a note.
    fn decode_words(rec: &mut Recognizer, window: &[i16]) -> Vec<(String, f32)> {
        let mut words = Vec::new();
        let mut take = |r: CompleteResult| words.extend(r.single().into_iter().flat_map(|s| s.result).map(|w| (w.word.to_owned(), w.conf)));
        for c in window.chunks(CHUNK) {
            if let Ok(DecodingState::Finalized) = rec.accept_waveform(c) {
                take(rec.result());
            }
        }
        take(rec.final_result());
        words
    }

    fn first_note(words: &[(String, f32)]) -> Option<usize> {
        words.iter().find_map(|(w, _)| GRAMMAR[..7].iter().position(|g| g == w))
    }

    fn show(note: Option<usize>, words: &[(String, f32)]) -> String {
        let ws: Vec<_> = words.iter().map(|(w, c)| format!("{w} {c:.2}")).collect();
        format!("{:<4} [{}]", note.map_or("-", |n| voice::NAMES[n]), ws.join(", "))
    }

    unsafe extern "C" {
        /// Kaldi dithers every frame (`dither` defaults to 1.0) from libc's global `rand()`.
        fn srand(seed: u32);
    }

    /// For each clip of the dev corpus: every decode `GrowingWindow` makes (window length, note, words with
    /// confidence), its decision, and the note from decoding the whole clip at once. Replays the
    /// corpus exactly as `voice::score` does, from the same `rand()` seed (1, a fresh process's;
    /// READYBOY_DITHER_SEED overrides it), and checks both give the same confusion matrix.
    /// `cargo test --release vosk_engine::tests::trace_corpus_decodes -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn trace_corpus_decodes() {
        let seed = env::var("READYBOY_DITHER_SEED").map_or(1, |s| s.parse().unwrap());
        let dir = model_path_from(env::var_os("READYBOY_VOSK_MODEL"), env::var_os("XDG_DATA_HOME"), env::var_os("HOME")).unwrap();
        vosk::set_log_level(LogLevel::Error);
        let model = Model::new(dir.to_string_lossy()).unwrap();
        let recognizer = || {
            let mut rec = Recognizer::new_with_grammar(&model, RATE as f32, &GRAMMAR).unwrap();
            rec.set_words(true);
            rec
        };
        let (mut rule_rec, mut whole_rec) = (recognizer(), recognizer());
        let log = Rc::new(RefCell::new(Vec::new()));
        let sink = log.clone();
        let mut rule = GrowingWindow::new(move |window: &[i16]| {
            let words = decode_words(&mut rule_rec, window);
            let note = first_note(&words);
            sink.borrow_mut().push((window.len(), note, words));
            note
        });

        let [(_, corpus), _] = corpus_dirs();
        let mut paths: Vec<_> = std::fs::read_dir(&corpus).unwrap().map(|e| e.unwrap().path()).collect();
        paths.sort();
        let clips: Vec<(String, usize, Vec<i16>)> = paths
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "wav"))
            .filter_map(|p| {
                let stem = p.file_stem()?.to_str()?;
                let name = stem.split_once('_')?.0;
                let said = voice::NAMES.iter().position(|&n| n == name)?;
                Some((stem.to_owned(), said, voice::read_wav(p)))
            })
            .collect();

        // Pass 1, the rule alone, so that no other decode moves the rand() stream.
        unsafe { srand(seed) };
        let noise = voice::read_wav(&corpus.join("noise.wav"));
        for c in noise.as_chunks::<CHUNK>().0.iter().take(CALIBRATION_CHUNKS) {
            rule.feed(c);
        }
        let noise = noise.as_chunks::<CHUNK>().0;
        let decided: Vec<_> = clips
            .iter()
            .enumerate()
            .map(|(k, (_, _, pcm))| {
                let mut decision = None;
                for c in pcm.as_chunks::<CHUNK>().0.iter().chain(voice::tail(noise, k)) {
                    decision = decision.or(rule.feed(c)); // the same tail as voice::score
                }
                (decision, log.borrow_mut().drain(..).collect::<Vec<_>>())
            })
            .collect();

        // Pass 2, the whole clips.
        let mut confusion = [[0; 8]; 7];
        let (mut rule_ok, mut whole_ok) = (0, 0);
        for ((stem, said, pcm), (decision, decodes)) in clips.iter().zip(&decided) {
            let whole_words = decode_words(&mut whole_rec, pcm);
            let whole = first_note(&whole_words);
            confusion[*said][decision.unwrap_or(7)] += 1;
            rule_ok += usize::from(*decision == Some(*said));
            whole_ok += usize::from(whole == Some(*said));
            let mark = if *decision == Some(*said) { "  " } else { "!!" };
            println!("{mark} {stem}: decided {} | whole clip: {}", decision.map_or("-", |n| voice::NAMES[n]), show(whole, &whole_words));
            for (len, note, words) in decodes {
                println!("       {:>5} ms: {}", len * 1000 / RATE as usize, show(*note, words));
            }
        }
        println!("seed {seed}: GrowingWindow {rule_ok}/{n}, whole clip {whole_ok}/{n}", n = clips.len());
        let mut engine = load().unwrap(); // loading draws from rand() too
        unsafe { srand(seed) };
        let s = voice::score(&mut *engine, &corpus);
        assert_eq!(confusion, s.confusion, "the trace does not replay what voice::score measures");
    }
}
