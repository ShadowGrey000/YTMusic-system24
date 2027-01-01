// Runs inside music.youtube.com: the [mini] and [Settings] buttons, the mini player, and
// the messages between the page and the app.
(() => {
  "use strict";
  // WebView2 also runs this in subframes, including Google's sign-in frames.
  if (window !== window.top || location.hostname !== "music.youtube.com") return;
  const send = message => window.ipc.postMessage(message);
  const FONT = "'DM Mono','Cascadia Mono',Consolas,monospace";

  // YouTube Music's background worker takes 10 to 20 MB. It is only needed for offline
  // downloads and notifications.
  if (MAX_MEMORY_SAVING_AT_LAUNCH && navigator.serviceWorker) {
    ServiceWorkerContainer.prototype.register = () => Promise.reject(new DOMException("Turned off to save memory", "SecurityError"));
    navigator.serviceWorker.getRegistrations().then(workers => workers.forEach(worker => worker.unregister()), () => {});
  }

  let performance;
  function followSaver() {
    const next = document.documentElement.hasAttribute("data-m24-saver");
    if (next === performance) return;
    performance = next;
    send(next ? "performance:on" : "performance:off");
  }
  // This script can run before the root element exists. The theme also applies its
  // defaults first and the saved settings a moment later. Wait for both, so a launch
  // does not switch performance mode off and on.
  setTimeout(() => {
    followSaver();
    new MutationObserver(followSaver).observe(document.documentElement, { attributes: true, attributeFilter: ["data-m24-saver"] });
  }, 2000);

  const player = {
    video: () => document.querySelector("ytmusic-player video, video"),
    // A narrow window adds a second, incomplete bar before the main one.
    press: selector => document.querySelector("ytmusic-player-bar:not(#top-player-bar) " + selector)?.click(),
    previous: () => player.press(".previous-button"),
    toggle: () => player.press("#play-pause-button"),
    next: () => player.press(".next-button"),
    shuffle: () => player.press(".shuffle"),
    repeat: () => player.press(".repeat"),
    like: () => player.press("ytmusic-like-button-renderer .like button"),
    media: () => document.getElementById("m24-player-media")?.click()
  };

  // Audio only: YouTube's player refuses a song without any video, so leave it just the
  // smallest one and show the cover instead.
  let audioOnly = AUDIO_ONLY_AT_LAUNCH;
  function keepSmallestVideo(value) {
    if (!audioOnly || !value || typeof value !== "object") return value;
    for (const item of Array.isArray(value) ? value : [value]) {
      for (const response of [item, item?.playerResponse]) {
        const data = response?.streamingData;
        if (!Array.isArray(data?.adaptiveFormats)) continue;
        const isVideo = format => format.mimeType?.startsWith("video/");
        const [smallest] = data.adaptiveFormats.filter(isVideo).sort((a, b) => a.height - b.height || a.bitrate - b.bitrate);
        data.adaptiveFormats = data.adaptiveFormats.filter(format => !isVideo(format) || format === smallest);
      }
    }
    return value;
  }
  JSON.parse = new Proxy(JSON.parse, {
    apply: (parse, self, args) => keepSmallestVideo(Reflect.apply(parse, self, args))
  });
  Response.prototype.json = new Proxy(Response.prototype.json, {
    apply: (json, self, args) => Reflect.apply(json, self, args).then(keepSmallestVideo)
  });

  const COVER_STYLE = `
    html[data-m24-audio-only] ytmusic-player[video-mode] video { visibility: hidden !important; }
    html[data-m24-audio-only] ytmusic-player[video-mode] #movie_player { background: var(--m24-cover) center / contain no-repeat #000 !important; }`;
  let coverStyle;
  function showCover() {
    const root = document.documentElement;
    root.toggleAttribute("data-m24-audio-only", audioOnly);
    if (!audioOnly) return;
    if (!coverStyle) {
      coverStyle = document.createElement("style");
      coverStyle.textContent = COVER_STYLE;
      document.head.append(coverStyle);
    }
    const art = navigator.mediaSession.metadata?.artwork?.at(-1)?.src;
    const cover = art ? `url(${JSON.stringify(art)})` : "none";
    if (root.style.getPropertyValue("--m24-cover") !== cover) root.style.setProperty("--m24-cover", cover);
  }
  for (const name of ["loadedmetadata", "playing", "timeupdate"]) document.addEventListener(name, () => audioOnly && showCover(), true);

  // Reports whether the current song is liked. The site keeps one element and changes its state.
  let likeButton, liked = false;
  function followLike() {
    const next = likeButton?.getAttribute("like-status") === "LIKE";
    if (next === liked) return;
    liked = next;
    send(JSON.stringify({ event: "liked", value: liked }));
    drawMini();
  }
  const likeObserver = new MutationObserver(followLike);
  function findLike() {
    if (likeButton?.isConnected) return;
    likeButton = document.querySelector("ytmusic-player-bar:not(#top-player-bar) ytmusic-like-button-renderer");
    likeObserver.disconnect();
    if (likeButton) likeObserver.observe(likeButton, { attributes: true, attributeFilter: ["like-status"] });
    followLike();
  }
  for (const name of ["loadedmetadata", "playing", "timeupdate"]) document.addEventListener(name, findLike, true);

  // Buttons in the top bar.
  function barButton(text, title, message) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = text;
    button.title = title;
    button.style.cssText = `margin-right:12px;padding:6px 8px;border:1px solid #444;background:transparent;color:inherit;font:14px ${FONT};cursor:pointer`;
    button.addEventListener("click", typeof message === "function" ? message : () => send(message));
    return button;
  }
  const lyricsButton = barButton("[lyrics]", "Show or hide the lyrics panel", () => dispatchEvent(new CustomEvent("m24-app", { detail: "lyrics" })));
  lyricsButton.hidden = true;
  const buttons = document.createElement("div");
  buttons.style.cssText = "display:flex;flex:none";
  buttons.append(
    lyricsButton,
    barButton("[mini]", "Mini player (Ctrl+M)", "mini"),
    barButton("[Settings]", "Settings (Ctrl+,)", "settings")
  );
  function mount() {
    const bar = document.querySelector("ytmusic-nav-bar .right-content, ytmusic-nav-bar #right-content");
    if (bar && buttons.parentElement !== bar) bar.prepend(buttons);
  }
  let queued = false;
  new MutationObserver(() => {
    if (queued || buttons.isConnected) return;
    queued = true;
    setTimeout(() => {
      queued = false;
      mount();
    }, 250);
  }).observe(document, { childList: true, subtree: true });

  addEventListener("keydown", event => {
    const message = event.ctrlKey && !event.altKey && !event.shiftKey && { ",": "settings", m: "mini" }[event.key.toLowerCase()];
    if (!message) return;
    event.preventDefault();
    event.stopPropagation();
    send(message);
  }, true);

  // Mini player: covers the page, which stops being drawn while the music plays on.
  const ICONS = {
    previous: "M6 5h2v14H6zM19 5v14L9 12z",
    play: "M7 4v16l13-8z",
    pause: "M6 4h4v16H6zM14 4h4v16h-4z",
    next: "M16 5h2v14h-2zM5 5v14l10-7z",
    like: "M12 20.5 4.2 12.7a5 5 0 0 1 7-7.1l.8.8.8-.8a5 5 0 0 1 7 7.1z",
    expand: "M5 5h7v2H7v5H5zM19 19h-7v-2h5v-5h2z",
    close: "M6 7.4 7.4 6 12 10.6 16.6 6 18 7.4 13.4 12 18 16.6 16.6 18 12 13.4 7.4 18 6 16.6 10.6 12z"
  };
  const STYLE = `
    html[data-m24-mini], html[data-m24-mini] body { overflow: hidden !important; }
    html[data-m24-mini] ytmusic-app { content-visibility: hidden !important; }
    html[data-m24-mini] body > :not(#m24-mini):not(#m24-lyrics):not(ytmusic-app) { display: none !important; }
    #m24-mini { position: fixed; inset: 0; z-index: 2147483647; display: grid; grid-template-columns: auto 1fr; gap: 12px;
      padding: 10px 10px 13px; background: var(--m24-panel, #141414); color: var(--m24-text, #cecece);
      border: 1px solid var(--m24-line, #323232); font: calc(12px * var(--mini-scale, 1)) ${FONT}; app-region: drag; user-select: none; box-sizing: border-box; cursor: default; }
    #m24-mini img { width: clamp(54px, calc(100vh - 26px - var(--mini-extra, 0px)), min(32vw, 320px)); aspect-ratio: 1; align-self: center; object-fit: cover; background: #0c0c0c; border: 1px solid var(--m24-line, #323232); }
    #m24-mini[data-art="small"] img { width: 48px; }
    #m24-mini[data-art="large"] img { width: clamp(78px, calc(100vh - 24px - var(--mini-extra, 0px)), min(46vw, 240px)); }
    #m24-mini[data-art="hidden"] { grid-template-columns: 1fr; }
    #m24-mini[data-art="hidden"] img { display: none !important; }
    #m24-mini .text { min-width: 0; display: flex; flex-direction: column; justify-content: space-between; }
    #m24-mini .text div { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
    #m24-mini .title { font-size: clamp(12px, calc(4vw * var(--mini-scale, 1)), calc(20px * var(--mini-scale, 1))); padding-right: 58px; }
    #m24-mini .artist { color: var(--m24-muted, #a0a0a0); font-size: calc(12px * var(--mini-scale, 1)); }
    #m24-mini .controls { display: flex; align-items: center; gap: 4px; }
    #m24-mini .time { margin-left: auto; color: var(--m24-muted, #a0a0a0); font-size: calc(11px * var(--mini-scale, 1)); }
    #m24-mini[data-no-controls] .controls button { display: none !important; }
    #m24-mini[data-no-time] .time { display: none !important; }
    #m24-mini[data-no-seek] .seek { display: none !important; }
    #m24-mini[data-layout="compact"] { align-items: center; gap: 8px; padding: 6px 56px 11px 8px; }
    #m24-mini[data-layout="compact"] img { width: 42px; }
    #m24-mini[data-layout="compact"] .text { gap: 2px; justify-content: center; }
    #m24-mini[data-layout="compact"] .title { padding-right: 0; font-size: calc(13px * var(--mini-scale, 1)); }
    #m24-mini[data-layout="vertical"] { grid-template-columns: 1fr; justify-items: center; text-align: center; gap: 8px; padding: 14px 12px 16px; }
    #m24-mini[data-layout="vertical"] img { width: clamp(64px, 42vh, 200px); }
    #m24-mini[data-layout="vertical"][data-art="small"] img { width: 52px; }
    #m24-mini[data-layout="vertical"][data-art="large"] img { width: clamp(92px, 54vh, 240px); }
    #m24-mini[data-layout="vertical"] .text { width: 100%; align-items: center; gap: 4px; }
    #m24-mini[data-layout="vertical"] .title { padding-right: 0; max-width: 92%; }
    #m24-mini[data-layout="vertical"] .artist { max-width: 92%; }
    #m24-mini[data-layout="vertical"] .controls { justify-content: center; width: 100%; }
    #m24-mini[data-layout="vertical"] .time { margin-left: 8px; }
    #m24-mini button { app-region: no-drag; padding: 4px; border: 1px solid transparent; background: none; color: inherit; cursor: pointer; line-height: 0; }
    #m24-mini button:hover, #m24-mini button:focus-visible { color: var(--m24-accent, #ff4545); border-color: currentColor; outline: none; }
    #m24-mini [aria-pressed="true"] { color: var(--m24-accent, #ff4545); }
    #m24-mini svg { width: 20px; height: 20px; fill: currentColor; }
    #m24-mini .window { position: absolute; top: 5px; right: 5px; display: flex; }
    #m24-mini .window svg { width: 16px; height: 16px; }
    #m24-mini .seek { app-region: no-drag; position: absolute; inset: auto 0 0; height: 9px; cursor: pointer; background: linear-gradient(var(--m24-line, #323232), var(--m24-line, #323232)) bottom / 100% 3px no-repeat; }
    #m24-mini .seek i { position: absolute; inset: auto auto 0 0; height: 3px; background: var(--m24-accent, #ff4545); }`;

  function iconButton(icon, label, action) {
    const button = document.createElement("button");
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    svg.setAttribute("viewBox", "0 0 24 24");
    path.setAttribute("d", ICONS[icon]);
    svg.append(path);
    button.type = "button";
    button.append(svg);
    button.title = label;
    button.setAttribute("aria-label", label);
    button.addEventListener("click", action);
    button.setIcon = name => path.setAttribute("d", ICONS[name]);
    return button;
  }
  function box(className, ...children) {
    const node = document.createElement("div");
    node.className = className;
    node.append(...children);
    return node;
  }

  let mini, miniOpts = {};
  function applyMiniStyle() {
    if (!mini) return;
    const r = mini.root;
    const layout = ["standard", "compact", "vertical"].includes(miniOpts.miniLayout) ? miniOpts.miniLayout : "standard";
    const art = ["small", "medium", "large", "hidden"].includes(miniOpts.miniArt) ? miniOpts.miniArt : "medium";
    const scale = Math.min(150, Math.max(75, Number(miniOpts.miniFontScale) || 100)) / 100;
    r.setAttribute("data-layout", layout);
    r.setAttribute("data-art", art);
    r.toggleAttribute("data-no-controls", miniOpts.miniShowControls === false);
    r.toggleAttribute("data-no-time", miniOpts.miniShowTime === false);
    r.toggleAttribute("data-no-seek", miniOpts.miniShowSeek === false);
    r.style.setProperty("--mini-scale", String(scale));
  }
  function buildMini() {
    const style = document.createElement("style");
    style.textContent = STYLE;
    document.head.append(style);
    const art = document.createElement("img");
    art.alt = "";
    art.draggable = false;
    const title = box("title"), artist = box("artist"), time = box("time"), bar = document.createElement("i");
    const play = iconButton("play", "Play or pause", player.toggle);
    const like = iconButton("like", "Like or unlike", player.like);
    const seek = box("seek", bar);
    seek.addEventListener("click", event => {
      const video = player.video();
      if (video && Number.isFinite(video.duration)) video.currentTime = event.clientX / innerWidth * video.duration;
    });
    const root = box("", art,
      box("text", title, artist, box("controls",
        iconButton("previous", "Previous", player.previous), play, iconButton("next", "Next", player.next), like, time)),
      box("window", iconButton("expand", "Back to the full window (Ctrl+M)", () => send("mini")), iconButton("close", "Close", () => send("close"))),
      seek);
    root.id = "m24-mini";
    mini = { root, art, title, artist, time, bar, play, like };
    applyMiniStyle();
  }

  const clock = seconds => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, "0")}`;
  function setText(node, text) {
    if (node.textContent !== text) node.textContent = text;
  }
  function drawMini() {
    if (!mini?.root.isConnected || document.hidden) return;
    const video = player.video(), song = navigator.mediaSession.metadata;
    setText(mini.title, song?.title || "Nothing playing");
    setText(mini.artist, song?.artist || "Pick a song in the full window");
    const art = song?.artwork?.at(-1)?.src || "";
    if (mini.art.getAttribute("src") !== art) mini.art.setAttribute("src", art);
    mini.art.style.visibility = art ? "" : "hidden";
    mini.play.setIcon(video && !video.paused ? "pause" : "play");
    mini.like.setAttribute("aria-pressed", String(liked));
    const known = video && Number.isFinite(video.duration) && video.duration > 0;
    setText(mini.time, known ? `${clock(video.currentTime)} / ${clock(video.duration)}` : "");
    mini.bar.style.width = known ? video.currentTime / video.duration * 100 + "%" : "0";
  }
  for (const name of ["play", "pause", "timeupdate", "loadedmetadata", "durationchange", "emptied"]) document.addEventListener(name, drawMini, true);
  document.addEventListener("visibilitychange", drawMini);

  // The page is covered, so hold the HUD's lights too. The theme clears this when the
  // window gets the focus, so set it again.
  const holdEffects = new MutationObserver(() => pauseEffects());
  const pauseEffects = () => document.documentElement.toggleAttribute("data-m24-paused", true);
  function setMini(on) {
    const root = document.documentElement;
    if (root.hasAttribute("data-m24-mini") === on) return;
    root.toggleAttribute("data-m24-mini", on);
    if (on) {
      if (!mini) buildMini();
      document.body.append(mini.root);
      pauseEffects();
      holdEffects.observe(root, { attributes: true, attributeFilter: ["data-m24-paused"] });
      drawMini();
    } else {
      mini.root.remove();
      holdEffects.disconnect();
      if (!root.hasAttribute("data-m24-eco")) {
        root.toggleAttribute("data-m24-paused", false);
        // Lets the theme decide again whether its own pause setting applies.
        dispatchEvent(new Event(document.hasFocus() ? "focus" : "blur"));
      }
    }
  }

  addEventListener("m24-options", event => {
    miniOpts = event.detail || {};
    lyricsButton.hidden = !(miniOpts.lyrics && miniOpts.lyricsPanel);
    applyMiniStyle();
  });

  addEventListener("m24-app", event => {
    if (event.detail === "mini:on") setMini(true);
    else if (event.detail === "mini:off") setMini(false);
    else if (event.detail === "audio:on" || event.detail === "audio:off") {
      audioOnly = event.detail === "audio:on";
      showCover();
    } else if (["previous", "toggle", "next", "media", "like", "shuffle", "repeat"].includes(event.detail)) player[event.detail]();
  });
  addEventListener("DOMContentLoaded", () => send("hello"));
})();
