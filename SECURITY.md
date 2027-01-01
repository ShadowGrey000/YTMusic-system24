# Security Policy

## Supported Versions

Only the latest release on the `main` branch is actively maintained.

| Version | Supported |
| ------- | --------- |
| 2.6.x   | Yes       |
| < 2.6.0 | No        |

## Windows app

The experimental app in [`app/`](app/) shows `music.youtube.com` and Google's sign-in pages in Microsoft Edge WebView2. Other links open in the default browser.

- **Profile data** lives under `%LOCALAPPDATA%\YTMusic-system24` by default. A custom location can hold a copy of the active sign-in and preferences. Named profiles use separate browser folders. Portable mode uses `YTMusic-data` beside the executable. Keep every folder private. Windows can bind cookies to the current user or PC.
- **Private sessions** use a new temporary profile. Normal exit attempts to delete it. A crash or forced termination can leave files in `%TEMP%\YTMusic-private-*`. Private sessions still connect to Google and YouTube. Windows and the service can record activity.
- **App permissions** are split between the music page and the bundled settings page. The player can report playback state, likes, title, device choices, track metadata and a resume link. Only the settings page can request profile changes, data cleanup, startup registration or installation of an update, or connect a scrobbling account. A local lyrics file is passed into the music page when loaded. Theme imports keep only recognized appearance fields.
- **Optional integrations** include track notifications, Discord Rich Presence via local IPC, and Windows startup via the current user's `Run` key. Discord receives the song and artist while sharing is on. The cover art setting also sends a thumbnail URL from YouTube or Google image hosts, with query strings and fragments removed. Song progress shares estimated start and end times. The optional **Listen Along** button shares a link to the current song. You can disable progress and cover art independently, and privacy filters keep matching songs off Discord. The Discord field accepts a public application ID. Never enter an account token.
- **Automatic lyrics** are off by default. When enabled outside a private session, the app sends the song title, artist, album and duration to `lrclib.net` over HTTPS. If there is no exact match, a second request searches by title and artist. Responses are capped at 1 MB and used only as text.
- **Scrobbling** is off by default. When enabled outside a private session, played songs go to the Last.fm or ListenBrainz account the user connected. Tokens and keys are encrypted with Windows DPAPI for the current user in `scrobble.dat`, are never passed to a web page after they are saved, and are not sent to other hosts because redirects are refused.
- **Skipping parts without music** is off by default. It sends the first four characters of the SHA-256 hash of the video ID to `sponsor.ajay.app`, which returns every video with that prefix.
- **Listening history** is off by default and stays in the profile folder as readable text. Private sessions are never recorded.
- **App updates** contact the project's GitHub Releases endpoint only on request or if automatic installs are enabled. The updater checks the release SHA-256 digest, expected ZIP contents and EXE product version before replacing the executable. The digest and ZIP come from GitHub and share the same trust boundary. Keep the installation folder private.
- **Ad blocker:** a second bundled extension with only the `declarativeNetRequest` permission. It runs only on `music.youtube.com` and is not part of the browser extension.

## Browser extension

The separate Chrome and Edge download is a Manifest V3 theme extension.

- **Host scope:** Content scripts match only `https://music.youtube.com/*`. No other sites are accessed.
- **Permissions:** Uses only `storage` (`chrome.storage.local`) to store appearance and layout preferences on the local device. There are no `host_permissions`, `optional_permissions`, background service workers, `web_accessible_resources`, or `externally_connectable` entries.
- **Zero network activity:** The extension makes no `fetch`, `XMLHttpRequest`, `WebSocket`, `sendBeacon`, or `EventSource` calls, loads no remote scripts, stylesheets, or fonts, and collects no telemetry or account data.
- **Safe DOM handling:** Scripts do not use `eval`, `new Function`, `innerHTML`, `outerHTML`, `insertAdjacentHTML`, or `document.write`. External links in the popup set `rel="noopener noreferrer"`.
- **Message validation:** Runtime messages in `extension/media.js` validate the message payload and verify `sender.id` matches the extension's own `chrome.runtime.id`.
- **Automated checks:** Run `node scripts/verify.mjs` from the repository root to verify manifest boundaries, static security invariants, offline CSS self-containment, preference normalization, and runtime behavior.

## Reporting a Vulnerability

If you discover a security issue (such as a permission boundary flaw, unsafe DOM sink, or unintended data exposure), please **do not** open a public GitHub issue.

Instead, report it privately using GitHub's **Security → Advisories → Report a vulnerability** workflow on this repository. Include:

- A clear description of the issue and affected file(s)
- Steps to reproduce or a minimal proof of concept
- Windows app and WebView2 versions, or browser and extension versions

Reports will be reviewed and addressed before public disclosure.
