// SPDX-License-Identifier: GPL-3.0-only
// ==UserScript==
// @name Omazen native surface regression checks
// @include main
// @loadOrder 100
// ==/UserScript==

(async () => {
  const file = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile);
  file.initWithPath(Services.env.get("OMAZEN_SURFACE_LOG"));
  function log(message) {
    const stream = Cc["@mozilla.org/network/file-output-stream;1"].createInstance(Ci.nsIFileOutputStream);
    stream.init(file, 0x02 | 0x08 | 0x10, 0o600, 0);
    stream.write(message + "\n", message.length + 1);
    stream.close();
  }
  const sleep = ms => new Promise(resolve => window.setTimeout(resolve, ms));
  async function waitFor(name, condition) {
    for (let i = 0; i < 80; i++) {
      const value = condition();
      if (value) return value;
      await sleep(100);
    }
    throw new Error("timeout: " + name);
  }
  function check(doc, selector, expected, property = "backgroundColor", pseudo = null) {
    const node = doc.querySelector(selector);
    if (!node) throw new Error("missing " + selector);
    const actual = doc.defaultView.getComputedStyle(node, pseudo)[property];
    const rgb = "rgb(" + expected.match(/../g).map(pair => parseInt(pair, 16)).join(", ") + ")";
    if (actual !== rgb) throw new Error(selector + " " + property + ": " + actual + " expected " + rgb);
  }
  try {
    await waitFor("bridge", () => document.documentElement.hasAttribute("data-omazen-enabled"));
    document.getElementById("zen-welcome")?.remove();
    document.documentElement.removeAttribute("zen-welcome-stage");
    // Use a local about: result. Search suggestions are off in this profile.
    Services.prefs.setBoolPref("browser.search.suggest.enabled", false);
    Services.prefs.setBoolPref("browser.urlbar.suggest.searches", false);
    await sleep(900);
    window.gURLBar.focus();
    window.gURLBar.search("about:pref");
    await waitFor("local results", () => window.gURLBar.view.isOpen && document.querySelector(".urlbarView-row"));
    window.gURLBar.view.selectedRowIndex = 0;
    await waitFor("address bar result", () => document.querySelector(".urlbarView-row[selected]"));
    await sleep(300);
    check(document, ".urlbarView-row[selected]", "304050");
    check(document, ".urlbarView-row[selected] .urlbarView-title", "f5eedd", "color");
    window.gURLBar.view.close();
    await window.openPreferences();
    const settings = await waitFor("settings", () => Services.wm.getMostRecentWindow("Zen:Settings"));
    const base = "chrome://browser/content/zen-components/windows/";
    const about = settings.openDialog(base + "zen-about.xhtml", "_blank", "chrome,dependent");
    const editor = window.openDialog(base + "zen-boost-editor.xhtml", "_blank", "chrome,dependent");
    await waitFor("settings controller", () => settings.gZenSettingsWindow);
    settings.gZenSettingsWindow.showPane("shortcuts");
    await waitFor("native shortcuts", () => settings.document.querySelector(".zen-settings-keycap"));
    settings.gZenSettingsWindow.openDialog("chrome://browser/content/preferences/dialogs/languages.xhtml");
    const subdialog = await waitFor("language dialog", () =>
      settings.document.querySelector("#zen-settings-dialog-stack .dialogFrame")?.contentDocument
        ?.location.href.endsWith("/languages.xhtml") &&
      settings.document.querySelector("#zen-settings-dialog-stack .dialogFrame").contentDocument);
    document.getElementById("cmd_zenToggleLibrary").doCommand();
    await waitFor("library", () => document.querySelector("zen-library[open]"));

    // Exercise transient selectors without sharing a link, capturing a page or sending a search.
    const add = (parent, name) => {
      const el = document.createElementNS("http://www.w3.org/1999/xhtml", "div");
      el.className = name;
      parent.append(el);
      return el;
    };
    const capture = document.getElementById("zen-browser-toolbar-capture");
    capture.hidden = false;
    capture.openPopup(document.getElementById("nav-bar"), "after_start");
    const fixture = add(document.body, "omazen-fixture");
    fixture.style.cssText = "position:fixed;left:-2000px;top:0;pointer-events:none";
    const link = document.createElementNS("http://www.w3.org/1999/xhtml", "link");
    link.rel = "stylesheet";
    link.href = "chrome://browser/content/zen-styles/zen-share.css";
    document.documentElement.append(link);
    add(add(fixture, "zen-share-overlay"), "zen-share-overlay-card");
    add(fixture, "zen-browser-toolbar");
    add(fixture, "zen-browser-toolbar").setAttribute("developer", "true");
    add(document.querySelector("zen-library"), "zen-library-tab-toggle omazen-toggle").hidden = true;
    add(add(fixture, "zen-library-media-preview-panel"), "zen-library-media-preview-stage");
    const row = add(fixture, "urlbarView-row");
    row.setAttribute("selected", "true");
    add(row, "urlbarView-url");
    add(add(fixture, "urlbarView-row"), "urlbarView-url");
    const frame = () => window.gDialogBox.dialog?._frame?.contentDocument;
    async function openBoost(kind, args) {
      const url = base + "zen-boost-" + kind + ".xhtml";
      window.gDialogBox.open(url, { parentWindow: window, ...args });
      return waitFor(kind, () => frame()?.location.href === url && frame().querySelector(".zbs-card") && frame());
    }
    window.gDialogBox.open(base + "zen-share-confirm.xhtml", { name: "Test" });
    const confirm = await waitFor("confirm", () => frame()?.querySelector("#zen-share-confirm-name") && frame());
    await sleep(400);
    check(confirm, "#zen-share-confirm-name", "203040");
    confirm.querySelector("dialog").cancelDialog();
    await waitFor("dismiss confirm", () => frame() !== confirm);
    const share = await openBoost("share", {
      boost: { domain: "example.invalid", boostEntry: { boostData: {} } },
    });
    await sleep(600);
    check(share, ".zbs-card", "102030");
    share.querySelector("dialog").cancelDialog();
    await waitFor("dismiss share", () => !frame() || frame() !== share);
    const receive = await openBoost("receive", {
      shared: { domain: "example.invalid", name: "Test", boostData: {} },
    });
    const roots = [document, settings.document, about.document, editor.document, subdialog, receive];
    async function verify(name, accent, background, dark, light, text, selection, muted) {
      await waitFor(name, () => roots.every(doc =>
        doc.documentElement.style.getPropertyValue("--omazen-accent") === "#" + accent));
      await sleep(450);
      check(settings.document, "#zen-settings-sidebar", dark);
      check(settings.document, "#zen-settings-main", background);
      check(settings.document, ".zen-settings-keycap", dark);
      check(settings.document, '.zen-settings-category[aria-selected="true"]', accent);
      check(about.document, "#zen-about-dialog", background);
      check(about.document, "#zen-about-version", muted, "color");
      check(editor.document, "#zen-boost-filter-wrapper", background);
      check(subdialog, ":root", background);
      check(receive, ".zbs-card", background);
      check(document, ".zen-integrations-settings", light, "backgroundColor", "::before");
      check(document, ".zen-browser-toolbar-capture-plain", dark);
      check(document, "zen-library", text, "color");
      check(document, ".omazen-toggle", light);
      const developer = document.querySelector(".omazen-fixture [developer]");
      if (window.getComputedStyle(developer).getPropertyValue("--zen-browser-toolbar-developer-background").trim() !== "#" + dark) {
        throw new Error("developer toolbar did not pick up the palette");
      }
      check(document, ".omazen-fixture .zen-library-media-preview-stage", background);
      check(document, ".omazen-fixture .zen-share-overlay-card", dark);
      check(document, ".omazen-fixture .zen-browser-toolbar", background);
      check(document, ".omazen-fixture [selected]", selection);
      check(document, ".omazen-fixture [selected] .urlbarView-url", text, "color");
      check(document, ".omazen-fixture :not([selected]) > .urlbarView-url", muted, "color");
      log("PASS " + name);
    }
    await verify("dark", "ff7a18", "102030", "081018", "203040", "f5eedd", "304050", "a0b0c0");
    await verify("alternate", "44ccdd", "193249", "0c1622", "27394b", "eeeedd", "374859", "b4bccd");
    const light = ["7a18ff", "efe4d2", "d6c5ad", "fff7ea", "241b12", "c9b4ff", "6a5845"];
    await verify("light", ...light);
    await waitFor("disabled", () => roots.every(doc =>
      !doc.documentElement.hasAttribute("data-omazen-enabled") &&
      !doc.documentElement.style.getPropertyValue("--omazen-accent")));
    await sleep(300);
    for (const [doc, selector, themed] of [
      [settings.document, "#zen-settings-sidebar", "rgb(214, 197, 173)"],
      [about.document, "#zen-about-dialog", "rgb(239, 228, 210)"],
      [receive, ".zbs-card", "rgb(239, 228, 210)"],
      [editor.document, "#zen-boost-filter-wrapper", "rgb(239, 228, 210)"],
    ]) {
      if (doc.defaultView.getComputedStyle(doc.querySelector(selector)).backgroundColor === themed) {
        throw new Error("disabled palette still visible on " + selector);
      }
    }
    log("PASS disabled");
    await verify("reenabled", ...light);
  } catch (error) {
    log("FAIL " + error + " " + error.stack);
  }
})();
