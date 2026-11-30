//! English and French texts. The language comes from LC_ALL, LC_MESSAGES or LANG.

pub struct Tr {
    pub fr: bool,
    pub clefs: [&'static str; 5],
    pub levels: [&'static str; 5],
    pub score: &'static str,
    pub settings: &'static str,
    pub big_buttons: &'static str,
    pub mute: &'static str,
    pub mute_duck: &'static str,
    pub levels_header: &'static str,
    pub table_rows: [&'static str; 5],
    pub your_score: &'static str,
    pub best_score: &'static str,
}

pub static EN: Tr = Tr {
    fr: false,
    clefs: ["G key", "F key", "G and F keys", "C 3 key", "C 4 key"],
    levels: ["Level 1", "Level 2", "Level 3", "Level 4", "Level 5"],
    score: "Score",
    settings: "Settings",
    big_buttons: "Big buttons",
    mute: "Mute",
    mute_duck: "Mute the duck",
    levels_header: "Levels",
    table_rows: ["G key", "F key", "G and F keys", "C 3 key", "C 4 key"],
    your_score: "Your score",
    best_score: "This is your best score",
};

pub static FR: Tr = Tr {
    fr: true,
    clefs: ["Clef de Sol", "Clef de Fa", "Clefs de Sol et Fa", "Clef d'Ut 3", "Clef d'Ut 4"],
    levels: ["Niveau 1", "Niveau 2", "Niveau 3", "Niveau 4", "Niveau 5"],
    score: "Score",
    settings: "Réglages",
    big_buttons: "Grands boutons",
    mute: "Muet",
    mute_duck: "Faire taire le canard",
    levels_header: "Niveaux",
    table_rows: ["Clef de Sol", "Clef de Fa", "Sol et Fa", "Clef d'Ut 3", "Clef d'Ut 4"],
    your_score: "Votre score",
    best_score: "C'est votre meilleur score",
};

/// Texts for the user's locale: French when the first set variable starts with "fr", else English.
pub fn current() -> &'static Tr {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    if lang.starts_with("fr") { &FR } else { &EN }
}
