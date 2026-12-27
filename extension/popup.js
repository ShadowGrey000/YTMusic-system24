"use strict";
const enabled = document.getElementById("enabled");
const saver = document.getElementById("saver");
const style = document.getElementById("style");
const hudMotion = document.getElementById("hudMotion");
const hudCursor = document.getElementById("hudCursor");
const hudPause = document.getElementById("hudPause");
const accent = document.getElementById("accent");
const glow = document.getElementById("glow");
const shelfLegends = document.getElementById("shelfLegends");
const mediaFill = document.getElementById("mediaFill");
const settings = document.getElementById("settings");
const status = document.getElementById("status");
const reset = document.getElementById("reset");
const resetAll = document.getElementById("reset-all");
const sliders = Object.fromEntries(Object.keys(M24.controls).map(key => [key, document.getElementById(key)]));

function formatValue(key, value) {
  if (key === "queueHeight") return value + "% of screen";
  if (key === "libraryColumns") return value + " columns";
  if (key === "mediaHideDelay") return value + "s";
  if (key === "borderWidth" && Number(value) === 0) return "0px (hidden)";
  if (key === "radius" && Number(value) === 0) return "0px (square)";
  return value + "px";
}

function syncPopupTheme(values) {
  if (document.documentElement?.setAttribute) {
    document.documentElement.setAttribute("data-p24-accent", values.accent);
    document.documentElement.setAttribute("data-p24-style", values.style);
  }
  // Saving resources overrides these, but their saved choices are kept for later.
  hudMotion.disabled = hudCursor.disabled = hudPause.disabled = values.style !== "hud" || values.saver || values.stillPage;
  glow.disabled = values.saver;
}

function labels() {
  for (const [key, input] of Object.entries(sliders)) {
    document.getElementById(key + "Value").textContent = formatValue(key, input.value);
  }
}

function render(values) {
  renderExtra(values);
  enabled.checked = values.enabled !== false;
  saver.checked = values.saver;
  style.value = values.style;
  hudMotion.checked = values.hudMotion !== false;
  hudCursor.checked = values.hudCursor !== false;
  hudPause.checked = values.hudPause;
  accent.value = values.accent;
  glow.checked = values.glow;
  shelfLegends.checked = values.shelfLegends !== false;
  mediaFill.checked = values.mediaFill;
  for (const [key, input] of Object.entries(sliders)) input.value = values[key];
  syncPopupTheme(values);
  labels();
}

async function load() {
  try {
    const saved = M24.normalize(await chrome.storage.local.get(M24.defaults));
    render(saved);
    settings.disabled = false;
    status.textContent = "Changes apply instantly. Narrow windows limit queue width.";
  } catch {
    status.textContent = "Could not load settings. Reopen this popup.";
  }
}

let pending = Promise.resolve();
function save() {
  labels();
  const values = M24.normalize({
    ...extra,
    enabled: enabled.checked,
    saver: saver.checked,
    style: style.value,
    hudMotion: hudMotion.checked,
    hudCursor: hudCursor.checked,
    hudPause: hudPause.checked,
    accent: accent.value,
    glow: glow.checked,
    shelfLegends: shelfLegends.checked,
    mediaFill: mediaFill.checked,
    ...Object.fromEntries(Object.entries(sliders).map(([key, input]) => [key, input.value]))
  });
  syncPopupTheme(values);
  // Serialize rapid slider updates so an older save cannot overwrite a new one.
  pending = pending.then(async () => {
    try {
      await chrome.storage.local.set(values);
      status.textContent = values.enabled ? "Saved // preferences updated." : "Theme off // preferences saved.";
    } catch {
      status.textContent = "Could not save. Adjust a control to retry.";
    }
  });
  return pending;
}

enabled.addEventListener("change", save);
saver.addEventListener("change", save);
style.addEventListener("change", save);
hudMotion.addEventListener("change", save);
hudCursor.addEventListener("change", save);
hudPause.addEventListener("change", save);
accent.addEventListener("change", save);
glow.addEventListener("change", save);
shelfLegends.addEventListener("change", save);
mediaFill.addEventListener("change", save);
document.getElementById("media-view").addEventListener("click", async () => {
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (!tab || typeof tab.id !== "number") throw new Error("No active tab");
    const result = await chrome.tabs.sendMessage(tab.id, { action: "m24-toggle-media" });
    status.textContent = result && typeof result.message === "string" ? result.message : "Updated media view.";
  } catch {
    status.textContent = "Open YouTube Music and refresh its tab, then try again.";
  }
});
for (const input of Object.values(sliders)) input.addEventListener("input", save);
reset.addEventListener("click", () => {
  for (const [key, spec] of Object.entries(M24.controls)) {
    if (spec.group === "layout") sliders[key].value = M24.defaults[key];
  }
  return save();
});
resetAll.addEventListener("click", () => {
  render(M24.defaults);
  return save();
});
// While this stays connected, the page keeps moving even though the popup has the focus.
async function holdPage() {
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    const port = chrome.tabs.connect(tab.id, { name: "m24-popup" });
    // Reading the error keeps other sites, which have no listener, out of the log.
    port.onDisconnect.addListener(() => void chrome.runtime.lastError);
  } catch {}
}

// Universal's controls are shared by the standalone popup and the embedded settings view.
let extra = {};
const editors = new Map();
function renderExtra(values) {
  extra = Object.fromEntries(Object.keys(M24.fields).map(k => [k, values[k]]));
  for (const [k, refresh] of editors) refresh(extra[k]);
}
if (document.createElement) {
  const groups = {
    "colors & surfaces": "customAccent lightColor surfaceColor surfaceTone surfaceTint transparency textColor headingColor lineColor panelGlow textGlow linkGlow",
    "type & spacing": "monospace fontPreset customFont fontScale fontWeight headingWeight headingCase letterSpacing wordSpacing ligatures",
    "HUD lighting": "rails brackets gridIntensity wallpaperBlur ambientGlow vignette scanlines lightBrightness lightSpeed beamCount beamLength beamThickness beamDirection particleCount particleSize particleShape",
    "pointer effects": "sparks pointerBox clickRipple rippleShape rippleSize trailLength trailWidth trailFade",
    "artwork & video": "mediaBrightness mediaSaturation mediaContrast mediaBlur mediaRadius mediaBorder mediaGlow mediaGlowStrength mediaHover roundArtists",
    "interface & schedule": "schedule nightFrom nightTo pageDim warmth stillPage hideChips square selection focusRing scrollbar accentScrollbar"
  };
  const make = (tag, text = "") => Object.assign(document.createElement(tag), {textContent:text});
  const section = name => {
    const group = make("details");
    group.append(make("summary", name));
    settings.append(group);
    return group;
  };
  for (const [title, keys] of Object.entries(groups)) {
    const group = section(title);
    for (const k of keys.split(" ")) {
      const field = M24.fields[k];
      const label = make("label", k.replace(/[A-Z]/g, c => " " + c.toLowerCase()));
      label.className = "row";
      const input = make(field.options ? "select" : "input");
      input.id = "t-" + k;
      const out = make("output");
      const color = !field.options && field.value === "" && k !== "customFont";
      if (field.options) {
        for (const [value,name] of Object.entries(field.options)) input.add(new Option(name,value));
      } else if (typeof field.value === "number") {
        Object.assign(input,{type:"range",min:field.min,max:field.max});
        label.className = "slider";
        label.append(out);
      } else if (typeof field.value === "boolean") input.type = "checkbox";
      else input.type = color ? "color" : "text";
      const refresh = v => {
        if (input.type === "checkbox") input.checked = v;
        else input.value = color && !v ? "#79c7d6" : v;
        if (input.type === "range") out.textContent = v + field.unit;
        if (color) out.textContent = v || "Auto";
      };
      editors.set(k,refresh);
      label.append(input);
      if (color) {
        const clear = make("button","Auto");
        clear.type = "button";
        clear.onclick = e => { e.preventDefault(); extra[k] = ""; refresh(""); save(); };
        label.append(out,clear);
      }
      group.append(label);
      input.addEventListener(input.type === "range" ? "input" : "change", () => {
        extra[k] = input.type === "checkbox" ? input.checked : input.type === "range" ? +input.value : input.value;
        refresh(extra[k]);
        save();
      });
    }
  }
  accent.addEventListener("change", () => { extra.customAccent = ""; editors.get("customAccent")(""); save(); });
  const presets = section("theme presets");
  settings.append(settings.querySelector(".actions"));
  const area = make("textarea");
  area.placeholder = "Paste YT Music or Universal // system24 theme JSON";
  const backup = make("button","Export JSON"), restore = make("button","Import JSON");
  backup.type = restore.type = "button";
  backup.onclick = async () => {
    await pending;
    area.value = JSON.stringify(M24.normalize(await chrome.storage.local.get(M24.defaults)),null,2);
    area.select();
  };
  restore.onclick = async () => {
    try {
      render(M24.importPreset(JSON.parse(area.value)));
      await save();
    } catch { status.textContent = "Invalid theme JSON. Settings unchanged."; }
  };
  const file = make("input"), download = make("button","Save file");
  file.type = "file";
  file.accept = ".json,application/json";
  file.onchange = async () => {
    const selected = file.files[0];
    if (!selected) return;
    try {
      if (selected.size > 2000000) throw Error();
      // Keep other sites' settings out of the editor and local storage.
      area.value = JSON.stringify(M24.importPreset(JSON.parse(await selected.text())),null,2);
      status.textContent = "Theme ready. Click Import JSON to apply.";
    } catch { status.textContent = "Invalid theme file or larger than 2 MB."; }
    file.value = "";
  };
  download.type = "button";
  download.onclick = async () => {
    await backup.onclick();
    const link = make("a");
    link.href = URL.createObjectURL(new Blob([area.value],{type:"application/json"}));
    link.download = "ytmusic-system24-theme.json";
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href),10000);
  };
  presets.append(file,area,backup,download,restore);
}
holdPage();
load();
