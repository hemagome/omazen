/* SPDX-License-Identifier: GPL-3.0-only */
/* See NOTICE for the required Omazen project attribution terms. */

// ==UserScript==
// @name           Omazen privileged palette bridge
// @description    Applies a validated local Omazen palette to Zen chrome and internal pages.
// @version        1.6.5
// @author         Omazen contributors
// @include        main
// @WindowActor    Omazen
// @WindowActorMatches ["about:addons","about:config","about:debugging","about:devtools-toolbox","about:devtools-toolbox?*","about:downloads","about:home","about:logins","about:newtab","about:preferences","about:privatebrowsing","about:profiles","about:protections","about:support","about:translations","about:welcome","chrome://browser/content/aboutlogins/aboutLogins.html","chrome://browser/content/spotlight.html","chrome://devtools/content/*","chrome://global/content/commonDialog.xhtml","chrome://global/content/print.html","chrome://global/content/translations/about-translations.html"]
// ==/UserScript==

(() => {
  "use strict";

  const POLL_MS = 250;
  const WATCHER_SAFETY_POLL_MS = 5000;
  const CSS_DIAGNOSTIC_DELAYS = Object.freeze([100, 250, 500, 1000]);
  const MAX_PALETTE_BYTES = 2048;
  const MAX_LOG_BYTES = 131072;
  const LOG_LEAF = "bridge.log";
  const LOG_ARCHIVE_LEAF = "bridge.log.1";
  const STYLE_ID = "omazen-chrome-style";
  const CONTENT_STYLE_ID = "omazen-content-style";
  const VERSION = "1.6.5";
  const STYLE_URI = "chrome://userscripts/content/Omazen/omazen-chrome-v1.6.5.css";
  const CONTENT_STYLE_URI = "chrome://userscripts/content/Omazen/omazen-content-v1.6.5.css";
  const {
    COLOR_KEYS,
    actorPayload,
    deriveAccentForeground,
    setRootPalette,
    validatePalette,
  } = ChromeUtils.importESModule(
    "chrome://userscripts/content/Omazen/OmazenPalette.sys.mjs",
  );
  const { subscribePaletteWatcher } = ChromeUtils.importESModule(
    "chrome://userscripts/content/Omazen/OmazenWatcher.sys.mjs",
  );
  const SPOTLIGHT_URI = "chrome://browser/content/spotlight.html";
  const COMMON_DIALOG_URI = "chrome://global/content/commonDialog.xhtml";
  const ABOUT_DIALOG_URI = "chrome://browser/content/aboutDialog.xhtml";
  const PLACES_ORGANIZER_URI = "chrome://browser/content/places/places.xhtml";
  const DEVTOOLS_TOOLBOX_URI = "chrome://devtools/content/framework/toolbox-window.xhtml";
  const ACTOR_CHROME_PREFIXES = Object.freeze([
    "chrome://browser/content/aboutlogins/aboutLogins.html",
    "chrome://browser/content/spotlight.html",
    "chrome://devtools/content/",
    "chrome://global/content/commonDialog.xhtml",
    "chrome://global/content/print.html",
    "chrome://global/content/translations/about-translations.html",
  ]);
  const ZEN_WINDOWS = "chrome://browser/content/zen-components/windows/";
  const SETTINGS_URI = ZEN_WINDOWS + "zen-settings-window.xhtml";
  const SHARE_DIALOGS = new Set([
    ZEN_WINDOWS + "zen-share-confirm.xhtml",
    ZEN_WINDOWS + "zen-boost-share.xhtml",
    ZEN_WINDOWS + "zen-boost-receive.xhtml",
  ]);
  const SETTINGS_DIALOGS = new Set([
    "chrome://browser/content/preferences/dialogs/containers.xhtml",
    "chrome://browser/content/preferences/dialogs/languages.xhtml",
    "chrome://browser/content/preferences/dialogs/translations.xhtml",
    "chrome://browser/content/search/addEngine.xhtml",
    "chrome://mozapps/content/update/history.xhtml",
  ]);
  const AUXILIARY_WINDOW_TYPES = Object.freeze({
    "Browser:About": [ABOUT_DIALOG_URI, ZEN_WINDOWS + "zen-about.xhtml"],
    "Zen:Settings": [SETTINGS_URI],
    "Zen:BoostEditor": [ZEN_WINDOWS + "zen-boost-editor.xhtml"],
    "Places:Organizer": [PLACES_ORGANIZER_URI],
    "devtools:toolbox": [DEVTOOLS_TOOLBOX_URI],
  });
  let paletteSignature = "";
  let disabledState = null;
  let currentPalette = null;
  let contentPaletteSheet = null;
  let broadcastTimer = 0;
  let internalPageObserver = null;
  let pollTimer = 0;
  let watcherSyncTimer = 0;
  let watcherUnsubscribe = null;
  let watcherReady = false;
  const diagnosticTimers = new Set();

  function stableProfileId() {
    try {
      const path = Services.dirsvc.get("ProfD", Ci.nsIFile).path;
      let hash = 2166136261;
      for (let index = 0; index < path.length; index += 1) {
        hash ^= path.charCodeAt(index);
        hash = Math.imul(hash, 16777619);
      }
      return `p${(hash >>> 0).toString(16).padStart(8, "0")}`;
    } catch (_error) {
      return "unknown";
    }
  }

  const PROFILE_ID = stableProfileId();

  function stateDirectory() {
    const configured = Services.env.get("XDG_STATE_HOME");
    const base = configured || Services.dirsvc.get("Home", Ci.nsIFile).path + "/.local/state";
    const directory = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile);
    directory.initWithPath(base + "/omazen");
    return directory;
  }

  function stateFile(leafName) {
    const file = stateDirectory().clone();
    file.append(leafName);
    return file;
  }

  function appendLog(level, message) {
    const line = `${new Date().toISOString()} [${level}] ${message}\n`;
    try {
      let file = stateFile(LOG_LEAF);
      if (file.exists() && file.fileSize + line.length > MAX_LOG_BYTES) {
        const archive = stateFile(LOG_ARCHIVE_LEAF);
        if (archive.exists()) archive.remove(false);
        file.moveTo(null, LOG_ARCHIVE_LEAF);
        file = stateFile(LOG_LEAF);
      }
      const stream = Cc["@mozilla.org/network/file-output-stream;1"].createInstance(
        Ci.nsIFileOutputStream,
      );
      stream.init(file, 0x02 | 0x08 | 0x10, 0o600, 0);
      stream.write(line, line.length);
      stream.close();
    } catch (error) {
      console.error("Omazen log write failed", error);
    }
  }

  function readText(file) {
    if (file.fileSize < 2 || file.fileSize > MAX_PALETTE_BYTES) {
      throw new Error("palette size outside accepted range");
    }
    const input = Cc["@mozilla.org/network/file-input-stream;1"].createInstance(
      Ci.nsIFileInputStream,
    );
    const converter = Cc["@mozilla.org/intl/converter-input-stream;1"].createInstance(
      Ci.nsIConverterInputStream,
    );
    input.init(file, -1, 0, 0);
    converter.init(
      input,
      "UTF-8",
      4096,
      Ci.nsIConverterInputStream.DEFAULT_REPLACEMENT_CHARACTER,
    );
    try {
      let text = "";
      const chunk = {};
      while (converter.readString(4096, chunk)) text += chunk.value;
      return text;
    } finally {
      converter.close();
    }
  }

  function ensureStyleLink(targetDocument, root, id, uri) {
    let link = targetDocument.getElementById(id);
    if (link) return link;
    link = targetDocument.createElementNS("http://www.w3.org/1999/xhtml", "link");
    link.id = id;
    link.rel = "stylesheet";
    link.href = uri;
    root.appendChild(link);
    return link;
  }

  function ensureChromeStyle() {
    return ensureStyleLink(document, document.documentElement, STYLE_ID, STYLE_URI);
  }

  function contentPaletteCss(palette) {
    const accentForeground = deriveAccentForeground(palette);
    const hover = `color-mix(in srgb, ${palette.background_light} 82%, ${palette.accent})`;
    const accentHover = `color-mix(in srgb, ${palette.accent} 82%, ${palette.foreground})`;
    return `
@-moz-document url("about:logins"), url-prefix("chrome://browser/content/aboutlogins/"),
  url("about:translations"), url-prefix("chrome://global/content/translations/"),
  url("about:debugging"), url-prefix("chrome://devtools/content/"),
  url("chrome://global/content/print.html") {
  :root {
    color-scheme: ${palette.mode} !important;
    --omazen-accent: ${palette.accent} !important;
    --omazen-background: ${palette.background} !important;
    --omazen-background-dark: ${palette.background_dark} !important;
    --omazen-background-light: ${palette.background_light} !important;
    --omazen-foreground: ${palette.foreground} !important;
    --omazen-foreground-muted: ${palette.foreground_muted} !important;
    --omazen-accent-foreground: ${accentForeground} !important;
    --omazen-action-text: var(--omazen-foreground) !important;
    --omazen-secondary-text: color-mix(in srgb, var(--omazen-foreground-muted) 40%, var(--omazen-foreground)) !important;
    --omazen-disabled-text: var(--omazen-foreground-muted) !important;
    --omazen-selection: ${palette.selection} !important;
    --omazen-border: ${palette.border} !important;
    --background-color-canvas: ${palette.background} !important;
    --background-color-box: ${palette.background_dark} !important;
    --background-color-box-info: ${palette.background_light} !important;
    --background-color-overlay: ${palette.background_dark} !important;
    --button-background-color: ${palette.background_light} !important;
    --button-background-color-hover: ${hover} !important;
    --button-background-color-active: ${palette.selection} !important;
    --button-background-color-primary: ${palette.accent} !important;
    --button-background-color-ghost-hover: ${palette.background_light} !important;
    --button-text-color: ${palette.foreground} !important;
    --button-text-color-hover: ${palette.foreground} !important;
    --button-text-color-primary: ${accentForeground} !important;
    --button-text-color-primary-active: ${accentForeground} !important;
    --button-text-color-primary-hover: ${accentForeground} !important;
    --in-content-primary-button-text-color: ${accentForeground} !important;
    --button-text-color-ghost: var(--omazen-action-text) !important;
    --button-text-color-ghost-hover: var(--omazen-action-text) !important;
    --button-text-color-ghost-active: var(--omazen-action-text) !important;
    --button-text-color-ghost-selected: var(--omazen-action-text) !important;
    --button-text-color-ghost-disabled: var(--omazen-disabled-text) !important;
    --button-text-color-menu: var(--omazen-action-text) !important;
    --button-text-color-menu-hover: var(--omazen-action-text) !important;
    --button-text-color-menu-active: var(--omazen-action-text) !important;
    --button-text-color-menu-selected: var(--omazen-action-text) !important;
    --button-text-color-menu-disabled: var(--omazen-disabled-text) !important;
    --box-button-text-color: var(--omazen-action-text) !important;
    --box-button-text-color-hover: var(--omazen-action-text) !important;
    --box-button-text-color-active: var(--omazen-action-text) !important;
    --box-button-text-color-disabled: var(--omazen-disabled-text) !important;
    --border-color: ${palette.border} !important;
    --border-color-selected: ${palette.accent} !important;
    --card-background-color: ${palette.background_dark} !important;
    --card-border-color: ${palette.border} !important;
    --color-accent-primary: ${palette.accent} !important;
    --color-accent-primary-hover: ${accentHover} !important;
    --link-color: ${palette.accent} !important;
    --link-color-hover: ${accentHover} !important;
    --link-color-active: ${palette.accent} !important;
    --link-color-visited: ${palette.accent} !important;
    --icon-color: ${palette.foreground_muted} !important;
    --input-text-background-color: ${palette.background_dark} !important;
    --input-text-border-color: ${palette.border} !important;
    --input-text-color: ${palette.foreground} !important;
    --text-color: ${palette.foreground} !important;
    --text-color-deemphasized: ${palette.foreground_muted} !important;
    --box-background: ${palette.background_dark} !important;
    --category-background-hover: ${palette.background_light} !important;
    --category-text: ${palette.foreground} !important;
    --category-text-selected: ${palette.accent} !important;
    --sidebar-text-color: ${palette.foreground} !important;
    --sidebar-selected-color: ${palette.accent} !important;
    --sidebar-background-hover: ${palette.background_light} !important;
    --card-separator-color: ${palette.border} !important;
    --theme-body-background: ${palette.background} !important;
    --theme-body-emphasized-background: ${palette.background_light} !important;
    --theme-sidebar-background: ${palette.background_dark} !important;
    --theme-toolbar-background: ${palette.background_dark} !important;
    --theme-toolbar-alternate-background: ${palette.background_light} !important;
    --theme-toolbar-color: ${palette.foreground} !important;
    --theme-toolbar-selected-color: ${palette.accent} !important;
    --theme-toolbar-hover: ${palette.background_light} !important;
    --theme-toolbar-separator: ${palette.border} !important;
    --theme-selection-background: ${palette.selection} !important;
    --theme-selection-color: ${palette.foreground} !important;
    --theme-splitter-color: ${palette.border} !important;
    --theme-icon-color: ${palette.foreground_muted} !important;
    --theme-icon-checked-color: ${palette.accent} !important;
    --theme-body-color: ${palette.foreground} !important;
    --theme-link-color: ${palette.accent} !important;
    --theme-text-color-alt: ${palette.foreground_muted} !important;
    --theme-text-color-strong: ${palette.foreground} !important;
    --theme-focus-outline-color: ${palette.accent} !important;
    --omazen-scrollbar-thumb: ${palette.foreground_muted};
    --omazen-scrollbar-track: ${palette.background_dark};
    scrollbar-color: var(--omazen-scrollbar-thumb) var(--omazen-scrollbar-track) !important;
    background: ${palette.background} !important;
    color: ${palette.foreground} !important;
  }
  :is(a, .text-link), ::part(support-link) {
    color: ${palette.accent} !important;
  }
  :is(a, .text-link):hover, ::part(support-link):hover {
    color: ${accentHover} !important;
  }
  :is(a, .text-link):hover:active, ::part(support-link):hover:active {
    color: ${palette.accent} !important;
  }
  html, body, header, body > section {
    background-color: ${palette.background} !important;
    color: ${palette.foreground} !important;
  }
  login-list, .app__sidebar, .sidebar, .card, .debug-target-item {
    background-color: ${palette.background_dark} !important;
    color: ${palette.foreground} !important;
    border-color: ${palette.border} !important;
  }
  #print, .header-container, .body-container, .footer-container {
    background-color: ${palette.background} !important;
    color: ${palette.foreground} !important;
  }
  #print :is(select, input[type="number"], input[type="text"]),
  .toggle-group-label {
    background-color: ${palette.background_dark} !important;
    color: ${palette.foreground} !important;
    border-color: ${palette.border} !important;
  }
  .toggle-group-input:checked + .toggle-group-label {
    background-color: ${palette.accent} !important;
    color: ${accentForeground} !important;
    border-color: ${palette.accent} !important;
  }
  #print :is(input[type="radio"], input[type="checkbox"]) {
    accent-color: ${palette.accent} !important;
  }
  #print :is(hr, .twisty, #button-container) {
    border-color: ${palette.border} !important;
  }
  #open-dialog-link {
    color: ${palette.accent} !important;
  }
}
@-moz-document url-prefix("http://"), url-prefix("https://"), url-prefix("file://") {
  :root,
  * {
    scrollbar-color: ${palette.foreground_muted} ${palette.background_dark} !important;
  }
}`;
  }

  function syncContentPaletteSheet(palette, enabled) {
    const styleSheetService = Cc["@mozilla.org/content/style-sheet-service;1"].getService(
      Ci.nsIStyleSheetService,
    );
    if (contentPaletteSheet && styleSheetService.sheetRegistered(contentPaletteSheet, styleSheetService.USER_SHEET)) {
      styleSheetService.unregisterSheet(contentPaletteSheet, styleSheetService.USER_SHEET);
    }
    contentPaletteSheet = null;
    if (!enabled || !palette) return;
    contentPaletteSheet = Services.io.newURI(
      `data:text/css;charset=UTF-8,${encodeURIComponent(contentPaletteCss(palette))}`,
    );
    styleSheetService.loadAndRegisterSheet(contentPaletteSheet, styleSheetService.USER_SHEET);
  }

  function applyToAuxiliaryWindow(auxiliaryWindow, palette, enabled) {
    const auxiliaryDocument = auxiliaryWindow?.document;
    const root = auxiliaryDocument?.documentElement;
    const type = root?.getAttribute("windowtype");
    const urls = AUXILIARY_WINDOW_TYPES[type];
    if (!Array.isArray(urls) || !urls.includes(auxiliaryWindow.location.href)) return;

    ensureStyleLink(auxiliaryDocument, root, STYLE_ID, STYLE_URI);
    setRootPalette(root, palette, enabled);
    if (type === "Zen:Settings") {
      for (const frame of auxiliaryDocument.querySelectorAll("#zen-settings-dialog-stack .dialogFrame")) {
        applyZenDialog(frame.contentDocument, palette, enabled);
      }
    }
  }

  function applyZenDialog(doc, palette, enabled) {
    const uri = doc?.location?.href;
    if (!SHARE_DIALOGS.has(uri) && !SETTINGS_DIALOGS.has(uri)) return;
    const owner = doc.defaultView?.frameElement?.ownerDocument;
    if (SHARE_DIALOGS.has(uri) ? owner !== document : owner?.location?.href !== SETTINGS_URI) return;
    if (!doc.documentElement) return;
    ensureStyleLink(doc, doc.documentElement, STYLE_ID, STYLE_URI);
    setRootPalette(doc.documentElement, palette, enabled);
  }

  function writePalettePrefs(palette, enabled) {
    Services.prefs.setBoolPref("omazen.enabled", enabled);
    if (!palette) return;
    Services.prefs.setStringPref("omazen.palette.mode", palette.mode);
    for (const key of COLOR_KEYS) {
      Services.prefs.setStringPref(`omazen.palette.${key}`, palette[key]);
    }
  }

  function scheduleDiagnostic(callback, delay) {
    const timer = window.setTimeout(() => {
      diagnosticTimers.delete(timer);
      callback();
    }, delay);
    diagnosticTimers.add(timer);
  }

  function appendChromeStyleProbe() {
    const styleProbe = (selector) => {
      const element = document.querySelector(selector);
      if (!element) return `${selector}=missing`;
      const style = getComputedStyle(element);
      const background = style.backgroundColor.replaceAll(" ", "");
      const toolbar = style.getPropertyValue("--zen-toolbar-element-bg").trim().replaceAll(" ", "");
      const base = style.getPropertyValue("--zen-urlbar-background-base").trim().replaceAll(" ", "");
      return `${selector}=${background}|toolbar:${toolbar}|base:${base}`;
    };
    appendLog(
      "INFO",
      `CHROME_STYLE_PROBE ${styleProbe(".urlbar-background")} ${styleProbe(".urlbar-input-container")} ${styleProbe("#urlbar")} profile=${PROFILE_ID}`,
    );
  }

  function scheduleChromeDiagnostic(palette, attempt = 0) {
    const delay = CSS_DIAGNOSTIC_DELAYS[Math.min(attempt, CSS_DIAGNOSTIC_DELAYS.length - 1)];
    scheduleDiagnostic(() => {
      // Zen 1.26b may pin the root's accent inline in unsynced windows such as
      // Little Zen; Omazen re-declares it on the root's children, so probe the
      // body. Without the stylesheet it still inherits Zen's root value.
      const primary = getComputedStyle(document.body ?? document.documentElement)
        .getPropertyValue("--zen-primary-color")
        .trim();
      if (primary === palette.accent) {
        appendLog("INFO", `CHROME_CSS_APPLIED primary=${primary} profile=${PROFILE_ID}`);
        appendChromeStyleProbe();
        return;
      }
      if (attempt + 1 < CSS_DIAGNOSTIC_DELAYS.length) {
        scheduleChromeDiagnostic(palette, attempt + 1);
        return;
      }
      appendLog(
        "ERROR",
        `chrome stylesheet did not expose the expected primary color expected=${palette.accent} observed=${primary || "missing"} profile=${PROFILE_ID}`,
      );
      appendChromeStyleProbe();
    }, delay);
  }

  function isActorInternalUri(uri) {
    return uri?.startsWith("about:") || ACTOR_CHROME_PREFIXES.some((prefix) => uri?.startsWith(prefix));
  }

  function applyToInternalDialogFrame(frame, palette, enabled) {
    const contentDocument = frame?.contentDocument;
    const root = contentDocument?.documentElement;
    const uri = contentDocument?.location?.href;
    if (SHARE_DIALOGS.has(uri)) {
      applyZenDialog(contentDocument, palette, enabled);
      return;
    }
    if (!root || !uri || (!uri.startsWith(SPOTLIGHT_URI) && !uri.startsWith(COMMON_DIALOG_URI))) {
      return;
    }
    const wasEnabled = root.getAttribute("data-omazen-enabled") === "true";

    ensureStyleLink(contentDocument, root, CONTENT_STYLE_ID, CONTENT_STYLE_URI);

    if (!setRootPalette(root, palette, enabled)) {
      contentDocument
        .getElementById("commonDialog")
        ?.getButton?.("accept")
        ?.part.remove("omazen-primary-button");
      return;
    }

    const commonDialog = contentDocument.getElementById("commonDialog");
    const acceptButton = commonDialog?.getButton?.("accept");
    if (acceptButton) acceptButton.part.add("omazen-primary-button");
    if (!wasEnabled) {
      const kind = uri.startsWith(COMMON_DIALOG_URI) ? "COMMON_DIALOG" : "SPOTLIGHT";
      appendLog("INFO", `${kind}_PALETTE_APPLIED uri=${uri}`);
      scheduleDiagnostic(() => {
        const surface = contentDocument.querySelector(".main-content, #commonDialog");
        const primary = contentDocument.querySelector("button.primary") || acceptButton;
        const surfaceColor = surface ? contentDocument.defaultView.getComputedStyle(surface).backgroundColor : "missing";
        const primaryColor = primary ? contentDocument.defaultView.getComputedStyle(primary).backgroundColor : "missing";
        appendLog("INFO", `${kind}_STYLE_PROBE surface=${surfaceColor} primary=${primaryColor}`);
      }, 250);
    }
  }

  function broadcastToInternalPages(palette, enabled) {
    const payload = actorPayload(palette, enabled);
    const browsers = new Set(document.querySelectorAll("browser"));
    const dialogFrame = window.gDialogBox?.dialog?._frame;
    if (dialogFrame) {
      browsers.add(dialogFrame);
      applyToInternalDialogFrame(dialogFrame, palette, enabled);
    }
    if (window.gBrowser) {
      for (const tab of window.gBrowser.tabs) {
        const browser = tab.linkedBrowser;
        browsers.add(browser);
        const tabDialogBox = window.gBrowser.getTabDialogBox(browser);
        const tabDialogFrame = tabDialogBox?._tabDialogManager?._topDialog?._frame;
        if (tabDialogFrame) {
          browsers.add(tabDialogFrame);
          applyToInternalDialogFrame(tabDialogFrame, palette, enabled);
        }
        const contentDialogFrame = tabDialogBox?._contentDialogManager?._topDialog?._frame;
        if (contentDialogFrame) {
          browsers.add(contentDialogFrame);
          applyToInternalDialogFrame(contentDialogFrame, palette, enabled);
        }
      }
    }
    for (const browser of browsers) {
      try {
        const spec = browser?.currentURI?.spec;
        if (!isActorInternalUri(spec)) continue;
        const global = browser.browsingContext?.currentWindowGlobal;
        global?.getActor("Omazen")?.sendAsyncMessage("Omazen:Apply", payload);
      } catch (_error) {
        // Non-matching internal documents do not have an Omazen actor.
      }
    }
    for (const windowType of Object.keys(AUXILIARY_WINDOW_TYPES)) {
      const auxiliaryWindows = Services.wm.getEnumerator(windowType);
      while (auxiliaryWindows.hasMoreElements()) {
        applyToAuxiliaryWindow(auxiliaryWindows.getNext(), palette, enabled);
      }
    }
  }

  function scheduleInternalPageBroadcast() {
    if (broadcastTimer || !currentPalette) return;
    broadcastTimer = window.setTimeout(() => {
      broadcastTimer = 0;
      broadcastToInternalPages(currentPalette, !disabledState);
    }, 50);
  }

  function mutationAddsBrowser(records) {
    for (const record of records) {
      for (const node of record.addedNodes) {
        if (node?.localName === "browser" || node?.querySelector?.("browser")) return true;
      }
    }
    return false;
  }

  function applyPalette(palette) {
    ensureChromeStyle();
    const root = document.documentElement;
    setRootPalette(root, palette, true);
    currentPalette = palette;
    syncContentPaletteSheet(palette, true);
    writePalettePrefs(palette, true);
    broadcastToInternalPages(palette, true);
    appendLog("INFO", `PALETTE_APPLIED accent=${palette.accent} mode=${palette.mode} profile=${PROFILE_ID}`);
    scheduleChromeDiagnostic(palette);
  }

  function disablePalette() {
    const root = document.documentElement;
    setRootPalette(root, currentPalette, false);
    syncContentPaletteSheet(currentPalette, false);
    writePalettePrefs(currentPalette, false);
    broadcastToInternalPages(currentPalette, false);
  }

  function sync() {
    const disabledFile = stateFile("disabled");
    const nextDisabled = disabledFile.exists();
    let shouldReapplyCurrentPalette = false;
    if (nextDisabled !== disabledState) {
      disabledState = nextDisabled;
      if (disabledState) {
        disablePalette();
        appendLog("INFO", "DISABLED");
      } else if (currentPalette) {
        shouldReapplyCurrentPalette = true;
      }
    }
    if (disabledState) return;

    try {
      const file = stateFile("palette.json");
      if (!file.exists() || !file.isFile()) {
        if (shouldReapplyCurrentPalette) applyPalette(currentPalette);
        return;
      }
      const signature = `${file.lastModifiedTime}:${file.fileSize}`;
      if (signature === paletteSignature) {
        if (shouldReapplyCurrentPalette) applyPalette(currentPalette);
        return;
      }
      paletteSignature = signature;
      const palette = validatePalette(JSON.parse(readText(file)));
      applyPalette(palette);
    } catch (error) {
      appendLog("ERROR", error.message);
    }
  }

  function setPollInterval(delay) {
    if (pollTimer) window.clearInterval(pollTimer);
    pollTimer = window.setInterval(sync, delay);
  }

  function scheduleWatcherSync() {
    if (watcherSyncTimer) return;
    watcherSyncTimer = window.setTimeout(() => {
      watcherSyncTimer = 0;
      sync();
    }, 0);
  }

  function handleWatcherEvent(event) {
    if (event?.type === "ready") {
      watcherReady = true;
      setPollInterval(WATCHER_SAFETY_POLL_MS);
      appendLog(
        "INFO",
        `WATCHER_READY backend=${event.backend} safety_poll_ms=${WATCHER_SAFETY_POLL_MS} profile=${PROFILE_ID}`,
      );
      sync();
      return;
    }
    if (event?.type === "change") {
      appendLog(
        "INFO",
        `WATCHER_EVENT leaf=${event.leaf} events=${event.events} profile=${PROFILE_ID}`,
      );
      scheduleWatcherSync();
      return;
    }
    if (event?.type === "error") {
      if (watcherReady) watcherReady = false;
      setPollInterval(POLL_MS);
      appendLog(
        "WARN",
        `WATCHER_FALLBACK reason=${event.reason || "unknown"} poll_ms=${POLL_MS} profile=${PROFILE_ID}`,
      );
    }
  }

  ensureChromeStyle();
  const auxiliaryWindowObserver = {
    observe(subject, topic) {
      if (topic !== "domwindowopened") return;
      subject.addEventListener(
        "DOMContentLoaded",
        () => applyToAuxiliaryWindow(subject, currentPalette, !disabledState),
        { once: true },
      );
    },
  };
  // A dialog frame can be reused without adding a browser node.
  const dialogObserver = {
    observe(doc) {
      if (currentPalette && !disabledState) applyZenDialog(doc, currentPalette, true);
    },
  };
  Services.obs.addObserver(dialogObserver, "chrome-document-loaded");
  Services.obs.addObserver(auxiliaryWindowObserver, "domwindowopened");
  window.addEventListener(
    "unload",
    () => {
      Services.obs.removeObserver(dialogObserver, "chrome-document-loaded");
      Services.obs.removeObserver(auxiliaryWindowObserver, "domwindowopened");
      internalPageObserver?.disconnect();
      internalPageObserver = null;
      if (broadcastTimer) window.clearTimeout(broadcastTimer);
      broadcastTimer = 0;
      if (watcherSyncTimer) window.clearTimeout(watcherSyncTimer);
      watcherSyncTimer = 0;
      watcherUnsubscribe?.();
      watcherUnsubscribe = null;
      if (pollTimer) window.clearInterval(pollTimer);
      pollTimer = 0;
      for (const timer of diagnosticTimers) window.clearTimeout(timer);
      diagnosticTimers.clear();
    },
    { once: true },
  );
  internalPageObserver = new MutationObserver(records => {
    if (mutationAddsBrowser(records)) scheduleInternalPageBroadcast();
  });
  internalPageObserver.observe(document.documentElement, {
    childList: true,
    subtree: true,
  });
  appendLog("INFO", `BRIDGE_LOADED version=${VERSION} profile=${PROFILE_ID}`);
  sync();
  setPollInterval(POLL_MS);
  watcherUnsubscribe = subscribePaletteWatcher(handleWatcherEvent);
})();
