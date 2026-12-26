// The website's phone pictures (site/assets/phone): four steps of the Android phone app, straight from
// web/pdf-editor.html with the dev server's Android stand-in, and the short scan loop.
//   node docs/tools/phone-shots.mjs [--app <checkout>] [--only steps,scan] [--lang ko,en]
// <checkout> is a checkout with `npm ci` done in desktop/ (default: this one). Needs ffmpeg and cwebp.
// The scan loop is DRAWN, not recorded: a camera has nothing to look at here. Its layout, colours, words and timing
// follow CameraScreen.kt and ScanStrings.kt, and the page says so. Change it when they change.
// Every document, name and number is made up.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { createRequire } from "node:module";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const flag = (n, d) => { const i = process.argv.indexOf(n); return i > 0 ? process.argv[i + 1] : d; };
const APP = path.resolve(flag("--app", ROOT)), DESKTOP = path.join(APP, "desktop");
const ONLY = flag("--only", "steps,scan").split(","), LANGS = flag("--lang", "ko,en").split(",");
const { chromium } = createRequire(path.join(DESKTOP, "package.json"))("playwright");
const { startDevServer } = await import(pathToFileURL(path.join(DESKTOP, "test/support/dev-server.mjs")));
const OUT = path.join(ROOT, "site", "assets", "phone");
const W = 412, H = 864, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
fs.mkdirSync(OUT, { recursive: true });

/* ---------- the documents ---------- */
const DOC_CSS = `@page{size:A4;margin:0}*{box-sizing:border-box}body{margin:0;font:15px/1.75 Helvetica,AppleGothic,sans-serif;color:#1b1d24;background:#fff}
.p{width:794px;height:1122px;padding:76px 78px;break-after:page;position:relative}.p:last-child{break-after:auto}
h1{font-size:30px;text-align:center;margin:0 0 34px;letter-spacing:.02em}h2{font-size:17px;margin:24px 0 4px}p{margin:0 0 6px}
table{width:100%;border-collapse:collapse;margin:0 0 20px}td{border:1px solid #555;padding:9px 13px}td:first-child{width:29%;background:#f0f2f6}
.s{margin-top:44px;font-size:17px;line-height:2.8}`;
const rows = (r) => `<table>${r.map(([a, b]) => `<tr><td>${a}</td><td>${b}</td></tr>`).join("")}</table>`;
const terms = (l) => l.map(([h, b]) => `<h2>${h}</h2><p>${b}</p>`).join("");
const T = {
  ko: {
    form: ["입주 신청서", `<div class=p><h1>입주 신청서</h1>${rows([["신청인", "홍길동"], ["주민등록번호", "900101-1234567"], ["연락처", "010-0000-0000"], ["희망 호실", "새솔빌라 201호"], ["입주 희망일", "2027년 1월 15일"]])}${terms([["신청 내용", "위 호실에 입주하기를 신청하며, 적은 내용이 사실과 다르지 않음을 확인합니다."], ["제출 서류", "신분증 사본 1부, 재직증명서 1부"], ["안내", "제출한 서류는 입주 심사에만 쓰고, 심사가 끝나면 돌려드립니다."]])}</div>`],
    deal: ["용역계약서", `<div class=p><h1>용역 계약서</h1><p>의뢰인 한빛상사와 작업자 홍길동은 아래와 같이 계약합니다.</p>${terms([["제1조 (작업 내용)", "작업자는 의뢰인의 제품 안내서 디자인을 맡아 완성한다."], ["제2조 (기간)", "2027년 1월 4일부터 2027년 2월 26일까지로 한다."], ["제3조 (대금)", "작업 대금은 3,000,000원으로 하고, 납품한 날부터 14일 안에 지급한다."], ["제4조 (수정)", "수정은 두 번까지 대금에 포함한다. 그 뒤의 수정은 따로 정한다."], ["제5조 (비밀 유지)", "양쪽은 이 계약으로 알게 된 내용을 다른 사람에게 알리지 않는다."], ["제6조 (권리)", "대금을 모두 지급하면 완성본을 쓸 권리는 의뢰인에게 있다."]])}</div><div class=p>${terms([["제7조 (해지)", "한쪽이 계약을 지키지 않으면 상대방은 글로 알리고 계약을 끝낼 수 있다."], ["제8조 (그 밖의 일)", "이 계약에 없는 내용은 서로 의논해서 정한다."]])}<p style="margin-top:34px">계약서 두 부를 만들어 서명한 뒤 한 부씩 보관한다.</p><p style="margin-top:22px">2026년 12월 22일</p><div class=s>작업자 서명: ____________________</div></div>`],
    seen: "홍길동", search: "종이를 비춰 주세요", hold: "그대로 잠깐만요", shot: "찍었어요", next: "다음 쪽을 비춰 주세요", done: "완료", auto: "자동", manual: "수동", saved: "용역계약서_서명.pdf",
  },
  en: {
    form: ["Payment form", `<div class=p><h1>Payment authorization</h1>${rows([["Name", "Jordan Lee"], ["Card number", "4242 4242 4242 4242"], ["Phone", "555-0100"], ["Amount", "$480.00"], ["Date", "January 15, 2027"]])}${terms([["Authorization", "I authorize Northwind Studio to charge the card above once, for the amount shown."], ["What it is for", "Deposit for the room at 48 Maple Street, held until the move-in date."], ["Keeping this form", "The form is used for this payment only and returned when the payment has cleared."]])}</div>`],
    deal: ["Service agreement", `<div class=p><h1>Service agreement</h1><p>This agreement is between Brightline Goods (the client) and Jordan Lee (the designer).</p>${terms([["1. The work", "The designer creates and delivers a product guide for the client."], ["2. Dates", "Work starts on January 4, 2027 and ends on February 26, 2027."], ["3. Payment", "The fee is $3,000, paid within 14 days of delivery."], ["4. Changes", "Two rounds of changes are included. Further changes are agreed separately."], ["5. Confidentiality", "Neither party shares what it learns through this agreement."], ["6. Rights", "Once the fee is paid in full, the client may use the finished work."]])}</div><div class=p>${terms([["7. Ending the agreement", "If one party breaks the agreement, the other may end it in writing."], ["8. Anything else", "The parties settle anything not covered here by talking it over."]])}<p style="margin-top:34px">Each party keeps one signed copy.</p><p style="margin-top:22px">December 22, 2026</p><div class=s>Signature: ______________________________</div></div>`],
    seen: "Jordan Lee", search: "Point at the paper", hold: "Hold still", shot: "Got it", next: "Point at the next page", done: "Done", auto: "Auto", manual: "Manual", saved: "Service agreement_signed.pdf",
  },
};
const html = (body) => `<!doctype html><meta charset=utf-8><style>${DOC_CSS}</style>${body}`;
const webp = (png, name, w) => execFileSync("cwebp", ["-quiet", "-q", "86", "-m", "6", ...(w ? ["-resize", String(w), "0"] : []), png, "-o", path.join(OUT, name)]);

/* ---------- the four steps, from the app itself ---------- */
async function steps(browser, lang, tmp, port) {
  const L = T[lang], home = path.join(tmp, "home-" + lang);
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  const maker = await browser.newPage();
  for (const k of ["form", "deal"]) { await maker.setContent(html(L[k][1])); await maker.pdf({ path: path.join(home, "Documents", L[k][0] + ".pdf"), preferCSSPageSize: true, printBackground: true }); }
  await maker.close();
  const srv = await startDevServer({ root: APP, port, home });
  try {
    const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: lang === "ko" ? "ko-KR" : "en-US", colorScheme: "light", reducedMotion: "reduce" });
    const local = { "pdf.min.js": "pdfjs-dist/build/pdf.min.js", "pdf-lib.min.js": "pdf-lib/dist/pdf-lib.min.js" };
    await ctx.route(/^https?:\/\//, (r) => {
      const u = r.request().url(); if (u.startsWith(`http://localhost:${port}/`)) return r.continue();
      const f = Object.keys(local).find((k) => u.endsWith("/" + k));
      return f ? r.fulfill({ path: path.join(DESKTOP, "node_modules", local[f]), contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } }) : r.abort();
    });
    const page = await ctx.newPage();
    await page.goto(`http://localhost:${port}/?desktop=1&standalone=1&sandboxed=1&os=android&mobile=1`);
    await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfeScan, null, { timeout: 20000 });
    await page.evaluate(() => { const D = window.__pdfe.S.desktop; D.scanPages = async () => []; window.__pdfeScan.sync(); });
    const until = (s) => page.waitForFunction((x) => { const F = window.__pdfe.FLOW; return !F.busy && F.step === x && !F.acting; }, s, { timeout: 15000 });
    const shot = async (n) => { await sleep(500); const f = path.join(tmp, `${n}-${lang}.png`); await page.screenshot({ path: f }); webp(f, `${n}-${lang}.webp`, 660); };
    const open = async (name) => {
      await page.evaluate((n) => window.__shimOpenFile(`~/Documents/${n}.pdf`), name);
      await page.waitForFunction((n) => { const { FLOW, S } = window.__pdfe; return S.doc?.name === n + ".pdf" && FLOW.step === "next" && FLOW.d.looked; }, name, { timeout: 15000 });
    };
    await until("home"); await shot("home");
    await open(L.form[0]); await shot("cover");
    await page.evaluate(async () => { // a signature as the Library keeps it
      const c = document.createElement("canvas"); c.width = 520; c.height = 190; const g = c.getContext("2d");
      g.strokeStyle = "#1d3fb8"; g.lineWidth = 7; g.lineCap = g.lineJoin = "round"; g.beginPath(); g.moveTo(40, 60);
      for (const b of [[90, 30, 110, 40, 84, 96], [66, 140, 40, 160, 34, 134], [30, 104, 120, 78, 150, 100], [172, 116, 140, 150, 164, 142], [196, 130, 190, 84, 214, 92], [234, 100, 206, 148, 232, 140], [262, 128, 266, 50, 292, 28], [310, 14, 296, 96, 286, 146], [282, 164, 320, 82, 346, 96], [366, 108, 330, 146, 356, 142], [392, 134, 420, 88, 490, 70]]) g.bezierCurveTo(...b);
      g.stroke(); g.beginPath(); g.moveTo(60, 170); g.quadraticCurveTo(260, 140, 470, 156); g.stroke();
      await window.__pdfe.addToLibrary(await window.__pdfe.makeAssetFromSource(c.toDataURL(), { kind: "draw", name: "sig" }));
    });
    await open(L.deal[0]); await page.tap("#fl-cta"); await until("sign.pick"); await page.tap(".fl-tile"); await until("sign.place"); await shot("sign");
    await page.tap("#fl-cta"); await until("save.name");
    await page.evaluate((n) => { window.__shimSaveNext = `~/Downloads/${n}`; }, L.saved);
    await page.tap("#fl-cta"); await until("save.done"); await shot("saved");
    await ctx.close();
  } finally { srv.kill(); }
}

/* ---------- the scan loop, drawn ---------- */
const FPS = 25, LEN = 8;
function sceneHtml(L, pages) {
  const top = 56, fh = Math.round(W * 4 / 3);
  return `<!doctype html><meta charset=utf-8><style>
*{box-sizing:border-box}body{margin:0;width:${W}px;height:${H}px;background:#000;color:#fff;overflow:hidden;font-family:"Apple SD Gothic Neo",Roboto,Helvetica,sans-serif}
#f{position:absolute;left:0;top:${top}px;width:${W}px;height:${fh}px;overflow:hidden;background:#8d7660}
#desk{position:absolute;inset:-60px;background:radial-gradient(120% 90% at 28% 12%,rgba(255,240,215,.42),transparent 60%),radial-gradient(90% 80% at 90% 100%,rgba(20,10,4,.42),transparent 70%),repeating-linear-gradient(91deg,rgba(60,34,16,.10) 0 2px,transparent 2px 9px,rgba(60,34,16,.06) 9px 11px,transparent 11px 23px),linear-gradient(94deg,#a98663,#9b7753 45%,#a57f5b)}
.pg{position:absolute;left:0;top:0;transform-origin:0 0;filter:drop-shadow(0 6px 9px rgba(20,10,0,.42))}
svg{position:absolute;left:0;top:0;overflow:visible}#dark{position:absolute;inset:0;background:#000;opacity:0}
#line{position:absolute;top:${top + fh + 12}px;left:0;right:0;text-align:center}#line span{display:inline-block;background:rgba(255,255,255,.15);border-radius:24px;padding:9px 18px;font-size:16px;line-height:22px;font-weight:500}
#sh{position:absolute;left:${W / 2 - 40}px;top:${top + fh + 78}px}#ph{position:absolute;left:67px;top:${top + fh + 104}px}
#th{position:absolute;left:316px;top:${top + fh + 68}px;width:64px;text-align:center}#th .im{position:relative;width:36px;height:48px;margin:6px auto 12px}#th img{width:36px;height:48px;object-fit:cover;border-radius:6px;border:1.5px solid #fff;background:#fff}
#n{position:absolute;top:-6px;right:-12px;min-width:20px;border-radius:50px;background:#4f74ff;font:700 12px/19px Helvetica;padding:0 6px}#dn{display:inline-block;background:#fff;color:#000;border-radius:50px;padding:5px 14px;font-size:15px;line-height:20px;font-weight:700;white-space:nowrap}
#au{position:absolute;top:${top + fh + 170}px;left:0;right:0;display:flex;justify-content:center;gap:4px;font-size:14px;line-height:20px}#au b,#au i{font-style:normal;padding:5px 12px;border-radius:50px}#au b{background:rgba(255,255,255,.15)}#au i{opacity:.7}
.ic{position:absolute;top:16px;fill:none;stroke:#fff;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}#fly{position:absolute;left:0;top:0;transform-origin:0 0}
</style><div id=f><div id=desk></div><img class=pg id=p0 src="${pages[0]}" width=794 height=1123><img class=pg id=p1 src="${pages[1]}" width=794 height=1123><svg width=${W} height=${fh}><path id=o stroke="#4f74ff" stroke-width=2.5 stroke-linejoin=round fill="#4f74ff" fill-opacity=.28 /></svg><div id=dark></div></div>
<svg class=ic style="left:16px" width=24 height=24><path d="M6 6l12 12M18 6L6 18"/></svg><svg class=ic style="left:${W - 40}px" width=24 height=24><path d="M8 3h8v4l-2 3v10h-4V10L8 7zM8 6h8M12 12v2"/></svg>
<div id=line><span></span></div><svg id=ph width=28 height=28 viewBox="0 0 24 24" fill=none stroke=#fff stroke-width=1.8 stroke-linejoin=round><rect x=3.5 y=3.5 width=17 height=17 rx=1.5 /><path d="M6 17l4-5 3 3.5 2-2.5 3.5 4z"/></svg>
<svg id=sh width=80 height=80><circle cx=40 cy=40 r=36.5 fill=none stroke="#fff" stroke-opacity=.45 stroke-width=5 /><circle cx=40 cy=40 r=30 fill=#fff /><circle id=r cx=40 cy=40 r=36.5 fill=none stroke=#4f74ff stroke-width=5 stroke-linecap=round transform="rotate(-90 40 40)" stroke-dasharray=229.4 /></svg>
<div id=th><div class=im><img id=ti><span id=n></span></div><span id=dn>${L.done}</span></div><div id=au><b>${L.auto}</b><i>${L.manual}</i></div><img id=fly width=794 height=1123>
<script>
const $=(i)=>document.getElementById(i),cl=(x)=>Math.max(0,Math.min(1,x)),ea=(x)=>{x=cl(x);return x*x*(3-2*x)},mix=(a,b,k)=>a+(b-a)*k,L=${JSON.stringify({ search: L.search, hold: L.hold, shot: L.shot, next: L.next })},SRC=[$("p0").src,$("p1").src];
// the page's four corners in the frame, for a hand that is never quite still
const Q=(t,dx,dy,z,r)=>{const s=[[-.5,-.5],[.5,-.5],[.5,.5],[-.5,.5]],w=290*z,h=410*z;return s.map(([x,y])=>{const k=1+y*.13,X=x*w*k,Y=y*h*.97;return[${W / 2}+dx+X*Math.cos(r)-Y*Math.sin(r)+Math.sin(t*1.7)*2.2,${fh / 2}+dy+X*Math.sin(r)+Y*Math.cos(r)+Math.cos(t*1.3)*2]})};
function mat(q,w,h){const[[x0,y0],[x1,y1],[x2,y2],[x3,y3]]=q,dx1=x1-x2,dx2=x3-x2,dx3=x0-x1+x2-x3,dy1=y1-y2,dy2=y3-y2,dy3=y0-y1+y2-y3,d=dx1*dy2-dx2*dy1,g=(dx3*dy2-dx2*dy3)/d,k=(dx1*dy3-dx3*dy1)/d;return"matrix3d("+[(x1-x0+g*x1)/w,(y1-y0+g*y1)/w,0,g/w,(x3-x0+k*x3)/h,(y3-y0+k*y3)/h,0,k/h,0,0,1,0,x0,y0,0,1].join()+")"}
function shotAt(t,s){return{ring:cl((t-(s-1.25))/1.25)*(t<s?1:0),dark:t>=s?.8*(1-cl((t-s)/.26)):0,fly:t>=s&&t<s+.46?ea((t-s)/.46):null}}
window.draw=(t)=>{
 const A=2.7,B=6.1,i0=1-ea(t/1.3),out=ea((t-3.4)/.8),i1=1-ea((t-3.7)/1);
 const q0=Q(t,i0*60-out*470,i0*120-out*40,1-i0*.12,-.05+i0*.09-out*.2),q1=Q(t,i1*430,i1*60,1,.035+i1*.25);
 $("desk").style.transform="translate("+(i0*22+Math.sin(t*1.7)*2.2)+"px,"+(i0*40+Math.cos(t*1.3)*2)+"px)";
 $("p0").style.transform=mat(q0,794,1123);$("p1").style.transform=mat(q1,794,1123);$("p1").style.visibility=t>3.6?"":"hidden";$("p0").style.visibility=out<1?"":"hidden";
 const first=t<A+.12,q=first?q0:q1,a=first?ea((t-1.05)/.25)*(1-ea((t-A)/.12)):ea((t-4.55)/.25)*(1-ea((t-B)/.12));
 $("o").setAttribute("d","M"+q.map(p=>p.map(v=>v.toFixed(2)).join(" ")).join("L")+"Z");$("o").style.opacity=a;
 const s=t<3.5?shotAt(t,A):shotAt(t,B);$("r").style.strokeDashoffset=229.4*(1-s.ring);$("r").style.opacity=s.ring>.01?1:0;$("dark").style.opacity=s.dark;
 const n=t<A+.46?0:t<B+.46?1:2;$("th").style.visibility=n?"":"hidden";if(n){$("ti").src=SRC[n-1];$("n").textContent=n}
 const f=$("fly");if(s.fly===null)f.style.visibility="hidden";else{f.style.visibility="";f.src=SRC[t<3.5?0:1];const k=s.fly,from=t<3.5?q0:q1,to=[[330,${top + fh + 74}],[366,${top + fh + 74}],[366,${top + fh + 122}],[330,${top + fh + 122}]];f.style.transform=mat(from.map((p,i)=>[mix(p[0],to[i][0],k),mix(p[1]+${top},to[i][1],k)]),794,1123);f.style.opacity=Math.min(1,(1-k)*6)}
 $("line").firstChild.textContent=t<1.3?L.search:t<A?L.hold:t<A+.7?L.shot:t<4.8?L.next:t<B?L.hold:t<B+.7?L.shot:L.next;
};
</script>`;
}
async function scan(browser, lang, tmp) {
  const L = T[lang], dir = path.join(tmp, "scan-" + lang); fs.mkdirSync(dir);
  const paper = await browser.newPage({ viewport: { width: 794, height: 1122 }, deviceScaleFactor: 1.5 });
  await paper.setContent(html(L.deal[1])); const pages = [];
  for (const n of [0, 1]) pages.push("data:image/png;base64," + (await paper.locator(".p").nth(n).screenshot()).toString("base64"));
  await paper.close();
  const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1.5 });
  await page.setContent(sceneHtml(L, pages)); await page.waitForFunction(() => [...document.images].filter((i) => i.src).every((i) => i.complete));
  for (let i = 0; i < FPS * LEN; i++) { await page.evaluate((t) => window.draw(t), i / FPS); await page.screenshot({ path: path.join(dir, String(i).padStart(4, "0") + ".png") }); }
  await page.close();
  webp(path.join(dir, String(Math.round(2.4 * FPS)).padStart(4, "0") + ".png"), `scan-${lang}.webp`);
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-framerate", String(FPS), "-i", path.join(dir, "%04d.png"), "-vf", "scale=618:1296", "-c:v", "libx264", "-preset", "slow", "-crf", "25", "-pix_fmt", "yuv420p", "-movflags", "+faststart", path.join(OUT, `scan-${lang}.mp4`)]);
}

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-phone-"));
const browser = await chromium.launch(process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {});
try {
  await Promise.all(LANGS.flatMap((l, i) => [ONLY.includes("steps") && steps(browser, l, tmp, 4760 + i), ONLY.includes("scan") && scan(browser, l, tmp)]).filter(Boolean));
} finally { await browser.close(); fs.rmSync(tmp, { recursive: true, force: true }); }
console.log(fs.readdirSync(OUT).map((f) => `${f} ${(fs.statSync(path.join(OUT, f)).size / 1024).toFixed(0)} KB`).join("\n"));
