// Opens the live YouTube Music player signed out and checks that the parts of the page
// this project depends on still exist. Needs Node 22+ and Chrome or Edge.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const SONG = "https://music.youtube.com/watch?v=dQw4w9WgXcQ&hl=en&gl=US";
// A narrow window adds a second bar, so the scripts always use this one.
const BAR = "ytmusic-player-bar:not(#top-player-bar)";
const CHECKS = {
  "player video": `document.querySelector("ytmusic-player video")`,
  "player API": `document.querySelector("#movie_player")?.getVideoData?.().video_id === "dQw4w9WgXcQ"`,
  "song title": `document.querySelector("${BAR} .title")?.textContent.trim()`,
  "byline": `document.querySelector("${BAR} .byline")?.textContent.trim()`,
  "previous button": `document.querySelector("${BAR} .previous-button")`,
  "play button": `document.querySelector("${BAR} #play-pause-button")`,
  "next button": `document.querySelector("${BAR} .next-button")`,
  "shuffle button": `document.querySelector("${BAR} .shuffle")`,
  "repeat button": `document.querySelector("${BAR} .repeat")`,
  "like button": `document.querySelector("${BAR} ytmusic-like-button-renderer .like button")`,
  "like state": `document.querySelector("${BAR} ytmusic-like-button-renderer")?.hasAttribute("like-status")`,
  "top bar": `document.querySelector("ytmusic-nav-bar .right-content, ytmusic-nav-bar #right-content")`,
  "queue": `document.querySelector("ytmusic-player-queue-item")`,
  "track loudness": `Number.isFinite(document.querySelector("#movie_player")?.getPlayerResponse?.()?.playerConfig?.audioConfig?.loudnessDb)`
};

const browser = [
  process.env.CHROME_PATH,
  "/usr/bin/google-chrome",
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
].find(file => file && fs.existsSync(file));
if (!browser) throw new Error("Chrome or Edge was not found. Set CHROME_PATH.");

const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ytm-site-check-"));
const child = spawn(browser, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
  "--no-first-run", "--mute-audio", "--window-size=1400,900", "--lang=en-US", "about:blank"], { stdio: "ignore" });
const wait = ms => new Promise(done => setTimeout(done, ms));

async function until(action, seconds) {
  for (const end = Date.now() + seconds * 1000; ;) {
    const value = await action();
    if (value || Date.now() > end) return value;
    await wait(500);
  }
}

async function check() {
  const portFile = path.join(profile, "DevToolsActivePort");
  const port = await until(() => fs.existsSync(portFile) && fs.readFileSync(portFile, "utf8").split("\n")[0], 20);
  if (!port) throw new Error("The browser did not start.");
  const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  const socket = new WebSocket(pages.find(page => page.type === "page").webSocketDebuggerUrl);
  await new Promise((open, fail) => { socket.onopen = open; socket.onerror = fail; });
  const pending = new Map();
  let id = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    pending.get(message.id)?.(message.result);
    pending.delete(message.id);
  };
  const call = (method, params) => new Promise(done => {
    pending.set(++id, done);
    socket.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async expression =>
    (await call("Runtime.evaluate", { expression, returnByValue: true }))?.result?.value;

  // Europe gets a consent page first. This is the cookie behind its "Reject all" button.
  await call("Network.setCookie", { name: "SOCS", value: "CAI", domain: ".youtube.com", path: "/", secure: true });
  // The site only accepts the normal name of the same browser.
  const userAgent = (await evaluate("navigator.userAgent")).replace("HeadlessChrome", "Chrome");
  await call("Network.setUserAgentOverride", { userAgent });
  await call("Page.navigate", { url: SONG });
  const missing = async () => {
    const results = await evaluate(`(${JSON.stringify(Object.entries(CHECKS))}).map(([name, code]) => {
      try { return [name, !!(0, eval)(code)]; } catch { return [name, false]; }
    })`);
    return (results || Object.keys(CHECKS).map(name => [name, false])).filter(([, ok]) => !ok).map(([name]) => name);
  };
  let failed = await missing();
  await until(async () => !(failed = await missing()).length, 25);
  const url = await evaluate("location.href");
  if (process.argv[2]) console.log(JSON.stringify(await evaluate(process.argv[2]), null, 1));
  socket.close();
  if (!url?.startsWith("https://music.youtube.com/")) throw new Error(`Could not open the player. Stopped at ${url}`);
  return failed;
}

try {
  const failed = await check();
  if (failed.length) {
    console.error(`FAIL: not found on YouTube Music: ${failed.join(", ")}`);
    process.exitCode = 1;
  } else {
    console.log(`PASS: all ${Object.keys(CHECKS).length} parts of the YouTube Music page were found.`);
  }
} finally {
  const closed = new Promise(done => child.once("exit", done));
  child.kill();
  await Promise.race([closed, wait(5000)]);
  await wait(500);
  try { fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch {}
}
