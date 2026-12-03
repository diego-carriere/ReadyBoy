//! Interface texts (English only).

pub struct Tr {
    pub clefs: [&'static str; 3],
    pub score: &'static str,
    pub kind_label: &'static str,
    /// Game types: stream, page.
    pub kinds: [&'static str; 2],
    pub quit: &'static str,
    pub time: &'static str,
    pub clef_label: &'static str,
    pub presets: &'static str,
    pub notes_label: &'static str,
    pub notes_count: &'static str,
    pub interval_label: &'static str,
    pub stepwise: &'static str,
    pub leaps: &'static str,
    /// Names of the intervals 1..=7 steps.
    pub intervals: [&'static str; 7],
    pub duration_label: &'static str,
    pub speed_label: &'static str,
    pub speeds: [&'static str; 5],
    pub metronome_label: &'static str,
    pub off: &'static str,
    pub best_for_settings: &'static str,
    pub settings: &'static str,
    pub stats: &'static str,
    pub set: &'static str,
    pub modified: &'static str,
    pub name_taken: &'static str,
    pub cancel: &'static str,
    pub overwrite: &'static str,
    pub delete: &'static str,
    /// Each for a count of 1, then any other count.
    pub games_word: [&'static str; 2],
    pub games_deleted: [&'static str; 2],
    pub games_kept: [&'static str; 2],
    pub mute: &'static str,
    pub mute_duck: &'static str,
    pub note_volume: &'static str,
    pub metronome_volume: &'static str,
    pub voice: &'static str,
    pub voice_unavailable: &'static str,
    pub game_over: &'static str,
    pub new_best: &'static str,
    pub previous: &'static str,
    pub best: &'static str,
    pub right: &'static str,
    pub wrong: &'static str,
    pub play_again: &'static str,
    pub home: &'static str,
    pub enter: &'static str,
    pub esc: &'static str,
    pub custom: &'static str,
    pub abandoned: &'static str,
    pub record_mark: &'static str,
    /// Tab names of the Stats screen, in the order of `STATS_TABS`.
    pub stats_tabs: [&'static str; 1],
    pub history_unavailable: &'static str,
    pub months: [&'static str; 12],
}

pub static EN: Tr = Tr {
    clefs: ["G clef", "F clef", "G and F clefs"],
    score: "Score",
    kind_label: "Type",
    kinds: ["Stream", "Page"],
    quit: "Quit",
    time: "Time",
    clef_label: "Clef",
    presets: "Presets",
    notes_label: "Notes",
    notes_count: "notes",
    interval_label: "Interval between notes",
    stepwise: "stepwise",
    leaps: "big leaps",
    intervals: ["second", "third", "fourth", "fifth", "sixth", "seventh", "octave"],
    duration_label: "Duration",
    speed_label: "Speed",
    speeds: ["very slow", "slow", "normal", "fast", "very fast"],
    metronome_label: "Metronome",
    off: "off",
    best_for_settings: "Best for these settings",
    settings: "Settings",
    stats: "Stats",
    set: "set",
    modified: "modified",
    name_taken: "name taken",
    cancel: "Cancel",
    overwrite: "Overwrite",
    delete: "Delete",
    games_word: ["game", "games"],
    games_deleted: ["and its answers will be deleted.", "and their answers will be deleted."],
    games_kept: ["stays in Stats as custom.", "stay in Stats as custom."],
    mute: "Mute",
    mute_duck: "Mute the duck",
    note_volume: "Note volume",
    metronome_volume: "Metronome volume",
    voice: "Voice answers",
    voice_unavailable: "Voice answers (unavailable)",
    game_over: "Game over",
    new_best: "New best!",
    previous: "previous:",
    best: "Best:",
    right: "right",
    wrong: "wrong",
    play_again: "Play again",
    home: "Home",
    enter: "Enter",
    esc: "Esc",
    custom: "custom",
    abandoned: "abandoned",
    record_mark: "★ best",
    stats_tabs: ["History"],
    history_unavailable: "History unavailable",
    months: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
};

pub fn current() -> &'static Tr {
    &EN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_names_clefs_not_keys() {
        assert!(EN.clefs.iter().all(|c| !c.contains("key")));
        assert_eq!(EN.clefs[0], "G clef");
    }
}
