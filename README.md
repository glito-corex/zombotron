# swfplayer (Ruffle + fenêtre Win32)

## Compiler sur GitHub (rien à installer)
1. Crée un dépôt GitHub, mets-y TOUT le contenu de ce dossier (y compris `6673.swf` à la racine).
2. Onglet **Actions** → **Build swfplayer (Windows)** → **Run workflow**.
3. Quand c'est vert : ouvre le run → **Artifacts** → télécharge `swfplayer-windows` (contient `swfplayer.exe`).

Un `push` sur `main` lance aussi le build. Un tag `v1.0.0` publie l'exe dans les Releases.

## Compiler en local (Windows, Rust + MSVC)
Remplace `__RUFFLE_TAG__` et `__WGPU_VERSION__` dans Cargo.toml, puis :
    cargo build --release --features embed

## Si ça ne compile pas
Regarde le log de l'étape « Build release ». L'appel le plus fragile est
`WgpuRenderBackend::for_window(...)` (signature variable selon la version de Ruffle,
voir ruffle/desktop/src/player.rs). Audio et clavier : à copier depuis ruffle/desktop/src (audio.rs, util.rs).
