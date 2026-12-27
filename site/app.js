(function () {
  "use strict";

  var REPO = "Dionyz0z/TagAll";
  var FALLBACK_URL = "https://github.com/" + REPO + "/releases/latest";
  var API_URL = "https://api.github.com/repos/" + REPO + "/releases/latest";
  var CACHE_KEY = "tagall.latestRelease.v1";
  var CACHE_TTL_MS = 10 * 60 * 1000;

  function formatSize(bytes) {
    if (typeof bytes !== "number" || !isFinite(bytes) || bytes <= 0) return "";
    return (bytes / (1024 * 1024)).toFixed(1) + " MB";
  }

  function applyReleaseData(data) {
    if (!data || typeof data !== "object") return;

    var tag = typeof data.tag_name === "string" ? data.tag_name : "";
    var htmlUrl = typeof data.html_url === "string" && data.html_url ? data.html_url : FALLBACK_URL;
    var assets = Array.isArray(data.assets) ? data.assets : [];

    var setupAsset = null;
    var portableAsset = null;

    for (var i = 0; i < assets.length; i++) {
      var asset = assets[i];
      if (!asset || typeof asset.name !== "string" || typeof asset.browser_download_url !== "string") {
        continue;
      }
      var lower = asset.name.toLowerCase();
      if (!setupAsset && lower.endsWith("-setup.exe")) {
        setupAsset = asset;
      } else if (!portableAsset && lower.endsWith("portable.zip")) {
        portableAsset = asset;
      }
    }

    // Secondary fallback if an NSIS installer uses .exe without -setup suffix
    if (!setupAsset) {
      for (var j = 0; j < assets.length; j++) {
        var candidate = assets[j];
        if (candidate && typeof candidate.name === "string" && candidate.name.toLowerCase().endsWith(".exe")) {
          setupAsset = candidate;
          break;
        }
      }
    }

    if (tag) {
      var tagNodes = document.querySelectorAll("[data-release-tag]");
      for (var t = 0; t < tagNodes.length; t++) {
        tagNodes[t].textContent = tag;
      }
    }

    var setupLinks = document.querySelectorAll('[data-dl="setup"]');
    for (var s = 0; s < setupLinks.length; s++) {
      setupLinks[s].setAttribute("href", setupAsset ? setupAsset.browser_download_url : htmlUrl);
    }

    var portableLinks = document.querySelectorAll('[data-dl="portable"]');
    for (var p = 0; p < portableLinks.length; p++) {
      portableLinks[p].setAttribute("href", portableAsset ? portableAsset.browser_download_url : htmlUrl);
    }

    var setupMeta = document.querySelector("[data-setup-meta]");
    if (setupMeta && setupAsset) {
      var sSize = formatSize(setupAsset.size);
      setupMeta.textContent = (tag ? tag + " · " : "") + (sSize ? sSize + " · " : "") + "Windows x64";
    }

    var portableMeta = document.querySelector("[data-portable-meta]");
    if (portableMeta && portableAsset) {
      var pSize = formatSize(portableAsset.size);
      portableMeta.textContent = (tag ? tag + " · " : "") + (pSize ? pSize + " · " : "") + "Windows x64";
    }
  }

  function loadLatestRelease() {
    try {
      var cachedRaw = sessionStorage.getItem(CACHE_KEY);
      if (cachedRaw) {
        var cached = JSON.parse(cachedRaw);
        if (cached && Date.now() - cached.ts < CACHE_TTL_MS && cached.payload) {
          applyReleaseData(cached.payload);
          return;
        }
      }
    } catch (_) {
      // sessionStorage unavailable or blocked; continue to network fetch
    }

    if (typeof fetch !== "function") return;

    fetch(API_URL, {
      headers: { Accept: "application/vnd.github+json" }
    })
      .then(function (res) {
        if (!res.ok) throw new Error("GitHub API status " + res.status);
        return res.json();
      })
      .then(function (payload) {
        applyReleaseData(payload);
        try {
          sessionStorage.setItem(CACHE_KEY, JSON.stringify({ ts: Date.now(), payload: payload }));
        } catch (_) {}
      })
      .catch(function () {
        // Fallback hrefs to /releases/latest remain active in HTML
      });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", loadLatestRelease);
  } else {
    loadLatestRelease();
  }
})();
