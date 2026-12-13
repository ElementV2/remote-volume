## Remote Volume

Controls the volume of Windows PCs from Companion: the master volume and the volume of each application (the same apps as the Windows Volume Mixer).

**On each PC to control**, run `RemoteVolume.exe` ([download the latest release](https://github.com/ElementV2/remote-volume/releases/latest)) (native, under 1 MB, about 3 MB of memory). It sits in the taskbar notification area; its menu shows the address to use (`ws://IP:2501`), the number of connected clients, and lets you start it with Windows. Allow TCP port 2501 through the Windows firewall on that PC.

**In Companion**, add one connection per PC with that PC's IP address and port 2501. With **Reconnect** on, a dropped connection is retried after 0.5 s, then up to every 5 s; a PC that is switched off or unplugged is detected within 10 s.

### Steps of 1, 5 or 10

Every increase/decrease action accepts any step from 1 to 99. The presets come with ±1, ±5 and ±10 buttons, fixed levels (0, 25, 50, 75, 100 %) and **dial presets** for Stream Deck + and other rotary encoders: turn for ±1, ±2 or ±5 per detent, press to toggle mute. A fast turn is applied step by step without lag.

### Per-application volume

Remote Volume can also control the volume of single applications, such as Spotify or a browser, the same way as the Windows Volume Mixer. This works on Windows and on Linux (PulseAudio or PipeWire). macOS has no per-application volume, so these actions log an error there.

An app with several audio streams (e.g. a browser) is controlled as one. An app's volume is its own level in the mixer, relative to the master volume.

**Choosing the app**

Every app action and feedback has an **App** option. You can:

- **Pick** an app from the list. It shows the apps that have an audio session on the PC, followed by apps seen earlier that are not running right now.
- **Type** a process name or title into the same field, case-insensitive and with or without `.exe` (e.g. `spotify`, `chrome`, `Google Chrome`). This works for apps that haven't been started yet.
- Choose **Text or variable…** and fill in the **App name or variable** field. It accepts plain text and variables, e.g. `$(internal:custom_app)`, which are replaced when the button is pressed. Feedbacks update when the variable changes.

**Refreshing the list of apps**

Remote Volume sends the list of apps when Companion connects, and again whenever it changes after an app action or a poll. If polling is off in the Remote Volume application, an app you start afterwards appears after the next app action, or when you press a button with **App: Refresh app list** (there is a preset for it). To have the list update on its own, enable polling in the Remote Volume application.

**When apps or Remote Volume restart**

Buttons always send the app's name, never its process id, so they keep working when an app is quit and started again. While it isn't running, Remote Volume replies with an error (shown in the module's log), and the app's variables and feedbacks show it as not running.

Every app seen since the module started, and every app named in an action or feedback, stays in the list with its variables while the module runs. After Companion or the connection restarts, apps used in buttons are added again straight away, and the others as they appear. If Remote Volume is quit or the PC restarts, all apps show as not running until the module reconnects (every 5 seconds while **Reconnect** is enabled in the connection settings), and then Remote Volume sends the list again.

**Actions**

- **App: Set Volume [absolute]**: set the app's volume to 0–100. Sends `{"action":"setAppVolume","app":"spotify","value":50}`.
- **App: Increase Volume** / **App: Decrease Volume**: change the app's volume by 1–99. Sends `increaseAppVolume` / `decreaseAppVolume`.
- **App: Set Mute**: mute, unmute or toggle the app. Sends `muteApp`, `unmuteApp` or `toggleAppMute`.
- **App: Refresh app list**: ask Remote Volume for the current list of apps. Sends `getApps`.

**Feedbacks**

- **App muted**: true while the selected app is muted. It is false while the app has no audio session.
- **App has an audio session**: true while the selected app is running and has an audio session on the PC.

**Variables**

- `app_names`: the process names of all apps with an audio session, comma separated.
- `app_<name>_volume`, `app_<name>_muted` and `app_<name>_running` for every known app. `<name>` is the process name in lower case without `.exe`, with anything other than letters and digits replaced by `_`. For example, `chrome.exe` gives `app_chrome_volume`. While an app isn't running, `_running` is `false` and `_volume` and `_muted` are empty.

**Presets**

- **Master volume**: ±1, ±5, ±10, fixed levels, toggle mute (red when muted) and a display of the output device and volume.
- **Master volume (dial)**: rotary presets with ±1, ±2 or ±5 per detent, press to mute.
- **App: <name>**, one category per known app: the same buttons and dials for that app, a status key (green while it plays, grey while it isn't running, red when muted).
- **Apps**: Refresh app list.

Until an app is known, an example set for Spotify is shown. You can change the app of a placed button in its action options.
