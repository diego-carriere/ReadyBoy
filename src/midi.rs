//! MIDI keyboard answers: every input port is connected while a game runs, and the white keys' note-ons
//! reach the main thread as note numbers (0 = A1 … 32 = E6, the numbering of `game.rs`).
use std::sync::mpsc::{Receiver, Sender, channel};

use midir::{MidiInput, MidiInputConnection};

use crate::db::warn;
use crate::game::note_name;

/// The lowest key answered, A1: note 0.
const LOWEST_KEY: u8 = 33;
/// The highest key answered, E6: note 32.
const HIGHEST_KEY: u8 = 88;

/// The note of a MIDI message, if it is a note-on (velocity above 0, any channel) of a white key
/// between A1 and E6. Note-offs, other messages, black keys and other keys give `None`.
pub fn key_to_note(msg: &[u8]) -> Option<u8> {
    let &[status, key, velocity, ..] = msg else { return None };
    if status & 0xF0 != 0x90 || velocity == 0 || !(LOWEST_KEY..=HIGHEST_KEY).contains(&key) {
        return None;
    }
    // Position of the pitch class among the white keys: C D E F G A B, None for a black key.
    let step = [0, 2, 4, 5, 7, 9, 11].iter().position(|&pitch| pitch == key % 12)? as u8;
    // C4 (key 60, note 16) is the 35th white key from C0.
    Some(7 * (key / 12) + step - 19)
}

/// Ports that are not a keyboard: ALSA's "Midi Through" loopback, and Android's own "USB Peripheral Port" (the
/// phone as a USB device, listed whenever a computer or charger is plugged in).
fn is_keyboard_port(name: &str) -> bool {
    !name.starts_with("Midi Through") && !name.contains("USB Peripheral Port")
}

/// The note button to press for the note `n` played on the keyboard, while `current` waits for its answer.
/// With `exact`, the right name in another octave becomes the next button, a wrong answer; any other
/// press keeps its own name, which is right or wrong by itself. `press` only takes a button.
pub fn answer(n: u8, current: Option<u8>, exact: bool) -> usize {
    let name = note_name(n);
    match current {
        Some(c) if exact && c != n && note_name(c) == name => (name + 1) % 7,
        _ => name,
    }
}

pub struct Midi {
    connections: Vec<MidiInputConnection<()>>,
    tx: Sender<u8>,
    rx: Receiver<u8>,
    listening: bool,
    /// A keyboard was connected when listening last started (any port but the loopbacks of `is_keyboard_port`).
    keyboard: bool,
    /// No sequencer client could be created: final, logged once.
    unavailable: bool,
}

impl Default for Midi {
    /// Opens nothing: the ports are scanned each time listening starts.
    fn default() -> Midi {
        let (tx, rx) = channel();
        Midi { connections: Vec::new(), tx, rx, listening: false, keyboard: false, unavailable: false }
    }
}

impl Midi {
    /// Listens only while `on`. Starting scans all the input ports, so a keyboard plugged in since the
    /// last game works; stopping closes them.
    pub fn set_listening(&mut self, on: bool) {
        if on == self.listening {
            return;
        }
        self.listening = on;
        self.connections.clear();
        while self.rx.try_recv().is_ok() {}
        if on {
            // Kept after the game ends, so that the layout does not change under the score panel.
            self.keyboard = false;
        }
        if on && !self.unavailable {
            self.connect_all();
        }
    }

    fn connect_all(&mut self) {
        let client = |what: &str| MidiInput::new(&format!("readyboy {what}"));
        let (ports, names) = match client("scan") {
            Ok(probe) => {
                let ports = probe.ports();
                let names: Vec<String> = ports.iter().map(|p| probe.port_name(p).unwrap_or_default()).collect();
                (ports, names)
            }
            Err(e) => {
                warn(format!("MIDI keyboard unavailable: {e}"));
                self.unavailable = true;
                return;
            }
        };
        for (port, name) in ports.iter().zip(&names) {
            let tx = self.tx.clone();
            let connected = client("input").map_err(|e| e.to_string()).and_then(|input| {
                let on_message = move |_, msg: &[u8], _: &mut ()| {
                    if let Some(n) = key_to_note(msg) {
                        let _ = tx.send(n);
                    }
                };
                input.connect(port, "keys", on_message, ()).map_err(|e| e.to_string())
            });
            match connected {
                Ok(c) => {
                    self.connections.push(c);
                    // shortcut: any other virtual port (a software synth) also counts as a piano; filter by name if it matters.
                    self.keyboard |= is_keyboard_port(name);
                }
                Err(e) => warn(format!("MIDI port skipped: {e}")),
            }
        }
    }

    /// A keyboard was connected when listening last started.
    pub fn keyboard(&self) -> bool {
        self.keyboard
    }

    /// The note played since the last call, if listening (the last one wins).
    pub fn update(&mut self) -> Option<u8> {
        let mut note = None;
        while let Ok(n) = self.rx.try_recv() {
            note = Some(n);
        }
        note.filter(|_| self.listening)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: u8 = 0x90;

    #[test]
    fn edges_and_middle_c() {
        assert_eq!(key_to_note(&[ON, 33, 100]), Some(0)); // A1
        assert_eq!(key_to_note(&[ON, 60, 100]), Some(16)); // C4
        assert_eq!(key_to_note(&[ON, 88, 100]), Some(32)); // E6
        assert_eq!(key_to_note(&[ON, 32, 100]), None); // G#1, and below the range
        assert_eq!(key_to_note(&[ON, 31, 100]), None); // G1, white but below
        assert_eq!(key_to_note(&[ON, 89, 100]), None); // F6, white but above
        assert_eq!(key_to_note(&[ON, 0, 100]), None);
        assert_eq!(key_to_note(&[ON, 127, 100]), None);
    }

    #[test]
    fn white_keys_in_order_and_black_keys_ignored() {
        let white: Vec<u8> = (33..=88).filter_map(|k| key_to_note(&[ON, k, 64])).collect();
        assert_eq!(white, (0..=32).collect::<Vec<u8>>());
        for (i, n) in white.iter().enumerate() {
            assert_eq!(note_name(*n), (i + 5) % 7); // A1 is La (button 5)
        }
        for k in [34, 37, 39, 61, 63, 66, 68, 70, 85, 87] {
            assert_eq!(key_to_note(&[ON, k, 64]), None, "key {k}");
        }
    }

    #[test]
    fn only_note_on_counts() {
        assert_eq!(key_to_note(&[ON, 60, 0]), None); // velocity 0 is a note-off
        assert_eq!(key_to_note(&[0x80, 60, 64]), None);
        assert_eq!(key_to_note(&[0xB0, 60, 64]), None);
        assert_eq!(key_to_note(&[0xF8]), None);
        assert_eq!(key_to_note(&[ON, 60]), None);
        assert_eq!(key_to_note(&[]), None);
        assert_eq!(key_to_note(&[0x95, 60, 64]), Some(16)); // any channel
        assert_eq!(key_to_note(&[0x9F, 60, 64, 0]), Some(16));
    }

    #[test]
    fn exact_octave_makes_the_wrong_octave_wrong() {
        let do4 = 16;
        assert_eq!(answer(do4, Some(do4), true), note_name(do4)); // the note itself
        assert_ne!(answer(do4 + 7, Some(do4), true), note_name(do4)); // Do an octave up
        assert_ne!(answer(do4 - 7, Some(do4), true), note_name(do4));
        assert_eq!(answer(do4 + 1, Some(do4), true), note_name(do4 + 1)); // another name: wrong anyway
        assert_eq!(answer(do4 + 7, Some(do4), false), note_name(do4)); // octave off: right
        assert_eq!(answer(do4 + 7, None, true), note_name(do4)); // nothing to judge
        for n in 0..=32 {
            for c in 0..=32 {
                assert_eq!(answer(n, Some(c), true) == note_name(c), n == c, "{n} against {c}");
            }
        }
    }

    /// The real path through ALSA's sequencer: a virtual output port plays into `Midi`. Needs /dev/snd/seq.
    #[test]
    fn only_real_keyboards_hide_the_buttons() {
        assert!(!is_keyboard_port("Midi Through:Midi Through Port-0 14:0"));
        assert!(!is_keyboard_port("Android USB Peripheral Port"));
        assert!(is_keyboard_port("Digital Piano"));
    }

    #[test]
    #[ignore]
    fn virtual_port_reaches_update() {
        use midir::{MidiOutput, os::unix::VirtualOutput};
        use std::time::{Duration, Instant};

        let mut out = MidiOutput::new("readyboy test").unwrap().create_virtual("readyboy test keyboard").unwrap();
        let mut midi = Midi::default();
        let poll = |midi: &mut Midi| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(500) {
                if let Some(n) = midi.update() {
                    return Some(n);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            None
        };
        out.send(&[ON, 60, 90]).unwrap();
        assert_eq!(poll(&mut midi), None, "not listening yet");
        midi.set_listening(true);
        assert!(!midi.connections.is_empty(), "the virtual port is connected");
        out.send(&[ON, 60, 90]).unwrap();
        out.send(&[ON, 61, 90]).unwrap(); // black key
        out.send(&[0x80, 62, 0]).unwrap();
        assert_eq!(poll(&mut midi), Some(16));
        assert_eq!(poll(&mut midi), None);
        midi.set_listening(false);
        out.send(&[ON, 62, 90]).unwrap();
        assert_eq!(poll(&mut midi), None, "stopped listening");
        midi.set_listening(true);
        out.send(&[ON, 64, 90]).unwrap();
        assert_eq!(poll(&mut midi), Some(18));
    }
}
