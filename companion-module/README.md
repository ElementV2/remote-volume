# companion-module-uts-remotevolume

Bitfocus Companion module for the [Remote Volume](https://github.com/ElementV2/remote-volume) application, which controls the audio volume of Windows PCs over a WebSocket connection (default port 2501).

## Features

- **Master volume**: set, increase or decrease the volume, and mute, unmute or toggle mute. Includes a "Muted" feedback and the `volume`, `muted` and `output_audio_device_name` variables.
- **Per-application volume**: set, increase or decrease the volume of a single app such as Spotify or a browser, and mute, unmute or toggle it. Includes "App muted" and "App has an audio session" feedbacks, `app_<name>_volume` / `_muted` / `_running` variables and an `app_names` variable. The app is picked from the list sent by Remote Volume, typed as a process name (e.g. `spotify`), or given as text with variables. Buttons keep working when an app or Remote Volume is quit and relaunched.
- **Presets** for the master volume and every known app: ±1, ±5 and ±10 steps, fixed levels (0–100 %), toggle mute, a status key, and dial presets for Stream Deck + and other rotary encoders (turn for ±1, ±2 or ±5, press to mute).
- **Connection**: reconnects with a short backoff (0.5 s up to 5 s) and pings Remote Volume every 5 s, so a PC that is switched off or unplugged is detected within 10 s.

See [companion/HELP.md](companion/HELP.md) for setup and the full list of actions, feedbacks and variables, and [LICENSE](LICENSE) for the license.

## Development

```bash
cd companion-module
corepack yarn install   # @companion-module/base expects Node 18 or 22; add --ignore-engines on other versions
corepack yarn package   # companion-module-build: writes uts-remotevolume-<version>.tgz
```

Install the `.tgz` in Companion with **Modules → Import module package**. The module id stays `uts-remotevolume`, so connections and buttons made with earlier versions keep working.

The per-app helpers (app name matching, variable ids, the JSON sent for app actions) are in `apps.js`.
