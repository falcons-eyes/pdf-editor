// A real scan through the real engine, run inside the app's page (test/smoke.mjs on the desktop app,
// mobile/test/android.mjs on the Android app): a white A4 page drawn at 300 dpi with a registration number, a
// mobile number and a line of plain Korean, made into a two-page PDF of pictures (no text layer), opened in the
// editor and searched with find's OCR path. Returns what was found, how much of each number's ink box its cover
// box holds, and the time per page (the first includes the engine starting; the second is a page like any other).
export const REAL_SCAN = async () => {
  const W = 2480, H = 3508, PX = 56, k = 72 / 300; // A4 at 300 dpi; 56 px ≈ 13.4 pt
  const c = document.createElement("canvas"); c.width = W; c.height = H;
  const g = c.getContext("2d");
  g.fillStyle = "#fff"; g.fillRect(0, 0, W, H); g.fillStyle = "#111"; g.font = `${PX}px sans-serif`; g.textBaseline = "alphabetic";
  const where = {};
  for (const [label, value, y, kind] of [["주민등록번호 ", "900101-1234567", 640, "rrn"], ["휴대폰 ", "010-1234-5678", 840, "mobile"], ["메모 ", "다음 주 화요일까지 회신 부탁드립니다.", 1040, null]]) {
    g.fillText(label + value, 300, y);
    if (!kind) continue;
    const m = g.measureText(value), x0 = 300 + g.measureText(label).width;
    // the digits' ink: from the baseline up the digit height (the "0"'s ascent), as wide as the number
    const up = g.measureText("0").actualBoundingBoxAscent;
    where[kind] = { x: x0 * k, y: (y - up) * k, w: m.width * k, h: up * k };
  }
  const png = new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/png"))).arrayBuffer());
  const { PDFDocument } = window.PDFLib, doc = await PDFDocument.create(), img = await doc.embedPng(png);
  for (let i = 0; i < 2; i++) doc.addPage([595.28, 841.89]).drawImage(img, { x: 0, y: 0, width: 595.28, height: 841.89 });
  await window.__pdfe.openPdfBytes(await doc.save(), "real-scan.pdf");
  for (let i = 0; i < 100 && window.__pdfe.S.pages.length !== 2; i++) await new Promise((r) => setTimeout(r, 100));
  const marks = [], t0 = performance.now();
  const res = await window.__pdfeSend.findInPages(window.__pdfe.S.pages, { kinds: ["rrn", "mobile"], ocr: "run", onProgress: () => marks.push(performance.now()) });
  const end = performance.now();
  const inside = (t, b) => {
    const x0 = Math.max(t.x, b.x), y0 = Math.max(t.y, b.y), x1 = Math.min(t.x + t.w, b.x + b.w), y1 = Math.min(t.y + t.h, b.y + b.h);
    return Math.max(0, x1 - x0) * Math.max(0, y1 - y0) / (t.w * t.h);
  };
  const cover = res.matches.map((m) => (where[m.kind] ? Math.max(...m.boxes.map((b) => inside(where[m.kind], b))) : 0));
  return {
    kinds: res.matches.map((m) => `${m.page}:${m.kind}${m.ocr ? "" : ":text"}`).sort(),
    ocrRead: res.ocrRead, noText: res.noText,
    coverMin: cover.length ? Math.min(...cover) : 0,
    firstMs: Math.round((marks[1] ?? end) - marks[0]), secondMs: Math.round(end - (marks[1] ?? end)),
  };
};
export const REAL_SCAN_OK = (r) => JSON.stringify(r.kinds) === JSON.stringify(["0:mobile", "0:rrn", "1:mobile", "1:rrn"]) && JSON.stringify(r.ocrRead) === "[0,1]" && r.coverMin >= 0.98;
