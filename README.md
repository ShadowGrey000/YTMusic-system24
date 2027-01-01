# YT Music // system24

A Windows app written in Rust for YouTube Music with an always-on-top mini player, tray controls and the system24 theme built in. You can also use the theme in Chrome or Edge with the separate browser extension.

**[Download the Windows app · x64 ZIP](https://github.com/ShadowGrey000/YTMusic-system24/releases/download/v2.6.0/YTMusic-system24-App-Windows-x64-v2.6.0.zip)** · [Browser extension · ZIP](https://github.com/ShadowGrey000/YTMusic-system24/releases/download/v2.6.0/YTMusic-system24-Extension-v2.6.0.zip) · [Release notes and checksums](https://github.com/ShadowGrey000/YTMusic-system24/releases/tag/v2.6.0)

![YT Music on Windows with the mini player and theme shortcuts in the top bar](docs/app.webp)

[Windows app](#windows-app) · [Browser extension](#browser-extension) · [Theme controls](#theme-controls) · [Previews](#previews) · [Troubleshooting](#troubleshooting) · [Build and test](#build-and-test)

## Windows app

The experimental Windows app is written in **Rust**. It uses **Microsoft Edge WebView2** to display YouTube Music in its own window. It keeps its own sign-in and preferences. **You only need the app ZIP.**

- **Player:** mini player layouts, compact mode, accent from album art, sleep timer
- **Sound:** 10-band equalizer with presets for each output, loudness matching, volume booster, visualizer, lyrics panel
- **Desktop:** desktop widget, taskbar buttons and progress, global shortcuts, Discord Rich Presence, scrobbling to Last.fm and ListenBrainz, listening history, updates from inside the app
- **Profiles:** several accounts, portable mode, private sessions, gaming and battery modes

The extras that use more memory, CPU or network are off until you turn them on. The [settings guide](docs/settings.md) explains each one.

### One command

Paste this into PowerShell:

```powershell
irm https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.ps1 | iex
```

It asks if you want the Windows app, the Chrome/Edge extension or both. Move with the arrow keys, select with Space and install with Enter. Each ZIP is checked against its SHA-256 hash.

- **App** — Installed in `%LOCALAPPDATA%\Programs\YTMusic-system24`, with a Start menu entry. Your sign-in and settings are kept when you update or uninstall.
- **Extension** — Goes into a `YTMusic-system24` folder in your home folder. Use **Load unpacked** with it. See [browser setup](#browser-extension).

Run it again to update. Earlier versions of this command used versioned folders in `Downloads`. You can delete those after closing the app, unless you use [portable mode](docs/settings.md): its data is in the `YTMusic-data` folder next to that EXE.

The extension alone, on macOS and Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.sh | sh
```

### Uninstall

**Windows (PowerShell)** — Quit the app first. This removes the app and extension folder. Your app settings and sign-in stay in place.

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.ps1))) -Uninstall
```

**macOS and Linux (extension only)**

```sh
curl -fsSL https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.sh | sh -s -- --uninstall
```

If you loaded the extension, click **Remove** on its card in `chrome://extensions` or `edge://extensions`.

### Manual download

1. [Download the Windows x64 ZIP](https://github.com/ShadowGrey000/YTMusic-system24/releases/download/v2.6.0/YTMusic-system24-App-Windows-x64-v2.6.0.zip) and choose **Extract All**.
2. Open the extracted folder and run **`ytmusic-system24.exe`**. Sign in to YouTube Music if you want to use your library.
3. Click **[Settings]** or press **Ctrl+,** to open app and theme settings. Choose **HUD** and the **Cyan** accent for the animated look, or keep **Classic** for flat panels.

To verify the ZIP, run `Get-FileHash .\YTMusic-system24-App-Windows-x64-v2.6.0.zip` in PowerShell from the download folder. Compare the result with the matching `.zip.sha256` file on the release page before running the EXE.

### Mini player and tray

![Always-on-top mini player with cover art, playback controls and seek bar](docs/app-mini.webp)

Press **Ctrl+M** or click **[mini]** to switch to the mini player. Drag it into place and use the progress bar to seek. Press **Ctrl+M** again to return to the full window.

**Close to tray** is on by default. Closing the window keeps music playing. Right-click the tray icon to play, pause, skip tracks, reopen the window or **Quit**. Turn off **Close to tray** if you prefer the window’s close button to exit.

### Settings window

<img src="docs/app-settings.webp" alt="Settings window with the Desktop tab open, showing search, taskbar progress, smart resume, listening history and scrobbling" width="450">

Press **Ctrl+,** to open settings and **Ctrl+F** to search all five tabs.

### Playback and memory

| App setting | What changes |
| --- | --- |
| Performance mode | Stops moving effects immediately and reduces memory use after a restart. |
| Auto performance mode | Pauses drawing and frees memory while minimized or in the tray. Music continues. On by default. |
| Maximum memory saving | Also disables GPU acceleration and the site’s background worker, combines helper processes and releases unused memory every two minutes. Restart to apply. Video and scrolling may be less smooth. Offline downloads and notifications are unavailable. |
| Audio only | Shows cover art starting with the next song. The player still requests the smallest available video stream. |
| Block ads | Enabled by default in the app. Restart after changing it. It may conflict with YouTube’s terms or stop working when the site changes. |

### Performance measurements

Earlier Windows tests measured the app and its WebView2 processes together with **Maximum memory saving** enabled. These figures compare two builds using the same settings.

| Workload | Before memory optimizations | After | Savings |
| --- | ---: | ---: | ---: |
| Playing a song before browsing | 285 MB | 223 MB | 62 MB (22%) |
| After a minute of playback and browsing | 385 MB | 302 MB | 83 MB (22%) |

These are approximate private memory measurements from a separate test profile. Individual runs varied by about 25 MB. They predate the features added in v2.5.0. Your results depend on account state, browsing, video playback and WebView2 version. The EXE size excludes the shared WebView2 Runtime.

### Cookies and settings

Press **Win+R**, paste `%LOCALAPPDATA%\YTMusic-system24` and press **Enter** to open the default folder. This is normally `C:\Users\<username>\AppData\Local\YTMusic-system24`.

| Location | Contents |
| --- | --- |
| `browser\` in the active folder | WebView2 profile, sign-in cookies, theme preferences and cache |
| `state.txt` and `desktop.json` in the active folder | App options and window size |
| `history.jsonl` in the active folder | Listening history, present only after you turn it on |
| `scrobble.dat` and `scrobbles.json` in the active folder | Encrypted Last.fm and ListenBrainz accounts, and songs waiting to be sent |
| `resume.txt` in the active folder | Last song and position, present only when **Resume last song and playlist** is on |
| `accounts\` in the default folder | Named profiles, each with its own sign-in |
| `profile.txt` in the default folder | Active custom path, present only when a custom profile is selected |
| `extension\` and `adblock\` in the default folder | Bundled files kept at stable paths to preserve extension IDs |

Open **[Settings] → Profiles → Cookies and settings** or press **Ctrl+,** and scroll to **Cookies and settings**. The current path appears above **Choose folder**.

1. Choose a private, writable local folder with enough space for the profile. For example, choosing `D:\Music` creates `D:\Music\YTMusic-system24`.
2. Check the destination and confirm the restart. The app waits for WebView2 to close, then copies the profile and settings. The original remains as a backup.
3. Choose **Use default** to reopen the original AppData profile, or select a previously created profile to switch back. Changes stay separate. Switching never merges profiles.

Keep both folders private. Avoid shared or cloud-synced locations. Sign-in may need to be renewed, particularly on a different PC or Windows account. If the custom drive is unavailable, you can quit and reconnect it or switch to the default profile.

### Update or remove the app

Open **[Settings] → Desktop → Startup & updates → Check and install now**. The app checks the download, replaces the EXE and keeps the previous one beside it as a `.bak` file. Restart to finish. Coming from v2.4.0 or older, download the new version once by hand.

To update by hand, choose **Quit** from the tray before replacing the EXE. The new copy uses your selected profile automatically.

To uninstall, turn off **Start in tray with Windows** if you enabled it, then quit and delete the EXE. To also erase sign-in data and preferences, first note the active path in settings, then remove only the app’s own profile folders, including any backups and the default folder. The browser extension has separate settings.

## Browser extension

Choose **Browser extension** in the [install command](#one-command) or download the ZIP below if you listen in a Chrome or Edge tab. It includes the same theme, layout controls and Media-only view. The mini player, Windows tray controls and ad blocker are exclusive to the app.

1. [Download the extension ZIP](https://github.com/ShadowGrey000/YTMusic-system24/releases/download/v2.6.0/YTMusic-system24-Extension-v2.6.0.zip) and extract it to a folder you will keep.
2. Open `chrome://extensions` or `edge://extensions` and turn on **Developer mode**.
3. Click **Load unpacked** and select the extracted folder containing `manifest.json`. From a source checkout, select [`extension/`](extension/) instead.
4. Refresh YouTube Music. Click the extension’s toolbar icon to change settings across open YouTube Music tabs.

To get only the extension with one command, without the question, on Windows:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.ps1))) -Install extension
```

On macOS and Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.sh | sh
```

It goes into a `YTMusic-system24` folder in your home folder. Then continue with step 2 above.

### Update the extension

1. Run the install command again, or extract the new ZIP over your existing extension folder, replacing the old files. Keeping the same folder keeps your settings.
2. Click **Reload** on the extension card in `chrome://extensions` or `edge://extensions`.
3. Refresh your YouTube Music tab.

After editing extension files locally, repeat steps 2 and 3.

### Remove the extension

Open `chrome://extensions` or `edge://extensions`, find YT Music // system24 and click **Remove**. You can then delete the extracted folder.

## Theme controls

Open **[Settings] → Theme** in the app or the toolbar popup in your browser. Preferences are saved locally in each version.

- **Theme style:** **Classic** (default) keeps the flat system24 panels. **HUD** recreates the look of [shadowgrey000.vercel.app](https://shadowgrey000.vercel.app/): an illuminated grid with moving light beams, translucent bracketed panels, badge-style chips, numbered queue tabs, and a vector cursor with a light trail, all in your chosen accent (use **Cyan** for the closest match). Turn off **Animated background** or **HUD cursor** separately if you prefer it calmer.
- **Performance mode** in the app or **Save resources** in the extension — Freezes the HUD background lights and turns off the HUD cursor, blinking, glow and wide shadows in one switch, keeping the colors and layout. Your individual effect settings return when you turn it off.
- **Pause when not in focus:** (HUD) Runs the full effects while you are using the tab, and freezes them while it is in the background, minimized or not in focus.
- **Appearance:** Enable/disable the theme, choose from 5 accents (**Red** default, **Cyan**, **Green**, **Purple**, **Amber**), toggle **Border glow**, and switch **Frame edge legends** on or off.
- **Media-only view:** Toggle from settings or the on-page **Media only** button beside the player bar's three-dot menu after selecting a song or video. Hides all surrounding UI (top nav bar, sidebar, queue, and idle overlays) so only the song artwork (in Song mode) or music video (in Video mode) fills the viewport while following the active theme (the dark theme surface in Classic, or the full-viewport HUD grid, instrument rails, and HUD cursor in HUD style; black when the theme is off). Enable **Fill window in media view** in settings — or click the floating **Fill window** / **Fit window** button beside **Exit media** — to scale the video or artwork edge to edge across the entire window. Move your cursor onto the window to fade in the themed floating controls (top-right, zoom-proof at any browser zoom level), **Song / Video** switch (top-left), and bottom playback bar; move the cursor away or leave it idle (configurable 1–6s) and the controls disappear again. Press `Escape` or click **Exit media** to return. State is per tab and resets on refresh.
- **Style & typography sliders:** Panel border thickness (`0–4px`, `0px` hides borders), corner radius (`0–16px`, `0px` sharp square), title text size (`11–18px`), shelf heading size (`12–36px`), glow intensity (`0–40px`), and Media UI auto-hide delay (`1–6s`).
- **Colors, type & effects:** Custom accent, surface, text and line colors, 10 font presets or any installed font, text scale and weight, letter and word spacing, HUD light and pointer details, and artwork filters.
- **Schedule & presets:** Show the theme always, between set hours or with the system dark mode. Export your theme as JSON, or import one from here or from [Universal // system24](https://github.com/ShadowGrey000/Universal-system24-Theme-For-Browser).
- **Layout sliders:** Content width, panel spacing, queue width (capped at 45% on desktop; narrow windows keep YouTube Music's stacked layout), queue height (viewport percentage), and gap above the player. **Reset layout** restores layout/library sliders while keeping your appearance settings; **Reset all** restores every preference to defaults.
- **Library layout sliders:** Grid columns (capped at 4 on narrow screens), card spacing, and top spacing below Library tabs, scoped to Library grid views so song lists stay intact.

Album artwork, music videos, and YouTube Music's playback controls remain native. Uses locally installed DM Mono when available, with local monospace fallbacks (`Cascadia Mono`, `SFMono-Regular`, `Consolas`, `Liberation Mono`, `monospace`); no remote fonts are downloaded.

## Previews

### HUD style

An illuminated grid, moving light beams, bracketed panels and a cursor with a light trail. Shown with the Cyan accent.

**Home page**

![HUD style Home page with the animated grid and cursor](docs/hud-home.webp)

**Player & Queue**

![HUD style Player and Queue with numbered tabs](docs/hud-player.webp)

### Classic style (default)

**Home page, before and after**

![YT Music // system24 Home page — Before and After](docs/home-animation.webp)

**Player & Queue, before and after**

![YT Music // system24 Player and Queue — Before and After](docs/player-animation.webp)

*(Want to drag the divider manually? Open the [interactive GitHub Swipe diff](https://github.com/ShadowGrey000/YTMusic-system24/commit/8269c759859df256d44145d72d88359c07b4e8b3) and click **Swipe**.)*

### Settings

<img src="docs/Settings%20list.png" alt="YT Music // system24 extension popup settings with the HUD style selected" width="360">

## Troubleshooting

- **App won’t start?** Extract the ZIP before launching the EXE and check that Microsoft Edge WebView2 Runtime is installed. It normally comes with Windows 11.
- **Window disappeared?** Check the system tray and choose **Show**.
- **HUD animations missing?** Select HUD, then turn off Maximum memory saving and Performance mode in the app or Save resources in the extension. Check Animated background and HUD cursor individually.
- **Browser can’t find a manifest?** Use the extension ZIP and select the folder directly containing `manifest.json`.

## Privacy

The app loads YouTube Music and Google sign-in through WebView2. Its local profile is separate from your regular browser. Everything below is off until you turn it on:

- **Discord** — the current song goes to your Discord client.
- **Automatic lyrics** — the title, artist, album and length go to [lrclib.net](https://lrclib.net).
- **Scrobbling** — played songs go to the Last.fm or ListenBrainz account you connect.
- **Skip parts without music** — four characters of a hash of the video ID go to [sponsor.ajay.app](https://sponsor.ajay.app).
- **Updates** — the app contacts GitHub.

The listening history stays on your PC. See [Security](SECURITY.md) for both versions’ permissions and reporting instructions.

The extension runs only on `https://music.youtube.com/*`. The only permission is `storage` (`chrome.storage.local`) for saving appearance and layout preferences on this device. There is no background service worker, `host_permissions`, analytics, remote styles, external scripts, font downloads, account access, or browsing-history permission. The extension makes no network requests, and external popup links open only when clicked with `rel="noopener noreferrer"`.

Disable **Theme enabled** to remove the root styling attribute immediately. All theme rules are gated behind opt-in root attributes. Uninstalling the extension and refreshing also restores YouTube Music's original appearance.

## Build and test

### Windows app from source

Install [Rust](https://rustup.rs/) with the MSVC toolchain and Visual Studio C++ build tools. Keep [`app/`](app/) and [`extension/`](extension/) together. The Rust build embeds the theme files into the executable.

```powershell
cd app
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

The executable is `app/target/release/ytmusic-system24.exe`. To customize the shared theme, edit the `--m24-*` properties in [theme.css](extension/theme.css) and rebuild the app. For the unpacked extension, reload it and refresh YouTube Music.

### Browser extension checks

Run `node scripts/verify.mjs` and `node scripts/desktop.mjs` from the repository root. The desktop script uses simulated media and audio nodes to check effect routing, pause and resume, timed lyrics, presets and input validation. Local checks verify:

- Manifest V3 least-privilege boundaries and required extension resources
- JavaScript syntax and the absence of network calls, dynamic code execution, and raw HTML sinks
- Popup HTML script/link hygiene and CSS offline self-containment, brace balance, and selector gating
- Preference normalization, storage-area isolation, startup race protection, live updates, layout controls, save error handling, Media-only view lifecycle/sender validation, and HUD mounting/cleanup

YouTube Music's signed-out live component structure and panel markup were inspected during development. Full visual verification across every signed-in Library view and active playback state depends on live usage in Chrome/Edge. YouTube Music can change its markup over time, which may require selector updates. Firefox packaging is not currently included.

### Check the live site

`node scripts/site-check.mjs` opens YouTube Music signed out in Chrome or Edge and checks that the buttons and data both versions use still exist. It needs Node 22 or newer. Run it from a home connection, because Google asks GitHub’s servers for a CAPTCHA.

See [release instructions](docs/releasing.md), [version history](CHANGELOG.md) and [security policy](SECURITY.md).

## License

Copyright © 2026 ShadowGrey000. All Rights Reserved. Free for personal, non-commercial use. See [LICENSE](LICENSE) for details.

Inspired by [refact0r/system24](https://github.com/refact0r/system24) (MIT). No upstream stylesheet code is bundled. Skipping uses [SponsorBlock](https://sponsor.ajay.app) data under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/). This project is independent of YouTube, Google and the original system24 author.
