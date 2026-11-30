# SolfaRead (Linux)

Portage pour Linux de SolfaRead v1.2, application Android d'entraînement à la lecture de notes :
les notes défilent sur la portée, on clique sur leur nom le plus vite possible pendant 2 minutes.

## Compiler, lancer, tester

```sh
cargo run --release   # nécessite Rust (https://rustup.rs)
cargo test
```

Le binaire `target/release/solfaread` est autonome (ressources incluses).
Commandes : souris ; **Échap** remplace la touche Retour d'Android (revenir, annuler, quitter).
Les réglages et meilleurs scores sont enregistrés dans `~/.config/solfaread/prefs`.

## Ressources

Les images et les sons de `assets/` proviennent de l'APK d'origine de Christophe Thommeret,
régénérables avec `tools/extract_assets.sh solfaread.apk`. Aucune licence n'a été trouvée pour
ces ressources : la confirmer avec l'auteur avant toute redistribution.
Polices DejaVu : voir `assets/DejaVu-LICENSE`.
