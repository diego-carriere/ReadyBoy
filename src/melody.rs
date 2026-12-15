//! Tunes: the collection of `assets/melodies.txt`, which versions fit a game's settings, and the order they are played.
//! Pure: no drawing, no game state.
//!
//! Format: a `# Title` line, then one line of notes. A note is a pitch (letter, octave: `C4` is middle C, `A1` the
//! lowest note, `E6` the highest) and an optional `h` (half) or `e` (eighth; eighths come in pairs); a quarter note
//! has no suffix. `|` separates bars, which are 4/4. Blank lines are ignored. Only white keys.

use std::sync::OnceLock;

use macroquad::rand::gen_range;

use crate::game::{Dur, Settings};
use crate::page::TICKS_PER_BAR;

/// One written version of a tune: pitches are note numbers 0..=32 (see `game::note_name`).
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub title: String,
    pub notes: Vec<(u8, Dur)>,
}

/// Pitch `C4` and a value suffix, as (note number, value; eighths are marked `first: false`, the pair is built by the caller).
fn note(tok: &str) -> Result<(u8, Dur), String> {
    let (body, dur) = match tok.chars().last() {
        Some('h') => (&tok[..tok.len() - 1], Dur::Half),
        Some('e') => (&tok[..tok.len() - 1], Dur::Eighth { first: false }),
        _ => (tok, Dur::Quarter),
    };
    let mut chars = body.chars();
    let step = match chars.next() {
        Some('C') => 0,
        Some('D') => 1,
        Some('E') => 2,
        Some('F') => 3,
        Some('G') => 4,
        Some('A') => 5,
        Some('B') => 6,
        _ => return Err(format!("bad pitch '{tok}'")),
    };
    let octave = i32::from(chars.as_str().parse::<u8>().map_err(|_| format!("bad pitch '{tok}'"))?);
    let n = 7 * octave + step - 12;
    u8::try_from(n).ok().filter(|&n| n <= 32).map(|n| (n, dur)).ok_or_else(|| format!("pitch '{tok}' is outside A1..E6"))
}

fn notes(line: &str) -> Result<Vec<(u8, Dur)>, String> {
    let (mut out, mut ticks, mut open): (Vec<(u8, Dur)>, u32, bool) = (Vec::new(), 0, false);
    let close = |ticks: &mut u32, open: bool| -> Result<(), String> {
        if open {
            return Err("an eighth note without its pair".into());
        }
        if *ticks != 0 && *ticks != TICKS_PER_BAR {
            return Err(format!("a bar of {ticks} ticks instead of {TICKS_PER_BAR}"));
        }
        *ticks = 0;
        Ok(())
    };
    for tok in line.split_whitespace() {
        if tok == "|" {
            close(&mut ticks, open)?;
            continue;
        }
        let (n, dur) = note(tok)?;
        let dur = match dur {
            Dur::Eighth { .. } if open => {
                open = false;
                Dur::Eighth { first: false }
            }
            Dur::Eighth { .. } => {
                open = true;
                Dur::Eighth { first: true }
            }
            d if open => return Err(format!("an eighth note without its pair before '{tok}' ({d:?})")),
            d => d,
        };
        ticks += dur.ticks();
        if ticks > TICKS_PER_BAR {
            return Err(format!("a bar longer than {TICKS_PER_BAR} ticks at '{tok}'"));
        }
        out.push((n, dur));
        if ticks == TICKS_PER_BAR && !open {
            ticks = 0;
        }
    }
    close(&mut ticks, open)?;
    if out.is_empty() { Err("no notes".into()) } else { Ok(out) }
}

/// Every version of `text`; the error names the title it stopped at.
pub fn parse(text: &str) -> Result<Vec<Version>, String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut out = Vec::new();
    while let Some(head) = lines.next() {
        let title = head.strip_prefix('#').map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| format!("expected a '# title' line, got '{head}'"))?;
        let body = lines.next().filter(|l| !l.starts_with('#')).ok_or_else(|| format!("{title}: no notes line"))?;
        out.push(Version { title: title.into(), notes: notes(body).map_err(|e| format!("{title}: {e}"))? });
    }
    Ok(out)
}

/// The embedded collection; empty (and logged) if it does not parse.
pub fn collection() -> &'static [Version] {
    static ALL: OnceLock<Vec<Version>> = OnceLock::new();
    ALL.get_or_init(|| {
        parse(crate::MELODIES).unwrap_or_else(|e| {
            crate::platform::log(&format!("melodies: {e}"));
            Vec::new()
        })
    })
}

/// Octave shifts (multiples of 7 steps) that put every note of `v` inside the settings' range; none when the
/// version has a value the settings exclude (no half notes at 0 % half, no eighths at 0 % eighth).
pub fn shifts(v: &Version, s: &Settings) -> Vec<i32> {
    let has = |f: fn(&Dur) -> bool| v.notes.iter().any(|(_, d)| f(d));
    if s.eighth == 0 && has(|d| matches!(d, Dur::Eighth { .. })) || s.half == 0 && has(|d| *d == Dur::Half) {
        return Vec::new();
    }
    let lo = v.notes.iter().map(|n| i32::from(n.0)).min().unwrap_or(0);
    let hi = v.notes.iter().map(|n| i32::from(n.0)).max().unwrap_or(0);
    (-5..=5).map(|j| j * 7).filter(|k| lo + k >= i32::from(s.low) && hi + k <= i32::from(s.high)).collect()
}

/// Some tune of the collection can be played with these settings.
pub fn any_fits(s: &Settings) -> bool {
    collection().iter().any(|v| !shifts(v, s).is_empty())
}

/// Hands out tunes one at a time: every eligible title once, in random order, before any comes back.
pub struct Picker {
    settings: Settings,
    versions: Vec<Version>,
    /// Indices into `versions` of the eligible ones, grouped by title.
    groups: Vec<Vec<usize>>,
    bag: Vec<usize>,
    last: Option<usize>,
}

impl Picker {
    /// `None` when no tune fits.
    pub fn new(s: &Settings) -> Option<Picker> {
        Picker::over(collection().to_vec(), s)
    }

    pub fn over(versions: Vec<Version>, s: &Settings) -> Option<Picker> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (i, v) in versions.iter().enumerate().filter(|(_, v)| !shifts(v, s).is_empty()) {
            match groups.iter_mut().find(|g| g.0 == v.title) {
                Some(g) => g.1.push(i),
                None => groups.push((v.title.clone(), vec![i])),
            }
        }
        // A phrase is played only where no longer version of its title fits: the whole tune wins.
        let inside = |a: &Version, b: &Version| b.notes.len() > a.notes.len() && b.notes.windows(a.notes.len()).any(|w| w == a.notes);
        let groups: Vec<Vec<usize>> = groups
            .into_iter()
            .map(|g| g.1.iter().copied().filter(|&i| !g.1.iter().any(|&j| inside(&versions[i], &versions[j]))).collect())
            .collect();
        (!groups.is_empty()).then(|| Picker { settings: *s, versions, groups, bag: Vec::new(), last: None })
    }

    /// The next title, one of its versions and one of that version's shifts applied.
    pub fn next_tune(&mut self) -> (String, Vec<(u8, Dur)>) {
        if self.bag.is_empty() {
            self.bag = (0..self.groups.len()).collect();
            for i in (1..self.bag.len()).rev() {
                self.bag.swap(i, gen_range(0, i + 1));
            }
            // The tune that just ended does not start the next round.
            let end = self.bag.len() - 1;
            if end > 0 && self.bag.last() == self.last.as_ref() {
                self.bag.swap(0, end);
            }
        }
        let group = self.bag.pop().unwrap_or(0);
        self.last = Some(group);
        let versions = &self.groups[group];
        let v = &self.versions[versions[gen_range(0, versions.len())]];
        let shifts = shifts(v, &self.settings);
        let k = shifts[gen_range(0, shifts.len())];
        (v.title.clone(), v.notes.iter().map(|&(n, d)| ((i32::from(n) + k) as u8, d)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Settings {
        Settings { low: 0, high: 32, half: 40, eighth: 30, ..Settings::default() }
    }

    #[test]
    fn parses_pitches_and_values() {
        let v = parse("# T\nC4 D4 E4 F4 | A1 E6 C4e C4e C4 | C4h C4h").unwrap();
        let (e1, e2) = (Dur::Eighth { first: true }, Dur::Eighth { first: false });
        let want = [(16, Dur::Quarter), (17, Dur::Quarter), (18, Dur::Quarter), (19, Dur::Quarter), (0, Dur::Quarter), (32, Dur::Quarter), (16, e1), (16, e2), (16, Dur::Quarter), (16, Dur::Half), (16, Dur::Half)];
        assert_eq!(v, [Version { title: "T".into(), notes: want.to_vec() }]);
        assert_eq!(parse("# A\nC4h C4h\n\n# B\nD4h D4h").unwrap().len(), 2);
    }

    #[test]
    fn an_absurd_octave_is_an_error() {
        assert!(parse("# A\nC999999999 D4 E4 F4 | G4 A4 B4 C5").is_err());
        assert!(parse("# A\nC-1 D4 E4 F4 | G4 A4 B4 C5").is_err());
    }

    #[test]
    fn rejects_what_does_not_make_whole_bars() {
        for (body, why) in [
            ("C4 C4 C4", "a bar of 6 ticks"),
            ("C4 C4 C4 C4 C4", "a bar that overflows"),
            ("C4e C4 C4 C4h", "a lone eighth"),
            ("C4e C4e C4e C4 C4 C4e", "three eighths in a row"),
            ("H4 C4 C4 C4", "a pitch that is no note"),
            ("G0 C4 C4 C4", "below A1"),
            ("F6 C4 C4 C4", "above E6"),
        ] {
            let e = parse(&format!("# T\n{body}")).expect_err(why);
            assert!(e.contains('T'), "{why}: {e}");
        }
        assert!(parse("# T\n").unwrap_err().contains('T'));
        assert!(parse("# T\n# U\nC4h C4h").is_err());
    }

    #[test]
    fn shifts_follow_range_and_values() {
        let v = parse("# T\nC4 D4 E4 D4").unwrap().remove(0);
        assert_eq!(shifts(&v, &Settings { low: 16, high: 22, ..all() }), [0]);
        assert_eq!(shifts(&v, &all()), [-14, -7, 0, 7, 14]);
        let e = parse("# T\nC4e C4e C4h C4").unwrap().remove(0);
        assert!(shifts(&e, &Settings { eighth: 0, ..all() }).is_empty());
        assert!(!shifts(&e, &all()).is_empty());
        assert!(shifts(&e, &Settings { half: 0, ..all() }).is_empty());
    }

    #[test]
    fn picker_cycles_titles() {
        macroquad::rand::srand(1);
        let versions = parse("# A\nC4 D4 E4 D4\n# B\nE4h E4h\n# B\nF4h F4h").unwrap();
        let mut p = Picker::over(versions.clone(), &all()).unwrap();
        let titles: Vec<String> = (0..6).map(|_| p.next_tune().0).collect();
        assert_eq!(titles.iter().filter(|t| *t == "A").count(), 3);
        assert!(titles.windows(2).all(|w| w[0] != w[1]), "{titles:?}");
        // Shifted tunes keep their contour and stay in range.
        let s = Settings { low: 16, high: 22, ..all() };
        let (_, notes) = Picker::over(versions, &s).unwrap().next_tune();
        assert!(notes.iter().all(|n| (16..=22).contains(&n.0)));
        assert!(Picker::over(parse("# A\nC4 D4 E4 D4").unwrap(), &Settings { low: 20, high: 21, ..all() }).is_none());
    }

    #[test]
    fn a_phrase_is_played_only_when_its_whole_tune_does_not_fit() {
        macroquad::rand::srand(4);
        // The phrase is the start, the middle and the end of the whole (and the pair of bars is a phrase of both).
        let text = "# A\nC4 D4 E4 F4 | G4 A4 B4 C5 | C5 B4 A4 G4\n# A\nC4 D4 E4 F4\n# A\nG4 A4 B4 C5\n# A\nC5 B4 A4 G4 | C5 B4 A4 G4";
        let versions = parse(text).unwrap();
        let wide = Settings { low: 0, high: 32, ..all() };
        let mut p = Picker::over(versions.clone(), &wide).unwrap();
        for _ in 0..40 {
            let notes = p.next_tune().1;
            // The whole tune (12 notes) or the unrelated last version (8 notes), never a piece of the whole.
            assert!(notes.len() == 12 || notes.len() == 8, "{} notes", notes.len());
        }
        // Where only a phrase fits, the phrase is played.
        let narrow = Settings { low: 16, high: 19, ..all() };
        assert_eq!(Picker::over(versions, &narrow).unwrap().next_tune().1.len(), 4);
    }

    #[test]
    fn collection_is_well_formed() {
        let all = parse(crate::MELODIES).unwrap();
        assert!(!all.is_empty() && all.len() == collection().len());
        for v in &all {
            assert!(!v.title.trim().is_empty());
            assert!(v.notes.len() <= 80, "{}: {} notes", v.title, v.notes.len());
            assert!(v.notes.iter().all(|n| n.0 <= 32), "{}", v.title);
            // Whole bars of at least two.
            let ticks: u32 = v.notes.iter().map(|n| n.1.ticks()).sum();
            assert!(ticks.is_multiple_of(TICKS_PER_BAR) && ticks >= 2 * TICKS_PER_BAR, "{}: {ticks} ticks", v.title);
        }
        let mut keys: Vec<_> = all.iter().map(|v| (&v.title, &v.notes)).collect();
        keys.sort_by(|a, b| a.0.cmp(b.0).then_with(|| format!("{:?}", a.1).cmp(&format!("{:?}", b.1))));
        let before = keys.len();
        keys.dedup();
        assert_eq!(before, keys.len(), "the same version twice");
    }

    /// Distinct titles that can be played with each built-in preset's settings.
    fn titles_per_preset() -> Vec<(&'static str, usize)> {
        crate::db::DEFAULT_PRESETS
            .iter()
            .map(|&(name, clef, low, high, half, eighth)| {
                let s = Settings { clef, low, high, half, eighth, melody: true, ..Settings::default() };
                let mut titles: Vec<&str> = collection().iter().filter(|v| !shifts(v, &s).is_empty()).map(|v| v.title.as_str()).collect();
                titles.sort_unstable();
                titles.dedup();
                (name, titles.len())
            })
            .collect()
    }

    #[test]
    fn the_collection_serves_every_built_in_preset() {
        assert!(collection().len() >= 150, "{} versions", collection().len());
        for (name, titles) in titles_per_preset() {
            assert!(titles >= 8, "{name}: {titles} titles");
        }
    }
}
