# Revue de code : logique de jeu et écrans

Date : 2026-11-30. Commit revu : `16fcba8`. Rapports liés : [audit](2026-11-30-audit.md), [revue de sécurité](2026-11-30-revue-securite.md).

## Contexte

Revue de `src/game.rs` et `src/main.rs` (commande `/code-review high`), limitée aux bugs probables, chacun avec un scénario concret. Elle respecte les règles du CLAUDE.md : constantes copiées de l'APK intouchables, un seul clic traité par image, boîte de fin qui ignore les clics extérieurs.
Chaque point a ensuite été revérifié dans le code et dans le plan (`docs/superpowers/plans/2026-11-30-solfaread-linux.md`). Le verdict de cette seconde lecture figure en tête de chaque point.

## Règles du CLAUDE.md : respectées

- **Constantes de l'APK :** `BASES`, `RANGES`, durées, vitesse, `START_X`, rectangles de l'atlas et couleurs correspondent mot pour mot au plan.
- **Un clic par image :** `press` écrase le clic précédent et `apply_key` le consomme avec `take()`.
- **Boîte de fin :** elle est appelée avec `outside_cancels = false`, et le test `end_dialog_ignores_clicks_outside` le vérifie.

L'ordre des appels dans une image, le placement des notes, les lignes supplémentaires, la mise en page et la sauvegarde des scores suivent aussi le plan.

## Points signalés

### 1. Fenêtre étroite : aucune note pendant 2 minutes (`src/game.rs:119`)

**Gravité donnée par la revue :** importante. **Verdict :** confirmé.

- **Problème :** `Metronom::new` calcule `len = end - start`, avec `end = w / ratio`. Quand la largeur visible est au plus `START_X` (85 unités), `len` est nul ou négatif. La vitesse devient négative (ou infinie) et `offset` augmente : les notes partent vers la droite et restent hors de l'écran.
- **Scénario :** fenêtre de 220×720 (colonne étroite d'un gestionnaire de fenêtres en mosaïque). `layout` donne un `ratio` d'environ 2,77, donc `view_w` ≈ 79 < 85 et `len` ≈ -6. `visible()` ne produit aucune note, `current` reste à -1, chaque clic est ignoré, et la partie finit sur « Votre score : 0 ». Entre 85 et environ 130 unités, la partie reste jouable, mais avec une seule note visible.
- **Correctif :** limiter `ratio` à `w / (START_X + SPACING)` pour garder `view_w ≥ 130` unités ; la portée s'affiche alors un peu plus petite dans les fenêtres très étroites.
- **Attention :** le correctif de secours proposé par la revue, « protéger `len <= 0` dans `Metronom` », ne suffit pas. `update` ramène `pos` à `START_X` puis force `dt = 0` : les notes resteraient figées hors de l'écran.
- **Fidélité :** l'Android d'origine était sans doute verrouillé en paysage ; ce cas n'y existait pas.

### 2. Le menu d'accueil disparaît sous le dialogue des réglages (`src/main.rs:394`)

**Gravité donnée par la revue :** mineure. **Verdict :** pas un bug.

- **Constat de la revue :** quand le dialogue est ouvert, `start_screen` le dessine puis fait `return None` avant de dessiner les listes et les boutons. Seul le titre reste visible sous le fond assombri.
- **Pourquoi ce n'est pas un bug :** le plan l'impose noir sur blanc (tâche 5, étape 3) : « Les widgets de l'accueil ne sont pas dessinés tant qu'il est ouvert ». On peut discuter la fidélité à l'Android d'origine, qui laissait l'activité visible sous le dialogue, mais le plan a déjà tranché.

### 3. Fermer la fenêtre sur la boîte de fin perd un nouveau record (`src/main.rs:531`)

**Gravité donnée par la revue :** mineure. **Verdict :** confirmé. Ce point manquait dans l'audit.

- **Problème :** le score n'est écrit dans les préférences qu'au moment où la boîte renvoie un résultat (OK ou Échap). Fermer la fenêtre par le gestionnaire de fenêtres quitte la boucle sans rien enregistrer.
- **Scénario :** partie terminée avec 42 points, ancien record 30. La boîte « C'est votre meilleur score » s'affiche ; on ferme la fenêtre avec la croix ou Alt+F4. Au lancement suivant, le tableau affiche toujours 30.
- **Correctif :** enregistrer le meilleur score dès que `tick()` renvoie vrai (fin de partie), et retirer l'enregistrement de la fermeture de la boîte. OK et Échap enregistrent déjà tous les deux, donc le résultat est le même dans tous les cas, fermeture comprise. Le titre de la boîte ne change pas : il compare à `g.best`, lu au début de la partie.

### 4. Espace de 2 dp entre les cellules du tableau des scores (`src/main.rs:471`)

**Gravité donnée par la revue :** mineure. **Verdict :** incertain, purement visuel.

- **Constat de la revue :** chaque cellule est rétrécie de `margin = 1 dp` de chaque côté, donc deux cellules voisines sont à 2 dp l'une de l'autre, alors que le plan dit « 1 dp d'espace entre les cellules ». Écart : environ 1,8 px en 1280×720.
- **Pourquoi c'est incertain :** si l'original mettait `layout_margin="1dp"` sur chaque cellule, ce qui est l'usage habituel sous Android, l'écart y était aussi de 2 dp (les marges voisines s'additionnent) et le code est fidèle. Il faudrait lire le layout XML de l'APK pour trancher.
- **Correctif si l'écart est confirmé :** `margin = 0.5 * dp`.

## Non vérifié

Ni la revue ni la seconde lecture n'ont lancé l'application ou `cargo test` : tout vient de la lecture du code, du plan et des sources de macroquad.
