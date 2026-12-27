# Security Policy

## Supported Versions

Only the latest release on the `main` branch is actively maintained.

| Version | Supported |
| ------- | --------- |
| 2.3.x   | Yes       |
| < 2.3.0 | No        |

## Windows app

The experimental app in [`app/`](app/) shows `music.youtube.com` and Google's sign-in pages in Microsoft Edge WebView2. Other links open in the default browser.

- **Data:** the default profile is in `%LOCALAPPDATA%\YTMusic-system24`. A custom folder stores the WebView2 profile and app preferences. The path pointer and bundled extensions stay in AppData. Treat all profile copies as private because they may contain active sessions. WebView2 connects to YouTube Music and Google using its own profile, separate from your browser.
- **Messages:** the YouTube Music page can only ask the app for a few actions, such as opening the settings or the mini player. It can also signal changes to Performance mode. Only the settings window can request the native profile picker, switch to the default folder or restart the app. A folder change also requires local confirmation.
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
