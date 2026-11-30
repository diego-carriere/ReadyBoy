# SolfaRead pour Linux (Rust + macroquad) — Plan d'implémentation

> **Pour l'agent qui exécute :** sous-skill requis : `superpowers:executing-plans` (exécution native, voir la fin du plan). Les étapes utilisent des cases `- [ ]`.

**Goal :** recréer l'appli Android SolfaRead v1.2 (entraînement à la lecture de notes) en programme natif Linux, avec exactement les mêmes fonctionnalités.

**Architecture :** un seul binaire Rust. macroquad affiche les sprites de l'atlas d'origine, joue les sons et gère la fenêtre. La logique du jeu (portage de `Chopin`, `Metronom` et des règles de `GLRenderer`) vit dans `game.rs`, testée sans fenêtre ; `main.rs` gère les écrans, le dessin et les sons. Les ressources d'origine sont extraites de l'APK puis intégrées au binaire (`include_bytes!`).

**Tech Stack :** Rust stable (édition 2024), macroquad 0.4.16 avec la feature `audio`, seule dépendance. Outils ponctuels : unzip et ffmpeg (déjà installés).

**Spec :** la section « Spécification » ci-dessous, tirée du désassemblage de `solfaread.apk` (aucun dépôt de code source trouvé ; auteur Christophe Thommeret).

## Contexte

L'utilisateur reprend SolfaRead, une appli Android de lecture de notes (Java + OpenGL ES 1.1, une vingtaine de classes), pour l'améliorer plus tard. Première étape : la faire tourner sous Linux avec une stack performante, **sans aucune fonctionnalité en plus**. Il a choisi Rust + macroquad. Le code source n'étant publié nulle part, tout le comportement décrit ci-dessous vient du bytecode décompilé, des fichiers d'écran (layouts) et de `resources.arsc`.

## Spécification

### Écrans
1. **Accueil** — image de fond `background` ; titre « SolfaRead » en blanc, serif gras italique, centré en haut. Dans le tiers central de la largeur, centrés verticalement : liste déroulante « clé » (5 choix), liste « niveau » (Niveau 1 à 5), boutons **Score**, **Réglages**, **GO !**. Les sélections de départ viennent des préférences `current_mode` / `current_level` (0 par défaut). Elles ne sont enregistrées qu'au clic sur GO !, qui lance la partie avec `mode = clé*10 + niveau`.
2. **Réglages** — boîte de dialogue au-dessus de l'accueil, fond assombri `rgba(0,0,0,0.6)`. Titre « Réglages ». 4 cases à cocher :
   - « Do Ré Mi » (`notesMode` : 0 = coché, 1 = décoché) ;
   - « Grands boutons » (`bigButtons`) ;
   - « Muet » (`muteSound`) ;
   - « Faire taire le canard » (`muteDuck`).

   Bouton « OK » = enregistre. Échap ou clic hors de la boîte = annule.
3. **Scores** — image de fond. Tableau centré sur la moitié centrale de la largeur :
   - ligne d'en-tête « Niveaux | 1 | 2 | 3 | 4 | 5 » ;
   - une ligne par clé (« Clef de Sol », « Clef de Fa », « Sol et Fa », « Clef d'Ut 3 », « Clef d'Ut 4 ») avec le meilleur score `prefs["{clé*10+niveau}"]` (0 s'il n'existe pas).

   Couleurs : en-têtes et étiquettes sur fond `#B0B0FF` (alpha 0xDD), texte noir ; scores sur fond `#0000FF` (alpha 0x45), texte blanc. 1 dp d'espace entre les cellules.
4. **Partie** — image de fond ; zone de portée sur toute la largeur et rangée de 7 boutons de notes en bas (voir « Mise en page »). Durée : 2 min. À la fin, boîte de dialogue :
   - titre « C'est votre meilleur score » si `score > best`, sinon « Votre score » ;
   - message : le score ;
   - bouton « OK ».

   OK, Échap ou clic hors de la boîte : si `score > prefs[mode]`, le score est enregistré ; puis retour à l'accueil.

### Règles de partie (constantes exactes)
- Durée `DURATION_MS = 120_000`. Pénalité d'une mauvaise réponse : `start_ms -= 3_000`, donc le temps écoulé saute de 3 s.
- Bonne réponse : `score += 1` et la note est jouée.
- Mauvaise réponse : la note est marquée « bad » (dessinée en rouge avec son nom) et `coin.wav` est joué (le « canard »).
- Dans les deux cas, la note courante passe à la suivante.
- Une seule réponse par image : le clic est mémorisé (`last_key`, le dernier clic écrase le précédent) puis appliqué au début de l'image suivante. Il est ignoré si la partie est finie ou s'il n'y a pas de note courante.
- Sons : volume 0,5 ; **un seul son à la fois** (on arrête le précédent avant de jouer le suivant). `muteSound` coupe tous les sons, `muteDuck` coupe seulement le canard.

### Notes, clés, niveaux
- Une note `n` va de 0 à 32 et correspond à l'échantillon `nNN.ogg` : `n=0` = La1, `n=16` = Do4 (do central), `n=32` = Mi6.
- Nom de la note (0 = Do … 6 = Si) : `note_name(n) = (n % 7 + 5) % 7`. Le bouton k (0 = Do … 6 = Si) est la bonne réponse si `k == note_name(n)`.
- Index des clés : 0 Sol, 1 Fa, 2 Sol+Fa, 3 Ut 3, 4 Ut 4.
- Tables indexées `[clé][niveau]` :
  - `BASES = [[16,23,26,12,12],[10,3,14,0,0],[12,8,4,0,0],[10,17,20,6,6],[8,15,18,4,4]]`
  - `RANGES = [[7,7,7,7,21],[7,7,7,7,21],[8,16,24,33,33],[7,7,7,7,21],[7,7,7,7,21]]`
- Tirage des notes (uniforme, répétitions permises), avec `b = BASES[clé][niveau]`, `r = RANGES[clé][niveau]` et `rand(m)` dans [0, m) :
  - clé ≠ 2 : `n = b + rand(r)` ;
  - clé 2 (Sol+Fa), selon le compteur de notes déjà tirées `c` (0, 1, 2…) : si `c` est pair, `n = 16 + rand(b + r − 16)` (portée de Sol) ; s'il est impair, `n = b + rand(16 − b)` (portée de Fa).
- Position verticale : `k = n − offset`, avec offset 12 (Sol), 0 (Fa), 6 (Ut 3), 4 (Ut 4).
  - En Sol+Fa : si `n < 16`, portée du bas avec `k = n` ; sinon portée du haut avec `k = n − 12`.
  - Toutes les coordonnées d'une note sont relatives à sa portée ; celle du haut est décalée de +100 unités.
  - Contrôle : `k = 6` correspond à la ligne du bas (Mi4 en clé de Sol, Sol2 en clé de Fa).

### Défilement (portage de `Metronom`, `SPACING = 45`, vitesse max 240)
- `new(end, start, spacing, now)` : `offset = end`, `len = end − start`, `time = now`. Créé avec `end = largeur visible en unités` et `start = START_X = 40 + 45 = 85`.
- `update(pos, now) -> bool` :
```
pos = max(pos, start)
speed = 240 / len * ((pos - start) + spacing / 4)
dt = (now - time) * spacing / 1000 * speed / 60
if pos - dt < start { dt = pos - start }      // la note courante s'arrête juste après la barre
offset -= dt
let wrapped = offset < 0; if wrapped { offset += spacing }   // une seule fois, comme l'original
time = now; wrapped
```
- **Passe d'affichage** (portage de `GLRenderer.draw`), à chaque image. `x` part de `offset`, puis tant que `x < largeur visible` :
  1. `idx` = position de lecture dans la file, puis `n = next()`.
  2. Si `current == -1`, alors `current = idx`.
  3. Lire `bad(idx)`, **avant** l'étape suivante.
  4. Si `idx == current` :
     - si `x < START_X` : `set_bad(current)` et `current = -1` ; la note suivante devient courante dans la même passe ;
     - sinon : fenêtre bleue derrière la note, et `pos = x − 3`.
  5. `x += 45`.

  Si aucune note n'est courante, `pos` vaut la largeur visible.
- Ensuite : `elapsed = metronom.time − start_ms`. Si la partie est en cours :
  - `elapsed ≥ 120 000` → fin de partie ;
  - sinon, si `update(pos, now)` renvoie vrai → retirer la première note de la file et faire `current -= 1`.

  Garder `current: i32` avec −1 pour « aucune », comme l'original.
- Redimensionner la fenêtre pendant une partie la relance (comme `onSurfaceChanged` sous Android).

### Rendu

Atlas `texture.png` de 512×256. 1 unité = 1 pixel de l'atlas ; l'axe y part du bas de la zone de portée et monte.

| Sprite | Rectangle dans l'atlas (x,y,w,h) | | Sprite | Rectangle dans l'atlas |
|---|---|---|---|---|
| portée | 0,0,330,100 | | ligne supplémentaire | 127,201,17,3 |
| portée double | 0,0,330,200 | | barre de temps (vert dégradé) | 146,201,1,10 |
| clé de Sol | 331,0,40,100 | | note, queue en haut | 0,213,11,29 |
| clé de Fa | 331,100,40,100 | | idem en rouge | 12,213,11,29 |
| fond de clé | 372,0,40,100 | | note, queue en bas | 24,213,11,29 |
| fond de clé double | 372,0,40,200 | | idem en rouge | 36,213,11,29 |
| clé d'Ut 3 | 454,0,40,100 | | étiquettes Do…Si (images fixes) | x=18·i, y=201, 18×11 |
| clé d'Ut 4 | 454,100,40,100 | | | |

- `ratio = (hauteur_zone − ct) / 100`, à multiplier par 0,5 en Sol+Fa. Conversion unité → écran : `X = u·ratio`, `Y = bas_zone − (v + h_sprite)·ratio`. Largeur visible en unités : `largeur_fenêtre / ratio`.
- Ordre de dessin :
  1. rectangle noir sur toute la zone ;
  2. portée étirée à `largeur × 100·ratio` (portée double : `200·ratio`), collée en bas de la zone ;
  3. pour chaque note visible : lignes supplémentaires, note, étiquette si « bad », fenêtre si c'est la note courante ;
  4. fond de clé et clé en (0,0), barre limite en x = 85. En Sol+Fa : clé de Fa en bas, clé de Sol et deuxième barre en haut (+100) ;
  5. barre de temps.
- Note : `up = 9.5 + 3.5·k`.
  - Si `k > 17` : sprite à queue en bas placé en `(x, up − 19)`, étiquette en `(x − 9, up − 14)`.
  - Sinon : sprite à queue en haut placé en `(x, up)`, étiquette en `(x, up + 15)`.
  - Si la note est « bad » : version rouge et étiquette `note_name(n)`.
- Lignes supplémentaires (sprite placé en `(x − 3, p − 1)`) :
  - si `up < 35` : `p = 28, 21, 14…` tant que `p > up + 1` ;
  - si `up > 63` : `p = 70, 77, 84…` tant que `p < up + 6`.
- Fenêtre de la note courante : rectangle de 17×100 unités en `(x − 3, 0)` de sa portée, couleur `rgba(0, 0, 0.5, 0.2)`.
- Barre limite : 1×100 unités en x = 85, couleur `rgba(0, 0, 0, 0.2)`.
- Barre de temps : bande de `ct` px tout en haut de la zone. D'abord un rectangle rouge `rgb(153,0,0)` sur toute la largeur, puis le sprite vert étiré à `largeur × ct` et décalé vers la droite de `elapsed/120000 · largeur`.
- Aucune note ne sort de sa portée (`k` reste entre 0 et 20, donc y entre 9,5 et 89,5) : pas besoin de découper le dessin.

### Mise en page de l'écran de partie (algorithme d'origine, en mm)
L'original calcule en mm physiques de téléphone. On fait comme si la hauteur de la fenêtre mesurait 65 mm : `dpi = H / 65 · 25.4`, à commenter dans le code par `// shortcut: hauteur de fenêtre = 65 mm (téléphone en paysage), passer au vrai DPI si on veut des tailles physiques`.

Calculs en f32, comme l'original :
```
itm = 25.39 ; ct = (0.8·dpi/itm) as i32
bw = if big {15} else {8} (mm) ; gh = 200 (px) ; margin = 5 ; 7 boutons
if bw·7·dpi/itm + 40 > W { bw = ((W − 40)·itm/dpi/7) as i32 }
while (gh+2)·itm/dpi < 50 && (gh+2+margin+ct) + bw·dpi/itm < H { gh += 2 }
while (gh+margin+ct) + (bw+1)·dpi/itm < H && (bw+1)·dpi/itm·7 < W − 2·margin && bw < 15 { bw += 1 }
btn = (bw·dpi/itm) as i32                       // boutons carrés de btn×btn px
zone_h = if Sol+Fa { gh + ct } else { gh/2 + ct }   // division entière
reste = H − zone_h − btn ; zone_y = 0.4·reste     // marges verticales 0.1 et 0.15 d'Android
boutons collés en bas et centrés : x0 = (W − 7·btn)/2
```
- Garde-fous : `btn ≥ 1`, `reste ≥ 0`, taille de police ≥ 1 (fenêtre minuscule).
- Libellés des boutons : `notesMode == 0` → Do Ré Mi Fa Sol La Si ; `notesMode == 1` → C D E F G A B.
- Toutes les autres tailles d'interface sont en dp Android, avec 1 dp = `dpi/160` px (même dpi virtuel) : titre 40 dp, marges 16 dp, texte des widgets 18 dp, texte des boutons de notes ≈ 0,35·btn.

### Préférences (`$XDG_CONFIG_HOME/solfaread/prefs`, sinon `~/.config/solfaread/prefs`)
- Une ligne `clé=entier` par réglage : `current_mode`, `current_level`, `notesMode`, `bigButtons`, `muteSound`, `muteDuck` (0/1), et les meilleurs scores `"0"` à `"44"` (la clé est le mode).
- Écriture atomique (fichier temporaire puis renommage). Les lignes invalides sont ignorées. Un échec d'écriture affiche un message sur stderr sans planter.
- Si `notesMode` est absent : 0 quand la langue est le français, 1 sinon. C'est la seule différence volontaire avec l'original : celui-ci prenait un défaut différent pour les boutons et pour la case à cocher.

### Textes
Langue : premier non vide parmi LC_ALL, LC_MESSAGES, LANG. Commence par « fr » → français ; sinon anglais.

| Élément | EN | FR |
|---|---|---|
| liste des clés | G key / F key / G and F keys / C 3 key / C 4 key | Clef de Sol / Clef de Fa / Clefs de Sol et Fa / Clef d'Ut 3 / Clef d'Ut 4 |
| liste des niveaux | Level 1…5 | Niveau 1…5 |
| boutons de l'accueil | Score / Settings / GO ! | Score / Réglages / GO ! |
| réglages | Settings ; Do Ré Mi ; Big buttons ; Mute ; Mute the duck ; OK | Réglages ; Do Ré Mi ; Grands boutons ; Muet ; Faire taire le canard ; OK |
| tableau des scores | Levels ; G key / F key / G and F keys / C 3 key / C 4 key | Niveaux ; Clef de Sol / Clef de Fa / Sol et Fa / Clef d'Ut 3 / Clef d'Ut 4 |
| fin de partie | Your score / This is your best score ; OK | Votre score / C'est votre meilleur score ; OK |

### Adaptations à l'ordinateur (nécessaires, ce ne sont pas des fonctionnalités)
- Le toucher devient la souris (clic au relâchement, comme Android). Le bouton Retour d'Android devient **Échap** :
  - en partie → retour à l'accueil sans enregistrer ;
  - écran des scores → accueil ;
  - dialogue ouvert → annule ;
  - liste déroulante ouverte → la ferme ;
  - accueil → quitte l'appli.
- Fenêtre de 1280×720 redimensionnable, titre « SolfaRead », icône de l'appli, synchronisation verticale.
- Pas d'écran « Chargement » (les sons sont intégrés et se chargent en moins d'une seconde). Pas d'équivalent de `onPause` : perdre le focus n'arrête pas la partie.
- Sons convertis une fois pour toutes de 8/11 kHz à 44,1 kHz avec ffmpeg : sinon macroquad les convertit au plus proche voisin, ce qui donne un son métallique. `background.jpg` est converti en PNG, car macroquad ne lit que le PNG et le TGA.

### Volontairement exclu (absent de l'original)
Raccourcis clavier pour les notes, MIDI, statistiques, plein écran par une touche, paquet .deb/AppImage/Flatpak, chaînes inutilisées de l'APK (Help, Save, Loading).

## Global Constraints
- Rust stable, édition 2024. `macroquad = { version = "0.4.16", features = ["audio"] }` est la **seule** dépendance.
- Toutes les ressources sont intégrées avec `include_bytes!` : le binaire est autonome.
- Les valeurs de la spec sont recopiées telles quelles (BASES, RANGES, 120 000, 3 000, 45, 240, 85, 65 mm, rectangles de l'atlas, couleurs, volume 0,5).
- Profil release : `lto = true`, `codegen-units = 1`, `strip = true`. En debug : `[profile.dev.package."*"] opt-level = 3`.
- Fenêtre : backend X11 par défaut de miniquad (via XWayland sous Wayland) et `platform.swap_interval = Some(1)`.
- Aucun commit sans demande explicite de l'utilisateur (`cargo init` crée le dépôt git).

## Review Focus
1. Fichier de préférences absent, corrompu, ou dossier impossible à écrire → l'appli démarre avec les valeurs par défaut et ne plante jamais (test en tâche 4).
2. Fenêtre minuscule, très large ou très haute → mise en page sans plantage ni taille négative (test en tâche 6).
3. Clics rapides (plusieurs dans la même image) → une seule réponse par image, jamais comptée deux fois (test en tâche 3).
4. Redimensionnement en pleine partie → partie relancée proprement, sans note fantôme (vérification manuelle en tâche 6).
5. Aucun périphérique audio → le jeu reste jouable sans son : le fil audio de quad-snd s'arrête seul et le jeu continue (vérification manuelle, voir « Vérification »).

## Structure des fichiers
- `Cargo.toml` — dépendance et profils de compilation.
- `tools/extract_assets.sh` — régénère `assets/` à partir de l'APK (garde la trace de la provenance).
- `assets/` — texture.png, background.png, coin.wav, n00 à n32.ogg (44,1 kHz), icon16/32/64.rgba, DejaVuSans.ttf, DejaVuSerif-BoldItalic.ttf, DejaVu-LICENSE (42 fichiers).
- `src/game.rs` — notes, défilement, règles de partie (sans dépendance à l'affichage, testé).
- `src/prefs.rs` — enregistrement clé=entier (testé).
- `src/i18n.rs` — textes anglais et français.
- `src/main.rs` — fenêtre, chargement, widgets (bouton, case à cocher, liste déroulante), écrans, mise en page, dessin, sons.
- `README.md` — compiler, lancer, tester ; Échap = Retour ; provenance et licence des ressources.
- `docs/superpowers/plans/2026-11-30-solfaread-linux.md` — copie de ce plan (seule trace écrite du comportement d'origine).

---

### Tâche 1 : Socle — Rust, projet, ressources, fenêtre

**Files :** créer `Cargo.toml`, `src/main.rs`, `tools/extract_assets.sh`, `assets/*`, `README.md`, `docs/superpowers/plans/2026-11-30-solfaread-linux.md`.
**Interfaces :** produit `assets/` (noms ci-dessus) et `fn window_conf() -> Conf`.

- [ ] **Étape 1 :** installer Rust. C'est à l'utilisateur de le faire (modifie `~/.cargo`, `~/.rustup` et le profil du shell) : `! curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y`. Attendu : `~/.cargo/bin/cargo --version` répond.
- [ ] **Étape 2 :** lancer `cargo init --name solfaread` dans `solfaMore/`, compléter `Cargo.toml` selon les Global Constraints, et copier ce plan dans `docs/superpowers/plans/`.
- [ ] **Étape 3 :** écrire `tools/extract_assets.sh`. Script bash avec `set -euo pipefail` ; il prend le chemin de l'APK en argument et dézippe dans un dossier temporaire. Il doit :
  - copier `res/raw/texture.png` ;
  - convertir `background.jpg` en `background.png` ;
  - convertir `n00` à `n32.ogg` avec `ffmpeg -ar 44100 -c:a libvorbis -q:a 4`, et `coin.wav` avec `-ar 44100 -c:a pcm_s16le` ;
  - convertir `res/drawable-xxhdpi-v4/ic_launcher.png` en `icon{16,32,64}.rgba` (`-vf scale=S:S -f rawvideo -pix_fmt rgba`) ;
  - copier `/usr/share/fonts/truetype/dejavu/{DejaVuSans.ttf,DejaVuSerif-BoldItalic.ttf}`, et `/usr/share/doc/fonts-dejavu-core/copyright` sous le nom `DejaVu-LICENSE`.
- [ ] **Étape 4 :** lancer `bash tools/extract_assets.sh solfaread.apk`. Vérifier :
  - `ls assets | wc -l` → `42` ;
  - `ffprobe -v error -show_entries stream=sample_rate -of csv=p=0 assets/n16.ogg` → `44100` ;
  - `stat -c %s assets/icon64.rgba` → `16384`.
- [ ] **Étape 5 :** écrire un `main.rs` minimal :
  - `window_conf()` : titre « SolfaRead », 1280×720, `window_resizable: true`, `high_dpi: true`, `icon: Some(Icon { small: *include_bytes!("../assets/icon16.rgba"), … })`, `platform.swap_interval = Some(1)` ;
  - au démarrage, `rand::srand(miniquad::date::now() as u64)` ;
  - une boucle qui dessine `background.png` étiré sur toute la fenêtre.
- [ ] **Étape 6 :** `cargo run` → une fenêtre « SolfaRead » affiche le fond et suit le redimensionnement.
- [ ] **Étape 7 :** écrire `README.md` (une quinzaine de lignes) : `cargo run --release`, `cargo test`, Échap = Retour, ressources issues de l'APK de Christophe Thommeret (licence à confirmer avant toute redistribution), polices DejaVu (licence jointe).

### Tâche 2 : Tirage et vérification des notes (`src/game.rs`)

**Files :** créer `src/game.rs` ; ajouter `mod game;` dans `main.rs`.
**Interfaces :** produit
- `pub fn note_name(n: u8) -> usize`
- `pub fn placement(clef: usize, n: u8) -> (f32, usize)` — renvoie `(k, portée)` avec portée 0 = unique ou du bas, 1 = du haut
- `pub struct Notes` ; `Notes::new(clef: usize, level: usize) -> Notes` ; `next(&mut self) -> u8` ; `to_first(&mut self)` ; `remove_first(&mut self)` ; `index(&self) -> usize` ; `get(&self, idx: i32) -> Option<(u8, bool)>` (note et marque « bad ») ; `set_bad(&mut self, idx: i32)` ; `answer(&mut self, key: usize, idx: i32) -> Option<bool>` (marque la note « bad » si la réponse est fausse)

- [ ] **Étape 1 : tests** (dans `game.rs`, `#[cfg(test)] mod tests { use super::*; … }`) :
```rust
#[test] fn names() { assert_eq!(note_name(0), 5); assert_eq!(note_name(16), 0); assert_eq!(note_name(32), 2); }
#[test] fn bottom_line() {
    assert_eq!(placement(0, 18), (6.0, 0)); assert_eq!(placement(1, 6), (6.0, 0));
    assert_eq!(placement(3, 12), (6.0, 0)); assert_eq!(placement(4, 10), (6.0, 0));
    assert_eq!(placement(2, 15), (15.0, 0)); assert_eq!(placement(2, 16), (4.0, 1));
}
#[test] fn ranges() { for clef in [0, 1, 3, 4] { for level in 0..5 {
    let (b, r) = (BASES[clef][level], RANGES[clef][level]); let mut s = Notes::new(clef, level);
    let v: Vec<u8> = (0..2000).map(|_| s.next()).collect();
    assert!(v.iter().all(|&n| n >= b && n < b + r));
    assert_eq!(*v.iter().min().unwrap(), b); assert_eq!(*v.iter().max().unwrap(), b + r - 1);
} } }
#[test] fn grand_staff_alternates() { for level in 0..5 {
    let (b, r) = (BASES[2][level], RANGES[2][level]); let mut s = Notes::new(2, level);
    for i in 0..2000 { let n = s.next(); if i % 2 == 0 { assert!(n >= 16 && n < b + r) } else { assert!(n >= b && n < 16) } }
} }
#[test] fn answer_marks_bad() {
    let mut s = Notes::new(0, 0); let n = s.next();
    assert_eq!(s.answer(note_name(n), 0), Some(true)); assert_eq!(s.get(0), Some((n, false)));
    assert_eq!(s.answer((note_name(n) + 1) % 7, 0), Some(false)); assert_eq!(s.get(0), Some((n, true)));
    assert_eq!(s.answer(0, 5), None); assert_eq!(s.answer(0, -1), None);
}
```
- [ ] **Étape 2 :** `cargo test` → les tests échouent (fonctions non définies).
- [ ] **Étape 3 :** implémenter selon la spec : file `Vec<(u8, bool)>`, index de lecture `seek`, compteur de tirages `c` ; `rand(m)` = `macroquad::rand::gen_range(0, m)` (le test `ranges` vérifie que la borne haute est bien exclue).
- [ ] **Étape 4 :** `cargo test` → tout passe.

### Tâche 3 : Défilement et règles de partie (`src/game.rs`)

**Interfaces :** utilise la tâche 2. Produit :
- `pub const DURATION_MS: f64 = 120_000.0; pub const PENALTY_MS: f64 = 3_000.0; pub const SPACING: f32 = 45.0; pub const START_X: f32 = 85.0;`
- `pub struct Metronom` (champs privés `start, len, spacing, offset: f32`, `time: f64`) ; `Metronom::new(end: f32, start: f32, spacing: f32, now_ms: f64) -> Metronom` ; `update(&mut self, pos: f32, now_ms: f64) -> bool`
- `pub struct VisNote { pub x: f32, pub n: u8, pub bad: bool, pub current: bool }`
- `pub struct Game { pub notes: Notes, pub clef: usize, pub level: usize, pub score: i32, pub best: i32, pub stopped: bool, metronom: Metronom, start_ms: f64, current: i32, key: Option<usize> }`
- `Game::new(clef, level, best: i32, view_w: f32, now_ms: f64) -> Game` (`start_ms = now_ms`, metronome `new(view_w, START_X, SPACING, now_ms)`, `current = -1`) ; `press(&mut self, key: usize)` ; `apply_key(&mut self) -> Option<(bool, u8)>` (renvoie : réponse juste ?, note jouée) ; `visible(&mut self, view_w: f32) -> (Vec<VisNote>, f32)` (la passe d'affichage ; le second élément est `pos`) ; `tick(&mut self, pos: f32, now_ms: f64) -> bool` (vrai uniquement à l'image où la partie se termine) ; `elapsed_ms(&self) -> f64` ; `mode(&self) -> usize`

- [ ] **Étape 1 : tests :**
```rust
#[test] fn stops_at_bar() { let mut m = Metronom::new(1000.0, 85.0, 45.0, 0.0);
    assert!(!m.update(100.0, 60_000.0)); assert_eq!(m.offset, 985.0);
    assert!(!m.update(85.0, 120_000.0)); assert_eq!(m.offset, 985.0); }
#[test] fn wraps() { let mut m = Metronom::new(1000.0, 85.0, 45.0, 0.0); m.offset = 1.0;
    assert!(m.update(1000.0, 10.0)); assert!(m.offset > 44.0 && m.offset < 45.0); }
fn ready() -> (Game, u8) { let mut g = Game::new(0, 0, 0, 1000.0, 0.0);
    let (_, pos) = g.visible(1000.0); g.tick(pos, 16.0); let (v, _) = g.visible(1000.0);
    assert!(v[0].current); (g, v[0].n) }
#[test] fn correct_answer_scores() { let (mut g, n) = ready(); let e = g.elapsed_ms();
    g.press(note_name(n)); assert_eq!(g.apply_key(), Some((true, n)));
    assert_eq!(g.score, 1); assert_eq!(g.elapsed_ms(), e); }
#[test] fn wrong_answer_costs_3s() { let (mut g, n) = ready(); let e = g.elapsed_ms();
    g.press((note_name(n) + 1) % 7); assert_eq!(g.apply_key(), Some((false, n)));
    assert_eq!(g.score, 0); assert_eq!(g.elapsed_ms(), e + 3000.0); assert_eq!(g.notes.get(0), Some((n, true))); }
#[test] fn one_answer_per_frame() { let (mut g, n) = ready();
    g.press((note_name(n) + 1) % 7); g.press(note_name(n));
    assert_eq!(g.apply_key(), Some((true, n))); assert_eq!(g.apply_key(), None); assert_eq!(g.score, 1); }
#[test] fn missed_note_moves_on() { let (mut g, n) = ready(); g.metronom.offset = 80.0;
    let (v, _) = g.visible(1000.0); assert_eq!(g.notes.get(0), Some((n, true))); assert!(!v[0].current && v[1].current); }
#[test] fn ends_after_two_minutes() { let (mut g, _) = ready(); let (mut ended, mut t) = (0, 16.0);
    while t < 130_000.0 { t += 16.0; let (_, pos) = g.visible(1000.0); if g.tick(pos, t) { ended += 1 } }
    assert_eq!(ended, 1); assert!(g.stopped); g.press(0); assert_eq!(g.apply_key(), None); }
```
- [ ] **Étape 2 :** `cargo test` → les nouveaux tests échouent.
- [ ] **Étape 3 :** implémenter `Metronom`, `visible` et `tick` selon la spec (section « Défilement »). `apply_key` : vide toujours `key` ; renvoie `None` si la partie est finie, si `current < 0` ou s'il n'y a pas de note ; sinon `+1` au score ou `start_ms -= PENALTY_MS`, puis `current += 1`.
- [ ] **Étape 4 :** `cargo test` → tout passe.

### Tâche 4 : Préférences et textes

**Files :** créer `src/prefs.rs` et `src/i18n.rs`.
**Interfaces :** produit
- `pub struct Prefs` ; `Prefs::load() -> Prefs` (chemin par défaut de la spec) ; `Prefs::load_from(path: PathBuf) -> Prefs` ; `get(&self, key: &str) -> Option<i32>` ; `set(&mut self, key: &str, value: i32)` ; `save(&self) -> std::io::Result<()>`
- `pub struct Tr { pub fr: bool, pub clefs: [&'static str; 5], pub levels: [&'static str; 5], pub score: &'static str, pub settings: &'static str, pub big_buttons: &'static str, pub mute: &'static str, pub mute_duck: &'static str, pub levels_header: &'static str, pub table_rows: [&'static str; 5], pub your_score: &'static str, pub best_score: &'static str }` ; `pub static EN: Tr` ; `pub static FR: Tr` ; `pub fn current() -> &'static Tr`. Les textes identiques dans les deux langues (« SolfaRead », « GO ! », « OK », « Do Ré Mi », « 1 »…« 5 ») restent des constantes de `main.rs`.

- [ ] **Étape 1 : tests** dans `prefs.rs` :
```rust
fn tmp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("solfaread-test-{}-{name}", std::process::id())).join("prefs") }
#[test] fn roundtrip() { let p = tmp("rt"); let mut a = Prefs::load_from(p.clone());
    a.set("14", 37); a.set("muteDuck", 1); a.save().unwrap();
    let b = Prefs::load_from(p); assert_eq!(b.get("14"), Some(37)); assert_eq!(b.get("muteDuck"), Some(1)); assert_eq!(b.get("0"), None); }
#[test] fn missing_or_garbage() { let p = tmp("bad"); assert_eq!(Prefs::load_from(p.clone()).get("0"), None);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(&p, "x\n=3\n12=abc\n20=5\n").unwrap();
    assert_eq!(Prefs::load_from(p).get("20"), Some(5)); }
```
- [ ] **Étape 2 :** `cargo test prefs` → les tests échouent.
- [ ] **Étape 3 :** implémenter `Prefs` (une `BTreeMap<String, i32>` ; `save` fait `create_dir_all`, écrit `prefs.tmp` puis le renomme). Écrire `i18n.rs` avec le tableau « Textes » de la spec.
- [ ] **Étape 4 :** `cargo test` → tout passe.

### Tâche 5 : Menus — accueil, réglages, scores

**Files :** modifier `src/main.rs`.
**Interfaces :** utilise `Prefs` et `i18n::current()`. Produit :
- `enum Screen { Start, Scores, Game(game::Game) }`
- `struct Assets` (textures, polices, sons), chargée une seule fois
- widgets `button(r: Rect, label: &str, fs: f32) -> bool`, `checkbox(r: Rect, label: &str, value: &mut bool, fs: f32)`, `dropdown(r: Rect, items: &[&str], selected: &mut usize, open: &mut bool, fs: f32)`

- [ ] **Étape 1 :** écrire les widgets à la main (rectangle gris clair, texte DejaVu Sans centré, survol, clic au relâchement). On n'utilise pas le module d'interface de macroquad : il se dessine toujours en dernier, donc par-dessus l'assombrissement des dialogues, et son habillage demande autant de code.
- [ ] **Étape 2 :** écran d'accueil (spec, écran 1). La liste ouverte se dessine en dernier.
- [ ] **Étape 3 :** dialogue Réglages (spec, écran 2). Les widgets de l'accueil ne sont pas dessinés tant qu'il est ouvert.
- [ ] **Étape 4 :** écran Scores (spec, écran 3).
- [ ] **Étape 5 :** gestion d'Échap selon « Adaptations à l'ordinateur ». GO ! enregistre les préférences et ouvre `Screen::Game` (pour l'instant le fond seul, Échap pour revenir).
- [ ] **Étape 6 :** vérification manuelle avec `cargo run` :
  - choisir une clé et un niveau, cliquer GO !, relancer l'appli → les choix sont conservés ;
  - cocher les 4 réglages, OK, relancer → ils sont toujours cochés ;
  - `cat ~/.config/solfaread/prefs` montre les clés ;
  - `LANG=en_US.UTF-8 cargo run` puis `LANG=fr_FR.UTF-8 cargo run` → textes en anglais puis en français ;
  - le tableau des scores n'affiche que des 0.

### Tâche 6 : Partie — mise en page et dessin de la portée

**Files :** modifier `src/main.rs`.
**Interfaces :** utilise `Game::{new, visible, tick, elapsed_ms}`, `placement` et `note_name`. Produit `struct Layout { zone_y: f32, zone_h: f32, ct: f32, btn: f32, btn_x0: f32 }` et `fn layout(w: f32, h: f32, big: bool, both: bool) -> Layout`.

- [ ] **Étape 1 : test** dans `main.rs` :
```rust
#[test] fn layout_sane() {
    for (w, h) in [(1.0, 1.0), (30.0, 300.0), (320.0, 200.0), (1280.0, 720.0), (3840.0, 400.0), (800.0, 2000.0)] {
        for big in [false, true] { for both in [false, true] { let l = layout(w, h, big, both);
            assert!(l.btn >= 1.0 && l.zone_y >= 0.0 && l.ct >= 0.0 && l.zone_h > l.ct); } } }
    let l = layout(1280.0, 720.0, false, false); assert_eq!((l.btn, l.zone_h, l.ct), (144.0, 285.0, 8.0));
}
```
- [ ] **Étape 2 :** `cargo test layout` → le test échoue.
- [ ] **Étape 3 :** implémenter `layout` (spec, « Mise en page »).
- [ ] **Étape 4 :** dessin de la zone de portée (spec, « Rendu ») :
  - `Game::new(clé, niveau, prefs[mode] ou 0, largeur/ratio, get_time()*1000)` au lancement de la partie, et à chaque changement de taille de la fenêtre ;
  - à chaque image : `visible()`, puis dessin, puis `tick(pos, get_time()*1000)` ;
  - les 7 boutons de notes sont dessinés mais restent inactifs pour l'instant.
- [ ] **Étape 5 :** `cargo test` passe. Vérification manuelle pour chacune des 5 clés :
  - la portée et la clé sont correctes ;
  - les notes entrent par la droite et s'arrêtent juste après la barre ;
  - la fenêtre bleue est sur la note courante ;
  - des lignes supplémentaires apparaissent sous et sur la portée (niveau 5) ;
  - en Sol+Fa, double portée avec alternance haut/bas ;
  - la barre de temps vire au rouge en 2 min ;
  - redimensionner la fenêtre relance la partie.

### Tâche 7 : Partie — réponses, sons, fin de partie

**Files :** modifier `src/main.rs`.
**Interfaces :** utilise `Game::{press, apply_key, mode}`, les champs `score`, `best`, `stopped`, et `Prefs`.

- [ ] **Étape 1 :** charger les 33 notes et `coin.wav` avec `load_sound_from_bytes` (une macro `concat!` évite d'écrire 33 lignes `include_bytes!`). Écrire `fn play(&mut self, i: usize)` : `stop_sound` sur le dernier son joué, puis `play_sound(…, PlaySoundParams { looped: false, volume: 0.5 })`.
- [ ] **Étape 2 :** un clic sur le bouton k appelle `game.press(k)`. Au début de chaque image, `apply_key()` :
  - `Some((true, n))` → jouer la note n, sauf si `muteSound` ;
  - `Some((false, _))` → jouer le canard, sauf si `muteSound` ou `muteDuck`.
- [ ] **Étape 3 :** quand `tick` renvoie vrai, ouvrir le dialogue de fin (spec, écran 4). À sa fermeture : si `score > prefs[mode]`, faire `prefs.set(mode, score)` puis `save()` ; retour à l'accueil.
- [ ] **Étape 4 :** vérification manuelle :
  - une bonne réponse joue la bonne hauteur (en clé de Sol, le Do4 est sur la première ligne supplémentaire sous la portée) ;
  - une mauvaise réponse → note rouge avec son nom, cri du canard, la barre de temps saute de 3 s ;
  - « Grands boutons » change bien la taille des boutons ;
  - « Muet » et « Faire taire le canard » sont respectés ;
  - au bout de 2 min, dialogue « C'est votre meilleur score », et la valeur apparaît dans le tableau ;
  - Échap en pleine partie → retour à l'accueil sans enregistrer.

## Vérification de bout en bout
1. `cargo test` passe, et `cargo clippy` ne signale rien de nouveau.
2. `cargo build --release`, puis `ls -lh target/release/solfaread` → quelques Mo, ressources comprises.
3. Jouer une partie complète avec chaque clé. Si un téléphone ou un émulateur Android est disponible, comparer avec l'APK : vitesse de défilement, position des notes, couleurs.
4. Performances : pendant une partie, `ps -o %cpu,rss -C solfaread` → quelques % d'un cœur et moins de 100 Mo de mémoire ; la fenêtre apparaît en moins d'une seconde.
5. Sans son : `ALSA_CONFIG_PATH=/dev/null target/release/solfaread` → l'appli tourne normalement, sans son.

## Risques à connaître
- **Licence des ressources :** aucun dépôt ni licence trouvés ; les images et les sons viennent de l'APK. Pas de problème pour un usage personnel ; avant de publier, confirmer avec l'auteur.
- **Latence audio :** le moteur audio de macroquad (quad-snd) écrit vers ALSA par blocs de 4 096 échantillons, soit environ 90 ms de retard possible. C'est du même ordre que SoundPool sous Android ; à remplacer plus tard si c'est gênant.
- **Qualité des sons d'origine :** les échantillons sont en 8 kHz (son « téléphone ») et sont gardés tels quels.

## Exécution
En natif dans cette session : les tâches s'enchaînent sur les mêmes interfaces, environ 800 lignes de code au total. Puis une relecture complète à la fin.
