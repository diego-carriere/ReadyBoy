//! Settings and best scores: one `key=integer` per line, like the Android app's SharedPreferences.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub struct Prefs {
    path: PathBuf,
    map: BTreeMap<String, i32>,
}

impl Prefs {
    /// Reads `$XDG_CONFIG_HOME/solfaread/prefs`, or `~/.config/solfaread/prefs`.
    pub fn load() -> Prefs {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
        Prefs::load_from(config.join("solfaread").join("prefs"))
    }

    /// A missing file or malformed lines are skipped, so the app starts with its defaults.
    pub fn load_from(path: PathBuf) -> Prefs {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let map = text
            .lines()
            .filter_map(|line| {
                let (key, value) = line.split_once('=')?;
                Some((key.to_owned(), value.trim().parse().ok()?))
            })
            .filter(|(key, _)| !key.is_empty())
            .collect();
        Prefs { path, map }
    }

    pub fn get(&self, key: &str) -> Option<i32> {
        self.map.get(key).copied()
    }

    pub fn set(&mut self, key: &str, value: i32) {
        self.map.insert(key.to_owned(), value);
    }

    /// Writes a temporary file then renames it, so a crash never leaves the scores half-written.
    pub fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text: String = self.map.iter().map(|(key, value)| format!("{key}={value}\n")).collect();
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("solfaread-test-{}-{name}", std::process::id())).join("prefs")
    }

    #[test]
    fn roundtrip() {
        let p = tmp("rt");
        let mut a = Prefs::load_from(p.clone());
        a.set("14", 37);
        a.set("muteDuck", 1);
        a.save().unwrap();
        let b = Prefs::load_from(p);
        assert_eq!(b.get("14"), Some(37));
        assert_eq!(b.get("muteDuck"), Some(1));
        assert_eq!(b.get("0"), None);
    }

    #[test]
    fn missing_or_garbage() {
        let p = tmp("bad");
        assert_eq!(Prefs::load_from(p.clone()).get("0"), None);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "x\n=3\n12=abc\n20=5\n").unwrap();
        assert_eq!(Prefs::load_from(p).get("20"), Some(5));
    }
}
