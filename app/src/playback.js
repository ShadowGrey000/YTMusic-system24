// Runs in the music page only. No settings-window commands are accepted here.
(() => {
  "use strict";
  if (window !== top || location.origin !== "https://music.youtube.com") return;
  const report = (event,value) => window.ipc.postMessage(JSON.stringify({event,value}));
  const info = text => report("info", text);
  // A paused preview can precede the real player in the DOM.
  let currentMedia, playerBar, receivedOptions=false;
  const active = v => v && !v.paused && !v.ended;
  function media(target) {
    if (currentMedia && currentMedia.isConnected !== false && (target===currentMedia || active(currentMedia))) return currentMedia;
    const main=document.querySelector("ytmusic-player video, #movie_player video, ytmusic-player audio");
    if (active(main)) return currentMedia=main;
    if (active(target) && target.isConnected !== false) return currentMedia=target;
    const elements=document.querySelectorAll("video, audio");
    for (const element of elements) if (active(element)) return currentMedia=element;
    return currentMedia=main || elements[0];
  }
  const graphs = new WeakMap();
  let prefs = {}, previous, lastTrack="", lastReported="", lastCover="", lastSave=0, lastProgress=0;
  let lines=[], plainLyrics="", manualLrc=false, lyrics, panel, panelClosed=false, activeLine=-1, browsedAt=0;
  let theme, fading, fadingVideo, fadeVolume=1, skips={video:"",segments:[]}, skipFrom=0, ecoActive=false, ecoObserver;
  let vizCanvas, vizCtx, vizFrame=0, vizLastDraw=0, vizBins;
  let crossfadeOut=false, crossfadeInTrack="", baseVolume=null;
  const frequencies = [32,64,125,250,500,1000,2000,4000,8000,16000];

  function needsWebAudio() {
    return !!(prefs.equalizer || prefs.normalize || prefs.boost || prefs.visualizer || prefs.crossfade);
  }

  // YouTube measures every track. Its player turns loud ones down to its own target, but never
  // raises quiet ones. This brings all of them to -14 LUFS, the usual streaming level.
  function trackGain() {
    try {
      const audio=document.querySelector("#movie_player").getPlayerResponse().playerConfig.audioConfig;
      const target=Number.isFinite(audio.loudnessTargetLkfs) ? audio.loudnessTargetLkfs : -14;
      const loudness=[audio.trackAbsoluteLoudnessLkfs,audio.perceptualLoudnessDb,target+audio.loudnessDb].find(Number.isFinite);
      if (loudness===undefined) return 1;
      const db=-14-Math.min(loudness,target);
      return 10**(Math.min(12,Math.max(-12,db))/20);
    } catch { return 1; }
  }

  // A media element can only be connected once. Keep its source when bypassing effects.
  async function audio(video) {
    if (!video) return;
    let graph = graphs.get(video);
    try {
      if (!graph && !video.paused && needsWebAudio()) {
        if (video.currentSrc && !video.crossOrigin && new URL(video.currentSrc).origin !== location.origin) {
          info("Effects bypassed for an unsupported media source.");
          return;
        }
        const ctx = new AudioContext();
        const filters = frequencies.map((frequency,i) => {
          const filter = ctx.createBiquadFilter();
          filter.type = i===0 ? "lowshelf" : i===9 ? "highshelf" : "peaking";
          filter.frequency.value=frequency;
          return filter;
        });
        const compressor = ctx.createDynamicsCompressor();
        compressor.threshold.value=-20;
        compressor.ratio.value=4;
        const gain = ctx.createGain();
        gain.gain.value=1.5;
        const boostGain = ctx.createGain();
        boostGain.gain.value=1;
        const limiter = ctx.createDynamicsCompressor();
        limiter.threshold.value=-1.5;
        if (limiter.knee) limiter.knee.value=2;
        limiter.ratio.value=20;
        if (limiter.attack) limiter.attack.value=0.002;
        if (limiter.release) limiter.release.value=0.08;
        const fadeGain = ctx.createGain();
        fadeGain.gain.value=1;
        const loudGain = ctx.createGain();
        const analyser = typeof ctx.createAnalyser === "function" ? ctx.createAnalyser() : null;
        if (analyser) {
          analyser.fftSize=256;
          analyser.smoothingTimeConstant=0.8;
        }
        let source;
        try { source = ctx.createMediaElementSource(video); }
        catch (error) { void ctx.close(); throw error; }
        graph = {ctx,source,filters,compressor,gain,boostGain,limiter,fadeGain,loudGain,analyser};
        graphs.set(video,graph);
      }
      if (graph) {
        const {ctx,source,filters,compressor,gain,boostGain,limiter,fadeGain,loudGain,analyser}=graph;
        const live = prefs.normalizeMode==="live";
        const useViz = !!(prefs.visualizer && analyser);
        const routing = [!!prefs.equalizer, !!prefs.normalize, live, !!prefs.boost, !!prefs.crossfade, useViz].join();
        if (routing !== graph.routing) {
          for (const node of [source,...filters,compressor,gain,boostGain,limiter,fadeGain,loudGain,analyser].filter(Boolean)) node.disconnect();
          let tail=source;
          if (prefs.equalizer) for (const filter of filters) tail=tail.connect(filter);
          if (prefs.normalize) tail=live ? tail.connect(compressor).connect(gain) : tail.connect(loudGain);
          if (prefs.boost) tail=tail.connect(boostGain);
          // Each of these can push the signal past the point where it distorts.
          if (prefs.equalizer || prefs.normalize || prefs.boost) tail=tail.connect(limiter);
          if (prefs.crossfade) tail=tail.connect(fadeGain);
          if (useViz) tail=tail.connect(analyser);
          tail.connect(ctx.destination);
          graph.routing = routing;
        }
        if (prefs.equalizer) filters.forEach((f,i)=>{
          const db=Math.min(12,Math.max(-12,Number(prefs.bands?.[i])||0));
          if (f.gain.value !== db) f.gain.value=db;
        });
        if (prefs.normalize && !live) {
          const factor=trackGain();
          if (loudGain.gain.value !== factor) loudGain.gain.value=factor;
        }
        if (prefs.boost) {
          const factor=Math.min(2.5,Math.max(1,Number(prefs.boostGain||130)/100));
          if (boostGain.gain.value !== factor) boostGain.gain.value=factor;
        }
        if (!prefs.crossfade && fadeGain.gain.value !== 1) fadeGain.gain.value=1;
        syncVisualizer(video);
        if (video.paused && ctx.state==="running") await ctx.suspend();
        if (!video.paused && ctx.state==="suspended") await ctx.resume();
      }
      const output=graph ? graph.ctx : video;
      const sink=prefs.sink || "";
      if ((output.sinkId || "")!==sink) await output.setSinkId(sink);
    } catch { info("Audio settings unavailable for this source or output. Try System default and reload."); }
    syncVisualizer(video);
  }

  // Smooth fade-out / fade-in transitions between tracks. Inactive when disabled.
  function applyCrossfade(video) {
    if (!video) return;
    const graph = graphs.get(video);
    if (!prefs.crossfade || fading) {
      if (graph?.fadeGain && graph.fadeGain.gain.value !== 1) graph.fadeGain.gain.value = 1;
      if (baseVolume !== null && !fading) { video.volume = baseVolume; baseVolume = null; }
      return;
    }
    const sec = Math.min(12, Math.max(1, Number(prefs.crossfadeSec) || 4));
    const dur = video.duration, pos = video.currentTime;
    if (!Number.isFinite(dur) || !Number.isFinite(pos) || dur <= sec * 2.5) {
      if (graph?.fadeGain) graph.fadeGain.gain.value = 1;
      return;
    }
    let level = 1;
    const rem = dur - pos;
    if (rem > 0 && rem <= sec) {
      level = Math.max(0.05, Math.sin((rem / sec) * Math.PI / 2));
      crossfadeOut = true;
    } else if (pos < sec && crossfadeInTrack === lastTrack) {
      const fadeIn = Math.min(sec, dur / 4);
      level = Math.max(0.05, Math.min(1, Math.sin((pos / fadeIn) * Math.PI / 2)));
    } else if (pos >= sec) {
      crossfadeInTrack = "";
    }
    if (graph?.fadeGain) {
      graph.fadeGain.gain.value = level;
    } else {
      if (level < 1) {
        if (baseVolume === null) baseVolume = video.volume;
        video.volume = Math.max(0, Math.min(1, baseVolume * level));
      } else if (baseVolume !== null) {
        video.volume = baseVolume;
        baseVolume = null;
      }
    }
  }

  // Optional system24 spectrum visualizer: runs only when enabled, playing, visible, and not in eco mode.
  function stopVisualizer() {
    if (vizFrame) {
      if (typeof cancelAnimationFrame === "function") cancelAnimationFrame(vizFrame);
      vizFrame = 0;
    }
  }
  function removeVisualizer() {
    stopVisualizer();
    if (vizCanvas) { vizCanvas.remove(); vizCanvas = null; vizCtx = null; vizBins = null; }
  }
  function syncVisualizer(video) {
    const v = video || media();
    const shouldMount = !!prefs.visualizer;
    if (!shouldMount) { removeVisualizer(); return; }
    if (!vizCanvas) {
      vizCanvas = document.createElement("canvas");
      vizCanvas.id = "m24-viz";
      vizCanvas.setAttribute?.("aria-hidden", "true");
      document.body.append(vizCanvas);
      vizCtx = vizCanvas.getContext?.("2d") || null;
    }
    const height = Math.min(120, Math.max(24, Number(prefs.visualizerHeight) || 48));
    if (vizCanvas.style) vizCanvas.style.height = height + "px";
    const canRun = shouldMount && !ecoActive && !document.hidden && active(v) && graphs.get(v)?.analyser && vizCtx && typeof requestAnimationFrame === "function";
    if (!canRun) {
      stopVisualizer();
      if (vizCtx && vizCanvas.width && vizCanvas.height) vizCtx.clearRect(0, 0, vizCanvas.width, vizCanvas.height);
      return;
    }
    if (vizFrame) return;
    const draw = now => {
      vizFrame = 0;
      const cur = media();
      const analyser = cur && graphs.get(cur)?.analyser;
      if (!prefs.visualizer || ecoActive || document.hidden || !active(cur) || !analyser || !vizCanvas || !vizCtx) return;
      vizFrame = requestAnimationFrame(draw);
      if (now - vizLastDraw < 32) return;
      vizLastDraw = now;
      const w = Math.max(160, Math.floor(window.innerWidth || 800));
      const h = Math.min(120, Math.max(24, Number(prefs.visualizerHeight) || 48));
      if (vizCanvas.width !== w || vizCanvas.height !== h) {
        vizCanvas.width = w;
        vizCanvas.height = h;
      }
      if (!vizBins || vizBins.length !== analyser.frequencyBinCount) {
        vizBins = new Uint8Array(analyser.frequencyBinCount);
      }
      analyser.getByteFrequencyData(vizBins);
      vizCtx.clearRect(0, 0, w, h);
      const color = (typeof getComputedStyle === "function" && getComputedStyle(document.documentElement).getPropertyValue("--m24-accent").trim()) || "#ff4545";
      const bars = Math.min(64, Math.max(16, Number(prefs.visualizerBars) || 32));
      const mode = prefs.visualizerStyle || "bars";
      const usable = Math.max(1, Math.floor(vizBins.length * 0.72));
      const step = usable / bars;
      vizCtx.fillStyle = color;
      vizCtx.strokeStyle = color;
      if (mode === "line") {
        vizCtx.lineWidth = 2;
        vizCtx.beginPath();
        for (let i = 0; i < bars; i++) {
          const val = vizBins[Math.min(vizBins.length - 1, Math.floor(i * step))] / 255;
          const x = (i / (bars - 1)) * w;
          const y = h - Math.max(2, val * (h - 4));
          if (i === 0) vizCtx.moveTo(x, y); else vizCtx.lineTo(x, y);
        }
        vizCtx.stroke();
      } else if (mode === "mirror") {
        const half = Math.floor(bars / 2);
        const bw = Math.max(2, w / bars - 2);
        const mid = w / 2;
        for (let i = 0; i < half; i++) {
          const val = vizBins[Math.min(vizBins.length - 1, Math.floor(i * (usable / half)))] / 255;
          const bh = Math.max(2, val * (h - 2));
          const offset = i * (bw + 2);
          vizCtx.globalAlpha = 0.78;
          vizCtx.fillRect(mid + offset + 1, h - bh, bw, bh);
          vizCtx.fillRect(mid - offset - bw - 1, h - bh, bw, bh);
        }
        vizCtx.globalAlpha = 1;
      } else {
        const bw = Math.max(2, w / bars - 2);
        for (let i = 0; i < bars; i++) {
          const val = vizBins[Math.min(vizBins.length - 1, Math.floor(i * step))] / 255;
          const bh = Math.max(2, val * (h - 2));
          const x = i * (bw + 2) + 1;
          vizCtx.globalAlpha = 0.78;
          vizCtx.fillRect(x, h - bh, bw, bh);
          vizCtx.globalAlpha = 1;
          vizCtx.fillRect(x, h - bh - 2, bw, 2);
        }
      }
    };
    vizFrame = requestAnimationFrame(draw);
  }

  addEventListener("m24-devices",async()=>{
    try {
      const devices=(await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==="audiooutput" && d.deviceId && d.deviceId!=="default");
      report("devices",devices.map((d,i)=>[d.deviceId,d.label || "Output "+(i+1)]));
      if (!devices.length) info("WebView2 exposes only the default output. Use Windows Volume Mixer to route the app.");
    } catch {info("Output device list unavailable. Use Windows Volume Mixer.");}
  });

  function syncWidgetAccent(hex) {
    if (!prefs.widget) return;
    if (hex && /^#[0-9a-f]{6}$/i.test(hex)) { report("accent", hex); return; }
    if (typeof getComputedStyle === "function") {
      const c = getComputedStyle(document.documentElement).getPropertyValue("--m24-accent").trim();
      if (/^#[0-9a-f]{6}$/i.test(c)) report("accent", c);
    }
  }

  function cover(url) {
    lastCover=url;
    theme.textContent="";
    document.documentElement.removeAttribute("data-m24-cover");
    if (!url || !prefs.dynamic || ecoActive) return;
    const image=new Image();
    image.crossOrigin="anonymous";
    image.onload=()=>{
      if (!prefs.dynamic || ecoActive || lastCover!==url) return;
      const canvas=document.createElement("canvas");
      canvas.width=canvas.height=12;
      const g=canvas.getContext("2d");
      g.drawImage(image,0,0,12,12);
      const data=g.getImageData(0,0,12,12).data;
      let pick, score=-1;
      for(let i=0;i<data.length;i+=4){
        const rgb=Array.from(data.slice(i,i+3)), peak=Math.max(...rgb);
        const weight=peak-Math.min(...rgb)+peak*.25;
        if (weight>score){pick=rgb;score=weight;}
      }
      const hex=pick.map(n=>Math.round(65+190*n/Math.max(1,...pick)).toString(16).padStart(2,"0")).join("");
      theme.textContent="html[data-m24]{--m24-accent:#"+hex+"!important;--m24-accent-bg:#"+hex+"33!important}";
      document.documentElement.toggleAttribute("data-m24-cover",true);
      syncWidgetAccent("#"+hex);
    };
    image.src=url;
  }

  // The side panel lists every line. A click on a timed line plays from there.
  function buildPanel() {
    panel=document.createElement("aside");
    panel.id="m24-lyrics-panel";
    panel.setAttribute("aria-label","Lyrics");
    const close=document.createElement("button");
    close.type="button";close.className="close";close.textContent="[x]";close.title="Close lyrics";
    close.addEventListener("click",()=>togglePanel());
    panel.list=document.createElement("div");
    for (const name of ["wheel","pointerdown"]) panel.list.addEventListener(name,()=>{browsedAt=Date.now();},{passive:true});
    panel.append(close,panel.list);
    document.body.append(panel);
  }
  function fillPanel() {
    if (!panel) return;
    activeLine=-1;
    const rows=lines.length ? lines.map(([time,text])=>{
      const row=document.createElement("button");
      row.type="button";row.textContent=text || "♪";
      row.addEventListener("click",()=>{
        const video=media();
        if (video) video.currentTime=Math.max(0,time-(Number(prefs.lyricOffset)||0));
        browsedAt=0;
      });
      return row;
    }) : (plainLyrics || "No lyrics for this song.").split(/\r?\n/).map(text=>{
      const row=document.createElement("p");
      row.textContent=text;
      return row;
    });
    panel.list.replaceChildren(...rows);
    panel.list.scrollTop=0;
  }
  function togglePanel() {
    panelClosed=!panelClosed;
    syncPanel();
    drawLyrics(media());
  }
  function syncPanel() {
    const wanted=!!(prefs.lyrics && prefs.lyricsPanel);
    if (!wanted && panel) { panel.remove(); panel=null; }
    if (wanted && !panel) { buildPanel(); fillPanel(); }
    if (panel) panel.hidden=panelClosed;
  }
  function followPanel(index) {
    if (!panel || panel.hidden || index===activeLine) return;
    const rows=panel.list.children;
    rows[activeLine]?.removeAttribute("aria-current");
    activeLine=index;
    const row=rows[index];
    if (!row) return;
    row.setAttribute("aria-current","true");
    // Leave the list alone for a moment after the user scrolled it.
    if (Date.now()-browsedAt>4000) panel.list.scrollTo({top:row.offsetTop-panel.list.clientHeight/2,behavior:"smooth"});
  }

  function drawLyrics(video) {
    if (!lyrics || !video) return;
    let text="";
    if (lines.length) {
      const time=video.currentTime+(Number(prefs.lyricOffset)||0);
      const index=lines.findLastIndex(l=>l[0]<=time);
      text=lines[index]?.[1] || "";
      followPanel(index);
    } else {
      text=document.querySelector('ytmusic-player-page [class*="lyric"] [aria-current="true"], ytmusic-lyrics-renderer .active, ytmusic-player-page [class*="lyric"][class*="active"]')?.textContent?.trim() || "";
    }
    if (lyrics.textContent!==text) lyrics.textContent=text;
    // The panel already shows the line, except in the mini player, which covers the panel.
    lyrics.hidden=!text || !!(panel && !panel.hidden && lines.length && !document.documentElement.hasAttribute("data-m24-mini"));
  }

  addEventListener("m24-lrc",e=>{
    const isObj = e.detail && typeof e.detail === "object";
    const text = isObj ? String(e.detail.text || "") : String(e.detail || "");
    const auto = !!(isObj && e.detail.auto);
    if (auto && manualLrc) return;
    if (!auto) manualLrc = !!text;
    lines=[];
    plainLyrics = isObj && e.detail.plain ? text : "";
    if (!plainLyrics) for(const line of text.split(/\r?\n/)){
      for(const match of line.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)){
        lines.push([Number(match[1])*60+Number(match[2]),line.replace(/\[[^\]]+\]/g,"").trim()]);
      }
    }
    lines.sort((a,b)=>a[0]-b[0]);
    if (!auto) info(lines.length ? lines.length+" timed lines loaded for this track." : "No timed lines loaded.");
    fillPanel();
    drawLyrics(media());
  });

  function bar() {
    if (!playerBar?.isConnected) playerBar=document.querySelector("ytmusic-player-bar:not(#top-player-bar)");
    return playerBar;
  }
  function thumbnail(src) {
    if (!src || typeof src!=="string") return "";
    const url=src.split(/[?#]/,1)[0].replace(/^\/\//,"https://");
    if (url.length>1024 || !/^https:\/\/(?:lh[3-6]\.(?:googleusercontent|ggpht)\.com|i\d?\.ytimg\.com)\//i.test(url)) return "";
    // The player bar often has a tiny square rendition of the same cover.
    return url.replace(/=w\d+-h\d+\b/,"=w544-h544");
  }
  function currentVideoId() {
    try {
      const id=document.querySelector("#movie_player")?.getVideoData?.()?.video_id;
      if (/^[\w-]{11}$/.test(id)) return id;
    } catch {}
    try {
      const link=document.querySelector("ytmusic-player-bar a[href*='watch?v=']");
      const url=new URL(location.pathname==="/watch" ? location.href : link?.href || location.href);
      const id=url.searchParams.get("v");
      if (id && /^[\w-]{11}$/.test(id)) return id;
    } catch {}
    return "";
  }
  function discordCover(song, vid) {
    const images=song.artwork;
    for (let i=(images?.length || 0)-1; i>=0; i--) {
      const url=thumbnail(images[i].src);
      if (url) return url;
    }
    const image=bar()?.querySelector("img.image, .image img, #thumbnail img, yt-img-shadow img");
    const coverUrl=thumbnail(image?.src) || thumbnail(image?.currentSrc);
    if (coverUrl) return coverUrl;
    if (vid) return "https://i.ytimg.com/vi/"+vid+"/hqdefault.jpg";
    return "";
  }
  function nowPlaying() {
    const session=navigator.mediaSession?.metadata;
    const player=bar();
    const text=selector=>player?.querySelector(selector)?.textContent?.trim() || "";
    const bylineParts=text(".byline, .subtitle").split(/\s*[•·]\s*/).map(s=>s.trim()).filter(Boolean);
    // Songs show "artist • album • year". Videos show views and likes there instead.
    const barAlbum=bylineParts.length>=3 && /^\d{4}$/.test(bylineParts.at(-1)) ? bylineParts.at(-2) : "";
    const album=session?.album || barAlbum || "";
    const playlist=document.querySelector("ytmusic-player-queue-item[selected]")?.closest?.("ytmusic-player-queue")?.querySelector?.(".title")?.textContent?.trim()
      || new URLSearchParams(location.search || "").get("list") || "";
    if (session?.title && session.artist) return {title:session.title, artist:session.artist, album, playlist, artwork:session.artwork};
    // WebView2 can play audio without publishing Media Session metadata.
    const title=text(".content-info-wrapper .title, yt-formatted-string.title, .title");
    const artist=text(".byline a, .subtitle a") || bylineParts[0] || "";
    let data;
    if (!title || !artist) {
      try { data=document.querySelector("#movie_player")?.getVideoData?.(); } catch {}
    }
    return {
      title:title || data?.title || session?.title || "",
      artist:artist || data?.author || session?.artist || "",
      album,
      playlist,
      artwork:session?.artwork
    };
  }
  // Discord advances the clock locally. Keep a stable interval across timeupdates.
  let timeline;
  function progress(video,key,resync) {
    const {currentTime:position,duration,playbackRate:rate}=video;
    if (!prefs.discord || prefs.discordProgress===false || !Number.isFinite(duration) ||
        !Number.isFinite(position) || position<0 || position>=duration ||
        !Number.isFinite(rate) || rate<=0 || duration/rate>86400) {
      timeline=undefined;
      return;
    }
    const length=Math.max(1,Math.round(duration/rate));
    if (resync || !timeline || timeline.key!==key || timeline.length!==length || timeline.rate!==rate) {
      const start=Math.floor(Date.now()/1000-position/rate);
      timeline={key,length,rate,start,end:start+length};
    }
    return timeline;
  }
  function needsTrackReport() {
    return !!(prefs.notify || prefs.discord || (prefs.lyrics && prefs.autoLyrics === "lrclib") || prefs.widget || prefs.taskbarProgress ||
      prefs.stats || prefs.scrobble || prefs.skips);
  }
  function reportProgress(video, force) {
    if (!video || !(prefs.taskbarProgress || prefs.widget || prefs.stats || prefs.scrobble)) return;
    const now = Date.now();
    if (!force && now - lastProgress < 1500) return;
    lastProgress = now;
    const dur = Number.isFinite(video.duration) && video.duration > 0 ? video.duration : 0;
    const pos = Number.isFinite(video.currentTime) && video.currentTime >= 0 ? video.currentTime : 0;
    report("progress", { pos: Math.round(pos * 10) / 10, dur: Math.round(dur * 10) / 10 });
  }
  function track(video,resync=false){
    const song=nowPlaying();
    if (!song.title) return;
    const key=song.title+"\n"+song.artist;
    const url=song.artwork?.at(-1)?.src || "";
    if (prefs.dynamic && lastCover!==url) cover(url);
    if (key!==lastTrack) {
      if (lastTrack) {
        lines=[];
        plainLyrics="";
        manualLrc=false;
        fillPanel();
        if (prefs.crossfade && crossfadeOut) {
          crossfadeInTrack = key;
          crossfadeOut = false;
        }
      }
      lastTrack=key;
    }
    if (!active(video) || !needsTrackReport()) return;
    const vid = (prefs.discord || prefs.autoLyrics === "lrclib" || prefs.scrobble || prefs.skips) ? currentVideoId() : "";
    const artwork=prefs.discord && prefs.discordArtwork!==false ? discordCover(song, vid) : "";
    // Artwork can arrive after the text. Send a new activity without changing tracks.
    const timing=progress(video,key,resync);
    const dur = Number.isFinite(video.duration) && video.duration > 0 ? Math.round(video.duration) : 0;
    const signature=key+"\n"+(song.album||"")+"\n"+vid+"\n"+artwork+"\n"+(timing ? timing.start+":"+timing.end : "");
    if (signature===lastReported) return;
    lastReported=signature;
    const item={title:song.title.slice(0,120),artist:(song.artist||"").slice(0,120)};
    if (song.album) item.album=song.album.slice(0,120);
    if (song.playlist) item.playlist=song.playlist.slice(0,120);
    if (vid) item.videoId=vid;
    if (dur) item.duration=dur;
    if (artwork) item.artwork=artwork;
    if (timing) item.timestamps={start:timing.start,end:timing.end};
    report("track",item);
  }
  function remember(v,force){
    if (!v || !Number.isFinite(v.duration) || v.currentTime<1) return;
    if (!force && Date.now()-lastSave<15000) return;
    const link=document.querySelector("ytmusic-player-bar a[href*='watch?v=']");
    const url=new URL(location.pathname==="/watch" ? location.href : link?.href || location.href);
    const id=url.searchParams.get("v");
    if (!id || !/^[\w-]{11}$/.test(id)) return;
    const params=new URLSearchParams({v:id});
    for (const key of ["list","index"]) if(url.searchParams.has(key)) params.set(key,url.searchParams.get(key));
    params.set("t",Math.floor(v.currentTime)+"s");
    report("resume","https://music.youtube.com/watch?"+params);
    lastSave=Date.now();
  }
  // Jumps over parts of music videos that SponsorBlock lists as not music.
  function skipParts(v) {
    if (!prefs.skips || !skips.segments.length || currentVideoId()!==skips.video) return;
    const now=v.currentTime;
    // The song started over, so its parts may be skipped again.
    if (now<3 && skipFrom>v.duration-5) for (const part of skips.segments) part.done=false;
    skipFrom=now;
    for (const part of skips.segments) {
      if (part.done || now<part.start || now>=part.end-.5) continue;
      // Only once, so going back into the part plays it.
      part.done=true;
      v.currentTime=Math.min(part.end,v.duration);
      return;
    }
  }
  addEventListener("m24-skips",e=>{
    skips={video:e.detail.video,segments:e.detail.segments.map(([start,end])=>({start,end,done:false}))};
    skipFrom=0;
  });

  function changed(e){
    const v=media(e?.target);
    if(!v || (e && e.target!==v)) return;
    if (!receivedOptions && active(v)) window.ipc.postMessage("hello");
    const playing=active(v);
    if (previous!==playing){report("playing",playing);previous=playing;}
    if (!playing) { lastReported=""; timeline=undefined; }
    if (needsWebAudio() || prefs.sink || graphs.has(v) || v.sinkId) audio(v);
    else syncVisualizer(v);
    if (prefs.dynamic||prefs.lyrics||needsTrackReport()) track(v,e?.type==="playing");
    reportProgress(v, true);
    applyCrossfade(v);
    remember(v,e?.type === "pause" || e?.type === "ended");
  }
  for(const name of ["play","playing","pause","ended","loadedmetadata","emptied"]) document.addEventListener(name,changed,true);
  for (const name of ["seeked","ratechange","durationchange"]) {
    document.addEventListener(name,e=>{
      if (e.target !== media(e.target)) return;
      if (prefs.discord && active(e.target)) track(e.target,true);
      reportProgress(e.target, true);
      if (name === "seeked") crossfadeInTrack = "";
    },true);
  }
  document.addEventListener("visibilitychange", () => syncVisualizer(media()));
  document.addEventListener("timeupdate",e=>{
    if(e.target!==media(e.target)) return;
    if (previous!==active(e.target)) {
      changed(e);
      drawLyrics(e.target);
      return;
    }
    if (prefs.dynamic||prefs.lyrics||needsTrackReport()) track(e.target);
    skipParts(e.target);
    drawLyrics(e.target);
    applyCrossfade(e.target);
    reportProgress(e.target, false);
    remember(e.target,false);
  },true);

  function endFade() {
    if (!fading) return;
    clearInterval(fading);
    fading=0;
    fadingVideo.volume=fadeVolume;
  }
  // Seconds until the music pauses. A negative number cancels a fade that is running.
  addEventListener("m24-fade",e=>{
    const ms=Number(e.detail)*1000;
    endFade();
    const v=media();
    if (ms<0 || !v || v.paused) return;
    if(!ms){v.pause();return;}
    const start=performance.now();
    fadingVideo=v;fadeVolume=v.volume;
    fading=setInterval(()=>{
      const left=1-(performance.now()-start)/ms;
      if(left<=0 || v.paused){v.pause();endFade();}
      else v.volume=fadeVolume*left;
    },150);
  });

  addEventListener("m24-app",e=>{
    const v=media();
    if (!v) return;
    if (e.detail==="up"||e.detail==="down") {
      v.volume=Math.min(1,Math.max(0,v.volume+(e.detail==="up" ? .05 : -.05)));
      if (baseVolume !== null) baseVolume = v.volume;
    } else if (e.detail==="pause") {
      if (!v.paused) v.pause();
    } else if (e.detail==="play") {
      if (v.paused) {
        const res = v.play?.();
        if (res && typeof res.catch === "function") res.catch(() => {});
      }
    } else if (e.detail==="lyrics") togglePanel();
  });

  addEventListener("m24-eco",e=>{
    const activeEco = !!e.detail?.active;
    const reason = String(e.detail?.reason || "");
    ecoActive = activeEco;
    const root = document.documentElement;
    if (activeEco) {
      root.setAttribute?.("data-m24-eco", reason || "eco");
      root.toggleAttribute("data-m24-paused", true);
      if (!ecoObserver && typeof MutationObserver === "function") {
        ecoObserver = new MutationObserver(() => {
          if (ecoActive) root.toggleAttribute("data-m24-paused", true);
        });
        ecoObserver.observe(root, { attributes: true, attributeFilter: ["data-m24-paused"] });
      }
      stopVisualizer();
    } else {
      root.removeAttribute("data-m24-eco");
      if (ecoObserver) { ecoObserver.disconnect(); ecoObserver = null; }
      if (!root.hasAttribute?.("data-m24-mini")) {
        root.toggleAttribute("data-m24-paused", false);
        if (typeof dispatchEvent === "function" && typeof Event === "function") {
          dispatchEvent(new Event(document.hasFocus?.() ? "focus" : "blur"));
        }
      }
      syncVisualizer(media());
    }
  });

  addEventListener("m24-options",e=>{
    const old=prefs;
    prefs=e.detail || {};
    receivedOptions=true;
    if(!theme){
      theme=document.createElement("style");
      const style=document.createElement("style");
      style.textContent=`
        html[data-m24-compact] :is(#guide-wrapper,#mini-guide,ytmusic-chip-cloud-renderer,ytmusic-cast-button){display:none!important}
        html[data-m24-compact] ytmusic-app-layout{--ytmusic-guide-width:0px;--ytmusic-mini-guide-width:0px}
        html[data-m24-compact] #m24-hud{left:0!important}
        #m24-lyrics{position:fixed;bottom:110px;left:50%;transform:translateX(-50%);z-index:2147483647;
          background:#101010ed;color:var(--m24-accent,#fff);border:1px solid currentColor;padding:9px 18px;font:600 19px var(--m24-font,monospace);
          text-align:center;max-width:85vw;pointer-events:none}
        html[data-m24-mini] #m24-lyrics{bottom:6px;font-size:12px;padding:2px;width:94%;max-width:100%;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;z-index:2147483647}
        html[data-m24-mini]:has(#m24-lyrics:not([hidden])) #m24-mini{padding-bottom:30px;z-index:2147483646;--mini-extra:18px}
        #m24-lyrics-panel{position:fixed;top:76px;right:16px;bottom:96px;width:min(380px,calc(100vw - 32px));z-index:2147483000;box-sizing:border-box;
          display:flex;flex-direction:column;background:var(--m24-panel,#141414);color:var(--m24-text,#cecece);border:1px solid var(--m24-line,#323232);font:15px/1.5 var(--m24-font,monospace)}
        #m24-lyrics-panel[hidden]{display:none}
        #m24-lyrics-panel>div{position:relative;overflow-y:auto;padding:0 16px 40%;overscroll-behavior:contain}
        #m24-lyrics-panel button{font:inherit;color:inherit;background:none;border:0;cursor:pointer}
        #m24-lyrics-panel .close{align-self:flex-end;padding:8px 12px}
        #m24-lyrics-panel>div>button{display:block;width:100%;padding:6px 0;text-align:start;opacity:.72}
        #m24-lyrics-panel button:hover,#m24-lyrics-panel button:focus-visible,#m24-lyrics-panel [aria-current]{color:var(--m24-accent,#ff4545);opacity:1;outline:none}
        #m24-lyrics-panel [aria-current]{font-weight:700}
        #m24-lyrics-panel p{margin:0;min-height:1.5em;overflow-wrap:anywhere}
        #m24-viz{position:fixed;left:0;right:0;bottom:72px;width:100%;height:48px;pointer-events:none;z-index:900;opacity:.92}
        html[data-m24-mini] #m24-viz, html[data-m24-eco] #m24-viz{display:none!important}
      `;
      document.head.append(style,theme);
    }
    document.documentElement.toggleAttribute("data-m24-compact",!!prefs.compact);
    if (prefs.lyrics&&!lyrics) {
      lyrics=document.createElement("div"); lyrics.id="m24-lyrics";lyrics.hidden=true;document.body.append(lyrics);
    } else if(!prefs.lyrics && lyrics){lyrics.remove();lyrics=null;}
    syncPanel();
    if(!prefs.dynamic && old.dynamic) cover("");
    if (old.notify!==prefs.notify || old.discord!==prefs.discord || old.discordButton!==prefs.discordButton || old.widget!==prefs.widget || old.autoLyrics!==prefs.autoLyrics ||
      old.stats!==prefs.stats || old.scrobble!==prefs.scrobble || old.skips!==prefs.skips) lastReported="";
    if (prefs.widget && !old.widget) syncWidgetAccent();
    changed();drawLyrics(media());
  });
})();
