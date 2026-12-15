# Remote Volume (natif)

Pilote le volume d'un PC Windows depuis [Bitfocus Companion](https://bitfocus.io/companion) : le volume général **et le volume de chaque application** (les mêmes que le mélangeur de volume de Windows).

Réécriture native en Rust de [Remote Volume](https://github.com/ultimategmbh/remote-volume) (Electron), avec **exactement le même protocole WebSocket** : le module Companion existant fonctionne sans changement.

| | Version Electron | Version native |
|---|---|---|
| Taille | 271 Mo | ~1,3 Mo, un seul `.exe` |
| Mémoire au repos | ~370 Mo, 4 processus | ~3 Mo privés, 1 processus |
| Processeur au repos | relecture toutes les secondes | ~0,1 % d'un cœur (notifications Windows) |
| Réponse à une commande | | 2 à 9 ms |

## Installation

1. Copier `RemoteVolume.exe` où vous voulez (par exemple `%LOCALAPPDATA%\Programs\Remote Volume Native\`) et le lancer.
2. Au premier lancement, Remote Volume propose d'**autoriser le pare-feu Windows** : répondez « Oui » puis confirmez la demande de Windows. La règle n'admet que le réseau local, sur le port et le `.exe` de l'appli (tous types de réseau, car un réseau de régie est souvent classé « Public »). Inutile si Companion tourne sur le même PC ; sinon, le panneau de l'appli permet de le faire plus tard.
3. Dans Companion, ajouter une connexion **Remote Volume** avec l'adresse IP du PC et le port 2501. L'adresse exacte est affichée dans le panneau de l'appli (« Copier »). Le port se change dans `config.json`.

Windows 10 ou 11 (x64). Le panneau utilise WebView2, déjà présent sur Windows 11.

## Utilisation

C'est un **agent** : il tourne en fond sur chaque PC et fait le lien avec Companion, où se règle le son. Il vit dans la zone de notification :

- **clic (gauche ou droit)** : un petit panneau (comme le volume de Windows) avec l'adresse à donner à Companion et un bouton « Copier », les connexions en cours et leur latence, l'état du pare-feu (avec « Autoriser » s'il bloque) et « Lancer au démarrage de Windows » ;
- en bas du panneau : « Journal » ouvre le dossier des réglages et du journal, « Quitter » arrête l'agent.

Relancer le `.exe` ouvre le panneau de la copie déjà lancée. Réglages et journal : `%APPDATA%\RemoteVolumeNative\`.

## Comportement

Testé en conditions réelles avec Companion :

Les changements faits sur le PC lui-même arrivent par les **notifications de Windows** (volume, mute, sorties audio, applis qui ouvrent du son, processus qui se terminent), sans relecture permanente ; une relecture de sécurité a lieu toutes les 5 s.

| Situation | Résultat |
|---|---|
| Une appli se lance (ou joue son premier son) | visible en ~0,4 s, Companion la voit aussitôt |
| Une appli est fermée | retirée en ~60 ms, Companion la marque « pas lancée » |
| Volume changé au clavier ou dans le mélangeur | Companion à jour aussitôt |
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

Depuis la version 3.0.0, le module utilise l'API de modules 2.2 et demande **Companion 5.1 ou plus récent**. Ses presets sont des boutons à calques : une tuile par appli (icône dans un anneau de volume, appui = mute) et des touches `+` / `−`. L'icône est choisie d'après le nom du processus ; les applis courantes sont aussi proposées dans « Popular apps » avant d'avoir été vues. Les icônes se régénèrent avec `corepack yarn icons` (glyphes [Simple Icons](https://simpleicons.org), CC0, complétés par `tools/custom-icons.mjs`), et les tests se lancent avec `corepack yarn test`.

Le module garde l'identifiant `uts-remotevolume` : les connexions et boutons créés avec les anciennes versions restent valides.

## Licence

MIT, voir [LICENSE](LICENSE). Icône d'origine et protocole issus de [ultimategmbh/remote-volume](https://github.com/ultimategmbh/remote-volume) (MIT, Ultimate Technology Solutions GmbH). Le module Companion, dérivé de [companion-module-uts-remotevolume](https://github.com/bitfocus/companion-module-uts-remotevolume), garde sa propre [licence MIT](companion-module/LICENSE).
