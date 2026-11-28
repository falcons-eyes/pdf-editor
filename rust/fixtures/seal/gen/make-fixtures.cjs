// Makes rust/fixtures/seal/*: made-up PDFs and a throwaway identity, sealed by the current JS code.
const path = require("node:path"), fs = require("node:fs"), os = require("node:os");
const DESKTOP = process.argv[2], OUT = process.argv[3];
const req = (m) => require(path.join(DESKTOP, "node_modules", m));
const { PDFDocument, StandardFonts, PDFName } = req("pdf-lib");
const sig = require(path.join(DESKTOP, "src", "pdfsig.js"));
const pki = require(path.join(DESKTOP, "src", "pki.js"));
const { createSeal } = require(path.join(DESKTOP, "src", "seal.js"));
const crypto = require("node:crypto");
const NO_AI_XMP = `<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:tdm="http://www.w3.org/ns/tdmrep/" xmlns:plus="http://ns.useplus.org/ldf/xmp/1.0/"><tdm:reservation>1</tdm:reservation><plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-AIMLTRAINING</plus:DataMining><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">권리자는 이 문서를 AI 학습과 분석을 포함한 텍스트와 데이터 마이닝에 쓰는 것을 허락하지 않습니다.</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>`;
async function sample(objStreams) {
  const doc = await PDFDocument.create();
  doc.setTitle("Sample contract (made up)");
  const font = await doc.embedFont(StandardFonts.Helvetica);
  for (let i = 0; i < 2; i++) doc.addPage([400, 300]).drawText(`Sample page ${i + 1} - Example Co.`, { x: 40, y: 150, size: 18, font });
  return Buffer.from(await doc.save({ useObjectStreams: objStreams }));
}
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const plain = await sample(false), objstm = await sample(true);
  fs.writeFileSync(path.join(OUT, "plain.pdf"), plain);
  fs.writeFileSync(path.join(OUT, "plain-objstm.pdf"), objstm);
  const d = await PDFDocument.load(objstm);
  d.catalog.set(PDFName.of("Metadata"), d.context.register(d.context.stream(new TextEncoder().encode(NO_AI_XMP), { Type: "Metadata", Subtype: "XML" })));
  const noai = Buffer.from(await d.save({ useObjectStreams: true }));
  fs.writeFileSync(path.join(OUT, "noai.pdf"), noai);
  // a throwaway identity kept in a JS-made store folder with file protection (as without a keyring)
  const storeDir = path.join(OUT, "js-store", "seal");
  fs.rmSync(path.join(OUT, "js-store"), { recursive: true, force: true });
  const store = createSeal({ dir: storeDir, useOs: false, appVersion: "1.3.0" });
  const id = await store.createIdentity({ name: "홍길동", org: "테스트 주식회사", email: "hong@example.com" });
  fs.writeFileSync(path.join(OUT, "js-sealed.pdf"), Buffer.from(await store.sign(plain, { reason: "계약서 (최종)", location: "Seoul", lang: "ko" })));
  fs.writeFileSync(path.join(OUT, "js-sealed-noai.pdf"), Buffer.from(await store.sign(noai, { lang: "en" })));
  fs.writeFileSync(path.join(OUT, "js-backup.p12"), Buffer.from(await store.exportIdentity({ password: "pw-테스트" })));
  // an EC P-256 identity (openssl) sealed by JS
  fs.writeFileSync(path.join(OUT, "js-fingerprint.txt"), id.fingerprint + "\n");
  console.log("ok", id.fingerprint);
})().catch((e) => { console.error(e); process.exit(1); });
