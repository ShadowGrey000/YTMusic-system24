let scheduleTimer, scheduleQuery, scheduleListener;
(() => {
  "use strict";
  const PAUSE_DELAY = 1000;
  let pauseWhenAway = false, popups = 0, pauseTimer = 0;
  const setPaused = value => document.documentElement.toggleAttribute("data-m24-paused", value);

  // A hidden page pauses at once. A visible one waits a moment, so a quick switch
  // or opening the popup does not make the lights stutter.
  function followFocus() {
    clearTimeout(pauseTimer);
    if (!pauseWhenAway) return setPaused(false);
    if (document.hidden) return setPaused(true);
    if (document.hasFocus() || popups) return setPaused(false);
    pauseTimer = setTimeout(() => setPaused(true), PAUSE_DELAY);
  }

  const apply = (values) => {
    const settings = M24.normalize(values);
    const root = document.documentElement;
    applyExtra(root, settings);
    // Saving resources overrides the costly effects without changing their saved values.
    root.toggleAttribute("data-m24-saver", settings.saver);
    root.toggleAttribute("data-m24-glow", settings.glow && !settings.saver);
    root.toggleAttribute("data-m24-legends", settings.shelfLegends);
    root.toggleAttribute("data-m24-media-fill", settings.mediaFill);
    root.setAttribute("data-m24-view", location.pathname.startsWith("/library") ? "library" : "other");
    root.toggleAttribute("data-m24-hud-motion", settings.hudMotion && !settings.stillPage && !settings.saver);
    root.toggleAttribute("data-m24-hud-cursor", settings.hudCursor && !settings.stillPage && !settings.saver);
    pauseWhenAway = settings.hudPause;
    followFocus();
    root.setAttribute("data-m24-style", settings.style);
    root.setAttribute("data-m24-accent", settings.accent);
    for (const [key, spec] of Object.entries(M24.controls)) {
      if (spec.css) root.style.setProperty(spec.css, (key === "fontSize" || key === "headingSize" ? settings[key]*settings.fontScale/100 : settings[key]) + spec.unit);
    }
  };
  let revision = 0;
  // Enable before the first paint; saved preferences arrive asynchronously.
  apply({});
  window.addEventListener("focus", followFocus);
  window.addEventListener("blur", followFocus);
  document.addEventListener("visibilitychange", followFocus);
  // The popup takes the focus, but its changes should stay visible on the page.
  chrome.runtime.onConnect.addListener(port => {
    if (port.name !== "m24-popup") return;
    popups++;
    followFocus();
    port.onDisconnect.addListener(() => {
      popups--;
      followFocus();
    });
  });
  chrome.storage.onChanged.addListener((changes, area) => {
    if (area === "local" && Object.keys(changes).some(key => key in M24.defaults)) {
      const current = ++revision;
      chrome.storage.local.get(M24.defaults).then(values => {
        if (revision === current) apply(values);
      }).catch(() => {});
    }
  });
  const initialRevision = revision;
  chrome.storage.local.get(M24.defaults).then(values => {
    if (revision === initialRevision) apply(values);
  }).catch(() => {});
})();


function applyExtra(root, s) {
  if (scheduleTimer) clearTimeout(scheduleTimer);
  scheduleQuery?.removeEventListener("change",scheduleListener);
  scheduleQuery = null;
  const toggle = (name,on) => root.toggleAttribute("data-m24-opt-"+name,!!on);
  const set = (key,v) => root.style.setProperty("--"+key, String(v));
  const check = () => {
    const now = new Date(), h = now.getHours(), a = s.nightFrom, b = s.nightTo;
    const night = a < b ? h >= a && h < b : h >= a || h < b;
    root.toggleAttribute("data-m24",s.enabled && (s.schedule === "night" ? night : scheduleQuery?.matches ?? true));
    if (s.schedule === "night") scheduleTimer = setTimeout(check,3600000 - now.getMinutes()*60000 - now.getSeconds()*1000);
  };
  if (s.schedule === "dark") {
    scheduleQuery = matchMedia("(prefers-color-scheme: dark)");
    scheduleQuery.addEventListener("change",scheduleListener=check);
  }
  check();
  const palette = M24.surfacePalette(s.surfaceTone,s.surfaceColor,s.surfaceTint);
  for (const k of ["bg","panel","raised"]) set("m24-"+k,palette[k]);
  set("m24-accent",s.customAccent);
  set("m24-accent-bg",s.customAccent ? "color-mix(in srgb,var(--m24-accent) 18%,var(--m24-bg))" : "");
  set("m24-text",s.textColor);
  set("m24-line",s.lineColor);
  set("m24-card","color-mix(in srgb,var(--m24-bg) "+(100-s.transparency)+"%,transparent)");
  set("m24-font", !s.monospace ? "system-ui,sans-serif" : s.fontPreset === "custom" && s.customFont ?
    '"'+s.customFont+'",monospace' : s.fontPreset === "system24" ? "" : M24.fontPresets[s.fontPreset]);
  for (const [k,v] of Object.entries(M24.fields)) {
    const name = k.replace(/[A-Z]/g,c=>"-"+c.toLowerCase());
    if (typeof v.value === "boolean") toggle(name,s[k]);
    else if (v.options) root.setAttribute("data-m24-opt-"+name,s[k]);
    set("m24-opt-"+name,v.as ? v.as(s[k]) : s[k]);
  }
  for (const k of ["rails","sparks","pointerBox","hideChips","roundArtists"]) toggle("app-"+k.replace(/[A-Z]/g,c=>"-"+c.toLowerCase()),s[k]);
  toggle("ripple",s.clickRipple);
  set("m24-opt-beam-width",s.beamThickness/100);
  set("m24-opt-light-brightness-num",s.lightBrightness);
  set("m24-opt-light-speed-num",s.lightSpeed);
  set("m24-opt-heading",s.headingColor);
  set("m24-opt-grid",s.gridIntensity/100);
  set("m24-opt-ambient",s.saver ? 0 : s.ambientGlow/100);
  set("m24-opt-glow",s.saver ? "0%" : s.panelGlow*.4+"%");
  set("m24-opt-image","brightness("+s.mediaBrightness+"%) saturate("+s.mediaSaturation+"%) contrast("+s.mediaContrast+"%) blur("+s.mediaBlur+"px)");
  toggle("filter",s.mediaBrightness!==100 || s.mediaSaturation!==100 || s.mediaContrast!==100 || s.mediaBlur);
  toggle("radius",s.mediaRadius);
  toggle("shade",s.pageDim || s.warmth);
  toggle("blur",s.wallpaperBlur);
  toggle("head",s.headingColor);
}
