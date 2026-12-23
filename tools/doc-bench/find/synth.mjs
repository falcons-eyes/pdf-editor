// Made-up valid numbers of every kind, written the ways people write them, in page layouts like real documents'; PDFs
// printed by the browser, truth from the layout itself. All numbers come from a seeded generator, none from a document.
import fs from "node:fs";
import path from "node:path";
import { DATA } from "../app.mjs";

const rng = (s) => () => ((s = (s * 1664525 + 1013904223) >>> 0) / 2 ** 32);
const FW = (s) => s.replace(/[0-9]/g, (c) => String.fromCharCode(c.charCodeAt(0) + 0xfee0)).replace(/-/g, "－");
const DASH = { "-": "-", " - ": " - ", "–": "–", " ": " ", ".": ".", "": "" };

export async function makeSynth(bench, side) {
  const r = rng(side === "dev" ? 20261 : 90533), int = (a, b) => a + Math.floor(r() * (b - a + 1)), dig = (n) => Array.from({ length: n }, () => int(0, 9)).join(""), pick = (a) => a[int(0, a.length - 1)];
  const day = () => String(int(55, 99)).padStart(2, "0") + String(int(1, 12)).padStart(2, "0") + String(int(1, 28)).padStart(2, "0");
  const luhn = (d) => { let s = 0; [...d].reverse().forEach((c, i) => { let x = +c; if (i % 2 === 0) { x *= 2; if (x > 9) x -= 9; } s += x; }); return d + ((10 - (s % 10)) % 10); };
  const biz = () => { const d = pick(["1", "2", "3", "4", "5", "6"]) + dig(8), w = [1, 3, 7, 1, 3, 7, 1, 3, 5]; let s = 0; for (let i = 0; i < 9; i++) s += +d[i] * w[i]; s += Math.floor((+d[8] * 5) / 10); return d + ((10 - (s % 10)) % 10); };
  const cut = (d, ...n) => { const o = []; let k = 0; for (const x of n) { o.push(d.slice(k, k + x)); k += x; } return o; };
  const id = (c) => { const a = day() + c + dig(5), w = [2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5]; let s = 0; for (let i = 0; i < 12; i++) s += +a[i] * w[i]; return cut(a + ((11 - (s % 11)) % 10), 6, 7); };
  const FORMS = (g) => ({ "dash": g.join("-"), "spaced dash": g.join(" - "), "en dash": g.join("–"), "space": g.join(" "), "dots": g.join("."), "no separator": g.join(""), "full width": FW(g.join("-")), "wrapped after dash": g.slice(0, -1).join("-") + "-<br>" + g[g.length - 1], "letterspaced": `<i>${g.join("-")}</i>` });
  const KIND = {
    rrn: { label: ["주민등록번호", "주민번호"], make: () => FORMS(id(pick(["1", "2"]))), extra: (g) => ({}) },
    frn: { label: ["외국인등록번호"], make: () => FORMS(id(pick(["5", "6"]))) },
    card: { label: ["카드번호", "신용카드 번호"], make: () => FORMS(cut(luhn(pick(["4", "5", "9"]) + dig(14)), 4, 4, 4, 4)) },
    passport: { label: ["여권번호", "Passport No."], make: () => { const l = pick(["M", "S"]), a = l + int(100, 999) + pick(["A", "B", "C", "K"]) + dig(4), b = l + int(10000000, 99999999); return { "new form": a, "old form": b, "spaced": `${b[0]} ${b.slice(1)}`, "small letter": a.toLowerCase(), "full width": FW(b) }; } },
    account: { label: ["계좌번호", "입금계좌", "국민은행", "신한은행"], make: () => FORMS(pick([cut(dig(14), 6, 2, 6), cut(dig(12), 3, 3, 6), cut(dig(13), 3, 6, 2, 2), cut(dig(13), 4, 3, 6)])) },
    mobile: { label: ["휴대전화", "연락처", "H.P"], make: () => { const g = ["010", String(int(2000, 9999)), dig(4)]; return { ...FORMS(g), "+82": `+82-10-${g[1]}-${g[2]}`, "+82 spaces": `+82 10 ${g[1]} ${g[2]}` }; } },
    phone: { label: ["전화", "TEL", "팩스"], make: () => { const a = pick(["02", "031", "051", "042", "070"]), g = [a, String(a === "070" ? int(4000, 8999) : int(200, 999)), dig(4)]; return { ...FORMS(g), "(area)": `(${a}) ${g[1]}-${g[2]}`, "area)": `${a})${g[1]}-${g[2]}`, "+82": `+82-${a.slice(1)}-${g[1]}-${g[2]}`, "service number": `${pick(["1588", "1544", "1661", "1833"])}-${dig(4)}`, "080": `080-${int(200, 999)}-${dig(4)}` }; } },
    email: { label: ["이메일", "E-mail"], make: () => { const u = pick(["hana", "mirae.kim", "sales_01", "jy-park"]) + int(1, 99), d = pick(["sample-corp.co.kr", "madeup.kr", "notreal-mail.com"]); return { "plain": `${u}@${d}`, "space before @": `${u} @${d}`, "space after @": `${u}@ ${d}`, "wrapped at dot": `${u}@${d.split(".")[0]}.<br>${d.split(".").slice(1).join(".")}`, "wrapped after @": `${u}@<br>${d}`, "full width @": `${u}＠${d}`, "letterspaced": `<i>${u}@${d}</i>` }; } },
    bizno: { label: ["사업자등록번호", "등록번호"], make: () => FORMS(cut(biz(), 3, 2, 5)) },
    corp: { label: ["법인등록번호"], make: () => FORMS([pick(["110111", "131111", "120111", "134511"]), dig(7)]) },
    driver: { label: ["운전면허번호", "면허번호"], make: () => FORMS([String(int(11, 28)), dig(2), dig(6), dig(2)]) },
  };
  // things that look alike and are none of these
  const NOT = [["접수번호", () => `1-1-20${int(10, 26)}-${dig(7)}-${dig(2)}`], ["발급번호", () => `${dig(4)}-${dig(3)}-${dig(4)}-${dig(3)}`], ["출원번호", () => `10-20${int(10, 26)}-0${dig(6)}`], ["주문번호", () => `20${int(10, 26)}${dig(8)}`], ["운송장번호", () => dig(12)], ["공고", () => `제20${int(10, 26)}-${dig(3)}호`], ["회의 ID", () => `${dig(3)} ${dig(4)} ${dig(4)}`], ["금액", () => `${int(1, 99)},${dig(3)},${dig(3)}원`], ["기간", () => "2026.03.02 ~ 2026.11.30"], ["참고", () => `Vol. 27, pp. ${int(1500, 1999)}-${int(1500, 1999)}`], ["연도", () => "1995 2005 2015 2025"], ["생몰", () => `(${int(1500, 1899)}-${int(1900, 1960)})`]];
  const dir = path.join(DATA, "out/find/synth", side); fs.mkdirSync(dir, { recursive: true });
  const items = [], truth = [], t = await bench.tab(), page = await t.page.context().newPage();
  const CSS = `@page{size:A4;margin:0}*{box-sizing:border-box}body{margin:0;font:13px/1.7 Arial,"Apple SD Gothic Neo",sans-serif;color:#111}.p{width:794px;height:1122px;padding:64px;overflow:hidden}table{border-collapse:collapse;width:100%;margin:10px 0}td,th{border:1px solid #333;padding:5px 8px;font-weight:400;text-align:left}th{background:#eee}.c{text-align:center}i{font-style:normal;letter-spacing:5px}p{margin:0 0 9px}`;
  let n = 0;
  for (let rep = 0; rep < 2; rep++) for (const layout of ["sentence", "label", "table", "column", "narrow"]) {
    const all = [];
    for (const [kind, K] of Object.entries(KIND)) for (const [form, s] of Object.entries(K.make())) all.push({ kind, form, label: pick(K.label), s });
    for (let i = all.length - 1; i > 0; i--) { const j = int(0, i); [all[i], all[j]] = [all[j], all[i]]; }
    const per = layout === "sentence" ? 10 : 14;
    for (let k = 0; k < all.length; k += per) {
      const part = all.slice(k, k + per), span = (x, i) => `<span data-t="${k + i}">${x.s}</span>`, no = () => { const [l, f] = pick(NOT); return [l, f()]; };
      const rows = part.map((x, i) => {
        const [nl, ns] = no();
        if (layout === "sentence") return `<p>담당자는 ${x.label} ${span(x, i)} 를 확인하고 서류에 적는다. 관련 ${nl} ${ns} 은 따로 보관하며, 내용이 다르면 알려야 한다.</p>`;
        if (layout === "label") return `<p>${x.label} : ${span(x, i)} &emsp;&emsp; ${nl} : ${ns}</p>`;
        if (layout === "table") return `<tr><th style="width:130px">${x.label}</th><td>${span(x, i)}</td><th style="width:90px">${nl}</th><td>${ns}</td></tr>`;
        if (layout === "column") return `<table><tr><th>성명</th><th>${x.label}</th><th>${nl}</th></tr><tr><td>홍길동</td><td>${span(x, i)}</td><td>${ns}</td></tr></table>`;
        return `<tr><td style="width:90px">${x.label}</td><td style="width:92px;word-break:break-word">${span(x, i)}</td><td>${nl}</td><td>${ns}</td><td>확인</td></tr>`;
      }).join("");
      const id = `synth-${side}-${String(n++).padStart(3, "0")}`;
      await page.setContent(`<style>${CSS}</style><div class="p"><h2 class="c">신청서 (견본)</h2>${layout === "table" || layout === "narrow" ? `<table>${rows}</table>` : rows}</div>`);
      await page.emulateMedia({ media: "print" });
      const got = await page.evaluate(() => [...document.querySelectorAll("[data-t]")].map((e) => { // a box per line, over the letters' body
        const out = []; const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
        for (let t; (t = w.nextNode()); ) for (let i = 0; i < t.length; i++) { if (!t.data[i].trim()) continue; const g = document.createRange(); g.setStart(t, i); g.setEnd(t, i + 1); const b = g.getBoundingClientRect(), y = (b.top + b.bottom) / 2, l = out[out.length - 1]; if (l && Math.abs(l.y - y) < 4) { l.x1 = b.right; } else out.push({ x0: b.left, x1: b.right, y }); }
        return { t: +e.dataset.t, lines: out };
      }));
      const f = path.join(dir, `${id}.pdf`); fs.writeFileSync(f, await page.pdf({ preferCSSPageSize: true, printBackground: true }));
      for (const g of got) { const x = all[g.t]; truth.push({ doc: id, page: 0, kind: x.kind, cover: "yes", form: x.form, layout, n: g.t, lines: g.lines.length, boxes: g.lines.map((l) => [l.x0, l.y - 6, l.x1, l.y + 5].map((v) => Math.round(v * 75) / 100)) }); }
      items.push({ id, b64: f, pick: [0] });
    }
  }
  await t.close();
  fs.writeFileSync(path.join(DATA, "out/find", `synth-${side}.jsonl`), truth.map((x) => JSON.stringify(x)).join("\n") + "\n");
  console.log("synthetic", side, "pages", items.length, "numbers", truth.length);
  return items;
}
