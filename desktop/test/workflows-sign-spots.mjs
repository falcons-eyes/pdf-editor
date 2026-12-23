// Where to sign (docs/superpowers/specs/2026-12-22-easy-flow-design.md, B8): findSignSpots(pages?) in
// web/pdf-editor.html, driven in the page with the dev server's stand-in for the desktop app.
//
// Checks:
//   - contracts written as HTML and printed to PDF by the browser (real embedded fonts, table borders, ruled lines): the
//     place each party signs is known from the layout ([data-s="kind,mine"]) and each found box must be on it: a stamp's
//     middle on the (인), a signature's foot on the line or in the blank; nothing else may be found
//   - running text and headings about signing: nothing found
//   - turned pages, empty and filled signature fields, two cues for one place, the page the parties sign on, a page
//     without text (never read here), the words of a scan already read
//   - the app's own example contracts (pictures, so their words are given to the page as a scan's reading would be)
//   - time for a ten-page text PDF, and that a long one yields
//   - desktop.shareFile: the button in the Android save toast, its messages, and that iOS and the desktop stay as they were
//
//   node test/workflows-sign-spots.mjs [--draw]     --draw writes every fixture page with its boxes, not only a few
// Needs what test/workflows-before-send.mjs needs, and a Korean system font. Pictures go to test/out/workflows-sign-spots/.
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { startDevServer } from "./support/dev-server.mjs";
import { easyOff } from "./support/easy.mjs";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const OUT = path.join(DESKTOP, "test", "out", "workflows-sign-spots");
const { chromium } = require("playwright");
const { PDFDocument, StandardFonts, degrees } = require("pdf-lib");
const DRAW_ALL = process.argv.includes("--draw");
const MM = 72 / 25.4, A4 = [595.28, 841.89];

const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` — ${typeof detail === "string" ? detail : JSON.stringify(detail)}` : ""}`);
  return !!ok;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/* ---------- the documents: one .page per page; [data-s="kind,mine"] is where a hand would sign ---------- */
const CSS = `@page{size:A4;margin:0}*{box-sizing:border-box}body{margin:0;font:14px/1.7 "Apple SD Gothic Neo","Malgun Gothic","Noto Sans CJK KR",sans-serif;color:#111}
.page{width:794px;height:1122px;padding:76px;overflow:hidden;break-after:page;position:relative}h1{font-size:26px;text-align:center;margin:0 0 30px}h2{font-size:16px;margin:18px 0 4px}p{margin:0 0 10px}
.ln{display:inline-block;border-bottom:1px solid #111;height:20px;vertical-align:bottom}.gap{display:inline-block;height:20px;vertical-align:bottom}.cols{display:flex;gap:40px}.cols>div{flex:1}
table{border-collapse:collapse;width:100%}td,th{border:1px solid #333;padding:6px 10px;font-weight:400;height:38px}.c{text-align:center}.row{margin:14px 0}`;
const M = (s, kind, mine) => `<span data-s="${kind},${mine}">${s}</span>`;
const PROSE = `<p>제1조 (목적) 이 계약은 “갑”이 “을”에게 맡긴 업무의 범위와 대금을 정하는 것을 목적으로 한다.</p><p>제2조 (기간) 계약 기간은 2026년 12월 1일부터 2027년 2월 28일까지로 하며, 양 당사자가 서면으로 합의하면 연장할 수 있다.</p>`;
const CLOSING = `<p>이 계약을 증명하기 위해 계약서 2부를 작성하여 갑과 을이 서명날인하여 각 1부씩 보관한다.</p><p class="c">2026년 12월 22일</p>`;
const pageOf = (s) => `<div class="page">${s}</div>`;

const DOCS = {
  // the plain contract: names typed, (인) after them
  contract: pageOf(`<h1>용역 계약서</h1>${PROSE}`) + pageOf(`${CLOSING}
    <div class="row">“갑” &nbsp;주식회사 한빛상사<br>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;서울특별시 마포구 망원로 56<br>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;대표이사 김 하 늘 ${M("(인)", "stamp", false)}</div>
    <div class="row">“을” &nbsp;주식회사 새솔디자인<br>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;서울특별시 은평구 진관2로 15<br>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;대표이사 홍 길 동 ${M("(인)", "stamp", true)}</div>`),
  // the line to sign on comes after the mark: underscores for one party, a ruled line for the other, never over the name
  after: pageOf(`<h1>용역 계약서</h1>${PROSE}${CLOSING}<div class="row">근로자: 홍길동 (서명) ${M("____________________", "sign", true)}</div>
    <div class="row" style="margin-top:60px">사업주: 김하늘 (서명) <span class="ln" data-s="sign,false" style="width:190px"></span></div>`),
  // two parties side by side, spaced letters, a blank made of underscores, ( 인 )
  sides: pageOf(`<h1>합의서</h1>${PROSE}${CLOSING}<div class="cols"><div><p>임 대 인</p><p>주&nbsp;&nbsp;소 : 서울특별시 은평구</p><p>성&nbsp;&nbsp;명 : __________ ${M("( 인 )", "stamp", false)}</p></div>
    <div><p>임 차 인</p><p>주&nbsp;&nbsp;소 : 서울특별시 관악구</p><p>성&nbsp;&nbsp;명 : __________ ${M("( 인 )", "stamp", true)}</p></div></div>`),
  oneline: pageOf(`<h1>확인서</h1><p>위 내용을 확인합니다.</p><p>갑 : 김하늘 ${M("(인)", "stamp", false)}<span class="gap" style="width:120px"></span>을 : 홍길동 ${M("(서명)", "sign", true)}</p>`),
  // the employment contract form: a table, 서명 cells beside the names
  table: pageOf(`<h1>표준 근로계약서</h1>${PROSE}<table><tr><td style="width:90px" rowspan="3" class="c">사업주</td><td style="width:110px">사업체명</td><td colspan="2">푸른숲카페</td></tr>
    <tr><td>주소</td><td colspan="2">서울특별시 마포구 망원로 56</td></tr><tr><td>대표자</td><td>이서준</td><td style="width:130px" class="c">${M("(서명)", "sign", false)}</td></tr>
    <tr><td class="c" rowspan="3">근로자</td><td>주소</td><td colspan="2">서울특별시 관악구 봉천로 210</td></tr><tr><td>연락처</td><td colspan="2">010-1234-5678</td></tr><tr><td>성명</td><td>박민지</td><td class="c">${M("(서명)", "sign", true)}</td></tr></table>`),
  cells: pageOf(`<h1>개인정보 수집 동의서</h1><p>위와 같이 개인정보를 수집하고 이용하는 데 동의합니다.</p><table><tr><td style="width:100px" class="c">신청인</td><td style="width:90px" class="c">성명</td><td>최유진</td><td style="width:90px" class="c">서명</td><td style="width:200px" data-s="sign,true"></td></tr></table>`),
  header: pageOf(`<h1>참석자 명단</h1><table><tr><th>번호</th><th>성명</th><th>소속</th><th style="width:170px">서명</th></tr><tr><td class="c">1</td><td>강하은</td><td>디자인팀</td><td data-s="sign,null"></td></tr></table>`),
  // 임 / 대 / 인 down the first column, as a real-estate contract sets it
  vertical: pageOf(`<h1>부동산 임대차 계약서</h1>${CLOSING}<table>${[["임대인", "김하늘", false], ["임차인", "홍길동", true]].map(([r, n, m]) => `<tr><td rowspan="3" class="c" style="width:44px;line-height:2">${[...r].join("<br>")}</td><td style="width:120px" class="c">주 소</td><td colspan="2">서울특별시 은평구 진관2로 15</td></tr>
    <tr><td class="c">주민등록번호</td><td colspan="2">&nbsp;</td></tr><tr><td class="c">성 명</td><td>${n}</td><td class="c" style="width:90px">${M("㊞", "stamp", m)}</td></tr>`).join("")}</table>`),
  // a government form: a wide blank, then (서명 또는 인)
  form: pageOf(`<h1>위임장</h1><p>아래 사람에게 민원서류 발급에 관한 권한을 위임합니다.</p><p style="text-align:right">2026년 12월 22일</p>
    <p style="text-align:right">위임인 <span class="gap" data-s="sign,true" style="width:210px"></span>(서명 또는 인)</p><p style="text-align:right">수임인 <span class="gap" data-s="sign,null" style="width:210px"></span>(서명 또는 인)</p>`),
  labels: pageOf(`<h1>동의서</h1>${PROSE}<p>보호자 성명: 홍길동</p><p>보호자 서명: ${`<span class="ln" data-s="sign,true" style="width:200px"></span>`}</p>`),
  weak: pageOf(`<h1>신청서</h1><p>위와 같이 신청합니다.</p><p>신청인</p><p>성명: <span class="gap" data-s="sign,true" style="width:170px"></span></p>`),
  english: pageOf(`<h1>Services Agreement</h1><p>This agreement is made between Brightline Trading Inc. (“Party A”) and Northwind Design Ltd. (“Party B”).</p><p>Each party has read this agreement and signs it below. The signature of each party is binding.</p>
    <div class="cols"><div><p>LANDLORD</p><p>By: <span class="ln" data-s="sign,false" style="width:210px"></span></p><p>Name: Morgan Avery</p><p>Date: <span class="ln" style="width:150px"></span></p></div><div><p>TENANT</p><p>By: <span class="ln" data-s="sign,true" style="width:210px"></span></p><p>Name: Jordan Lee</p><p>Date: <span class="ln" style="width:150px"></span></p></div></div>`),
  englishText: pageOf(`<h1>Consent Form</h1><p>I have read this form and agree to take part in the program.</p><p>Signature of Applicant: ${M("______________________", "sign", true)} Date: ____________</p><p>Name &amp; Signature: ${M("______________________", "sign", "*")}</p><p>Sign here: ${M("______________________", "sign", "*")}</p>`),
  // the line first, its caption under it
  caption: pageOf(`<h1>Lease</h1><p>Signed in two copies, one kept by each party.</p><div class="cols" style="margin-top:70px"><div><div class="ln" data-s="sign,false" style="width:240px;display:block"></div>Landlord’s Signature</div><div><div class="ln" data-s="sign,true" style="width:240px;display:block"></div>Tenant’s Signature</div></div>`),
  // a party before a ruled line, no word for signing
  roles: pageOf(`<h1>Lease</h1><p>The parties agree to the terms above.</p><div class="row">Landlord <span class="gap" style="width:40px"></span>Morgan Avery <span class="gap" style="width:60px"></span><span class="ln" data-s="sign,false" style="width:200px"></span></div><div class="row">Tenant <span class="gap" style="width:40px"></span>Jordan Lee <span class="gap" style="width:60px"></span><span class="ln" data-s="sign,true" style="width:200px"></span></div>`),
  // near the bottom and the right edge of the paper
  corner: pageOf(`<h1>확약서</h1><p>위 사항을 지킬 것을 확약합니다.</p><div style="position:absolute;right:6px;bottom:4px">근로자 홍길동 ${M("(인)", "stamp", true)}</div>`),
  // one-line ways of writing it
  lines: pageOf([
    `신청인(대표자) 성명 <span class="gap" data-s="sign,true" style="width:190px"></span>(서명 또는 인)`,
    `(갑) 상호 : 한빛상사 대표자 : 김하늘 ${M("(인)", "stamp", false)}<span class="gap" style="width:60px"></span>(을) 상호 : 새솔 대표자 : 홍길동 ${M("(인)", "stamp", true)}`,
    `근로자 서 명 : ____________ ${M("(인)", "stamp", true)}`, `근로자: 박민지 ${M("(서명)", "sign", true)}`,
    `□ 동의함 &nbsp; □ 동의하지 않음 <span class="gap" style="width:60px"></span>보호자 성명: 홍길동 ${M("(서명)", "sign", true)}`,
    `동의자 성명 : 최유진 <span class="gap" style="width:40px"></span>서명 : <span class="gap" data-s="sign,true" style="width:170px"></span>`,
    `위 본인 홍길동 ${M("(서명/인)", "sign", true)}`, `수 급 인 : 주식회사 새솔 대표이사 홍길동 ${M("(날인)", "stamp", null)}`,
    `작성자: 홍길동 <span class="gap" style="width:80px"></span>확인자: 김하늘`,
    `Employee Signature ${M("____________________", "sign", true)} Date __________`,
  ].map((x) => `<p style="margin:0 0 56px">${x}</p>`).join("")),
  // 인 in a cell of its own, 서명 and the date under a row of headings, a representative with no mark
  lone: pageOf(`<h1>매매 계약서</h1><table>${[["매도인", "김하늘"], ["매수인", "홍길동"]].map(([r, n]) => `<tr><td class="c" style="width:90px">${r}</td><td style="width:90px" class="c">성명</td><td>${n}</td><td class="c" style="width:80px">${M("인", "stamp", null)}</td></tr>`).join("")}</table>`),
  rep: pageOf(`<h1>제안서</h1><p>아래와 같이 제안합니다.</p><p style="margin-top:60px">제안사 주식회사 새솔디자인</p><p>대표이사 홍 길 동 ${`<span class="gap" data-s="stamp,null" style="width:46px"></span>`}</p>`),
  topField: pageOf(`<h1>수강 신청서</h1><p>신청인</p><p>성명: </p>${["생년월일: ", "주소: ", "연락처: ", "소속: ", "과정: ", "비고: "].map((s) => `<p>${s}</p>`).join("")}`),
  threeCols: pageOf(`<h1>교육 이수 확인</h1><p>이름: <span class="gap" style="width:130px"></span>서명: <span class="gap" data-s="sign,null" style="width:130px"></span>날짜: </p>`),
  // a table with a row for each person: every row with a name, not the rows left over
  rows: pageOf(`<h1>개인정보 동의 확인</h1><table><tr><th>소속</th><th>성명</th><th>동의 여부</th><th style="width:150px">서명</th></tr>${["강하은", "최유진", "박민지"].map((n) => `<tr><td>새솔디자인</td><td>${n}</td><td>□ 동의</td><td data-s="sign,null"></td></tr>`).join("")}<tr><td></td><td></td><td>□ 동의</td><td></td></tr></table>`),
  rowsMark: pageOf(`<h1>참여자 명단</h1><table><tr><th>성 명</th><th>소속/직위</th><th style="width:170px">서 명 (인)</th></tr>${["강하은", "최유진"].map((n) => `<tr><td class="c">${n}</td><td>새솔디자인/팀장</td><td data-s="sign,null"></td></tr>`).join("")}</table>`),
  // small cells of a printed form, the words for signing at the right of a wide cell, no brackets
  dense: pageOf(`<h1>변경 신청서</h1><table style="font-size:10px">${[["위임받는분", null], ["위임하는분", null], ["신청인", true]].map(([r, m]) => `<tr><td style="width:110px;height:22px;padding:2px 6px">${r}</td><td style="width:230px;height:22px;padding:2px 6px;text-align:right"><span class="gap" data-s="sign,${m === null ? "*" : m}" style="width:150px;height:12px"></span>서명/인</td><td style="width:110px;height:22px;padding:2px 6px">생년월일</td><td style="height:22px;padding:2px 6px"></td></tr>`).join("")}</table>`),
  variants: pageOf([`대표자 : 홍길동 ${M("(서명 또는 법인날인)", "sign", null)}`, `신청인 : 홍길동 ${M("(직인 또는 인감)", "stamp", true)}`, `대표자 성명 : 홍길동 ${M("서명 또는 (인)", "sign", "*")}`, `대표자 : 홍길동 ${M("(서명 또는 법인인감)", "sign", "*")}`].map((x) => `<p style="margin:0 0 60px;text-align:right">${x}</p>`).join("")),
  // two marks in the cells of one row; a mark with the next field after it
  rowOfTwo: pageOf(`<h1>점검표</h1><table><tr><td style="width:90px">점검자</td><td style="text-align:right"><span class="gap" data-s="sign,*" style="width:130px"></span>(서명)</td><td style="width:120px">발주자 담당자</td><td style="text-align:right"><span class="gap" data-s="sign,*" style="width:130px"></span>(서명)</td></tr></table>
    <p style="margin-top:60px">임대인 상호 : 한빛상사 / 김하늘 ${M("(인)", "stamp", false)} 사업자번호 : 220-81-62517</p>`),
  seals: pageOf(`<h1>견적서</h1><p>아래와 같이 견적합니다.</p><p style="text-align:right">공급자 주식회사 새솔디자인 대표이사 홍길동 ${M("(직인)", "stamp", null)}</p>`),
};
// running text, headings and lists that name signing: nothing to sign in any of them
const FALSE_HITS = [
  "계약서에 서명한 후 1부를 보관한다.", "본인은 위 내용을 모두 확인하였습니다.", "인감증명서 1부를 붙여 제출한다.", "계약서 2부를 작성하여 서명날인하여 각 1부씩 보관한다.",
  "양 당사자가 서명 또는 날인함으로써 효력이 생긴다.", "법인인감도장을 지참하시기 바랍니다.", "임차인은 매월 1일에 월세를 지급한다.", "임대인과 임차인은 신의에 따라 성실히 이행한다.",
  "전자서명", "전자서명법에 따른 전자서명은 서면 서명과 효력이 같다.", "서명 방법 안내", "※ 성명 옆 (인)에 도장을 찍어 주세요.", "※ (서명)란은 반드시 본인이 직접 적습니다.",
  "제7조 (서명)", "제 8 조 (날인)", "3. 서명", "4. 서명 및 날인", "서명은 정자로 적는다.", "서명날인", "신청인의 서명이 없으면 접수하지 않는다.", "확인", "담당자가 확인",
  "대리인이 신청할 때에는 위임장을 함께 낸다.", "개인 정보는 인사 업무에만 쓴다.", "할인", "주인", "승인", "외국인", "법인", "대표이사의 승인을 받아야 한다.", "성명, 주소, 연락처를 정확히 적는다.",
  "성명: 홍길동", "서명일: 2026년 12월 22일", "서명자 정보", "본인 서명 사실 확인서", "도장(인)을 찍는 자리를 비워 둔다.", "서명 (인) 가운데 하나를 고른다.",
  "Your signature is required on the last page.", "By signing this form you agree to the terms.", "Signature page follows", "Digital signature", "Date of signature: June 1", "Sign in to your account to continue.",
  "The Tenant shall pay rent on the first day of each month.", "Signed copies are kept by each party.", "By: Morgan Avery", "5. Signatures", "This agreement needs a signature", "Design by Northwind",
];

/* ---------- the dev server, the browser ---------- */
const portFree = (port) => new Promise((res) => { const s = net.createServer().once("error", () => res(false)).once("listening", () => s.close(() => res(true))).listen(port, "127.0.0.1"); });
async function startServer() {
  let port = null;
  for (let p = 4800; p <= 4890 && !port; p++) if (await portFree(p)) port = p;
  if (!port) throw new Error("no free port in 4800 to 4890");
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-wf-sign-spots-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for test/workflows-sign-spots.mjs\n");
  easyOff(home); // this tests the editor, not the phone's steps
  for (const d of ["Documents", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  const proc = await startDevServer({ root: ROOT, port, home, ready: "/vendor/pdfjs/LICENSE.txt", tries: 50, every: 100 });
  return { port, stop: () => { proc.kill(); fs.rmSync(home, { recursive: true, force: true }); } };
}
function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const cache = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  if (!fs.existsSync(cache)) return undefined;
  for (const d of fs.readdirSync(cache).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse()) {
    for (const arch of ["chrome-mac-arm64", "chrome-mac", "chrome-mac-x64"]) {
      const p = path.join(cache, d, arch, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
      if (fs.existsSync(p)) return p;
    }
  }
  return undefined;
}
const LIBS = {
  "pdf.min.js": path.join(DESKTOP, "node_modules", "pdfjs-dist", "build", "pdf.min.js"),
  "pdf-lib.min.js": path.join(DESKTOP, "node_modules", "pdf-lib", "dist", "pdf-lib.min.js"),
};
async function openApp(browser, port, q = "", mobile = false) {
  const ctx = await browser.newContext({ locale: "ko-KR", viewport: mobile ? { width: 412, height: 880 } : { width: 1280, height: 860 }, ...(mobile ? { hasTouch: true, isMobile: true } : {}) });
  await ctx.route("**/*", (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${port}/`)) return route.continue();
    const lib = Object.keys(LIBS).find((k) => u.startsWith("https://cdnjs.cloudflare.com/") && u.endsWith("/" + k));
    if (lib) return route.fulfill({ status: 200, contentType: "application/javascript", headers: { "access-control-allow-origin": "*" }, body: fs.readFileSync(LIBS[lib]) });
    return route.abort();
  });
  const page = await ctx.newPage(), errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.addInitScript(() => { // what the examples write on their pages (1240 × 1754 drawings), in order
    const own = CanvasRenderingContext2D.prototype.fillText; window.__drawn = new Map();
    CanvasRenderingContext2D.prototype.fillText = function (s, x, y, ...r) {
      if (this.canvas.width === 1240 && this.canvas.height === 1754) {
        const w = this.measureText(s).width, px = +/(\d+(?:\.\d+)?)px/.exec(this.font)[1], x0 = this.textAlign === "center" ? x - w / 2 : this.textAlign === "right" ? x - w : x;
        const cs = [...s].map((c, i, a) => this.measureText(a.slice(0, i).join("")).width);
        if (!window.__drawn.has(this.canvas)) window.__drawn.set(this.canvas, []);
        window.__drawn.get(this.canvas).push({ s, x: x0, y, px, w, cs });
      }
      return own.call(this, s, x, y, ...r);
    };
  });
  await page.goto(`http://localhost:${port}/?desktop=1&standalone=1${q}`);
  await page.waitForFunction(() => window.__pdfe?.findSignSpots && window.__pdfe.S.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  return { ctx, page, errors };
}
const b64 = (u8) => Buffer.from(u8).toString("base64");
const open = (page, bytes, name = "test.pdf") => page.evaluate(async ([s, n]) => window.__pdfe.openPdfBytes(Uint8Array.from(atob(s), (c) => c.charCodeAt(0)), n), [b64(bytes), name]);
const find = (page, pages) => page.evaluate((p) => window.__pdfe.findSignSpots(p ?? undefined), pages ?? null);
// the open document's page with the boxes drawn: red for a stamp, blue for a signature, dashed green where it should be
async function draw(page, i, spots, want, name) {
  fs.mkdirSync(OUT, { recursive: true });
  const url = await page.evaluate(async ([i, spots, want]) => {
    const p = window.__pdfe.S.pages[i], k = 1.5, vp = p.pg.getViewport({ scale: k }), c = document.createElement("canvas"); c.width = vp.width; c.height = vp.height;
    const g = c.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height); await p.pg.render({ canvasContext: g, viewport: vp }).promise;
    spots.forEach((s, n) => { if (s.page !== i) return; g.setLineDash([]); g.strokeStyle = s.kind === "stamp" ? "#d22" : "#24c"; g.fillStyle = s.kind === "stamp" ? "rgba(220,30,30,.12)" : "rgba(30,60,220,.12)"; g.lineWidth = 2; g.fillRect(s.x * k, s.y * k, s.w * k, s.h * k); g.strokeRect(s.x * k, s.y * k, s.w * k, s.h * k); g.fillStyle = "#000"; g.font = "14px sans-serif"; g.fillText(`${n + 1} ${s.label} ${s.mine}`, s.x * k, s.y * k - 4); });
    g.setLineDash([5, 4]); g.strokeStyle = "#090"; for (const w of want) if (w.page === i) g.strokeRect(w.x * k, w.y * k, w.w * k, w.h * k);
    return c.toDataURL("image/png");
  }, [i, spots, want]);
  fs.writeFileSync(path.join(OUT, `${name}.png`), Buffer.from(url.split(",")[1], "base64"));
}
// is the box on the place? a stamp: its middle within 3 mm of the mark's; a signature: over the place, its foot by the line
function onIt(s, w) {
  if (s.page !== w.page || s.kind !== w.kind || (w.mine !== "*" && s.mine !== w.mine)) return false;
  const sx = s.x + s.w / 2, sy = s.y + s.h / 2, wx = w.x + w.w / 2, wy = w.y + w.h / 2;
  if (s.kind === "stamp") return (w.edge || (Math.abs(sx - wx) < 3 * MM && Math.abs(sy - wy) < 3 * MM)) && s.w >= 11.9 * MM && s.w <= 22 * MM && wx > s.x && wx < s.x + s.w && wy > s.y && wy < s.y + s.h;
  const over = Math.min(s.x + s.w, w.x + w.w) - Math.max(s.x, w.x);
  return over > 0.55 * Math.min(s.w, w.w) && s.w <= 46 * MM && s.h <= 18.5 * MM && s.h >= 6 * MM && s.w >= 18 * MM && Math.abs(s.y + s.h - (w.y + w.h)) < 6 * MM;
}
const shimLog = (page, op) => page.evaluate((o) => (window.__shimLog || []).filter((l) => l[0] === o), op);
const toasts = (page) => page.evaluate(() => [...document.querySelectorAll(".toast")].map((e) => ({ text: e.querySelector("span")?.textContent || "", buttons: [...e.querySelectorAll("button")].map((b) => b.textContent.trim()).filter(Boolean) })));
const inPaper = (s, [W, H] = A4) => s.x >= 0 && s.y >= 0 && s.x + s.w <= W && s.y + s.h <= H;
async function print(ctx, html) { // → the PDF and the marked places, in page points
  const p = await ctx.newPage();
  await p.setViewportSize({ width: 794, height: 1122 });
  await p.setContent(`<!doctype html><meta charset="utf-8"><style>${CSS}</style>${html}`); await p.evaluate(() => document.fonts.ready);
  const want = await p.evaluate(() => [...document.querySelectorAll("[data-s]")].map((e) => {
    const pg = e.closest(".page"), a = e.getBoundingClientRect(), b = pg.getBoundingClientRect(), [kind, mine] = e.dataset.s.split(",");
    return { page: [...document.querySelectorAll(".page")].indexOf(pg), x: (a.x - b.x) * 0.75, y: (a.y - b.y) * 0.75, w: a.width * 0.75, h: a.height * 0.75, kind, mine: mine === "*" ? "*" : JSON.parse(mine) };
  }));
  const bytes = await p.pdf({ preferCSSPageSize: true, printBackground: true });
  await p.close();
  return { bytes, want };
}
async function expectSpots(page, name, want, size) {
  const got = await find(page), left = [...got], miss = [];
  for (const w of want) { const k = left.findIndex((s) => onIt(s, w)); if (k < 0) miss.push(w); else left.splice(k, 1); }
  check(`${name}: ${want.length} place${want.length === 1 ? "" : "s"}, each box on it, nothing else`, !miss.length && !left.length && got.every((s) => inPaper(s, size)), { miss, extra: left });
  return got;
}

async function main() {
  const server = await startServer(), browser = await chromium.launch({ executablePath: chromiumPath() });
  try {
    const { ctx, page, errors } = await openApp(browser, server.port), printer = await browser.newContext(), made = {};
    /* ---- 1. contracts and forms ---- */
    for (const [name, html] of Object.entries(DOCS)) {
      const d = (made[name] = await print(printer, html));
      if (name === "corner") d.want.forEach((w) => { w.edge = true; });
      await open(page, d.bytes, `${name}.pdf`);
      const got = await expectSpots(page, name, d.want);
      if (d.want.some((w) => w.mine === true)) check(`${name}: the place on our side comes first`, got[0]?.mine === true, got[0]);
      if (DRAW_ALL || ["contract", "sides", "table", "form", "english", "caption", "vertical", "cells"].includes(name)) await draw(page, got[0]?.page ?? 0, got, d.want, name);
    }
    /* ---- 2. running text ---- */
    const hits = [];
    for (let k = 0; k < FALSE_HITS.length; k += 12) {
      const list = FALSE_HITS.slice(k, k + 12), { bytes } = await print(printer, pageOf(`<h1>안내</h1>${list.map((s) => `<p style="margin-bottom:22px">${s}</p>`).join("")}`));
      await open(page, bytes, "prose.pdf");
      for (const s of await find(page)) { const line = Math.round((s.y + s.h - 100) / 34); hits.push(`${s.label}@${Math.round(s.y)} near “${list[line] || list[line - 1]}”`); }
      if (DRAW_ALL) await draw(page, 0, await find(page), [], `prose-${k / 12}`);
    }
    check(`running text and headings: nothing found in ${FALSE_HITS.length} lines`, !hits.length, hits);
    const wrapped = await print(printer, pageOf(`<p style="width:330px;text-align:justify">${FALSE_HITS.slice(0, 30).join(" ")}</p>`));
    await open(page, wrapped.bytes, "wrapped.pdf");
    // tables of text and forms filled in: a row about signing, names in cells, a heading, a line cut at "by:"
    const tables = [`<table><tr><th>조항</th><th>이전</th><th>변경</th></tr><tr><td>제27조</td><td>2026-12-01</td><td>동일</td></tr><tr><td style="width:200px">서명란</td><td>발주자 한빛상사 / 공급자 새솔디자인, 2026-12-22</td><td>동일</td></tr></table>`,
      `<table><tr><td rowspan="2">대표자</td><td style="width:90px">성명</td><td>휴대전화</td><td>이메일</td></tr><tr><td>홍길동</td><td>010-1234-5678</td><td>hong@example.com</td></tr></table>`,
      `<h1 style="font-size:40px;text-align:left">문자 검사 (날인)</h1>${PROSE}`, `<p style="width:420px">The rate, defined as the number of items made in a unit of time, is given by:</p><p class="c">R = n / t</p>`], extra = [];
    for (const html of tables) { const d = await print(printer, pageOf(html)); await open(page, d.bytes, "table.pdf"); extra.push(...(await find(page)).map((s) => `${html.slice(0, 40)} ${s.label} ${Math.round(s.x)},${Math.round(s.y)}`)); }
    check("tables of text, filled-in forms, a heading and a cut line: nothing", !extra.length, extra);
    check("the same text wrapped in a narrow, justified column: nothing", !(await find(page)).length, await find(page));
    if (DRAW_ALL) await draw(page, 0, await find(page), [], "wrapped");
    /* ---- 3. turned pages ---- */
    for (const turn of [90, 180, 270]) { // the paper is stored turned and shown upright (Rotate), as scanners write it
      const out = await PDFDocument.create(), [src] = await out.embedPdf(made.table.bytes), [W, H] = A4, side = turn !== 180, p = out.addPage(side ? [H, W] : [W, H]);
      const at = { 90: { x: H, y: 0, rotate: degrees(90) }, 180: { x: W, y: H, rotate: degrees(180) }, 270: { x: 0, y: W, rotate: degrees(-90) } }[turn];
      p.drawPage(src, at); p.setRotation(degrees(turn));
      await open(page, await out.save(), `turned-${turn}.pdf`);
      const got = await expectSpots(page, `page turned ${turn}°`, made.table.want);
      if (turn === 90) await draw(page, 0, got, made.table.want, "turned-90");
    }
    /* ---- 4. signature fields ---- */
    {
      const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica), c = doc.context;
      const p1 = doc.addPage(A4), p2 = doc.addPage(A4); p1.drawText("Terms and conditions apply to everyone.", { x: 60, y: 760, size: 12, font });
      p2.drawText("Tenant signature:", { x: 60, y: 300, size: 12, font });
      const field = (page, Rect, extra = {}) => { const r = c.register(c.obj({ Type: "Annot", Subtype: "Widget", FT: "Sig", F: 4, Rect, P: page.ref, ...extra })); page.node.addAnnot(r); return r; };
      const ap = c.register(c.flateStream("0 0 10 10 re f", { Type: "XObject", Subtype: "Form", BBox: [0, 0, 100, 40] }));
      const { PDFString, PDFName } = require("pdf-lib");
      const refs = [field(p2, [170, 285, 330, 325]), field(p2, [350, 285, 500, 325], { AP: { N: ap }, V: { Type: "Sig" } }), field(p1, [0, 0, 0, 0])];
      refs.forEach((r, i) => c.lookup(r).set(PDFName.of("T"), PDFString.of(["Signature1", "Signed", "Hidden"][i])));
      doc.catalog.set(PDFName.of("AcroForm"), c.obj({ Fields: refs, SigFlags: 1 }));
      await open(page, await doc.save(), "fields.pdf");
      const got = await find(page);
      check("an empty signature field: its own box, the words beside it name the party; signed and hidden fields left out", got.length === 1 && got[0].page === 1 && Math.abs(got[0].x - 170) < 1 && Math.abs(got[0].y - (A4[1] - 325)) < 1 && Math.abs(got[0].w - 160) < 1 && got[0].mine === true && got[0].kind === "sign", got);
    }
    /* ---- 5. which page, which pages, no text ---- */
    {
      const both = await print(printer, pageOf(`<h1>신청서</h1><p>담당자 확인 ${M("(서명)", "sign", null)}</p>`) + DOCS.contract + pageOf("<h1>별첨</h1><p>품목과 수량은 아래와 같다.</p>"));
      await open(page, both.bytes, "pages.pdf");
      const got = await find(page);
      check("the last page where the parties sign comes first, ours before theirs, an earlier mark last", got.map((s) => `${s.page}:${s.mine}`).join() === "2:true,2:false,0:null", got);
      const one = await find(page, [0]);
      check("pages given: only those are looked at, the index stays the document's", one.length === 1 && one[0].page === 0, one);
      const blank = await PDFDocument.create(); blank.addPage(A4);
      await page.evaluate(() => { window.__reads = 0; window.__pdfe.S.desktop.ocrPage = async () => { window.__reads++; return { text: "", boxes: [] }; }; });
      await open(page, await blank.save(), "blank.pdf");
      check("a page without text: nothing found and nothing read", !(await find(page)).length && (await page.evaluate(() => window.__reads)) === 0);
    }
    /* ---- 6. the app's example contracts, their words read as from a scan ---- */
    const EX = { ko: { freelance: 2, lease: 2, parttime: 2, school: 1, proxy: 1, agreement: 2 }, en: { freelance: 2, lease: 2, parttime: 2 } };
    for (const [lang, list] of Object.entries(EX)) for (const [id, n] of Object.entries(list)) {
      const r = await page.evaluate(async ([id, lang]) => {
        const P = window.__pdfe, S = P.S; window.__drawn.clear();
        await P.loadExample(id, lang);
        const before = (await P.findSignSpots()).length, pages = [...window.__drawn.values()].slice(-S.pages.length); // the pages, in order
        let cur = 0;
        S.desktop.ocrPage = async (png) => {
          const k = (await createImageBitmap(new Blob([png]))).width / 1240, text = [], boxes = [];
          for (const d of pages[cur]) { // each drawn piece is a line of its own; spaces have no box
            [...d.s].forEach((c, i) => { const x0 = d.x + d.cs[i], x1 = d.x + (d.cs[i + 1] ?? d.w), y0 = d.y - 0.82 * d.px, y1 = d.y + 0.16 * d.px; text.push(c); boxes.push(c.trim() ? [x0, y0, x1, y0, x1, y1, x0, y1].map((v) => v * k) : null); });
            text.push("\n"); boxes.push(null);
          }
          return { engine: "test", text: text.join(""), boxes };
        };
        for (cur = 0; cur < S.pages.length; cur++) await window.__pdfeSend.findInPages([S.pages[cur]], { kinds: ["rrn"], words: [], ocr: "run" });
        const f = 595.28 / 1240, marks = [];
        pages.forEach((ds, page) => ds.forEach((d) => { const m = /\((?:인|서명)\)$/.exec(d.s); if (m && d.s.length < 5) marks.push({ page, x: d.x * f, y: (d.y - d.px) * f, w: d.w * f, h: d.px * 1.2 * f, kind: d.s === "(인)" ? "stamp" : "sign", mine: "*" }); }));
        return { before, spots: await P.findSignSpots(), marks, places: S.overlays.filter((o) => ["draw", "seal"].includes(S.assets.get(o.assetId)?.kind)).map((o) => ({ page: o.page, x: o.x, y: o.y, w: o.w, h: o.h })) };
      }, [id, lang]);
      const near = (s, w) => s.page === w.page && Math.abs(s.x + s.w / 2 - w.x - w.w / 2) < 60 * MM && Math.abs(s.y + s.h / 2 - w.y - w.h / 2) < 9 * MM;
      if (lang === "ko") {
        const ok = r.marks.every((m) => r.spots.some((s) => (m.kind === "stamp" ? onIt(s, m) : s.kind === "sign" && near(s, m))));
        check(`example ${id} (${lang}): ${n} place(s) on its marks, none before its words were read`, r.before === 0 && r.marks.length === n && r.spots.length === n && ok, r);
        check(`example ${id} (${lang}): the first place is ours, by the example's own signature`, r.spots[0]?.mine === true || id === "freelance" ? r.places.some((p) => near(r.spots[0], p)) : false, r.spots);
      } else check(`example ${id} (${lang}): places only by the signing lines`, r.before === 0 && r.spots.length <= n && r.spots.every((s) => r.places.some((p) => s.page === p.page && Math.abs(s.y + s.h / 2 - p.y - p.h / 2) < 60 * MM)), r);
      if (["lease", "freelance"].includes(id)) await draw(page, r.spots[0]?.page ?? 0, r.spots, r.marks, `example-${id}-${lang}`);
    }
    /* ---- 7. time ---- */
    {
      const body = Array.from({ length: 34 }, (_, k) => `<p style="margin:0">${FALSE_HITS[k % 20]} ${FALSE_HITS[(k + 7) % 20]}</p>`).join("");
      const long = async (n) => (await print(printer, Array.from({ length: n - 1 }, () => pageOf(body)).join("") + DOCS.contract.slice(DOCS.contract.lastIndexOf('<div class="page">')))).bytes;
      const time = async (n) => { await open(page, await long(n), `long-${n}.pdf`); return page.evaluate(async () => {
        const P = window.__pdfe; for (const p of P.S.pages) await window.__pdfeSend.pageText(p.pg, p.vp);
        let last = performance.now(), gap = 0, on = true; const tick = () => { const n = performance.now(); gap = Math.max(gap, n - last); last = n; if (on) setTimeout(tick); }; tick();
        const t0 = performance.now(), a = await P.findSignSpots(), first = performance.now() - t0, more = []; tick(); on = false;
        for (let i = 0; i < 5; i++) { const t = performance.now(); await P.findSignSpots(); more.push(performance.now() - t); }
        return { n: a.length, page: a[0]?.page, first, again: more.sort((x, y) => x - y)[2], gap };
      }); };
      const t = await time(10), l = await time(60);
      console.log(`     10 pages: first ${t.first.toFixed(1)} ms, again ${t.again.toFixed(1)} ms; 60 pages: first ${l.first.toFixed(1)} ms, longest pause ${l.gap.toFixed(1)} ms`);
      check("ten text pages, text loaded: under 100 ms, the two places on the last page", t.first < 100 && t.n === 2 && t.page === 9, t);
      check("sixty pages: the page gets its turn in between", l.gap < 80 && l.n === 2 && l.page === 59, l);
    }
    /* ---- 8. share ---- */
    for (const [os, q, mobile] of [["android", "&sandboxed=1&os=android&mobile=1", true], ["ios", "&mobile=1&os=ios", true], ["mac", "", false]]) {
      const app = await openApp(browser, server.port, q, mobile), p = app.page;
      await open(p, made.contract.bytes, "월세.pdf");
      const save = async () => { await p.evaluate(() => { document.querySelectorAll(".toast").forEach((e) => e.remove()); return window.__pdfe.performSave("월세_서명.pdf", "~/Documents", false); }); return (await toasts(p)).find((x) => /월세_서명\.pdf/.test(x.text)); };
      const press = async (label) => { await p.evaluate((l) => [...document.querySelectorAll(".toast button")].find((b) => b.textContent.trim() === l).click(), label); await sleep(250); };
      const T = await save(), want = { android: ["열기", "공유"], ios: ["열기", "공유"], mac: ["열기", "Finder에서 보기"] }[os];
      check(`${os}: the save toast offers ${want.join(", ")}`, T && want.every((w, i) => T.buttons[i] === w) && !T.buttons.slice(2).includes("공유"), T);
      check(`${os}: canShare is ${os !== "mac"}`, (await p.evaluate(() => window.__pdfe.canShare())) === (os !== "mac"));
      if (os === "mac") { await app.ctx.close(); continue; }
      if (os === "android") await p.screenshot({ path: path.join(OUT, "share-toast.png") });
      await press("공유");
      const calls = await shimLog(p, os === "android" ? "shareFile" : "showItemInFolder");
      check(`${os}: 공유 hands over the saved file`, calls.length === 1 && /월세_서명\.pdf$/.test(calls[0][1]), calls);
      if (os === "android") {
        const fail = async (code) => { await p.evaluate((c) => { document.querySelectorAll(".toast").forEach((e) => e.remove()); window.__shimShareFail = c; }, code); const r = await p.evaluate((x) => window.__pdfe.sharePath(x), calls[0][1]); return [r, (await toasts(p)).map((x) => x.text).join()]; };
        const gone = await fail("ENOENT"), none = await fail("ENOAPP"), other = await fail("EPERM");
        check("android: the file gone, no app, anything else: each says so", !gone[0] && /다시 저장/.test(gone[1]) && !none[0] && /앱이 없습니다/.test(none[1]) && !other[0] && /열지 못했습니다/.test(other[1]), { gone, none, other });
        const kept = await p.evaluate(async () => { const P = window.__pdfe, f = `${P.Store.DIR}/copy-1.pdf`; await P.S.fs.writeFile(f, new Uint8Array([37, 80, 68, 70])); const r = await P.sharePath(f, "월세 계약서.pdf"); return [r, window.__shimLog.filter((l) => l[0] === "shareFile").at(-1)]; });
        check("android: a file kept only in the app's store goes out under its own name", kept[0] === true && kept[1][2] === "월세 계약서.pdf", kept);
      }
      check(`${os}: no page errors`, !app.errors.length, app.errors);
      await app.ctx.close();
    }
    check("no page errors", !errors.length, errors);
    await ctx.close(); await printer.close();
  } finally { await browser.close(); server.stop(); }
}
await main();
const bad = results.filter((r) => !r.ok);
console.log(`\n${results.length - bad.length} passed, ${bad.length} failed`);
process.exit(bad.length ? 1 : 0);
