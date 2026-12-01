# Security review: preferences, locale and extraction script

Date: 2026-11-30. Reviewed commit: `16fcba8`. Related reports: [audit](2026-11-30-audit.md), [code review](2026-11-30-code-review.md).

## Context

Review focused on:
- reading `$XDG_CONFIG_HOME/solfaread/prefs` (paths, size, out-of-range values, symbolic links) and its atomic writing (`src/prefs.rs`);
- choosing the language from the environment variables (`src/i18n.rs`);
- `tools/extract_assets.sh` (injection through the APK path, temporary files).

Rule to respect: a missing or corrupt file, or a save that fails, must never crash the app.

**Threat model:** this is a local single-user game. The prefs file and the environment variables belong to the user themselves: whoever can modify them already controls the account. The only input that comes from outside is **the APK**, probably downloaded from a mirror site, that is given to the script.

## Vulnerability

### 1. A booby-trapped APK can copy a private file into `assets/` (`tools/extract_assets.sh:14`, `:17`)

**Severity:** medium. **Confidence:** high.

- **Scenario:** the APK contains `res/raw/texture.png` as a **symbolic link** to `~/.ssh/id_ed25519`. The `unzip` installed here (Debian's UnZip 6.00) is compiled with `SYMLINKS` (checked with `unzip -v`), and `-j` only flattens paths. `unzip` therefore creates `$tmp/texture.png` as a link; `cp` follows this link and writes the private key into `assets/texture.png`.
- **Consequence:** the `assets/` folder is versioned, so the next `git add assets` followed by a push publishes the key. The build also embeds it in the binary (`include_bytes!`). The game would crash at startup on this fake PNG, but the file would already be in the repository.
- **Fix:** one line right after `unzip`, which refuses any link:
  ```sh
  if find "$tmp" -type l | grep -q .; then echo "symbolic link in the APK, aborting" >&2; exit 1; fi
  ```
  `cp -P` would not be enough: it would copy the link, and `include_bytes!` would follow it at compile time.

## Robustness (not exploitable, but tied to the "never crash" rule)

### R1. Read without a size limit (`src/prefs.rs:23`)

- If `prefs` is a huge file, or a link to `/dev/zero`, `read_to_string` reads until memory is exhausted and the app is killed at startup. If `prefs` is a FIFO, the read blocks forever.
- **Fix,** to combine with point 1 of the audit (non-UTF-8 byte): `File::open(&path)?.take(64 * 1024).read_to_end(&mut buf)`, then `String::from_utf8_lossy`. 3 lines.

### R2. Writing to `prefs` when it is a symbolic link (`src/prefs.rs:49-51`)

- **Link on `prefs` itself** (a config file managed in a dotfiles repository, for example): the read follows the link, but `rename` replaces the link with an ordinary file. The target file is never updated again.
- **Link on `prefs.tmp`:** `fs::write(prefs.tmp)` follows an already present link and overwrites its target. Only someone who can write to the config folder can place this link, so it only matters in case R3.
- **Fix if wanted:** create the temporary file with `OpenOptions::new().write(true).create_new(true)` after removing any old `prefs.tmp` (this mode refuses links). To keep a linked `prefs`, apply `canonicalize` to the path before saving.

### R3. Relative paths (`src/prefs.rs:14-17`)

- A relative `XDG_CONFIG_HOME` is used as is, whereas the XDG standard asks to ignore it. If `HOME` is empty, the path becomes `.config/solfaread/prefs`, relative to the current folder.
- Launched from `/tmp` in this case, the app puts its prefs in a folder where everyone can write, and another user can place the R2 link there.
- **Fix:** `.filter(|d| Path::new(d).is_absolute())`, and do not save if `HOME` is empty. This is rare.

### R4. A failed save can still crash (`src/main.rs:295`)

- `eprintln!` panics if stderr is a closed pipe, for example `solfaread 2>&1 | head -1` once `head` has finished. Combined with a failed save, the app crashes.
- **Fix:** `let _ = writeln!(std::io::stderr(), ...);`. One line.

## Checked, no problem

- **Out-of-range values:** `current_mode` and `current_level` are bounded to 0..4 before being used as an index. The other values are only compared (`!= 0`, `== 0`, `>`), with no index or computation that could overflow. A key read from the file cannot contain `=` or a newline, so rewriting cannot inject a line.
- **File missing, unreadable, or a folder:** the app starts with the default values, without crashing. The data loss on a non-UTF-8 byte is point 1 of the audit.
- **Save failure:** `create_dir_all`, the write and `rename` return an error, which is only printed (see R4 for the only exception).
- **Locale:** a non-UTF-8 or empty value is ignored, and only `starts_with("fr")` is tested to choose one of the two fixed tables. No path, format or size depends on it. `XDG_CONFIG_HOME` is read with `var_os`, so non-UTF-8 paths are accepted.
- **Script:**
  - No injection through the APK path: `realpath` gives an absolute path, all variables are quoted and there is no `eval`.
  - `mktemp -d` (mode 0700, random name) with a cleanup `trap`: correct.
  - `-j` neutralises the `../` in entry names.
  - Detail: write `realpath -- "$1"`, otherwise a name that starts with `-` is taken for an option. Today, it simply fails.

## Not checked

Nothing was run (read-only review). The behaviour of `unzip -j` on a symbolic-link entry is deduced from the `SYMLINKS` option and the code, not tested with a booby-trapped archive. `ffmpeg` decodes files coming from the APK, which is a classic parser risk: only run the script on a trusted APK.
