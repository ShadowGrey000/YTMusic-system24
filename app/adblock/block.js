// Runs in the page itself, before YouTube Music's own scripts.
(() => {
  "use strict";
  const AD_KEYS = ["adPlacements", "adSlots", "playerAds", "adBreakHeartbeatParams"];

  // The player learns about ads from these lists, so removing them means no ad starts.
  function clean(value) {
    if (!value || typeof value !== "object") return value;
    for (const item of Array.isArray(value) ? value : [value]) {
      for (const target of [item, item?.playerResponse]) {
        if (!target || typeof target !== "object") continue;
        for (const key of AD_KEYS) if (key in target) delete target[key];
      }
    }
    return value;
  }

  JSON.parse = new Proxy(JSON.parse, {
    apply: (parse, self, args) => clean(Reflect.apply(parse, self, args))
  });
  Response.prototype.json = new Proxy(Response.prototype.json, {
    apply: (json, self, args) => Reflect.apply(json, self, args).then(clean)
  });
  let initial;
  Object.defineProperty(window, "ytInitialPlayerResponse", {
    configurable: true,
    get: () => initial,
    set: value => { initial = clean(value); }
  });

  // Backup for an ad that starts anyway: jump to its end.
  function skip(event) {
    const video = event.target;
    if (!(video instanceof HTMLVideoElement) || !video.closest(".ad-showing")) return;
    if (Number.isFinite(video.duration) && video.currentTime < video.duration - 0.1) video.currentTime = video.duration;
    document.querySelector(".ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button")?.click();
  }
  for (const name of ["loadedmetadata", "playing", "timeupdate"]) document.addEventListener(name, skip, true);
})();
