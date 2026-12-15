//! `readyboy record [--rhythm] <dir>`: records voice clips `<note>_<NN>.wav` (and `noise.wav`
//! if missing) into `<dir>`, through the game's own capture (`Voice`: cpal, mono, decimated to
//! 16 kHz), for `voice::score`.
//! - Isolated words: shows a note name and keeps the next 2 s, as the first corpus was recorded.
//! - Game rhythm (`--rhythm`): the game's engine listens as in a game; each answer plays the
//!   game's sound (the note if right, the duck if wrong) and shows the next note at once. The
//!   stream is then cut into one clip per note.
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use macroquad::prelude::*;
use macroquad::rand::ChooseRandom;

use crate::game::{SOLFEGE, note_name};
use crate::ui::{BG, Fonts, PLAY_MIN_W, TEXT, TEXT_DIM, centered, text, text_width, unit};
use crate::voice::{CHUNK, NAMES, SpeechEngine, Voice, VoiceState, rms, write_wav};
use crate::{Assets, DUCK, ENGINE};

/// Durations in 20 ms chunks.
const SECOND: usize = 50;
const NOISE_CHUNKS: usize = 30 * SECOND;
/// Isolated words: 2 s from the note's display, then 500 ms blank so a repeated note shows.
const CLIP_CHUNKS: usize = 2 * SECOND;
const GAP_CHUNKS: usize = SECOND / 2;
/// Game rhythm: a note nobody answered moves on after 3 s.
const MISS_CHUNKS: usize = 3 * SECOND;
/// Game rhythm: a clip starts at the quietest 300 ms before its word.
const QUIET_CHUNKS: usize = 15;
/// Upcoming notes shown, as the game's staff shows the notes ahead.
const AHEAD: usize = 3;
const PER_NOTE: usize = 20;

/// Feeds the game's engine (game rhythm only) and hands every chunk, with its answer, to the recorder.
struct Tap {
    inner: Option<Box<dyn SpeechEngine>>,
    tx: Sender<(Vec<i16>, Option<usize>)>,
}

impl SpeechEngine for Tap {
    fn feed(&mut self, pcm: &[i16]) -> Option<usize> {
        let n = self.inner.as_mut().and_then(|e| e.feed(pcm));
        let _ = self.tx.send((pcm.to_vec(), n));
        n
    }
    fn reset(&mut self) {
        if let Some(e) = &mut self.inner {
            e.reset();
        }
    }
}

struct Rec {
    voice: Voice,
    rx: Receiver<(Vec<i16>, Option<usize>)>,
    /// Everything captured since listening started.
    pcm: Vec<i16>,
    /// (chunk index, note) of each engine answer.
    answers: Vec<(usize, usize)>,
}

impl Rec {
    fn pos(&self) -> usize {
        self.pcm.len() / CHUNK
    }

    fn clip(&self, from: usize, to: usize) -> &[i16] {
        &self.pcm[from * CHUNK..to * CHUNK]
    }

    /// Takes the captured audio and draws one frame; false when Escape was pressed.
    async fn frame(&mut self, f: &Fonts, big: &str, ahead: &str, small: &str) -> bool {
        self.voice.update();
        for (c, n) in self.rx.try_iter() {
            if let Some(n) = n {
                self.answers.push((self.pcm.len() / CHUNK, n));
            }
            self.pcm.extend(c);
        }
        let (w, h) = (screen_width(), screen_height());
        let u = unit(w, h, PLAY_MIN_W);
        draw_rectangle(0.0, 0.0, w, h, BG);
        let fs = 160.0 * u;
        centered(&f.bold, big, Rect::new(0.0, 0.0, w, 0.7 * h), fs, TEXT);
        text(&f.regular, ahead, (w + text_width(&f.bold, big, fs)) / 2.0 + 60.0 * u, 0.35 * h, 60.0 * u, TEXT_DIM);
        let small = match self.voice.state() {
            VoiceState::Unavailable(e) => e,
            _ => small,
        };
        centered(&f.regular, small, Rect::new(0.0, 0.7 * h, w, 0.1 * h), 28.0 * u, TEXT_DIM);
        centered(&f.regular, "Esc: stop (finished clips are kept)", Rect::new(0.0, 0.85 * h, w, 0.1 * h), 20.0 * u, TEXT_DIM);
        let go = !is_key_pressed(KeyCode::Escape);
        next_frame().await;
        go
    }
}

pub async fn run(a: &mut Assets, args: &[String]) {
    let rhythm = args.iter().any(|s| s == "--rhythm");
    let [dir] = args.iter().filter(|s| *s != "--rhythm").collect::<Vec<_>>()[..] else {
        return eprintln!("usage: readyboy record [--rhythm] <dir>");
    };
    let dir = PathBuf::from(dir);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return eprintln!("{}: {e}", dir.display());
    }
    let (tx, rx) = channel();
    let voice = Voice::start(move || {
        let inner = if rhythm { Some(ENGINE()?) } else { None };
        Ok(Box::new(Tap { inner, tx }) as Box<dyn SpeechEngine>)
    });
    let mut rec = Rec { voice, rx, pcm: Vec::new(), answers: Vec::new() };
    rec.voice.set_listening(true);
    let end = match session(a, &mut rec, &dir, rhythm).await {
        Ok(n) => format!("{n} clips saved in {}", dir.display()),
        Err(e) => e,
    };
    while rec.frame(&a.fonts, "", "", &end).await {}
}

/// Returns the number of clips saved.
async fn session(a: &mut Assets, rec: &mut Rec, dir: &Path, rhythm: bool) -> Result<usize, String> {
    while matches!(rec.voice.state(), VoiceState::Loading) {
        if !rec.frame(&a.fonts, "", "", "Loading the speech engine…").await {
            return Ok(0);
        }
    }
    let noise = dir.join("noise.wav");
    if !noise.exists() {
        let from = rec.pos();
        while rec.pos() < from + NOISE_CHUNKS {
            if !rec.frame(&a.fonts, "", "", "Stay quiet: recording the room noise (30 s)").await {
                return Ok(0);
            }
        }
        write_wav(&noise, rec.clip(from, from + NOISE_CHUNKS)).map_err(|e| format!("{}: {e}", noise.display()))?;
    }
    let mut notes: Vec<usize> = (0..7).flat_map(|n| [n; PER_NOTE]).collect();
    notes.shuffle();
    if !rhythm {
        for (i, &note) in notes.iter().enumerate() {
            let progress = format!("{}/{}", i + 1, notes.len());
            let t = rec.pos();
            while rec.pos() < t + GAP_CHUNKS {
                if !rec.frame(&a.fonts, "", "", &progress).await {
                    return Ok(i);
                }
            }
            let from = rec.pos();
            while rec.pos() < from + CLIP_CHUNKS {
                if !rec.frame(&a.fonts, SOLFEGE[note], "", &progress).await {
                    return Ok(i);
                }
            }
            save(dir, note, rec.clip(from, from + CLIP_CHUNKS))?;
        }
        return Ok(notes.len());
    }

    let first = rec.pos();
    let mut next_answer = rec.answers.len();
    let mut ends = Vec::new();
    'notes: for (i, &note) in notes.iter().enumerate() {
        let progress = format!("{}/{}", i + 1, notes.len());
        let ahead = notes[i + 1..].iter().take(AHEAD).map(|&n| SOLFEGE[n]).collect::<Vec<_>>().join("  ");
        let shown = rec.pos();
        let end = loop {
            if let Some(&(at, n)) = rec.answers.get(next_answer) {
                next_answer += 1;
                a.play(if n == note { sample_of(note) } else { DUCK });
                break at.max(shown); // keeps the cuts in order if two answers came in one frame
            }
            if rec.pos() >= shown + MISS_CHUNKS {
                break shown + MISS_CHUNKS;
            }
            if !rec.frame(&a.fonts, SOLFEGE[note], &ahead, &progress).await {
                break 'notes;
            }
        };
        ends.push(end);
    }
    let tail = rec.pos() + SECOND; // the last word's end
    while ends.len() == notes.len() && rec.pos() < tail && rec.frame(&a.fonts, "", "", "").await {}
    let mut starts = clip_starts(&rec.clip(0, rec.pos()).as_chunks::<CHUNK>().0.iter().map(|c| rms(c)).collect::<Vec<_>>(), first, &ends);
    starts.push(rec.pos());
    for (w, &note) in starts.windows(2).zip(&notes) {
        save(dir, note, rec.clip(w[0], w[1]))?;
    }
    Ok(ends.len())
}

/// A random piano sample named `note` (0 = Do), as a game's notes span several octaves.
fn sample_of(note: usize) -> usize {
    let samples: Vec<usize> = (0..=32).filter(|&n| note_name(n) == note).map(usize::from).collect();
    *samples.choose().expect("every name has a sample")
}

/// Where each game-rhythm clip starts: the first at `first` (the first note's display), each
/// later one at the start of the quietest 300 ms between the previous answer (`ends`) and 300 ms
/// before its own, so that it holds neither the previous word's end nor a cut start of its own.
fn clip_starts(levels: &[f64], first: usize, ends: &[usize]) -> Vec<usize> {
    let quiet = |s: usize| levels[s..s + QUIET_CHUNKS].iter().sum::<f64>();
    let later = ends.windows(2).map(|e| {
        let last = e[1].saturating_sub(2 * QUIET_CHUNKS).max(e[0]);
        (e[0]..=last).min_by(|&a, &b| quiet(a).total_cmp(&quiet(b))).unwrap_or(e[0])
    });
    std::iter::once(first).chain(later).take(ends.len()).collect()
}

/// Saves to the first free `<note>_<NN>.wav`: never overwrites a clip.
fn save(dir: &Path, note: usize, pcm: &[i16]) -> Result<(), String> {
    let path = (1..).map(|k| dir.join(format!("{}_{k:02}.wav", NAMES[note]))).find(|p| !p.exists()).expect("a free name");
    write_wav(&path, pcm).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_start_after_the_previous_word() {
        // Word 1 is loud at chunks 20..40 (answered at 30), word 2 at 70..90 (answered at 80).
        let levels: Vec<f64> = (0..100).map(|i| if (20..40).contains(&i) || (70..90).contains(&i) { 1000.0 } else { 1.0 }).collect();
        assert_eq!(clip_starts(&levels, 5, &[30, 80]), vec![5, 40]);
        // Answers too close for a quiet window: the clip starts at the previous answer.
        assert_eq!(clip_starts(&levels, 5, &[30, 50]), vec![5, 30]);
        assert_eq!(clip_starts(&levels, 5, &[]), Vec::<usize>::new());
    }

    #[test]
    fn every_note_has_samples() {
        for note in 0..7 {
            assert_eq!(note_name(sample_of(note) as u8), note);
        }
    }

    #[test]
    fn save_never_overwrites() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-record");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        save(&dir, 4, &[1; CHUNK]).unwrap();
        save(&dir, 4, &[2; CHUNK]).unwrap();
        assert_eq!(crate::voice::read_wav(&dir.join("sol_01.wav")), vec![1; CHUNK]);
        assert_eq!(crate::voice::read_wav(&dir.join("sol_02.wav")), vec![2; CHUNK]);
    }
}
