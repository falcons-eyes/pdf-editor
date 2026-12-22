// The native frames' mirror scripts (web/native-frame/: core.js, panel.js, overlays.js) against the page, in the three
// layouts the frames host: desktop (macOS), compact (iOS-style phone layout) and Android. The scripts read the page's
// DOM, so any change to its sheets, menus, dialogs or toasts runs this first. A recording adapter stands in for the
// native side and keeps every post.
//
//   node test/workflows-native-frame.mjs [--layout desktop|compact|android] [--port 4527] [--headed]
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument, StandardFonts, rgb } from "pdf-lib";
import { startDevServer } from "./support/dev-server.mjs";
import { easyOff } from "./support/easy.mjs";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const argv = process.argv.slice(2);
const flag = (name, d) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : d; };
const LAYOUTS = flag("--layout") ? [flag("--layout")] : ["desktop", "compact", "android"];
const PORT = +flag("--port", 4527);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-frame-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  easyOff(home); // these test the editor and the Library, not the phone's steps
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  for (let k = 1; k <= 6; k++) doc.addPage([595.28, 841.89]).drawText(`PAGE ${k}`, { x: 72, y: 760, size: 20, font, color: rgb(0.1, 0.1, 0.1) });
  fs.writeFileSync(path.join(home, "Documents", "six.pdf"), await doc.save());
  return home;
}
async function startServer(home) {
  return startDevServer({ root: ROOT, port: PORT, home });
}
const LOCAL = {
  "pdf.min.js": path.join(DESKTOP, "node_modules", "pdfjs-dist", "build", "pdf.min.js"),
  "pdf-lib.min.js": path.join(DESKTOP, "node_modules", "pdf-lib", "dist", "pdf-lib.min.js"),
};
function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const base = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  try {
    for (const d of fs.readdirSync(base).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse())
      for (const sub of fs.readdirSync(path.join(base, d))) {
        const p = path.join(base, d, sub, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
        if (fs.existsSync(p)) return p;
      }
  } catch {}
  return undefined;
}

const VIEW = {
  desktop: { ctx: { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, locale: "en-US" }, q: "desktop=1&standalone=1" },
  compact: { ctx: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "en-US" }, q: "desktop=1&standalone=1&mobile=1" },
  android: { ctx: { viewport: { width: 412, height: 880 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "en-US" }, q: "desktop=1&standalone=1&sandboxed=1&os=android&mobile=1" },
};
const FILES = ["core.js", "panel.js", "overlays.js"];
const frameSource = () => FILES.map((f) => fs.readFileSync(path.join(ROOT, "web", "native-frame", f), "utf8")).join("\n;\n");
// the recording adapter: every post is kept as [name, raw string, sequence number, performance.now()]
const ADAPTER = `window.__posts = []; window.__postSeq = 0;
window.__nativePost = (n, v) => window.__posts.push([n, typeof v === "string" ? v : JSON.stringify(v), ++window.__postSeq, performance.now()]);`;

// every key a frame reads from the state post. The macOS frame's PageState is read from its source, because its
// decoder used to drop the whole update for one missing key; the others are listed by hand.
const MAC_STATE = path.join(ROOT, "spikes", "mac-native-shell", "Sources", "SealworksShell", "Shell.swift");
const macKeys = () => {
  const src = fs.readFileSync(MAC_STATE, "utf8");
  const body = /\nstruct PageState[^{]*\{([\s\S]*?)\n\}/.exec(src)?.[1] || "";
  return [...body.matchAll(/^    var (\w+)/gm)].map((m) => m[1]);
};
const STATE_KEYS = [...new Set([...macKeys(),
  "doneHidden", "backLabel", "moreLabel", "zoomIn", "zoomOut", "pill", "selBar", "libLabel", "libOpen", "verifyLabel", "verifyShown", "dark", // Android Model.kt
  "modeLabel", "compact", "sideOpen", "sideTitle", "closeLabel", "bottom", // iOS spike PageState (branch spike/ios-native-shell)
  "railTip", // macOS spike PageState on branch spike/mac-native-shell (the thumbnail rail)
  "kiosk", // sign here mode: Android FrameState.kt and iOS Shell.swift put their bars away while it is on
])];
const BTN_KEYS = ["id", "ref", "key", "label", "disabled", "danger", "on"]; // selBar / bottom items: Android reads id, label, danger; iOS the rest

async function newPage(browser, layout, atStart) {
  const ctx = await browser.newContext(VIEW[layout].ctx);
  await ctx.route(/^https?:\/\//, (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${PORT}/`)) return route.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
    return route.abort();
  });
  if (atStart) await ctx.addInitScript({ content: ADAPTER + "\n" + frameSource() });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !/net::ERR_FAILED|Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(`http://localhost:${PORT}/?${VIEW[layout].q}`);
  await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  await page.evaluate(() => window.__pdfe.setLang("en"));
  return { ctx, page, errors };
}

// the newest post named `name` after sequence number `after`, waiting up to 2 s; raw string or undefined
async function lastRaw(page, name, after = 0, test = () => true) {
  for (let i = 0; i < 40; i++) {
    const hit = await page.evaluate(([n, a]) => window.__posts.filter((p) => p[0] === n && p[2] > a).map((p) => p[1]), [name, after]);
    for (let k = hit.length - 1; k >= 0; k--) if (test(hit[k])) return hit[k];
    await sleep(50);
  }
  return undefined;
}
const last = async (page, name, after, test = () => true) => {
  const raw = await lastRaw(page, name, after, (r) => { try { return test(JSON.parse(r)); } catch { return false; } });
  return raw === undefined ? undefined : JSON.parse(raw);
};
const mark = (page) => page.evaluate(() => window.__postSeq);
const refs = (nodes, out = []) => { for (const n of nodes || []) { if (n?.ref) out.push(n.ref); refs(n?.items, out); } return out; };

async function run(layout, browser) {
  console.log(`\n== ${layout} ==`);
  const tag = (s) => `${layout}: ${s}`;
  const { ctx, page, errors } = await newPage(browser, layout, false);
  try {
    const openBefore = await page.evaluate(async () => { window.__desk = await window.claude.use("desktop"); window.__openBefore = window.__desk?.dialog?.open; return typeof window.__openBefore; });
    await page.evaluate(ADAPTER);
    await page.evaluate(frameSource());

    const st = await last(page, "state", 0);
    check(tag("state reads the macOS PageState keys from its source"), macKeys().length >= 20, macKeys().length);
    check(tag("state carries every key the frames read, none null"), !!st && STATE_KEYS.every((k) => k in st && st[k] !== null), st ? STATE_KEYS.filter((k) => !(k in st) || st[k] === null) : "no state post");
    check(tag("Library bar buttons carry every field"), Array.isArray(st?.bottom) && st.bottom.every((b) => BTN_KEYS.every((k) => k in b)) && (layout === "desktop" || st.bottom.length > 0), st?.bottom);
    check(tag("home state"), st?.view === "home" && JSON.stringify(st.modes?.map((m) => m.id)) === '["sign","cover","pages","check"]', st && { view: st.view, modes: st.modes });
    // sign here mode is html.ks-on (the page's ksMount / ksExit): the frames put their bars away while it is on
    {
      const m0 = await mark(page);
      await page.evaluate(() => document.documentElement.classList.add("ks-on"));
      const on = await last(page, "state", m0, (s) => s.kiosk === true);
      const m1 = await mark(page);
      await page.evaluate(() => document.documentElement.classList.remove("ks-on"));
      const off = await last(page, "state", m1, (s) => s.kiosk === false);
      check(tag("state: kiosk follows html.ks-on (sign here mode), on and off"), st?.kiosk === false && !!on && !!off, { first: st?.kiosk, on: !!on, off: !!off });
    }
    check(tag("dialog.open untouched without __nativePick"), openBefore === "function" && await page.evaluate(async () => { await new Promise((r) => setTimeout(r, 300)); return window.__desk.dialog.open === window.__openBefore; }));

    // a toast: the page's own "open a document first", from placing an item with no document open
    let m0 = await mark(page);
    const firstText = await page.evaluate(() => window.__pdfe.t("open.first"));
    await page.evaluate(() => window.__pdfe.placeAsset());
    const ts = await last(page, "toast", m0, (x) => Array.isArray(x) && x.some((t) => t.text === firstText));
    check(tag("toast mirrored"), !!ts, await lastRaw(page, "toast", m0));

    // open six.pdf the way each layout does
    m0 = await mark(page);
    await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/six.pdf"]; });
    const opener = await page.evaluate(() => ["#bb-open", "#btn-open"].find((s) => { const e = document.querySelector(s); return e && e.getBoundingClientRect().width > 0; }));
    await page.click(opener);
    await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6, null, { timeout: 10000 });
    const st2 = await last(page, "state", m0, (s) => s.view === "editor" && /six/.test(s.title + s.subtitle));
    check(tag("editor state"), !!st2, await lastRaw(page, "state", m0));

    // the selected item's quick actions carry every field (phone layouts: #sel-bar)
    if (layout !== "desktop") {
      m0 = await mark(page);
      const placed = await page.evaluate(async () => { const { S, placeAsset } = window.__pdfe; await placeAsset([...S.assets.keys()][0], 0); return { sel: window.__pdfe.S.sel, bar: !document.getElementById("sel-bar").hidden }; });
      const ss = await last(page, "state", m0, (s) => s.selBar?.length > 0);
      check(tag("selection bar buttons carry every field"), !!ss && ss.selBar.every((b) => BTN_KEYS.every((k) => k in b) && b.ref), ss?.selBar ?? { placed, state: await lastRaw(page, "state", m0) });
      await page.evaluate(() => window.__pdfe.undo());
    }

    // the side panel follows the mode; in the phone layouts it is a sheet that must be open. The editor may already be
    // in 가리기 (cover), and a panel that doesn't change posts nothing: start from 서명 (sign) so the click changes it
    const bar = await page.evaluate(() => ["#mode-bar", "#mode-switch"].find((s) => { const e = document.querySelector(s); return e && e.getBoundingClientRect().width > 0; }));
    if ((await page.evaluate(() => window.__pdfe.S.mode)) === "cover") {
      await page.click(`${bar} [data-mode-btn=sign]`);
      await page.waitForFunction(() => window.__pdfe.S.mode === "sign", null, { timeout: 3000 });
      await sleep(300); // let the panel post the sign mode first
    }
    m0 = await mark(page);
    await page.click(`${bar} [data-mode-btn=cover]`);
    if (layout !== "desktop" && !(await page.evaluate(() => window.__pdfe.SHEET.side))) await page.evaluate(() => window.__pdfe.openSheet());
    const coverTitle = await page.evaluate(() => window.__pdfe.t("mode.cover"));
    const p = await last(page, "panel", m0, (x) => x.title === coverTitle && x.nodes?.length > 0 && x.open === (layout !== "desktop"));
    check(tag("panel follows the mode"), p?.side === "ed-side" && p.title === coverTitle && p.nodes.length > 0, p ? { side: p.side, title: p.title, n: p.nodes?.length } : await lastRaw(page, "panel", m0));
    check(tag("panel open flag"), p?.open === (layout !== "desktop"), p?.open);
    const dead = p ? await page.evaluate((rs) => rs.filter((r) => !document.querySelector(`[data-nref="${r}"]`)), refs(p.nodes)) : ["no panel"];
    check(tag("every panel ref is a live element"), dead.length === 0 && refs(p?.nodes).length > 0, dead);
    if (layout !== "desktop") await page.evaluate(() => window.__pdfe.closeSheet());

    // the state is read when the page changes, not on a poll: a mode press shows within 50ms, an idle page reads about
    // once a second, a busy one (scrolling renders pages) at most ~30 times a second, and a colour scheme change, which
    // changes no DOM, still arrives
    const lag = [];
    for (let i = 0; i < 10; i++) {
      const mode = i % 2 ? "cover" : "sign", a = await mark(page);
      const t0 = await page.evaluate(([b, m]) => { const t = performance.now(); document.querySelector(`${b} [data-mode-btn=${m}]`).click(); return t; }, [bar, mode]);
      let hit;
      for (let k = 0; k < 40 && !hit; k++) {
        hit = await page.evaluate(([a, m]) => window.__posts.find((x) => x[0] === "state" && x[2] > a && JSON.parse(x[1]).mode === m), [a, mode]);
        if (!hit) await sleep(50);
      }
      lag.push(hit ? Math.round(hit[3] - t0) : null);
    }
    check(tag("state follows a mode press within 50ms"), lag.every((x) => x !== null) && Math.max(...lag) < 50, lag);
    if (layout !== "desktop") await page.evaluate(() => window.__pdfe.closeSheet());
    await page.evaluate(() => { const P = window.__pdfe, f = P.isCompact; window.__reads = 0; P.isCompact = (...a) => (window.__reads++, f(...a)); });
    await sleep(300);
    await page.evaluate(() => { window.__reads = 0; });
    await sleep(2500);
    const idle = await page.evaluate(() => window.__reads);
    check(tag("an idle page reads its state at most once a second"), idle <= 3, idle);
    const busy = await page.evaluate(async () => {
      const st = document.querySelector(".stage"); window.__reads = 0;
      for (const end = performance.now() + 2000; performance.now() < end;) { st.scrollTop += 40; await new Promise((r) => setTimeout(r, 16)); }
      st.scrollTop = 0; return window.__reads;
    });
    check(tag("scrolling reads the state at most ~30 times a second"), busy <= 70, busy);
    m0 = await mark(page);
    const tDark = await page.evaluate(() => performance.now());
    await page.emulateMedia({ colorScheme: "dark" });
    await last(page, "state", m0, (x) => x.dark === true);
    const darkAt = await page.evaluate((a) => window.__posts.find((x) => x[0] === "state" && x[2] > a && JSON.parse(x[1]).dark === true)?.[3], m0);
    check(tag("a colour scheme change arrives without a DOM change"), darkAt !== undefined && darkAt - tDark < 300, darkAt === undefined ? "no dark state" : Math.round(darkAt - tDark));
    await page.emulateMedia({ colorScheme: "light" });
    await last(page, "state", m0, (x) => x.dark === false);

    // 완료: one press of #btn-done. The page opens what comes next and the scripts mirror it: its save dialog (the
    // save flow), or on pages before that flow its own menu. The state no longer lists what 완료 offers.
    const stNow = await last(page, "state", 0);
    check(tag("완료 is one press: the state lists no 완료 items"), !!stNow && !("doneItems" in stNow), stNow && Object.keys(stNow).filter((k) => k.startsWith("done")));
    // 완료 is off while there is nothing to save (nothing placed, no page changed): place one item first, undone below
    await page.evaluate(async () => { const { S, placeAsset } = window.__pdfe; await placeAsset([...S.assets.keys()][0], 0); });
    await page.waitForFunction(() => !document.getElementById("btn-done").disabled, null, { timeout: 3000 });
    m0 = await mark(page);
    await page.evaluate(() => document.getElementById("btn-done").click());
    let m = null, dl = null;
    for (let i = 0; i < 40 && !m && !dl; i++) {
      [m, dl] = await page.evaluate((a) => {
        const p = window.__posts.filter((x) => x[2] > a);
        const find = (n, ok) => { for (let k = p.length - 1; k >= 0; k--) if (p[k][0] === n) { try { const v = JSON.parse(p[k][1]); if (ok(v)) return v; } catch {} } return null; };
        return [find("menu", (v) => v && Array.isArray(v.items)), find("dialog", (v) => v && v.id === "dlg-save")];
      }, m0);
      if (!m && !dl) await sleep(50);
    }
    check(tag("완료 opens the page's next step, mirrored (its save dialog, or its menu)"),
      (!!m && m.items.some((i) => i.t === "item") && m.items.every((i) => i.t !== "item" || i.ref)) || (!!dl && !!dl.title),
      m ? { menu: m.items.map((i) => i.label) } : dl ? { dialog: dl.id } : "nothing mirrored");
    if (dl) await page.evaluate(() => document.getElementById("dlg-save")?.close());
    await page.evaluate(() => window.__pdfe.undo());
    // a page menu closes through __shellMenu: 완료's where the page has one, otherwise ⋮ (#btn-more)
    if (!m) {
      m0 = await mark(page);
      await page.evaluate(() => document.getElementById("btn-more").click());
      m = await last(page, "menu", m0);
    }
    if (m) await page.evaluate((r) => window.__shellMenu(r, null), m.ref);
    await sleep(300);
    const left = await page.evaluate((a) => ({ open: [...document.querySelectorAll(".menu")].map((e) => e.dataset.nref), menus: window.__posts.filter((x) => x[0] === "menu" && x[2] > a).length }), m0);
    check(tag("menu closes through __shellMenu"), !!m && left.open.length === 0, { ...left, posted: m?.ref });

    // a mirrored dialog
    m0 = await mark(page);
    await page.evaluate(() => window.__pdfe.openAbout());
    const d = await last(page, "dialog", m0, (x) => x && x.id === "dlg-about");
    check(tag("mirrored dialog"), !!d && !!d.title && Array.isArray(d.body), d && { id: d.id, title: d.title });
    m0 = await mark(page);
    await page.evaluate(() => document.getElementById("dlg-about").close());
    check(tag("dialog closes"), (await lastRaw(page, "dialog", m0)) === "null", await lastRaw(page, "dialog", m0));

    // find and cover's review: each found place is a row the frame can draw and switch, with what was found (its
    // label wraps its own checkbox and names it with for=, which a label drawn beside its input doesn't)
    m0 = await mark(page);
    const found = await page.evaluate(async () => {
      const opts = { kinds: [], back: false, words: ["PAGE"] }, res = await window.__pdfeSend.findInPages(window.__pdfe.S.pages, opts);
      window.__pdfeSend.openFindReview(res, opts);
      return res.matches.map((m) => ({ ref: document.getElementById(`find-m-${m.id}`)?.dataset.nref ?? null, item: window.__pdfe.t("find.item", { page: m.page + 1, kind: window.__pdfe.t("find.k." + m.kind) }), mask: m.mask }));
    });
    const rv = await last(page, "dialog", m0, (x) => x && x.id === "dlg-find" && x.body.some((n) => n.t === "toggle"));
    const rows = (rv?.body || []).filter((n) => n.t === "toggle" && n.label !== null && found.some((f) => f.item === n.label));
    check(tag("find's review: a switch for every row, named by page and kind, with what was found under it"),
      found.length === 6 && rows.length === 6 && rows.every((n, k) => n.on === true && n.hint === found[k].mask && n.ref),
      { found: found.length, rows, body: (rv?.body || []).map((n) => `${n.t}:${n.label ?? n.text ?? ""}`) });
    await page.evaluate(() => document.getElementById("dlg-find").close());

    // 3b: a field node says which keyboard it wants (its inputmode, or a type other than text): the selection's X
    // (inputmode=decimal; on screen without a sheet in the desktop layout only, the emulator test covers the phone's)
    // and 쪽 이동's page number (type=number inputmode=numeric)
    const kbs = await page.evaluate(async () => {
      const P = window.__pdfe, K = window.__shellKit, w = (ms) => new Promise((r) => setTimeout(r, ms));
      const find = (a, pred) => { for (const n of a || []) { if (pred(n)) return n; const r = find(n.items, pred); if (r) return r; } return null; };
      const h0 = P.S.history.length;
      await P.placeAsset([...P.S.assets.keys()][0], 0); await w(300);
      const fx = document.getElementById("f-x");
      const x = fx ? find(K.walk(fx.closest(".fields").parentElement), (n) => n.ref === K.R(fx)) : null;
      const mp = document.getElementById("move-page"), dlg = mp.closest("dialog");
      dlg.showModal(); await w(100);
      const mv = find(K.walk(mp.closest(".opt-row").parentElement), (n) => n.ref === K.R(mp));
      dlg.close();
      while (P.S.history.length > h0) P.undo();
      P.select(null); P.closeSheet?.();
      return { x: x ? x.kb ?? null : "no node", move: mv ? mv.kb ?? null : "no node" };
    });
    check(tag("field nodes say which keyboard they want"), (layout !== "desktop" || kbs.x === "decimal") && kbs.move === "numeric", kbs);

    // labels come from the page's string table
    m0 = await mark(page);
    await page.evaluate(() => window.__pdfe.setLang("ko"));
    const koSign = await page.evaluate(() => window.__pdfe.t("mode.sign"));
    const st3 = await last(page, "state", m0, (s) => s.modes?.[0]?.label === koSign);
    check(tag("labels follow setLang"), !!st3 && koSign !== st.modes[0].label, { koSign, en: st.modes[0].label });
    // 3b: the sheet handle's words for TalkBack, in ko (st3) and en (st)
    const hl = await page.evaluate(() => { const t = window.__pdfe.t; return { expand: t("sheet.expand"), shrink: t("sheet.shrink") }; });
    const hlOk = (s, l) => !!s && !!s.expandLabel && !!s.shrinkLabel && s.expandLabel === l.expand && s.shrinkLabel === l.shrink;
    const enHl = { expand: "Expand panel", shrink: "Shrink panel" };
    check(tag("the state carries the handle's labels"), hlOk(st3, hl) && hlOk(st, enHl),
      { ko: st3 && [st3.expandLabel, st3.shrinkLabel], koWant: hl, en: st && [st.expandLabel, st.shrinkLabel] });

    // injected a second time into the same document: observers must not double
    await page.evaluate(frameSource());
    await sleep(300);
    m0 = await mark(page);
    await page.evaluate(() => window.__pdfe.setLang("en"));
    await page.evaluate(() => window.__pdfe.openAbout());
    await sleep(800);
    const twice = await page.evaluate((a) => ({
      state: window.__posts.filter((x) => x[0] === "state" && x[2] > a).length,
      dialog: window.__posts.filter((x) => x[0] === "dialog" && x[2] > a && x[1].includes('"dlg-about"')).length }), m0);
    check(tag("second injection adds no duplicate posts"), twice.state === 1 && twice.dialog === 1, twice);
    await page.evaluate(() => document.getElementById("dlg-about").close());

    // an asset tile's remove button carries the page's label, so a frame draws it without words of its own
    if (layout !== "desktop") {
      m0 = await mark(page);
      await page.evaluate(() => { window.__pdfe.showHome(); window.__pdfe.openSheet("home"); });
      const lib = await last(page, "panel", m0, (x) => x.side === "home-side" && x.open && x.nodes?.some((n) => n.t === "assets"));
      const removeLabel = await page.evaluate(() => window.__pdfe.t("lib.remove"));
      const assets = (lib?.nodes || []).filter((n) => n.t === "assets").flatMap((n) => n.items || []).filter((a) => !a.sample);
      check(tag("asset nodes carry the remove button's label"), assets.length > 0 && assets.every((a) => a.alt && a.altLabel === removeLabel),
        { removeLabel, assets: assets.map((a) => [a.label, a.alt, a.altLabel]) });
      await page.evaluate(() => window.__pdfe.closeSheet());
    }

    // 3c: the open document's id is in the state, and __shellOpen opens a Library record in a mode, which the Android
    // frame uses to bring the document back after Android dropped the app. six.pdf, opened from the Library's folder
    // above, is kept in the Library (the example isn't)
    const rid = await page.evaluate(() => window.__pdfe.S.docs.find((d) => /six\.pdf$/.test(d.source?.path || ""))?.id || null);
    await page.evaluate(() => window.__pdfe.showHome());
    // the latest Library state, from any time: the compact layouts are often in the Library already (from the asset
    // check above), and an unchanged state isn't posted again
    const homeSt = await last(page, "state", 0, (s) => s.view === "home");
    m0 = await mark(page);
    const opened = await page.evaluate((id) => window.__shellOpen ? window.__shellOpen(id, "pages") : "no __shellOpen", rid);
    const edSt = await last(page, "state", m0, (s) => s.view === "editor" && s.mode === "pages");
    const now = await page.evaluate(() => ({ view: window.__pdfe.S.view, mode: window.__pdfe.S.mode, id: window.__pdfe.S.rec?.id || null }));
    check(tag("state.doc is the open record's id, and null in the Library"), !!rid && homeSt?.doc === null && edSt?.doc === rid, { rid, home: homeSt?.doc, editor: edSt?.doc });
    check(tag("__shellOpen opens a Library record in the given mode"), opened === true && now.view === "editor" && now.mode === "pages" && now.id === rid, { opened, now, rid });
    // the user got somewhere first (opened a document while the Library loaded): __shellOpen leaves it be
    const ahead = await page.evaluate(async (id) => ({ r: window.__shellOpen ? await window.__shellOpen(id, "sign") : "no __shellOpen", view: window.__pdfe.S.view, mode: window.__pdfe.S.mode }), rid);
    check(tag("__shellOpen does nothing once something is open"), ahead.r === false && ahead.view === "editor" && ahead.mode === "pages", ahead);
    // the Library keeps a record's last mode: leave six.pdf in 서명, or the next run opens it in 쪽 정리 with the page
    // sorter already up (the adapter run's dialog and layer checks then start under it)
    await page.evaluate(() => window.__pdfe.setMode("sign"));
    await page.evaluate(() => window.__pdfe.showHome());
    const unknown = await page.evaluate(async () => ({ r: window.__shellOpen ? await window.__shellOpen("no-such-record", "pages") : "no __shellOpen", view: window.__pdfe.S.view }));
    check(tag("__shellOpen with an unknown id leaves the Library as it is"), unknown.r === false && unknown.view === "home", unknown);

    check(tag("no page errors"), errors.length === 0, errors);
  } finally {
    await ctx.close();
  }
}

// a frame with its own picker (both real frames have one): the page's dialog.open goes through __nativePick with the
// page's own word for the panel's button, and what the frame answers opens the document
async function runPicker(layout, browser) {
  console.log(`\n== ${layout}, with a native picker ==`);
  const tag = (s) => `${layout}: ${s}`;
  const { ctx, page, errors } = await newPage(browser, layout, false);
  try {
    await page.evaluate(async () => { window.__desk = await window.claude.use("desktop"); window.__openBefore = window.__desk.dialog.open; });
    await page.evaluate(ADAPTER + `
      window.__nativePick = async (x, open) => { window.__pickArgs = x; window.__shimDialogNext = ["~/Documents/six.pdf"]; return open(x); };`);
    await page.evaluate(frameSource());
    await page.waitForFunction(() => window.__desk.dialog.open !== window.__openBefore, null, { timeout: 3000 }).catch(() => {});
    check(tag("dialog.open goes through __nativePick"), await page.evaluate(() => window.__desk.dialog.open !== window.__openBefore));
    const opener = await page.evaluate(() => ["#bb-open", "#btn-open"].find((s) => { const e = document.querySelector(s); return e && e.getBoundingClientRect().width > 0; }));
    await page.click(opener);
    const opened = await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6, null, { timeout: 10000 }).then(() => true, () => false);
    check(tag("the frame's answer opens the document"), opened, await page.evaluate(() => ({ view: window.__pdfe.S.view, pages: window.__pdfe.S.pages.length })));
    const args = await page.evaluate(() => ({ x: window.__pickArgs, ok: window.__pickArgs && window.__pdfe.t("fb." + (window.__pickArgs.kind || "pdf") + ".ok") }));
    check(tag("the picker gets the page's word for its button"), !!args.x && typeof args.x.ok === "string" && args.x.ok.length > 0 && args.x.ok === args.ok, args);
    check(tag("picker: no page errors"), errors.length === 0, errors);
  } finally {
    await ctx.close();
  }
}

// the Android app's adapter (mobile/src/android-frame.js): it starts the shared mirror only when the shim reports a
// native frame, and posts through desktop.framePost (the SealworksFrame plugin)
async function androidAdapterPage(browser) {
  const r = await newPage(browser, "android", false);
  const serve = (file) => (route) => fs.existsSync(file(route)) ? route.fulfill({ path: file(route), contentType: "application/javascript" }) : route.fulfill({ status: 404, body: "" });
  await r.page.route("**/android-frame.js", serve(() => path.join(ROOT, "mobile", "src", "android-frame.js")));
  await r.page.route("**/native-frame/*.js", serve((route) => path.join(ROOT, "web", "native-frame", path.basename(new URL(route.request().url()).pathname))));
  await r.page.evaluate(async () => { window.__devDesktop = await window.claude.use("desktop"); });
  await r.page.addScriptTag({ url: "/android-frame.js" });
  return r;
}
async function runAndroidAdapter(browser) {
  console.log("\n== android, the app's adapter ==");
  const L = "android adapter";
  let { ctx, page, errors } = await androidAdapterPage(browser);
  try {
    check(`${L}: off — the dev desktop has no nativeFrame`, (await page.evaluate(() => window.__androidFrame(window.__devDesktop))) === false
      && !(await page.evaluate(() => document.documentElement.classList.contains("native-shell") || !!window.__frameCore)));
    await page.evaluate(() => { window.__fp = []; window.__fake = { nativeFrame: true, framePost: (n, v) => (window.__fp.push([n, v]), Promise.resolve()) }; });
    check(`${L}: on — starts once`, (await page.evaluate(() => window.__androidFrame(window.__fake))) === true
      && (await page.evaluate(() => window.__androidFrame(window.__fake))) === false);
    await page.waitForFunction(() => window.__fp.some((p) => p[0] === "state"), null, { timeout: 3000 }).catch(() => {});
    const posts = await page.evaluate(() => window.__fp.map(([n, v]) => [n, typeof v, n === "state" ? JSON.parse(v).modes?.length : v]));
    check(`${L}: ready first, then a state with the four modes`, posts[0]?.[0] === "frame" && posts[0]?.[2] === "ready"
      && posts.some(([n, t, m]) => n === "state" && t === "string" && m === 4), posts.slice(0, 4));
    check(`${L}: core, panel and overlays loaded`, await page.evaluate(() => !!window.__frameCore && !!window.__framePanel && !!window.__frameOverlays));
    // native says it draws by setting html.native-chrome; until then (a script failed, native not drawing) the page
    // keeps its own bars
    const shown = (sel) => { const e = document.querySelector(sel); return !!e && getComputedStyle(e).display !== "none"; };
    const homeBar = await page.evaluate(`(${shown})("#bottombar")`);
    await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/six.pdf"]; });
    await page.click("#bb-open");
    await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6, null, { timeout: 10000 });
    const modeBar = await page.evaluate(`(${shown})("#mode-bar")`);
    check(`${L}: without native-chrome the page keeps its bars`, homeBar && modeBar, { bottombar: homeBar, modeBar });
    // native not drawing still owns the window: the page's own bars clear the system bars the frame reports
    const bare = await page.evaluate(() => {
      const r = document.documentElement;
      r.style.setProperty("--native-top", "24px"); r.style.setProperty("--native-bottom", "48px"); r.style.setProperty("--native-bar", "24px");
      const probe = (v) => { const d = document.createElement("div"); d.style.cssText = `position:fixed;top:0;width:1px;height:${v}`; document.body.append(d); const h = d.getBoundingClientRect().height; d.remove(); return h; };
      return { sat: probe("var(--sat)"), sab: probe("var(--sab)"), chrome: r.classList.contains("native-chrome") };
    });
    check(`${L}: without native-chrome the page's safe areas are the system bars the frame reports`, !bare.chrome && bare.sat === 24 && bare.sab === 48, bare);
    const chrome = await page.evaluate(() => {
      const r = document.documentElement;
      r.classList.add("native-chrome");
      r.style.setProperty("--native-top", "80px"); r.style.setProperty("--native-bottom", "0px"); r.style.setProperty("--native-bar", "80px");
      const gone = (sel) => { const e = document.querySelector(sel); return !e || getComputedStyle(e).display === "none"; };
      const probe = (v) => { const d = document.createElement("div"); d.style.cssText = `position:fixed;top:0;width:1px;height:${v}`; document.body.append(d); const h = d.getBoundingClientRect().height; d.remove(); return h; };
      return { titlebar: document.querySelector(".titlebar").getBoundingClientRect().height, modeBar: gone("#mode-bar"), bottombar: gone("#bottombar"), status: gone(".status"),
        sat: probe("var(--sat)"), sab: probe("var(--sab)"), page: document.querySelector(".pages .page")?.getBoundingClientRect().top,
        main: document.getElementById("main").getBoundingClientRect().height, H: innerHeight };
    });
    check(`${L}: under native-chrome the page's bars are gone`, chrome.titlebar === 0 && chrome.modeBar && chrome.bottombar && chrome.status, chrome);
    check(`${L}: the safe areas are the native bars`, chrome.sat === 80 && chrome.sab === 0 && chrome.page >= 92, chrome);
    // 2b: the page's sheet stays laid out off screen (panel.js reads it by its client rects), its floating controls
    // are hidden, its pages and toasts clear the native sheet, and native hears when a web dialog or menu is open
    const fpMark = await page.evaluate(() => window.__fp.length);
    await page.evaluate(() => window.__pdfe.openSheet());
    await sleep(500);
    const off = await page.evaluate((m) => {
      const r = document.getElementById("ed-side").getBoundingClientRect();
      const ps = window.__fp.slice(m).filter((p) => p[0] === "panel").map((p) => JSON.parse(p[1]));
      const p = ps[ps.length - 1];
      return { right: r.right, open: p?.open, nodes: p?.nodes?.length ?? 0 };
    }, fpMark);
    check(`${L}: under native-chrome the open sheet is off screen but still mirrored`, off.right <= 0 && off.open === true && off.nodes > 0, off);
    const hiddenFloat = await page.evaluate(() => ["#sel-bar", "#fab-hist", "#page-pill"].map((q) => getComputedStyle(document.querySelector(q)).visibility));
    check(`${L}: under native-chrome the page's floating controls are hidden`, hiddenFloat.every((v) => v === "hidden"), hiddenFloat);
    const pads = await page.evaluate(() => {
      const r = document.documentElement.style; r.setProperty("--native-sheet", "300px"); r.setProperty("--native-bottom", "0px");
      return { pages: getComputedStyle(document.querySelector(".pages")).paddingBottom, toasts: getComputedStyle(document.querySelector(".toasts")).bottom };
    });
    check(`${L}: pads by the native sheet`, pads.pages === "396px" && pads.toasts === "316px", pads);
    // toasts also clear what floats above the sheet (--native-float: the selection bar, undo/redo and zoom), so
    // their buttons stay tappable
    const floatPad = await page.evaluate(() => {
      const r = document.documentElement.style; r.setProperty("--native-float", "60px");
      const b = getComputedStyle(document.querySelector(".toasts")).bottom; r.removeProperty("--native-float"); return b;
    });
    check(`${L}: toasts clear the native floating row`, floatPad === "376px", { toasts: floatPad });
    // the hidden sheet is inert (out of TalkBack's reach, Design 8), and native still acts on its controls
    const inert = await page.evaluate(() => {
      const sides = ["ed-side", "home-side"].map((id) => document.getElementById(id).inert);
      const b = [...document.querySelectorAll("#ed-side .side-body button")].find((x) => x.getClientRects().length);
      let hit = 0; const h = () => hit++; b.addEventListener("click", h);
      const i = document.createElement("input"); document.querySelector("#ed-side .side-body").append(i);
      let changed = ""; i.addEventListener("change", () => { changed = i.value; });
      window.__shellAct(window.__shellKit.R(b), "click"); window.__shellAct(window.__shellKit.R(i), "commit", "abc");
      b.removeEventListener("click", h); i.remove();
      return { sides, hit, changed };
    });
    check(`${L}: under native-chrome the page's sheets are inert, and native still acts on them`, inert.sides.every(Boolean) && inert.hit === 1 && inert.changed === "abc", inert);
    await page.evaluate(() => window.__pdfe.closeSheet());
    const homeH = await page.evaluate(async () => { window.__pdfe.showHome(); await new Promise((r) => setTimeout(r, 300)); return document.getElementById("home").getBoundingClientRect().height; });
    check(`${L}: the editor and the Library fill the window without the page's bars`, Math.abs(chrome.main - chrome.H) <= 1 && Math.abs(homeH - chrome.H) <= 1, { main: chrome.main, home: homeH, H: chrome.H });
    const layers = async (m) => page.evaluate((k) => window.__fp.slice(k).filter((p) => p[0] === "layer").map((p) => JSON.parse(p[1])), m);
    const firstLayer = (await layers(0))[0];
    let lm = await page.evaluate(() => window.__fp.length);
    await page.evaluate(() => document.getElementById("dlg-about").showModal());
    await sleep(200);
    const dlgOn = await layers(lm);
    lm = await page.evaluate(() => window.__fp.length);
    await page.evaluate(() => document.getElementById("dlg-about").close());
    await sleep(200);
    const dlgOff = await layers(lm);
    lm = await page.evaluate(() => window.__fp.length);
    await page.evaluate(() => document.getElementById("btn-more").click());
    await sleep(200);
    const menuOn = await layers(lm);
    lm = await page.evaluate(() => window.__fp.length);
    // the page's menu is hidden under the frame (overlays.js) and can't take Escape: native dismisses it as the frame does
    await page.evaluate(() => { const m = document.querySelector(".menu"); if (m) window.__shellMenu(m.dataset.nref, null); });
    await sleep(200);
    const menuOff = await layers(lm);
    const is = (a, d, m) => a.length > 0 && a[a.length - 1].dialog === d && a[a.length - 1].menu === m;
    check(`${L}: layer posts`, firstLayer?.dialog === false && firstLayer?.menu === false && is(dlgOn, true, false) && is(dlgOff, false, false) && is(menuOn, false, true) && is(menuOff, false, false),
      { firstLayer, dlgOn, dlgOff, menuOn, menuOff });
    // 2c: overlays.js draws the page's menus, dialogs and toasts natively; 2d adds the pad and the page sorter. The
    // sealer stays the page's (its password fields would be plain text fields: panel.js doesn't say a field is a password)
    const MIRROR = ["dlg-save", "dlg-move", "dlg-text", "dlg-form", "dlg-many", "dlg-verify", "dlg-hidden", "dlg-about", "dlg-licenses", "dlg-find", "dlg-kit", "dlg-draw", "dlg-pages"];
    const ov = await page.evaluate(() => ({ loaded: window.__frameOverlays === true, mirror: [...(window.__frameConfig?.mirror || [])].sort() }));
    check(`${L}: the adapter mirrors the signature pad and the page sorter; dlg-sealer stays the page's`,
      ov.loaded && JSON.stringify(ov.mirror) === JSON.stringify([...MIRROR].sort()), ov);
    const dlgs = await page.evaluate(async () => {
      const pause = () => new Promise((r) => setTimeout(r, 500)); // the page animates a dialog in
      const look = (id) => { const d = document.getElementById(id); return { open: d.open, inert: d.inert, opacity: getComputedStyle(d).opacity }; };
      window.__pdfe.openAbout(); await pause();
      const about = look("dlg-about"); document.getElementById("dlg-about").close();
      document.getElementById("dlg-sealer").showModal(); await pause();
      const sealer = look("dlg-sealer"); document.getElementById("dlg-sealer").close();
      return { about, sealer };
    });
    check(`${L}: a mirrored dialog is inert and see-through; dlg-sealer is the page's own`,
      dlgs.about.open && dlgs.about.inert === true && dlgs.about.opacity === "0" && dlgs.sealer.open && !dlgs.sealer.inert && dlgs.sealer.opacity === "1", dlgs);
    // 2d: the pad is a node of the mirrored dialog, with the canvas's ref and its size in CSS pixels
    const padPost = await page.evaluate(async () => {
      const k = window.__fp.length;
      document.getElementById("dlg-draw").showModal(); await new Promise((r) => setTimeout(r, 600));
      const posts = window.__fp.slice(k).filter((p) => p[0] === "dialog" && p[1].includes('"id":"dlg-draw"')).map((p) => JSON.parse(p[1]));
      document.getElementById("dlg-draw").close(); await new Promise((r) => setTimeout(r, 300));
      const find = (ns) => { for (const n of ns || []) { if (n?.t === "pad") return n; const m = find(n?.items); if (m) return m; } return null; };
      const last = posts.pop();
      const pad = last ? find(last.body) || find(last.nodes) : null;
      return { posted: !!last, pad: pad && { ref: pad.ref, num: pad.num, max: pad.max } };
    });
    check(`${L}: the pad is a node in the mirrored dialog`, padPost.posted && !!padPost.pad?.ref && padPost.pad.num > 0 && padPost.pad.max > 0, padPost);
    // 파일 크기 in the save sheet is a seg of three, opened with 더 보기
    const sizePost = await page.evaluate(async () => {
      const k = window.__fp.length;
      document.getElementById("save-more").open = true;
      document.getElementById("dlg-save").showModal(); await new Promise((r) => setTimeout(r, 600));
      const posts = window.__fp.slice(k).filter((p) => p[0] === "dialog" && p[1].includes('"id":"dlg-save"')).map((p) => JSON.parse(p[1]));
      document.getElementById("dlg-save").close(); await new Promise((r) => setTimeout(r, 300));
      const segs = [], walk = (ns) => { for (const n of ns || []) { if (n?.t === "seg") segs.push(n); walk(n?.items); walk(n?.body); walk(n?.nodes); } };
      const last = posts.pop(); if (last) { walk(last.body); walk(last.nodes); }
      return { posted: !!last, segs: segs.map((g) => g.items.map((i) => i.label)) };
    });
    check(`${L}: the save sheet mirrors 파일 크기`, sizePost.posted && sizePost.segs.some((g) => g.length === 3 && g.join() === "As is,Medium,Small"), sizePost);
    const ovPosts = await page.evaluate(async () => {
      const pause = () => new Promise((r) => setTimeout(r, 200));
      const k = window.__fp.length, since = (n) => window.__fp.slice(k).filter((p) => p[0] === n).map((p) => p[1]);
      document.getElementById("btn-more").click(); await pause();
      const menu = since("menu").map((v) => JSON.parse(v)).pop() || null;
      if (menu) window.__shellMenu(menu.ref, null);
      await pause();
      window.__pdfe.openAbout(); await pause();
      const opened = since("dialog").some((v) => v.includes('"id":"dlg-about"'));
      document.getElementById("dlg-about").close(); await pause();
      const closed = since("dialog").pop() === "null";
      const t = document.createElement("div"); t.className = "toast"; t.innerHTML = "<span>probe</span>";
      document.getElementById("toasts").append(t); await pause();
      const toast = since("toast").some((v) => JSON.parse(v).some((x) => x.text === "probe"));
      t.remove(); await pause();
      return { menuItems: menu ? menu.items.filter((i) => i.label).length : 0, menuGone: !document.querySelector(".menu"), opened, closed, toast };
    });
    check(`${L}: menus, dialogs and toasts post through framePost`,
      ovPosts.menuItems > 0 && ovPosts.menuGone && ovPosts.opened && ovPosts.closed && ovPosts.toast, ovPosts);
    // every mirrored dialog the page has is inert: TalkBack reads the native sheet, not the see-through web copy
    const inertAll = await page.evaluate((ids) => ids.map((id) => [id, document.getElementById(id)?.inert ?? null]), MIRROR);
    check(`${L}: every mirrored dialog is inert`, inertAll.every(([, v]) => v === true), inertAll);
    // native's presses and Back go through the adapter: a control in a dialog acts only while that dialog is open (a
    // second tap on a closing sheet's button must not reach the page again); outside dialogs, only while none is open.
    // Back on a dialog sheet is the page's Back (a menu in it first, the sealer's views), not the dialog's cancel
    const acts = await page.evaluate(async () => {
      const pause = () => new Promise((r) => setTimeout(r, 300));
      const K = window.__shellKit, about = document.getElementById("dlg-about");
      const btn = about.querySelector(".dlg-foot button"), more = document.getElementById("btn-more");
      const ref = K.R(btn), mref = K.R(more);
      let clicks = 0, mores = 0;
      btn.addEventListener("click", () => clicks++); more.addEventListener("click", () => mores++);
      window.__pdfe.openAbout(); await pause();
      const outsideWhileOpen = (window.__frameAct?.(mref, "click"), mores);
      window.__frameAct?.(ref, "click"); await pause();
      const closedByIt = clicks === 1 && !about.open;
      window.__frameAct?.(ref, "click"); await pause();
      const again = clicks;
      // Back: a menu opened over the dialog closes first, then the dialog; Back for a dialog that isn't open does nothing
      window.__pdfe.openAbout(); await pause();
      more.click(); await pause();
      const menuUp = !!document.querySelector("body > .menu");
      window.__frameBack?.("dlg-about"); await pause();
      const afterOne = { menu: !!document.querySelector("body > .menu"), about: about.open };
      window.__frameBack?.("dlg-about"); await pause();
      const afterTwo = about.open;
      const view = window.__pdfe.S.view;
      window.__frameBack?.("dlg-about"); await pause();
      return { outsideWhileOpen, closedByIt, again, menuUp, afterOne, afterTwo, stayed: window.__pdfe.S.view === view };
    });
    check(`${L}: a press acts only where the page would take it`, acts.outsideWhileOpen === 0 && acts.closedByIt && acts.again === 1, acts);
    check(`${L}: Back on a dialog sheet is the page's Back`, acts.menuUp && !acts.afterOne.menu && acts.afterOne.about && !acts.afterTwo && acts.stayed, acts);
    const onScreen = await page.evaluate(async () => {
      document.documentElement.classList.remove("native-chrome");
      window.__pdfe.openSheet("home"); await new Promise((r) => setTimeout(r, 400));
      const l = document.getElementById("home-side").getBoundingClientRect().left; window.__pdfe.closeSheet();
      return { left: l, inert: ["ed-side", "home-side"].map((id) => document.getElementById(id).inert) };
    });
    check(`${L}: without native-chrome the sheet opens on screen, not inert`, onScreen.left >= 0 && !onScreen.inert.some(Boolean), onScreen);
    check(`${L}: no page errors`, errors.length === 0, errors);
  } finally {
    await ctx.close();
  }
  ({ ctx, page, errors } = await androidAdapterPage(browser));
  try {
    await page.evaluate(() => { window.__calls = 0; window.__androidFrame({ nativeFrame: true, framePost: () => (window.__calls++, Promise.reject(new Error("bridge gone"))) }); });
    await sleep(1500);
    const calls = await page.evaluate(() => window.__calls);
    check(`${L}: a rejecting bridge doesn't loop`, calls > 0 && calls < 50 && errors.length === 0, { calls, errors });
  } finally {
    await ctx.close();
  }
}

// the frame injects at document start: the scripts wait for the page instead of failing
async function runAtStart(browser) {
  console.log("\n== desktop, injected at document start ==");
  const { ctx, page, errors } = await newPage(browser, "desktop", true);
  try {
    const st = await last(page, "state", 0);
    const p = await last(page, "panel", 0);
    check("works when injected at document start", !!st && !!p, { state: !!st, panel: !!p });
    check("document start: no page errors", errors.length === 0, errors);
  } finally {
    await ctx.close();
  }
}

const home = await makeHome();
let srv, browser;
try {
  srv = await startServer(home);
  browser = await chromium.launch({ headless: !argv.includes("--headed"), executablePath: chromiumPath() });
  for (const l of LAYOUTS) await run(l, browser).catch((e) => check(`${l}: ran to the end`, false, String(e).split("\n")[0]));
  for (const l of LAYOUTS) await runPicker(l, browser).catch((e) => check(`${l}: picker ran to the end`, false, String(e).split("\n")[0]));
  if (LAYOUTS.includes("android")) await runAndroidAdapter(browser).catch((e) => check("android adapter: ran to the end", false, String(e).split("\n")[0]));
  if (LAYOUTS.includes("desktop")) await runAtStart(browser).catch((e) => check("document start: ran to the end", false, String(e).split("\n")[0]));
} finally {
  await browser?.close();
  srv?.kill();
  fs.rmSync(home, { recursive: true, force: true });
}
console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
