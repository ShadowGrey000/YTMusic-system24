(() => {
  "use strict";
  const accents = ["red", "cyan", "green", "purple", "amber"];
  const styles = ["classic", "hud"];
  const controls = {
    borderWidth: { min: 0, max: 4, value: 2, unit: "px", css: "--m24-border-width", group: "style" },
    radius: { min: 0, max: 16, value: 0, unit: "px", css: "--m24-radius", group: "style" },
    fontSize: { min: 11, max: 18, value: 13, unit: "px", css: "--m24-font-size", group: "style" },
    headingSize: { min: 12, max: 36, value: 18, unit: "px", css: "--m24-heading-size", group: "style" },
    glowStrength: { min: 0, max: 40, value: 12, unit: "px", css: "--m24-glow-size", group: "style" },
    mediaHideDelay: { min: 1, max: 6, value: 2, unit: "s", css: null, group: "style" },
    contentWidth: { min: 800, max: 2600, value: 1600, unit: "px", css: "--m24-content-width", group: "layout" },
    spacing: { min: 0, max: 48, value: 20, unit: "px", css: "--m24-spacing", group: "layout" },
    queueWidth: { min: 300, max: 900, value: 520, unit: "px", css: "--m24-queue-width", group: "layout" },
    queueHeight: { min: 40, max: 95, value: 85, unit: "dvh", css: "--m24-queue-height", group: "layout" },
    bottomGap: { min: 0, max: 96, value: 24, unit: "px", css: "--m24-bottom-gap", group: "layout" },
    libraryColumns: { min: 2, max: 14, value: 9, unit: "", css: "--m24-library-columns", group: "layout" },
    libraryGap: { min: 0, max: 48, value: 18, unit: "px", css: "--m24-library-gap", group: "layout" },
    libraryTop: { min: 0, max: 80, value: 16, unit: "px", css: "--m24-library-top", group: "layout" }
  };
  const fontPresets = {
    system24: '"Cascadia Mono", "DM Mono", "JetBrains Mono", Consolas, "Liberation Mono", monospace',
    jetbrains: '"JetBrains Mono", "Cascadia Mono", Consolas, monospace',
    fira: '"Fira Code", "Cascadia Mono", Consolas, monospace',
    cascadia: '"Cascadia Mono", Consolas, monospace',
    consolas: 'Consolas, "Courier New", monospace',
    ibm: '"IBM Plex Mono", "Cascadia Mono", Consolas, monospace',
    ubuntu: '"Ubuntu Mono", "DejaVu Sans Mono", monospace',
    courier: '"Courier New", Courier, monospace',
    sans: '"Segoe UI", Inter, system-ui, -apple-system, sans-serif',
    serif: 'Georgia, Cambria, "Times New Roman", serif',
    custom: ''
  };
  const ratio = v => String(v / 100);
  const px = v => v + 'px';

  // Whole-number ranges, one step everywhere for exact tuning.
  const ranges = {
    transparency: { min: 0, max: 100, value: 22, unit: '%' },
    lightBrightness: { min: 0, max: 150, value: 75, unit: '%' },
    lightSpeed: { min: 5, max: 400, value: 100, unit: '%' },
    gridIntensity: { min: 0, max: 100, value: 100, unit: '%' },
    panelGlow: { min: 0, max: 100, value: 20, unit: '%' },
    beamCount: { min: 0, max: 24, value: 11, unit: '' },
    particleCount: { min: 0, max: 80, value: 32, unit: '' },
    trailLength: { min: 0, max: 45, value: 26, unit: '' },
    fontScale: { min: 80, max: 130, value: 100, unit: '%' },
    borderWidth: { min: 0, max: 4, value: 1, unit: 'px' },
    borderRadius: { min: 0, max: 16, value: 0, unit: 'px' },
    surfaceTone: { min: 0, max: 100, value: 50, unit: '%' },
    mediaBrightness: { min: 50, max: 100, value: 100, unit: '%' },
    mediaGlowStrength: { min: 10, max: 150, value: 65, unit: '%' },
    surfaceTint: { min: 0, max: 100, value: 60, unit: '%' },
    wallpaperBlur: { min: 0, max: 24, value: 0, unit: 'px', as: px },
    vignette: { min: 0, max: 160, value: 100, unit: '%', as: ratio },
    scanlines: { min: 0, max: 800, value: 100, unit: '%', as: ratio },
    ambientGlow: { min: 0, max: 400, value: 100, unit: '%', as: ratio },
    beamLength: { min: 20, max: 400, value: 100, unit: '%', as: ratio },
    beamThickness: { min: 50, max: 500, value: 100, unit: '%', as: ratio },
    particleSize: { min: 50, max: 500, value: 100, unit: '%', as: ratio },
    trailWidth: { min: 20, max: 300, value: 100, unit: '%', as: ratio },
    trailFade: { min: 25, max: 300, value: 100, unit: '%', as: ratio },
    rippleSize: { min: 25, max: 300, value: 100, unit: '%', as: ratio },
    letterSpacing: { min: -5, max: 25, value: 0, unit: '%', as: v => v / 100 + 'em' },
    wordSpacing: { min: 0, max: 60, value: 0, unit: '%', as: v => v / 100 + 'em' },
    mediaSaturation: { min: 0, max: 200, value: 100, unit: '%' },
    mediaContrast: { min: 50, max: 150, value: 100, unit: '%' },
    mediaBlur: { min: 0, max: 40, value: 0, unit: 'px' },
    mediaRadius: { min: 0, max: 48, value: 0, unit: 'px', as: px },
    pageDim: { min: 0, max: 80, value: 0, unit: '%' },
    warmth: { min: 0, max: 100, value: 0, unit: '%' }
  };

  // Pick-one settings.
  const weights = { site: 'Default', 300: 'Light', 400: 'Regular', 500: 'Medium', 600: 'Semibold', 700: 'Bold' };
  const choices = {
    style: { value: 'hud', options: { hud: 'HUD', classic: 'Classic' } },
    fontPreset: { value: 'system24', options: { system24: 'System24 Mono', jetbrains: 'JetBrains Mono', fira: 'Fira Code', cascadia: 'Cascadia Mono', consolas: 'Consolas', ibm: 'IBM Plex Mono', ubuntu: 'Ubuntu Mono', courier: 'Courier New', sans: 'System Sans', serif: 'Georgia Serif', custom: 'Custom font...' } },
    beamDirection: { value: 'both', options: { both: 'Both ways', horizontal: 'Horizontal', vertical: 'Vertical' } },
    particleShape: { value: 'square', options: { square: 'Squares', round: 'Dots' } },
    rippleShape: { value: 'square', options: { square: 'Square', round: 'Circle' } },
    fontWeight: { value: 'site', options: weights },
    headingWeight: { value: 'site', options: weights },
    headingCase: { value: 'site', options: { site: 'Default', uppercase: 'UPPERCASE', lowercase: 'lowercase', capitalize: 'Capitalized' } },
    selection: { value: 'accent', options: { accent: 'Accent', soft: 'Soft accent', invert: 'White', browser: 'Browser default' } },
    focusRing: { value: 'thin', options: { thin: 'Thin', thick: 'Thick', glow: 'Glowing', browser: 'Browser default' } },
    scrollbar: { value: 'theme', options: { theme: 'Default', thin: 'Thin', none: 'Hidden' } }
  };



  // Colors: a preset name, #rrggbb, or for all but the accent '' for the theme's own.
  const colors = {
    accent: { value: 'cyan' },
    lightColor: { value: '' },
    surfaceColor: { value: '' },
    textColor: { value: '' },
    headingColor: { value: '' },
    lineColor: { value: '' }
  };

  const bools = {
    saveResources: { value: false },
    motion: { value: true },
    unfocused: { value: false },
    cursor: { value: true },
    clickRipple: { value: true },
    monospace: { value: true },
    square: { value: true },
    brackets: { value: true },
    linkGlow: { value: true },
    mediaGlow: { value: false },
    mediaBorder: { value: false },
    textGlow: { value: false },
    mediaHover: { value: true },
    ligatures: { value: true },
    accentScrollbar: { value: false },
    stillPage: { value: false },
  };

  const themeFields = { ...colors, ...choices, ...ranges, ...bools };

  function surfacePalette(tone, color, tint) {
    const t = Math.max(0, Math.min(100, Number(tone) || 0)) / 100;
    const channels = isHex(color) ? [1, 3, 5].map(i => parseInt(color.slice(i, i + 2), 16)) : null;
    const peak = channels ? Math.max(1, ...channels) : 1;
    const strength = channels ? Math.max(0, Math.min(100, Number(tint) || 0)) / 100 : 0;
    const shade = grey => [0, 1, 2].map(i => Math.round(grey + (channels ? grey * 1.65 * channels[i] / peak - grey : 0) * strength));
    const hexOf = rgb => '#' + rgb.map(n => n.toString(16).padStart(2, '0')).join('');
    const out = {};
    for (const [name, base] of [['bg', 0], ['panel', 8], ['raised', 16]]) {
      const rgb = shade(Math.round(base + t * 24));
      out[name] = hexOf(rgb);
      out[name + 'Rgb'] = rgb.join(' ');
    }
    return out;
  }

  const isHex = v => typeof v === "string" && /^#[a-f0-9]{6}$/i.test(v);
  const fields = Object.fromEntries(Object.entries(themeFields).filter(([name]) =>
    !["style","borderWidth","borderRadius","saveResources","motion","unfocused","cursor"].includes(name)));
  delete fields.accent;
  fields.customAccent = {value:""};
  Object.assign(fields, {
    rails:{value:true}, sparks:{value:true}, pointerBox:{value:true}, roundArtists:{value:false}, hideChips:{value:false},
    customFont:{value:""}, schedule:{value:"always",options:{always:"Always",night:"Between hours",dark:"System dark mode"}},
    nightFrom:{value:20,min:0,max:23,unit:"h"}, nightTo:{value:7,min:0,max:23,unit:"h"}
  });
  const advanced = Object.fromEntries(Object.entries(fields).map(([k,f])=>[k,f.value]));
  function advancedValues(values) {
    const out = {};
    for (const [k,f] of Object.entries(fields)) {
      const v = values[k];
      if (f.options) out[k] = Object.hasOwn(f.options, String(v)) ? String(v) : f.value;
      else if (typeof f.value === "boolean") out[k] = typeof v === "boolean" ? v : f.value;
      else if (typeof f.value === "number") out[k] = Number.isFinite(v) ? Math.min(f.max,Math.max(f.min,Math.round(v))) : f.value;
      else if (k === "customFont") out[k] = typeof v === "string" && /^[\p{L}\p{N} _.-]{1,70}$/u.test(v) ? v : "";
      else out[k] = isHex(v) ? v : "";
    }
    return out;
  }
  const defaults = {
    ...advanced,
    enabled: true,
    saver: false,
    style: "classic",
    accent: "red",
    glow: false,
    shelfLegends: true,
    hudMotion: true,
    hudCursor: true,
    hudPause: false,
    mediaFill: false,
    ...Object.fromEntries(Object.entries(controls).map(([key, spec]) => [key, spec.value]))
  };
  function normalize(value) {
    const values = value && typeof value === "object" ? value : {};
    const result = {
      ...advancedValues(values),
      enabled: values.enabled !== false,
      saver: values.saver === true,
      style: styles.includes(values.style) ? values.style : "classic",
      accent: accents.includes(values.accent) ? values.accent : "red",
      glow: values.glow === true,
      shelfLegends: values.shelfLegends !== false,
      hudMotion: values.hudMotion !== false,
      hudCursor: values.hudCursor !== false,
      hudPause: values.hudPause === true,
      mediaFill: values.mediaFill === true
    };
    for (const [key, spec] of Object.entries(controls)) {
      const number = Number(values[key] ?? spec.value);
      result[key] = Number.isFinite(number) ? Math.max(spec.min, Math.min(spec.max, Math.round(number))) : spec.value;
    }
    return result;
  }
  function importPreset(data) {
    const wrapped = data?.app === "Universal // system24";
    const source = wrapped ? data.settings : data;
    if (!source || typeof source !== "object" || Array.isArray(source)) throw Error("Invalid preset");
    const rule = source.siteRules?.["music.youtube.com"];
    const values = wrapped ? {...source, ...source.appOptions?.ytmusic, ...(rule?.custom ? rule : {})} : {...source};
    if (wrapped) {
      for (const [from,to] of Object.entries({
        saveResources:"saver", motion:"hudMotion", cursor:"hudCursor", unfocused:"hudPause",
        borderRadius:"radius", glowSize:"glowStrength"
      })) if (Object.hasOwn(values,from)) values[to] = values[from];
      const swatches = {cyan:"#79c7d6",red:"#ff4545",green:"#50c878",purple:"#b388ff",amber:"#ffab40"};
      for (const key of ["lightColor","surfaceColor","textColor","headingColor","lineColor"]) {
        if (accents.includes(values[key])) values[key] = swatches[values[key]];
      }
      if (isHex(values.accent)) values.customAccent = values.accent;
    }
    if (!Object.keys(defaults).some(key => Object.hasOwn(values,key))) throw Error("No theme fields");
    return normalize(values);
  }
  globalThis.M24 = { importPreset, accents, styles, controls, defaults, normalize, fields, fontPresets, surfacePalette };
})();
