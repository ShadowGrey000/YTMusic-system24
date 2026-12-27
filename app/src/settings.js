// Runs inside the extension's own popup page, shown as the app's settings window.
// Adds the app's options above the theme's.
addEventListener("DOMContentLoaded", () => {
  "use strict";
  const send = message => window.ipc.postMessage(message);
  const make = (tag, text = "") => {
    const node = document.createElement(tag);
    node.textContent = text;
    return node;
  };

  // The popup hides the HUD options when they have no effect. Here every setting shows.
  const style = make("style", `
    :root { font-size: 16px; }
    body { width: 100%; max-height: none; line-height: 1.45; color: #e0e0e0; }
    h1 { font-size: 20px; }
    legend, summary { font-size: 17px; font-weight: 600; }
    p, small, footer, .row output { font-size: 14px; color: #bcbcbc; }
    .slider { font-size: 15px; }
    .slider output, .sub { color: #c4c4c4; }
    .row { min-height: 44px; gap: 10px; padding-block: 4px; }
    .row input[type=checkbox] { width: 19px; height: 19px; flex: none; }
    select, button { max-width: 100%; }
    button { overflow-wrap: anywhere; }
    @media (max-width: 480px) {
      body { padding: 12px; }
      .row:has(select, input[type=text]) { flex-wrap: wrap; }
      .row select, .row input[type=text] { width: 100%; max-width: 100%; }
      .actions { grid-template-columns: 1fr; }
    }
    .sub:has(:disabled) { display: flex; }
    #app { margin-bottom: 18px; }
    #app small { display: block; margin: -2px 32px 10px 0; }
    #app .restart { display: block; width: 100%; margin: 8px 0; }
    #app .restart[hidden], #profile [hidden] { display: none; }
    #profile { min-width: 0; margin-bottom: 18px; }
    #profile output { display: block; overflow-wrap: anywhere; user-select: text; margin: 4px 0 10px; }
    #profile small { display: block; margin-top: 9px; }
    #profile button { margin-right: 6px; }`);
  document.head.append(style);
  for (const section of document.querySelectorAll("details")) section.open = false;

  const app = document.createElement("fieldset");
  app.id = "app";
  app.append(make("legend", "app"));

  // The theme's "Save resources" switch also drives the app's performance mode.
  const saver = document.querySelector("label[for='saver']");
  saver.firstChild.textContent = "Performance mode ";
  app.append(saver, make("small", "Stops the moving effects now. Uses less memory after a restart."));

  const inputs = {};
  function option(key, label, note) {
    const row = make("label", label + " ");
    row.className = "row";
    const input = document.createElement("input");
    input.type = "checkbox";
    input.setAttribute("role", "switch");
    input.addEventListener("change", () => send(`set:${key}:${input.checked ? "on" : "off"}`));
    row.append(input);
    app.append(row, make("small", note));
    inputs[key] = input;
  }
  option("auto", "Auto performance mode", "While minimized or in the tray: stops drawing and frees memory. Music keeps playing.");
  option("max", "Maximum memory saving", "Turns the GPU and YouTube Music's background worker off, merges helper processes, and frees unused memory every 2 minutes. Scrolling and video may be less smooth, and offline downloads and notifications do not work. Also turns on performance mode. Changes after a restart.");
  inputs.max.addEventListener("change", () => {
    const performance = document.getElementById("saver");
    if (inputs.max.checked && !performance.checked) performance.click();
  });
  option("audio", "Audio only", "Shows the cover instead of music videos and streams only the smallest video. Changes with the next song.");
  option("tray", "Close to tray", "Closing the window keeps the music playing. Quit from the tray icon.");
  option("adblock", "Block ads", "Changes after a restart.");

  const restart = make("button", "Restart app to apply");
  restart.type = "button";
  restart.className = "restart";
  restart.hidden = true;
  restart.addEventListener("click", () => send("restart"));
  const mini = make("button", "Mini player (Ctrl+M)");
  mini.type = "button";
  mini.className = "media-view";
  mini.addEventListener("click", () => send("mini"));
  app.append(restart, mini);

  const profile = make("fieldset");
  profile.id = "profile";
  const folder = make("output");
  const choose = make("button", "Choose folder...");
  const reset = make("button", "Use default");
  choose.type = reset.type = "button";
  reset.hidden = true;
  choose.addEventListener("click", () => send("profile:choose"));
  reset.addEventListener("click", () => send("profile:default"));
  profile.append(make("legend", "Cookies and settings"), folder, choose, reset,
    make("small", "Choose a private location for the YTMusic-system24 folder. A new profile copies your sign-in and settings. Existing profiles open separately. Switching restarts the app."));
  document.getElementById("settings").before(app, profile);
  document.querySelector("label[for='hudPause']").after(
    Object.assign(make("small", "These three need the HUD style, with performance mode off."), { style: "display:block;padding-left:14px" }));

  // The popup looks for a browser tab here, so ask the app to do it instead.
  document.getElementById("media-view").addEventListener("click", event => {
    event.stopImmediatePropagation();
    send("media");
  }, true);

  addEventListener("m24-app", event => {
    for (const [key, input] of Object.entries(inputs)) input.checked = event.detail[key];
    restart.hidden = !event.detail.restart;
    folder.textContent = event.detail.folder;
    reset.hidden = !event.detail.custom;
  });

});

// Keep desktop preferences separate from exported appearance presets.
addEventListener("DOMContentLoaded", () => {
  "use strict";
  const send = (action,value) => window.ipc.postMessage(JSON.stringify({action,value}));
  const el = (tag,text="") => Object.assign(document.createElement(tag),{textContent:text});
  const pane=el("fieldset");
  pane.id="desktop";
  const note=el("p","Loading desktop preferences…");
  pane.disabled=true;
  note.setAttribute("role","status");
  pane.append(el("legend","desktop"),note);
  document.getElementById("app").after(pane);
  const css=el("style",`
    #desktop {margin:12px 0 18px}
    #desktop p {line-height:1.55;overflow-wrap:anywhere;margin:7px 0}
    #desktop > p {color:var(--p24-accent)}
    #desktop [hidden]{display:none}
    #desktop summary {padding-block:6px}
    #desktop input[type=number]{width:90px}
    #desktop input[type=file]{width:100%;height:auto;margin:8px 0}
    #desktop input[type=text]{min-width:0;width:230px;max-width:100%}
    #desktop .row{gap:7px}
    #desktop output{min-width:36px;text-align:right}
    #desktop .eq{display:grid;grid-template-columns:5em minmax(0,1fr) 4em;gap:6px;margin-block:6px}
    #desktop .eq input{width:100%;min-width:0}
    #desktop button:disabled{opacity:.5}
    #desktop button{white-space:normal;margin:3px 6px 3px 0}
    .search-wrap{position:sticky;top:0;z-index:6;background:#0c0c0c;padding:6px 0 4px}
    .search-bar{display:flex;gap:6px;align-items:center;margin-bottom:6px}
    .search-bar input{flex:1;min-width:0;padding:7px 10px;background:#141414;color:#e8e8e8;border:1px solid #393939;font:inherit;font-size:15px;height:auto;width:auto;cursor:text}
    .search-bar input:focus{outline:none;border-color:var(--p24-accent)}
    .search-bar button{padding:7px 10px;white-space:nowrap}
    .search-count{margin:2px 0 6px;font-size:13px;color:var(--p24-accent)}
    .search-hidden{display:none!important}
  `);
  document.head.append(css);
  let prefs, monitor=0;
  const bindings=[];
  const section = title => {
    const group=el("details");
    group.append(el("summary",title));
    pane.append(group);
    return group;
  };
  const button=(group,text,action)=>{
    const b=el("button",text);b.type="button";b.onclick=action;group.append(b);return b;
  };
  const save=()=>send("save",prefs);
  function field(group,k,name,def=false,items=null,min=0,max=100,placeholder="",maxLength=80){
    const row=el("label",name), input=el(items?"select":"input");
    row.className="row";
    if(items) for(const [value,text] of items) input.add(new Option(text,value));
    else if(typeof def==="boolean")input.type="checkbox";
    else if(typeof def==="number")Object.assign(input,{type:"number",min,max});
    else Object.assign(input,{type:"text",maxLength,placeholder});
    row.append(input);group.append(row);
    bindings.push(()=>{
      const val=prefs[k]??def;
      if(input.type==="checkbox")input.checked=val;
      else if(document.activeElement!==input)input.value=val;
    });
    input.onchange=()=>{
      prefs[k]=input.type==="checkbox"?input.checked:typeof def==="number"?Math.min(max,Math.max(min,Math.round(Number(input.value)))):input.value;
      save();
    };
    return input;
  }

  const startup=section("startup & updates");
  field(startup,"startup","Start in tray with Windows");
  field(startup,"resume","Resume last song and playlist");
  startup.append(el("p","Saves the watch link and playback position every 15 seconds. YouTube controls whether playback starts automatically."));
  field(startup,"updates","Install updates on launch");
  startup.append(el("p","Downloads the latest official Windows ZIP from GitHub, verifies its digest and keeps a backup beside the EXE. Restart to finish."));
  button(startup,"Check and install now",()=>send("check"));
  button(startup,"Restart app",()=>window.ipc.postMessage("restart"));

  const appearance=section("window & mini player");
  field(appearance,"compact","Compact layout");
  field(appearance,"dynamic","Accent from album art");
  field(appearance,"titlebar","System24 window title and colors");
  field(appearance,"showTitle","Show page title in title bar",true);
  field(appearance,"pin","Keep mini player on top",true);
  field(appearance,"resize","Resizable mini player");
  field(appearance,"opacity","Mini opacity (%)",100,null,35,100);
  field(appearance,"miniLayout","Mini player layout","standard",[["standard","Standard"],["compact","Compact bar"],["vertical","Vertical card"]]);
  field(appearance,"miniArt","Mini artwork size","medium",[["medium","Medium"],["small","Small"],["large","Large"],["hidden","Hidden"]]);
  field(appearance,"miniFontScale","Mini text scale (%)",100,null,75,150);
  field(appearance,"miniShowControls","Show playback buttons in mini player",true);
  field(appearance,"miniShowTime","Show track time in mini player",true);
  field(appearance,"miniShowSeek","Show seek bar in mini player",true);

  const audio=section("audio & equalizer");
  const sink=field(audio,"sink","Audio output","",[["","System default"]]);
  function devices(entries){
    sink.length=1;
    for(const [id,label] of entries||[])sink.add(new Option(label,id));
    if(prefs.sink && !Array.from(sink.options).some(o=>o.value===prefs.sink))sink.add(new Option("Saved device",prefs.sink));
    sink.value=prefs.sink||"";
  }
  addEventListener("m24-devices",e=>devices(e.detail));
  button(audio,"Find available outputs",()=>send("devices"));
  audio.append(el("p","Available outputs depend on WebView2 permissions. Use Windows Volume Mixer if the device is missing."));
  field(audio,"normalize","Normalize volume (live compressor)");
  field(audio,"boost","Volume booster (with clipping limiter)");
  const boostRow=el("label","Boost level"),boostSlider=el("input"),boostOut=el("output");
  Object.assign(boostSlider,{type:"range",min:100,max:250,step:5});
  boostRow.className="eq";
  boostSlider.oninput=()=>{boostOut.textContent=boostSlider.value+"%";};
  bindings.push(()=>{boostSlider.value=prefs.boostGain??130;boostSlider.oninput();});
  boostSlider.onchange=()=>{prefs.boostGain=+boostSlider.value;save();};
  boostRow.append(boostSlider,boostOut);
  audio.append(boostRow,el("p","Boosts quiet songs up to 250% through a built-in brickwall limiter to prevent harsh clipping."));
  field(audio,"crossfade","Smooth crossfade between tracks");
  field(audio,"crossfadeSec","Crossfade duration (s)",4,null,1,12);
  audio.append(el("p","Gently fades out the end of each song and fades in the next. Off by default."));
  field(audio,"equalizer","10-band equalizer");
  audio.append(el("p","These effects use Web Audio. If a track becomes silent, disable audio effects and restart."));
  const profiles={Flat:[0,0,0,0,0,0,0,0,0,0],Bass:[5,4,3,1,0,-1,0,0,0,0],Voice:[-3,-2,-1,0,2,3,3,2,0,-1],Bright:[-1,-1,0,0,0,1,2,3,3,2]};
  for(const [name,bands] of Object.entries(profiles))button(audio,name,()=>{prefs.bands=[...bands];save();});
  [32,64,125,250,500,"1k","2k","4k","8k","16k"].forEach((hz,i)=>{
    const row=el("label",hz+" Hz"),slider=el("input"),db=el("output");
    Object.assign(slider,{type:"range",min:-12,max:12,step:1});row.className="eq";
    slider.oninput=()=>{db.textContent=slider.value+" dB";};
    bindings.push(()=>{slider.value=prefs.bands[i];slider.oninput();});
    slider.onchange=()=>{prefs.bands[i]=+slider.value;save();};
    row.append(slider,db); audio.append(row);
  });

  const viz=section("audio visualizer");
  field(viz,"visualizer","System24 spectrum visualizer");
  field(viz,"visualizerStyle","Visualizer style","bars",[["bars","Bars"],["line","Spectrum line"],["mirror","Mirrored bars"]]);
  field(viz,"visualizerBars","Spectrum bars",32,null,16,64);
  field(viz,"visualizerHeight","Visualizer height (px)",48,null,24,120);
  viz.append(el("p","Off by default. Stops drawing immediately when paused, hidden, in mini player, or while gaming mode or battery saver is active."));

  const timer=section("sleep timer & deep sleep");
  field(timer,"minutes","Play for (minutes)",30,null,1,720);
  field(timer,"fade","Then fade for (seconds)",10,null,0,60);
  const start=button(timer,"Start timer",()=>send("timer",prefs.minutes??30));
  const stop=button(timer,"Cancel timer",()=>send("timer",0));
  field(timer,"sleep","Pause in tray before sleep (min)",0,null,0,180);
  timer.append(el("p","0 disables deep sleep. Only paused, silent sessions in the tray can suspend. Open from the tray to wake."));

  const lyrics=section("floating lyrics");
  field(lyrics,"lyrics","Show timed lyrics");
  field(lyrics,"autoLyrics","Automatic lyrics provider","",[["","Off (manual / YouTube tab only)"],["lrclib","LRCLIB (automatic synced lyrics)"]]);
  const lyricStatus=el("p");
  lyricStatus.setAttribute("role","status");
  lyrics.append(lyricStatus);
  addEventListener("m24-lyrics",e=>lyricStatus.textContent=e.detail);
  field(lyrics,"lyricOffset","Timing adjustment (s)",0,null,-30,30);
  lyrics.append(el("p","Open the song’s Lyrics tab, enable LRCLIB lookup (sends title, artist, album and duration to lrclib.net outside private mode), or load a timed .lrc file for this song."));
  const file=el("input");
  file.type="file";file.accept=".lrc,text/plain";
  file.onchange=async()=>{
    const f=file.files[0];if(!f)return;
    if(f.size>100000){note.textContent="LRC file must be under 100 KB.";return;}
    prefs.lyrics=true;save();send("lrc",await f.text());file.value="";
  };
  lyrics.append(file);
  button(lyrics,"Unload file",()=>send("lrc",""));

  const integration=section("desktop integration");
  field(integration,"taskbarProgress","Show song progress on taskbar icon");
  field(integration,"pauseOnDisconnect","Pause when headphones disconnect");
  field(integration,"smartResume","Smart resume after sleep or headphone reconnect");
  integration.append(el("p","Uses native Windows taskbar, power and Core Audio callbacks with zero background polling."));

  const widgetSec=section("desktop widget");
  field(widgetSec,"widget","Show floating desktop widget");
  field(widgetSec,"widgetOpacity","Widget opacity (%)",85,null,25,100);
  field(widgetSec,"widgetPin","Keep widget on top",true);
  field(widgetSec,"widgetClickThrough","Click-through mode (ignore mouse clicks)");
  button(widgetSec,"Reset widget position",()=>send("resetWidget"));
  widgetSec.append(el("p","Rendered natively with Windows GDI (<1 MB RAM, zero extra browser process). Drag anywhere to move. You can also toggle the widget from the tray icon."));

  const social=section("notifications & Discord");
  field(social,"notify","Windows track notifications");
  field(social,"discord","Discord Rich Presence");
  field(social,"client","Discord application ID","",null,0,0,"16–21 digit Application ID",40);
  field(social,"discordMode","Discord activity type","listening",[["listening","Listening"],["playing","Playing"]]);
  field(social,"discordArtwork","Show cover art on Discord",true);
  field(social,"discordProgress","Show song progress on Discord",true);
  field(social,"discordButton","Show Listen Along button on Discord");
  field(social,"discordButtonLabel","Listen button label","",null,0,0,"Listen on YouTube Music",32);
  field(social,"discordDetails","Top status line","",null,0,0,"{title}",80);
  field(social,"discordState","Second status line","",null,0,0,"{artist}",80);
  field(social,"discordLargeText","Cover hover text","",null,0,0,"{album}",80);
  for(const [label,d,s] of [
    ["Title / Artist","{title}","{artist}"],
    ["Title / Artist · Album","{title}","{artist} · {album}"],
    ["Artist — Title / Album","{artist} — {title}","{album}"]
  ]) button(social,label,()=>{prefs.discordDetails=d;prefs.discordState=s;save();});
  field(social,"discordPauseDelay","Hide after pause (s, 0 = immediately)",0,null,0,600);
  field(social,"discordFilterOn","Enable Discord privacy filters");
  field(social,"discordFilter","Hide matching songs, artists, albums or playlists","",null,0,0,"comma-separated terms",200);
  const connection=el("p");
  connection.setAttribute("role","status");
  social.append(connection);
  addEventListener("m24-social",e=>connection.textContent=e.detail);
  social.append(el("p","Templates support {title}, {artist} and {album}. If Discord accepts the song but your profile looks blank, check your other active cards or try Playing."));
  const retry=button(social,"Reconnect Discord",()=>send("reconnect"));
  bindings.push(()=>{retry.disabled=!prefs.discord;});
  social.append(el("p","Enter your Discord developer application’s numeric ID. Never enter a token or client secret."));

  const keys=section("global shortcuts");
  field(keys,"hotkeys","Register system-wide shortcuts");
  field(keys,"mods","Modifiers","Ctrl+Alt",["Ctrl+Alt","Ctrl+Shift","Alt+Shift"].map(s=>[s,s]));
  ["Play / pause","Previous","Next","Volume up","Volume down","Mini player","Show window","Toggle desktop widget"].forEach((name,i)=>{
    const row=el("label",name),input=el("select");row.className="row";
    input.add(new Option("Off",0));for(let n=65;n<=90;n++)input.add(new Option(String.fromCharCode(n),n));
    bindings.push(()=>{input.value=prefs.keys[i]??0;});
    input.onchange=()=>{prefs.keys[i]=+input.value;save();};
    row.append(input);keys.append(row);
  });

  const usage=section("resources & privacy"),stats=el("p"),disk=el("p"),ecoNote=el("p"),reclaimNote=el("p");
  ecoNote.setAttribute("role","status");
  reclaimNote.setAttribute("role","status");
  field(usage,"gamingMode","Gaming mode (pause effects while gaming)");
  field(usage,"batterySaver","Battery saver (pause effects when unplugged)");
  usage.append(ecoNote);
  addEventListener("m24-eco",e=>ecoNote.textContent=e.detail);
  field(usage,"memoryBudget","Memory budget in MiB (0 = off, min 150)",0,null,0,2048);
  usage.append(reclaimNote);
  addEventListener("m24-reclaim",e=>reclaimNote.textContent=e.detail);
  const live=field(usage,"monitor","Live CPU and private RAM");
  usage.append(stats,disk);
  function updateMonitor(){
    clearInterval(monitor);stats.hidden=!live.checked;
    if(live.checked && usage.open && !document.hidden){
      send("metrics");monitor=setInterval(()=>send("metrics"),2000);
    }
  }
  usage.ontoggle=updateMonitor;
  document.addEventListener("visibilitychange",updateMonitor);
  addEventListener("m24-metrics",e=>stats.textContent=e.detail);
  addEventListener("m24-storage",e=>disk.textContent=e.detail);
  button(usage,"Measure profile storage",()=>{disk.textContent="Measuring…";send("scan");});
  field(usage,"cache","HTTP cache target (MiB)",0,null,0,2048);
  usage.append(el("p","0 uses WebView2 defaults. Restart after changing. This is a cache target, not a limit on all browser data."));
  field(usage,"autoClean","Clear HTTP cache at startup");
  for(const kind of ["cache","cookies","history"])button(usage,"Clear "+kind,()=>{
    if(confirm("Clear this profile’s "+kind+"? "+(kind==="cookies"?"This signs you out.":kind==="history"?"This does not delete Google account activity.":"Your cookies will remain.")))send("clear",kind);
  });

  const accounts=section("accounts & portable mode");
  const name=el("input"),list=el("select");
  Object.assign(name,{type:"text",placeholder:"New profile name",maxLength:32});
  accounts.append(el("p","New profiles start signed out. Choose a saved account or enter a name to create one. Switching restarts the app."),list,name);
  const change=button(accounts,"Open profile",()=>{const v=name.value.trim()||list.value;if(v&&confirm("Restart using profile "+v+"?"))send("profile",v);});
  const portable=button(accounts,"",()=>{if(confirm("Restart and switch storage? Portable mode uses a separate YTMusic-data folder beside this EXE. Sign in again on first use. Only use a private, writable location."))send("portable");});
  const privacy=button(accounts,"",()=>{if(confirm("Restart to switch sessions? Temporary session data is removed on normal exit. Websites can still record your activity."))send("private");});

  addEventListener("m24-message",e=>note.textContent=e.detail);
  addEventListener("m24-desktop",e=>{
    const d=e.detail;
    pane.disabled=false;
    const savedKeys=Array.isArray(d.config?.keys)?[...d.config.keys]:[];
    const defKeys=[80,74,75,85,68,77,83,0];
    while(savedKeys.length<defKeys.length)savedKeys.push(defKeys[savedKeys.length]);
    prefs={bands:Array(10).fill(0),...d.config,keys:savedKeys};
    note.textContent=(d.private?"PRIVATE · ":d.portable?"PORTABLE · ":"")+"v"+d.version+"  "+d.status;
    list.length=0;list.add(new Option("Saved profiles",""));
    for(const n of d.accounts)list.add(new Option(n,n));
    portable.textContent=d.portable?"Return to local storage":"Enable portable mode";
    privacy.textContent=d.private?"End private session":"Start private session";
    for(const n of [startup,social,portable,list,name,change,document.getElementById("profile")])n.hidden=d.private;
    start.textContent=d.timer?"Restart timer":"Start timer";stop.disabled=!d.timer;
    for(const refresh of bindings)refresh();
    devices(d.devices);updateMonitor();
  });

  const nav=el("nav"), themePanel=document.getElementById("settings");
  const appPanel=document.getElementById("app"), storage=document.getElementById("profile");
  const groups = [
    ["Player",appPanel,appearance,timer],
    ["Sound",audio,viz,lyrics],
    ["Desktop",startup,integration,widgetSec,social,keys],
    ["Profiles",accounts,storage,usage],
    ["Theme",themePanel,document.getElementById("status")]
  ];
  nav.id="sections";
  nav.setAttribute("aria-label","Settings categories");

  // Global settings search across all five tabs.
  const searchWrap=el("div");
  searchWrap.className="search-wrap";
  const searchBar=el("div");
  searchBar.className="search-bar";
  const searchInput=el("input");
  Object.assign(searchInput,{type:"search",id:"settings-search",placeholder:"Search all settings… (Ctrl+F)"});
  searchInput.setAttribute("aria-label","Search all settings");
  const searchClear=el("button","Clear");
  searchClear.type="button";
  searchClear.hidden=true;
  const searchCount=el("p");
  searchCount.className="search-count";
  searchCount.setAttribute("role","status");
  searchCount.hidden=true;
  searchBar.append(searchInput,searchClear);
  searchWrap.append(nav,searchBar,searchCount);
  document.querySelector("header").after(searchWrap);

  let activeTab=0, savedOpen=null;
  const tabs=groups.map(([name],index)=>button(nav,name,()=>{
    if(searchInput.value){searchInput.value="";applySearch();}
    select(index);
  }));
  function select(index){
    activeTab=index;
    for(const [i,[, ...nodes]] of groups.entries()){
      tabs[i].setAttribute("aria-pressed",String(index===i));
      for(const node of nodes)node.classList.toggle("inactive",index!==i);
    }
    pane.classList.toggle("inactive",index===4);
    if(index!==3)usage.open=false;
    scrollTo(0,0);
  }

  function applySearch(){
    const q=searchInput.value.trim().toLowerCase();
    const tokens=q?q.split(/\s+/):[];
    searchClear.hidden=!q;
    searchCount.hidden=!q;
    const allDetails=Array.from(document.querySelectorAll("details"));
    if(!tokens.length){
      for(const n of document.querySelectorAll(".search-hidden"))n.classList.remove("search-hidden");
      if(savedOpen){
        for(const [d,wasOpen] of savedOpen)d.open=wasOpen;
        savedOpen=null;
      }
      select(activeTab);
      return;
    }
    if(!savedOpen)savedOpen=new Map(allDetails.map(d=>[d,d.open]));
    // Unhide all category containers so every tab is searched together.
    pane.classList.remove("inactive");
    for(const [i,[, ...nodes]] of groups.entries()){
      tabs[i].setAttribute("aria-pressed","false");
      for(const node of nodes)node.classList.remove("inactive");
    }
    let matches=0;
    const hasAll=text=>tokens.every(t=>text.toLowerCase().includes(t));
    // Filter <details> sections across Desktop and Theme panels.
    for(const d of allDetails){
      const sum=d.querySelector(":scope > summary")?.textContent||"";
      const sumMatch=hasAll(sum);
      const children=Array.from(d.children).filter(c=>c.tagName!=="SUMMARY");
      let sectionMatches=0;
      for(let i=0;i<children.length;i++){
        const child=children[i];
        if(child.tagName==="SMALL"||child.tagName==="P"){
          child.classList.toggle("search-hidden",!sumMatch&&!hasAll(child.textContent||""));
          continue;
        }
        const next=children[i+1];
        const nextNote=next&&(next.tagName==="SMALL"||next.tagName==="P")?next.textContent||"":"";
        const hit=sumMatch||hasAll((child.textContent||"")+" "+(child.querySelector?.("input")?.placeholder||"")+" "+nextNote);
        child.classList.toggle("search-hidden",!hit);
        if(hit){
          sectionMatches++;
          if(next&&(next.tagName==="SMALL"||next.tagName==="P")){next.classList.remove("search-hidden");i++;}
        }
      }
      const showSection=sumMatch||sectionMatches>0;
      d.classList.toggle("search-hidden",!showSection);
      d.open=showSection;
      matches+=sectionMatches||(sumMatch?1:0);
    }
    // Filter top-level fieldsets (#app, #profile).
    for(const box of [appPanel,storage]){
      const kids=Array.from(box.children).filter(c=>c.tagName!=="LEGEND");
      const legMatch=hasAll(box.querySelector(":scope > legend")?.textContent||"");
      let boxHits=0;
      for(let i=0;i<kids.length;i++){
        const child=kids[i];
        if(child.tagName==="SMALL"||child.tagName==="OUTPUT"){
          child.classList.toggle("search-hidden",!legMatch&&!hasAll(child.textContent||""));
          continue;
        }
        const next=kids[i+1];
        const nextNote=next&&next.tagName==="SMALL"?next.textContent||"":"";
        const hit=legMatch||hasAll((child.textContent||"")+" "+nextNote);
        child.classList.toggle("search-hidden",!hit);
        if(hit){
          boxHits++;
          if(next&&next.tagName==="SMALL"){next.classList.remove("search-hidden");i++;}
        }
      }
      box.classList.toggle("search-hidden",!(legMatch||boxHits>0));
      matches+=boxHits;
    }
    searchCount.textContent=matches?`${matches} matching ${matches===1?"setting":"settings"}`:"No matching settings.";
  }

  searchInput.addEventListener("input",applySearch);
  searchClear.addEventListener("click",()=>{searchInput.value="";applySearch();searchInput.focus();});
  addEventListener("keydown",e=>{
    if(e.ctrlKey&&!e.altKey&&e.key.toLowerCase()==="f"){e.preventDefault();searchInput.focus();searchInput.select();}
    else if(e.key==="Escape"&&document.activeElement===searchInput&&searchInput.value){e.preventDefault();searchInput.value="";applySearch();}
  });

  searchWrap.after(note);
  note.className="desktop-note";
  css.textContent+=`
    .inactive,[hidden]{display:none!important}
    #sections {display:flex;flex-wrap:wrap;gap:4px;padding-bottom:6px;background:#0c0c0c}
    #sections button {flex:1 0 auto;padding:8px 6px;color:#ccc;border-color:#393939;}
    #sections button[aria-pressed=true]{background:var(--p24-accent-bg);color:var(--p24-accent);border-color:currentColor;}
    .desktop-note{margin:6px 0 15px;overflow-wrap:anywhere;line-height:1.55;color:var(--p24-accent)}
    #desktop>details:first-of-type{border-top:none}
    #desktop{border:0;padding:0}
    #desktop legend{display:none}
    #settings .actions{margin-bottom:10px}
    #settings button{cursor:pointer}
  `;
  select(0);
  audio.open=true;
  accounts.open=true;
  startup.open=true;
  window.ipc.postMessage("hello");

});
