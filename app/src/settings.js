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
    body { width: 100%; max-height: none; }
    .sub:has(:disabled) { display: flex; }
    #app { margin-bottom: 18px; }
    #app small { display: block; color: #999; margin: -6px 40px 8px 0; line-height: 1.4; }
    #app .restart { display: block; width: 100%; margin: 8px 0; }
    #app .restart[hidden], #profile [hidden] { display: none; }
    #profile { min-width: 0; margin-bottom: 18px; }
    #profile output { display: block; overflow-wrap: anywhere; user-select: text; margin: 4px 0 10px; }
    #profile small { display: block; color: #aaa; margin-top: 9px; line-height: 1.4; }
    #profile button { margin-right: 6px; }`);
  document.head.append(style);
  for (const section of document.querySelectorAll("details")) section.open = true;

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
    Object.assign(make("small", "These three need the HUD style, with performance mode off."), { style: "display:block;color:#999;padding-left:14px" }));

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
  send("hello");
});
