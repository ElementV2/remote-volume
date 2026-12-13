# Remote Volume (natif)

Pilote le volume d'un PC Windows depuis [Bitfocus Companion](https://bitfocus.io/companion) : le volume général **et le volume de chaque application** (les mêmes que le mélangeur de volume de Windows).

Réécriture native en Rust de [Remote Volume](https://github.com/ultimategmbh/remote-volume) (Electron), avec **exactement le même protocole WebSocket** : le module Companion existant fonctionne sans changement.

| | Version Electron | Version native |
|---|---|---|
| Taille | 271 Mo | ~1,3 Mo, un seul `.exe` |
| Mémoire au repos | ~370 Mo, 4 processus | ~3 Mo privés, 1 processus |
| Réponse à une commande | | 2 à 9 ms |

## Installation

1. Copier `RemoteVolume.exe` où vous voulez (par exemple `%LOCALAPPDATA%\Programs\Remote Volume Native\`) et le lancer.
2. Autoriser le **port TCP 2501** en entrée dans le pare-feu Windows si Companion tourne sur un autre PC.
3. Dans Companion, ajouter une connexion **Remote Volume** avec l'adresse IP du PC et le port 2501. L'adresse exacte est affichée dans la fenêtre de l'appli (« Copier »).

Windows 10 ou 11 (x64). La fenêtre utilise WebView2, déjà présent sur Windows 11.

## Utilisation

L'appli vit dans la zone de notification :

- **clic gauche** : panneau rapide (volume général, mute de chaque appli) ;
- **double-clic** : fenêtre complète (adresse, clients connectés et leur latence, réglages, mélangeur) ;
- **clic droit** : menu (démarrage avec Windows, suivi des changements, dossier des réglages, quitter).

Relancer le `.exe` ouvre la fenêtre de la copie déjà lancée. Réglages et journal : `%APPDATA%\RemoteVolumeNative\`.

## Comportement

Testé en conditions réelles avec Companion :

| Situation | Résultat |
|---|---|
| Une appli se lance (ou joue son premier son) | visible en ~0,4 s, Companion la voit aussitôt |
| Une appli est fermée | retirée en ~0,2 s, Companion la marque « pas lancée » |
| L'appli est relancée | réapparaît seule avec son dernier volume ; les boutons Companion remarchent (ils visent le nom, pas le processus) |
| Appli à plusieurs processus (Chrome, Discord…) | regroupée en une seule appli |
| Remote Volume redémarre | Companion se reconnecte seul |
| PC figé ou câble débranché | coupure détectée en < 10 s, reconnexion dès le retour |
| Sortie audio changée, mise en veille | le volume général suit la sortie par défaut ; état complet renvoyé au réveil |

Les actions d'un encodeur rotatif sont appliquées dans l'ordre, une par une, et l'état n'est renvoyé qu'une fois la rafale terminée.

## Protocole

JSON sur WebSocket, port 2501 par défaut.

- Volume général : `setVolume` (0–100), `increaseVolume` / `decreaseVolume` (1–99), `mute`, `unmute`, `toggleMute`, `getState`, `isMuted`.
- Par application : `getApps`, `setAppVolume`, `increaseAppVolume`, `decreaseAppVolume`, `muteApp`, `unmuteApp`, `toggleAppMute`, avec `"app": "spotify"` (nom du processus, `.exe` facultatif, ou titre) ou `"pid"`.
- Messages envoyés : `{volume, muted, outputDevice}` pour l'état général (seulement les champs qui changent), `{apps: [...]}` pour les applis, `{action, response: {error}}` pour les erreurs.

## Compilation

```powershell
cargo build --release   # target\release\remote-volume.exe
cargo test
```

Rust stable, cible `x86_64-pc-windows-msvc`. L'icône se régénère avec `python tools/make_icon.py`.

## Module Companion

La source du module est dans [`companion-module/`](companion-module), avec son historique d'origine. Pour produire le paquet à importer dans Companion (*Modules → Import module package*) :

```powershell
cd companion-module
corepack yarn install --ignore-engines
corepack yarn package   # uts-remotevolume-<version>.tgz
```

Le module garde l'identifiant `uts-remotevolume` : les connexions et boutons créés avec les anciennes versions restent valides.

## Licence

MIT, voir [LICENSE](LICENSE). Icône d'origine et protocole issus de [ultimategmbh/remote-volume](https://github.com/ultimategmbh/remote-volume) (MIT, Ultimate Technology Solutions GmbH). Le module Companion, dérivé de [companion-module-uts-remotevolume](https://github.com/bitfocus/companion-module-uts-remotevolume), garde sa propre [licence MIT](companion-module/LICENSE).
