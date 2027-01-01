# Windows app settings

These controls are in the latest version of the Windows app. Open **[Settings]** or press **Ctrl+,**. Use the **Search all settings…** bar at the top (or press **Ctrl+F**) to filter settings across all five tabs at once. Settings apply to the active profile unless noted. The browser extension includes the shared appearance controls only.

## Keep resource use low

Stay on **Classic** and keep **Auto performance mode** on. For HUD, enable **Performance mode** to stop the moving effects. Your effect settings are preserved. **Maximum memory saving** takes effect after a restart and trades GPU acceleration and some background features for lower memory use.

Audio effects, volume booster, fading between tracks, audio visualizer, album colors, automatic lyrics, skipping, listening history, scrobbling, background updates, desktop widget, taskbar progress, headphone disconnect detection, smart resume, Discord, track notifications, global shortcuts, gaming mode, battery saver, memory budget, resume and resource monitoring all start off. Heavy visual features such as the visualizer stop automatically when paused, hidden, in mini player, or during gaming mode / battery saver.

## Player

- Press **Ctrl+M** to enter or leave the mini player. Under **Window & mini player**, customize opacity, resizing, always-on-top behavior, layout (**Standard**, **Compact bar**, or **Vertical card**), artwork size (**Small**, **Medium**, **Large**, or **Hidden**), text scale (75–150%), and whether to show playback controls, time, or the seek bar.
- Use compact layout to hide side navigation and chips. Album art can supply the accent when the site exposes readable artwork. The title bar color depends on Windows support.
- Set a sleep timer and fade duration, then click **Start timer**. Zero fade pauses immediately. **Cancel timer** removes the pending timer.
- Set a separate tray sleep delay to suspend a paused, silent page. Zero disables it. Open the window or use playback controls to wake the app.

## Sound

- Turn on the 10-band equalizer, then select Flat, Bass, Voice or Bright, or adjust each band by up to 12 dB. A limiter prevents distortion. Save your own bands as a preset.
- **Use these bands for this output** stores a sound for the current Windows output, such as your headphones. The app switches when the Windows default output changes.
- **Normalize volume** brings each song to the same loudness (-14 LUFS) with YouTube's own measurement. Choose **Live compressor** to even out loud and quiet parts within a song.
- **Volume booster** boosts quiet tracks from 100% up to 250% through a built-in limiter to reduce clipping.
- **Fade between tracks** fades out the end of a track and then fades in the next over 1–12 seconds. The songs do not overlap. Disabled by default.
- **Audio visualizer** displays an optional system24 spectrum (**Bars**, **Spectrum line**, or **Mirrored bars**) with configurable bar count and height. Disabled by default and automatically paused when hidden, paused, in mini player, or in eco mode.
- Pausing suspends the audio context. Disabling all Web Audio effects bypasses them. Restart to release an already attached Web Audio source or recover from a source that blocks processing.
- Select **Find available outputs**. If WebView2 exposes only the default device, select the app's output in Windows Volume Mixer.
- **Floating lyrics** can display an active line exposed by the site's Lyrics tab, fetch synchronized lyrics automatically from **LRCLIB** (disabled by default; sends song title, artist, album and duration to `lrclib.net` outside private sessions), or load a timed `.lrc` file for the current song. Manual `.lrc` files take priority over automatic lookups for the current track.
- **Show all lyrics in a side panel** lists every line. Click a line to play from there. **[lyrics]** in the top bar opens and closes the panel. Lyrics without timing can only be read there.

## Desktop

- Windows startup opens the app in the tray. This switch applies to your Windows account. Disable it before moving or deleting the EXE.
- Resume saves the last watch link, playlist, index when available, and playback time in `resume.txt`. Turning resume off removes the file.
- Updates can be installed manually or at launch. A verified newer release replaces the current EXE and keeps the previous version beside it. Restart to use the update.
- **Desktop integration** provides optional **Taskbar progress**, **Headphone disconnect detection** (pauses playback when an output device disconnects), and **Smart resume** (restores playback after Windows sleep or headphone reconnection). All three react to Windows events instead of polling.
- **Desktop widget** displays a transparent, draggable floating track card drawn by Windows itself, without a second WebView process. Configure opacity (25–100%), always-on-top, click-through mode, or reset its position. You can also toggle the widget from the tray icon or a global shortcut.
- Enable global shortcuts and choose a modifier combination plus a letter, digit, F-key or arrow key for each action, or **Off**. Like, shuffle, repeat and the desktop widget start without a key.
- The taskbar preview always has previous, play, next and like buttons.
- **Skip parts without music** jumps over intros, outros and talking in music videos, using [SponsorBlock](https://sponsor.ajay.app) data. Going back into a skipped part plays it.
- **Listening history** counts a song after half of it or four minutes, and shows your top songs and artists. It stays in `history.jsonl` on your PC. **Delete history** removes it.
- Enable track notifications or Discord separately. Private sessions disable these integrations.

### Scrobbling

Open **Ctrl+, → Desktop → Scrobbling**, connect an account and turn on **Send played songs to connected accounts**.

- **ListenBrainz** — Paste the user token from your [ListenBrainz settings](https://listenbrainz.org/settings/).
- **Last.fm** — [Create a free API account](https://www.last.fm/api/account/create), paste its API key and shared secret, then approve the connection in your browser within two minutes.

Tokens are encrypted for your Windows account, so connect again after moving a profile to another PC. Songs that cannot be sent wait on your PC until the next one plays.

### Discord setup and features

1. Open the Discord desktop app and enable activity sharing in Discord settings.
2. In YT Music, open **Ctrl+, → Desktop → Notifications & Discord** and enable **Discord Rich Presence**.

The activity is called **YT Music**. To use another name, create an application in the [Discord Developer Portal](https://discord.com/developers/applications) and paste its **Application ID**. Keep your token and client secret private.

Optional Discord controls:

- **Discord activity type** — **Listening** (default) or **Playing**.
- **Show cover art on Discord** — sends a validated YouTube/Google thumbnail URL.
- **Show song progress on Discord** — sends start and end timestamps so Discord advances locally.
- **Listen Along button** — adds a clickable button linking directly to `https://music.youtube.com/watch?v=<id>` with a customizable label.
- **Custom status formatting** — customize the top line, second line, and cover hover text using `{title}`, `{artist}`, and `{album}` tokens (or pick a quick preset).
- **Pause behavior** — set **Hide after pause** to `0` seconds to clear immediately, or a delay up to 600 seconds to show a paused status without a running timer before clearing.
- **Privacy filters** — enable and list comma-separated keywords to hide matching songs, artists, albums, or playlists from Discord.

## Profiles

Named profiles start signed out. Choose a saved name, or enter a new name with 1–32 ASCII letters, numbers, underscores or hyphens. **Use default** returns to the base profile. **Choose folder** can copy your current profile, including sign-in data.

**Portable mode** starts with separate storage beside the EXE. **Start private session** restarts with a temporary profile that is removed on normal exit.

**Resources & privacy** includes:

- **Gaming mode** — automatically pauses visual effects (HUD animations, audio visualizer, dynamic cover extraction) while a fullscreen game or busy app is running.
- **Battery saver** — automatically pauses visual effects when unplugged or when Windows Battery Saver is active (event-driven via Windows power notifications).
- **Memory budget** — optional private-RAM threshold (150–2048 MiB, `0` = off) that reclaims unused WebView2 and host memory when exceeded.
- Live CPU/RAM monitor, on-demand storage scanner, HTTP cache target, and separate controls for clearing cache, cookies, and browsing history.

## Theme

Customize colors, typography, layout, HUD lights, pointer behavior, artwork and scheduling. Use **Theme presets** to save or import JSON backups (including Universal // system24 backups). **Reset all** restores the shared theme defaults.
