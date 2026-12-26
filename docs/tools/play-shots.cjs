// Google Play listing graphics for 2.1: screenshots of the real Android app, framed with a caption on the Sealworks
// navy background.
//   1. mobile/scripts/play-shots.mjs   captures docs/tools/out/play-<l>/<kind>-<scene>.png (an emulator, or a phone
//      with a debug build of its own; the app's examples and made-up documents; the system's bars cropped off)
//   2. node play-shots.cjs en|ko       frames them (run from docs/tools)
// Writes mobile/store/play/ (24-bit PNG, no alpha):
//   phone-<l>-1-scan      1080x1920  the scan's check screen: a photographed agreement, flattened
//   phone-<l>-2-steps                the first screen, one job a row
//   phone-<l>-3-sign                 a signature on the place the app found
//   phone-<l>-4-cover                the numbers found in a form, covered
//   phone-<l>-5-ganin                the lease in the editor: signatures, stamps and the 간인 on the page edge (en: initials)
//   phone-<l>-6-idcopy               the ID copy: the cover box and the pattern
//   phone-<l>-7-receipts             four receipt photos on one page
//   phone-<l>-8-verify               Verify seal on the sealed agreement: "Seal intact"
//   tablet-<l>-*          1440x2560  5, 6 and 7 on a tablet (an emulator only; the numbers follow the phone's)
//   feature-<l>           1024x500   the app icon (docs/brand/sealworks-icon.svg), name, line, and the phone sign shot
const fs = require("fs");
const path = require("path");
const sharp = require("sharp");
const { ROOT, OUT, LANG, launch } = require("./lib.cjs");

const DEST = path.join(ROOT, "mobile", "store", "play");
const RAW = path.join(OUT, "play-" + LANG);
// canvas, caption box, and the device: its top, bottom margin and bezel; its width follows the capture's shape so the
// whole screen shows, from the top bar to the mode bar
const FRAME = {
  phone: { W: 1080, H: 1920, pad: 80, top: 120, h1: 70, sub: 38, dev: { y: 330, bottom: 64, r: 60, bezel: 16 } },
  tablet: { W: 1440, H: 2560, pad: 112, top: 160, h1: 92, sub: 46, dev: { y: 440, bottom: 80, r: 64, bezel: 18 } },
};

// Captions: Korean in 해요체, one short sentence each, no Hanja; English mirrors it.
const TXT = {
  ko: {
    phone: {
      "1-scan": ["종이를 찍으면 바로 PDF", "종이를 찾아서 반듯하게 펴 줘요"],
      "2-steps": ["할 일만 고르세요", "나머지는 한 단계씩 물어봐요"],
      "3-sign": ["서명할 자리를 찾아 줘요", "맞으면 누르고, 아니면 끌어서 옮겨요"],
      "4-cover": ["보내기 전에 번호 가리기", "주민등록번호와 카드번호를 찾아 줘요"],
      "5-ganin": ["계약서 간인, 출력 없이", "서명과 도장을 넣고 모든 쪽에 간인까지 찍어요"],
      "6-idcopy": ["신분증 사본도 안전하게", "번호를 가리고 받는 곳을 적어 넣어요"],
      "7-receipts": ["영수증 네 장을 한 쪽에", "사진을 A4 한 쪽에 2장, 4장, 6장씩 모아요"],
      "8-verify": ["봉인하면 고친 티가 나요", "봉인 확인으로 바뀌었는지 바로 알 수 있어요"],
    },
    feature: ["스캔부터 서명·가리기까지", "가입 없이, 파일은 기기 밖으로 나가지 않아요"],
  },
  en: {
    phone: {
      "1-scan": ["From paper to PDF", "Finds the page and straightens it."],
      "2-steps": ["Pick what you need to do", "Sealworks takes it one step at a time."],
      "3-sign": ["Finds where to sign", "Tap to confirm, or drag it somewhere else."],
      "4-cover": ["Cover numbers before you send", "Finds ID and card numbers for you."],
      "5-ganin": ["Sign a lease, no printer", "Sign, stamp and initial every page."],
      "6-idcopy": ["A safer copy of your ID", "Number covered, recipient written across it."],
      "7-receipts": ["Four receipts on one page", "Put 2, 4 or 6 photos on an A4 page."],
      "8-verify": ["A seal shows any later change", "Verify seal tells you in seconds."],
    },
    feature: ["Scan, sign and redact PDFs", "No account. Your files stay on your device."],
  },
}[LANG];
TXT.tablet = TXT.phone;

// ---------- compose ----------
const FONTS = (() => {
  for (const d of ["desktop", "mobile"]) {
    const p = path.join(ROOT, d, "node_modules", "@fontsource", "ibm-plex-sans-kr");
    if (fs.existsSync(path.join(p, "700.css"))) return ["400", "500", "700"].map((w) => `<link rel="stylesheet" href="file://${p}/${w}.css">`).join("");
  }
  return '<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=IBM+Plex+Sans+KR:wght@400;500;700&display=block">';
})();
const ICON = "file://" + path.join(ROOT, "docs", "brand", "sealworks-icon.svg");
const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
const BG = "linear-gradient(168deg, #22328a 0%, #18246a 42%, #0e1540 100%)";
const BASE_CSS = `* { box-sizing: border-box; margin: 0; } html, body { background: #0e1540; }
body { font-family: "IBM Plex Sans KR", "Apple SD Gothic Neo", sans-serif; -webkit-font-smoothing: antialiased; word-break: keep-all; }
.c { position: relative; overflow: hidden; background: ${BG}; }
.c::before { content: ""; position: absolute; inset: 0; background: radial-gradient(1200px 700px at 20% -10%, rgba(120,150,255,.22), transparent 60%); }
h1 { position: relative; color: #fff; font-weight: 700; letter-spacing: -0.01em; line-height: 1.15; white-space: nowrap; }
p.sub { position: relative; color: #c6cff3; font-weight: 400; line-height: 1.35; white-space: nowrap; }
.dev { position: absolute; background: #0a0e1e; box-shadow: 0 0 0 2px #2b3570 inset, 0 40px 90px rgba(3, 6, 24, .55); }
.scr { position: absolute; overflow: hidden; background: #fff; }
.scr img { display: block; width: 100%; }`;
// shrink a caption line until it fits its width
const FIT = `<script>document.fonts.ready.then(() => { for (const e of document.querySelectorAll("[data-fit]")) { let s = parseFloat(getComputedStyle(e).fontSize); while (e.scrollWidth > e.clientWidth && s > 10) e.style.fontSize = (s -= 1) + "px"; } document.body.dataset.ready = 1; });</script>`;

function framed(kind, img, ratio, [h1, sub]) {
  const F = FRAME[kind], d = F.dev, dh = F.H - d.y - d.bottom, sh = dh - 2 * d.bezel, sw = Math.round(sh / ratio), dw = sw + 2 * d.bezel, dx = Math.round((F.W - dw) / 2);
  return { W: F.W, H: F.H, sw, html: `<div class="c" style="width:${F.W}px;height:${F.H}px">
  <h1 data-fit style="margin:${F.top}px ${F.pad}px 0;font-size:${F.h1}px;overflow:hidden;text-align:center">${esc(h1)}</h1>
  <p class="sub" data-fit style="margin:${Math.round(F.h1 * 0.36)}px ${F.pad}px 0;font-size:${F.sub}px;overflow:hidden;text-align:center">${esc(sub)}</p>
  <div class="dev" style="left:${dx}px;top:${d.y}px;width:${dw}px;height:${dh}px;border-radius:${d.r}px"></div>
  <div class="scr" style="left:${dx + d.bezel}px;top:${d.y + d.bezel}px;width:${sw}px;height:${sh}px;border-radius:${d.r - d.bezel}px"><img src="${img}"></div>
</div>` };
}

function feature(img, [line, sub]) {
  return { W: 1024, H: 500, html: `<div class="c" style="width:1024px;height:500px">
  <img src="${ICON}" style="position:absolute;left:72px;top:92px;width:124px;height:124px;filter:drop-shadow(0 12px 24px rgba(0,0,0,.35))">
  <h1 style="position:absolute;left:72px;top:236px;font-size:72px;line-height:1;letter-spacing:-0.02em">Sealworks</h1>
  <p class="sub" data-fit style="position:absolute;left:72px;top:330px;width:520px;font-size:32px;color:#fff;font-weight:500;overflow:hidden">${esc(line)}</p>
  <p class="sub" data-fit style="position:absolute;left:72px;top:384px;width:520px;font-size:21px;overflow:hidden">${esc(sub)}</p>
  <div style="position:absolute;left:640px;top:58px;width:336px;height:682px;transform:rotate(-7deg);transform-origin:50% 0">
    <div class="dev" style="left:0;top:0;width:336px;height:682px;border-radius:40px"></div>
    <div class="scr" style="left:10px;top:10px;width:316px;height:662px;border-radius:30px"><img src="${img}"></div>
  </div>
</div>` };
}

async function render(browser, spec, dest, scale = 1) {
  fs.mkdirSync(RAW, { recursive: true });
  const html = path.join(RAW, path.basename(dest, ".png") + ".html");
  fs.writeFileSync(html, `<!doctype html><meta charset="utf-8">${FONTS}<style>${BASE_CSS}</style><body>${spec.html}${FIT}</body>`);
  const ctx = await browser.newContext({ viewport: { width: spec.W, height: spec.H }, deviceScaleFactor: scale });
  const p = await ctx.newPage();
  await p.goto("file://" + html, { waitUntil: "networkidle" });
  await p.waitForFunction(() => document.body.dataset.ready === "1");
  const ok = await p.evaluate(() => [...document.fonts].some((f) => f.family.replace(/"/g, "") === "IBM Plex Sans KR" && f.status === "loaded"));
  if (!ok) throw new Error("IBM Plex Sans KR did not load for the captions");
  await p.waitForTimeout(200);
  const png = await p.locator(".c").screenshot();
  await ctx.close();
  await sharp(png).resize(spec.W, spec.H, { kernel: "lanczos3" }).flatten({ background: "#0e1540" }).removeAlpha().toColorspace("srgb").png({ compressionLevel: 9 }).toFile(dest);
  const m = await sharp(dest).metadata();
  if (m.width !== spec.W || m.height !== spec.H || m.hasAlpha) throw new Error(`${dest}: ${m.width}x${m.height} alpha ${m.hasAlpha}`);
  console.log(`${path.relative(ROOT, dest)}  ${m.width}x${m.height}  ${(fs.statSync(dest).size / 1024).toFixed(0)} KB`);
}

// the raw capture scaled to the frame's screen width (Lanczos), as a file the caption page can load
async function screenImage(file, width) {
  const out = file.replace(/\.png$/, `.${width}.png`);
  await sharp(file).resize({ width, kernel: "lanczos3" }).png().toFile(out);
  return "file://" + out;
}

(async () => {
  fs.mkdirSync(DEST, { recursive: true });
  const shots = Object.fromEntries(fs.readdirSync(RAW).filter((f) => /^(phone|tablet)-\d-[a-z]+\.png$/.test(f)).map((f) => [f.slice(0, -4), path.join(RAW, f)]));
  if (!shots["phone-3-sign"]) throw new Error(`no captures in ${RAW}: run mobile/scripts/play-shots.mjs first`);
  const browser = await launch();
  for (const [key, file] of Object.entries(shots)) {
    const [kind, ...rest] = key.split("-"), scene = rest.join("-");
    if (!TXT[kind][scene]) throw new Error(`no caption for ${key}`);
    const m = await sharp(file).metadata(), spec = framed(kind, "", m.height / m.width, TXT[kind][scene]);
    const img = await screenImage(file, spec.sw);
    await render(browser, framed(kind, img, m.height / m.width, TXT[kind][scene]), path.join(DEST, `${kind}-${LANG}-${scene}.png`));
  }
  await render(browser, feature(await screenImage(shots["phone-3-sign"], 316 * 2), TXT.feature), path.join(DEST, `feature-${LANG}.png`), 2);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
