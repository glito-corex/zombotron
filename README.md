# SWF Player (Tauri + Ruffle web)

Fenêtre native Windows (WebView2) qui joue `6673.swf` avec Ruffle.

## Compiler sur GitHub
1. Mets TOUT ce dossier dans un dépôt GitHub (dont `6673.swf` à la racine et le dossier caché `.github`).
2. Onglet **Actions** → **Build SWF Player (Tauri, Windows)** → **Run workflow**.
3. Télécharge l'artefact `swfplayer-tauri-windows` → `swfplayer.exe` (le jeu est intégré dans l'exe).

## Changer de jeu
Remplace `6673.swf` à la racine (même nom) ou modifie le nom dans `web/index.html`.
