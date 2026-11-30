# Revue de sécurité : préférences, locale et script d'extraction

Date : 2026-11-30. Commit revu : `16fcba8`. Rapports liés : [audit](2026-11-30-audit.md), [revue de code](2026-11-30-revue-code.md).

## Contexte

Revue ciblée sur :
- la lecture de `$XDG_CONFIG_HOME/solfaread/prefs` (chemins, taille, valeurs hors bornes, liens symboliques) et son écriture atomique (`src/prefs.rs`) ;
- le choix de la langue à partir des variables d'environnement (`src/i18n.rs`) ;
- `tools/extract_assets.sh` (injection par le chemin de l'APK, fichiers temporaires).

Règle à respecter : un fichier absent, corrompu, ou une sauvegarde qui échoue ne doit jamais faire planter l'appli.

**Modèle de menace :** c'est un jeu local à un seul utilisateur. Le fichier prefs et les variables d'environnement appartiennent à l'utilisateur lui-même : quelqu'un qui peut les modifier contrôle déjà le compte. La seule entrée qui vient de l'extérieur est **l'APK**, sans doute téléchargé sur un site miroir, que l'on donne au script.

## Faille

### 1. Un APK piégé peut copier un fichier privé dans `assets/` (`tools/extract_assets.sh:14`, `:17`)

**Gravité :** moyenne. **Confiance :** élevée.

- **Scénario :** l'APK contient `res/raw/texture.png` sous forme de **lien symbolique** vers `~/.ssh/id_ed25519`. L'`unzip` installé ici (UnZip 6.00 de Debian) est compilé avec `SYMLINKS` (vérifié avec `unzip -v`), et `-j` aplatit seulement les chemins. `unzip` crée donc `$tmp/texture.png` comme un lien ; `cp` suit ce lien et écrit la clé privée dans `assets/texture.png`.
- **Conséquence :** le dossier `assets/` est versionné, donc le prochain `git add assets` suivi d'un push publie la clé. Le build l'intègre aussi au binaire (`include_bytes!`). Le jeu planterait au démarrage sur ce faux PNG, mais le fichier serait déjà dans le dépôt.
- **Correctif :** une ligne juste après `unzip`, qui refuse tout lien :
  ```sh
  if find "$tmp" -type l | grep -q .; then echo "lien symbolique dans l'APK, abandon" >&2; exit 1; fi
  ```
  `cp -P` ne suffirait pas : il copierait le lien, et `include_bytes!` le suivrait à la compilation.

## Robustesse (pas exploitable, mais liée à la règle « ne jamais planter »)

### R1. Lecture sans limite de taille (`src/prefs.rs:23`)

- Si `prefs` est un fichier énorme, ou un lien vers `/dev/zero`, `read_to_string` lit jusqu'à épuiser la mémoire et l'appli est tuée au démarrage. Si `prefs` est un FIFO, la lecture bloque pour toujours.
- **Correctif,** à combiner avec le point 1 de l'audit (octet non-UTF-8) : `File::open(&path)?.take(64 * 1024).read_to_end(&mut buf)`, puis `String::from_utf8_lossy`. 3 lignes.

### R2. Écrire dans `prefs` quand c'est un lien symbolique (`src/prefs.rs:49-51`)

- **Lien sur `prefs` lui-même** (fichier de config géré dans un dépôt de dotfiles, par exemple) : la lecture suit le lien, mais `rename` remplace le lien par un fichier ordinaire. Le fichier cible n'est plus jamais mis à jour.
- **Lien sur `prefs.tmp` :** `fs::write(prefs.tmp)` suit un lien déjà présent et écrase sa cible. Seul quelqu'un qui peut écrire dans le dossier de config peut poser ce lien, donc ça ne compte que dans le cas R3.
- **Correctif si on le souhaite :** créer le fichier temporaire avec `OpenOptions::new().write(true).create_new(true)` après avoir supprimé un éventuel ancien `prefs.tmp` (ce mode refuse les liens). Pour garder un `prefs` en lien, appliquer `canonicalize` au chemin avant d'enregistrer.

### R3. Chemins relatifs (`src/prefs.rs:14-17`)

- Un `XDG_CONFIG_HOME` relatif est utilisé tel quel, alors que la norme XDG demande de l'ignorer. Si `HOME` est vide, le chemin devient `.config/solfaread/prefs`, relatif au dossier courant.
- Lancée depuis `/tmp` dans ce cas, l'appli range ses prefs dans un dossier où tout le monde peut écrire, et un autre utilisateur peut y poser le lien de R2.
- **Correctif :** `.filter(|d| Path::new(d).is_absolute())`, et ne pas enregistrer si `HOME` est vide. C'est rare.

### R4. Une sauvegarde ratée peut quand même planter (`src/main.rs:295`)

- `eprintln!` panique si stderr est un tube fermé, par exemple `solfaread 2>&1 | head -1` une fois `head` terminé. Combiné à un échec de sauvegarde, l'appli plante.
- **Correctif :** `let _ = writeln!(std::io::stderr(), ...);`. Une ligne.

## Vérifié, sans problème

- **Valeurs hors bornes :** `current_mode` et `current_level` sont bornés à 0..4 avant de servir d'index. Les autres valeurs sont seulement comparées (`!= 0`, `== 0`, `>`), sans index ni calcul qui pourrait déborder. Une clé lue dans le fichier ne peut contenir ni `=` ni retour à la ligne, donc la réécriture ne peut pas injecter de ligne.
- **Fichier absent, illisible, ou qui est un dossier :** l'appli démarre avec les valeurs par défaut, sans plantage. La perte de données sur un octet non-UTF-8 est le point 1 de l'audit.
- **Échec de sauvegarde :** `create_dir_all`, l'écriture et `rename` renvoient une erreur, qui est seulement affichée (voir R4 pour la seule exception).
- **Locale :** une valeur non-UTF-8 ou vide est ignorée, et seul `starts_with("fr")` est testé pour choisir l'une des deux tables fixes. Aucun chemin, format ou taille n'en dépend. `XDG_CONFIG_HOME` est lu avec `var_os`, donc les chemins non-UTF-8 sont acceptés.
- **Script :**
  - Pas d'injection par le chemin de l'APK : `realpath` donne un chemin absolu, toutes les variables sont entre guillemets et il n'y a pas d'`eval`.
  - `mktemp -d` (droits 0700, nom aléatoire) avec un `trap` de nettoyage : correct.
  - `-j` neutralise les `../` dans les noms d'entrées.
  - Détail : écrire `realpath -- "$1"`, sinon un nom qui commence par `-` est pris pour une option. Aujourd'hui, ça échoue simplement.

## Non vérifié

Rien n'a été exécuté (revue en lecture seule). Le comportement de `unzip -j` sur une entrée en lien symbolique est déduit de l'option `SYMLINKS` et du code, pas testé avec une archive piégée. `ffmpeg` décode des fichiers venus de l'APK, ce qui est un risque classique de parseur : ne lancer le script que sur un APK de confiance.
