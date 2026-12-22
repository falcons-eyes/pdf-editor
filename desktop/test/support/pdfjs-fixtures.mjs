// Small PDFs for test/pdfjs.mjs, written by hand so every byte that matters is in view. Nothing here is a real document.
const L = (s) => Buffer.from(s, "latin1");

function pdf(objects) { // objects[0] is the catalog
  let out = L("%PDF-1.7\n");
  const at = [];
  objects.forEach((b, i) => { at.push(out.length); out = Buffer.concat([out, L(`${i + 1} 0 obj\n`), Buffer.isBuffer(b) ? b : L(b), L("\nendobj\n")]); });
  return Buffer.concat([out, L(`xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${at.map((n) => String(n).padStart(10, "0") + " 00000 n \n").join("")}`
    + `trailer\n<</Size ${objects.length + 1}/Root 1 0 R>>\nstartxref\n${out.length}\n%%EOF\n`)]);
}
const stream = (dict, data) => { const d = Buffer.isBuffer(data) ? data : L(data); return Buffer.concat([L(`<<${dict}/Length ${d.length}>>\nstream\n`), d, L("\nendstream")]); };
const onePage = (resources, ops, more = [], attrs = "") => pdf(["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Count 1/Kids[3 0 R]>>",
  `<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 160]${attrs}/Resources<<${resources}>>/Contents 4 0 R>>`, stream("", ops), ...more]); // more starts at object 5

/** CVE-2024-4367: the last "number" of the font matrix is text that closes a call and adds a statement. pdf.js before
 * 4.2.67, with isEvalSupported on, made a function of it. Harmless: the statement only sets globalThis.__pdfScriptRan. */
export function fontMatrixScript() {
  // a Type 1 font program with one box-shaped glyph and no matrix of its own, so the one in the PDF is used
  const crypt = (b, r) => Buffer.from(b.map((v) => { const c = v ^ (r >> 8); r = ((c + r) * 52845 + 22719) & 0xffff; return c; }));
  const num = (v) => (v >= -107 && v <= 107 ? [v + 139] : v > 0 ? [247 + ((v - 108) >> 8), (v - 108) & 255] : [251 + ((-v - 108) >> 8), (-v - 108) & 255]);
  const glyph = (...ops) => crypt(Buffer.from([0, 0, 0, 0, ...ops.flat()]), 4330);
  const HSBW = 13, HMOVE = 22, HLINE = 6, VLINE = 7, CLOSE = 9, END = 14;
  const box = glyph(num(0), num(600), HSBW, num(100), HMOVE, num(400), HLINE, num(700), VLINE, num(-400), HLINE, CLOSE, END);
  const none = glyph(num(0), num(600), HSBW, END);
  const head = L("%!PS-AdobeFont-1.0: Proof\n/FontName /Proof def\n/FontType 1 def\n/Encoding StandardEncoding def\ncurrentfile eexec\n");
  const body = crypt(Buffer.concat([L("0000dup /Private 8 dict dup begin\n/lenIV 4 def\n/CharStrings 2 dict dup begin\n"),
    L(`/.notdef ${none.length} RD `), none, L(` ND\n/A ${box.length} RD `), box, L(" ND\nend\nend\nmark currentfile closefile\n")]), 55665);
  return onePage("/Font<</F 5 0 R>>", "BT /F 40 Tf 60 100 Td (A) Tj ET q BT /F 40 Tf 7 Tr 60 40 Td (AAA) Tj ET 1 0 0 rg 0 0 300 80 re f Q", [
    "<</Type/Font/Subtype/Type1/BaseFont/Proof/FirstChar 65/LastChar 65/Widths[600]/FontDescriptor 6 0 R/FontMatrix[0.001 0 0 0.001 0 (0\\); globalThis.__pdfScriptRan = true; //)]>>",
    "<</Type/FontDescriptor/FontName/Proof/Flags 4/FontBBox[0 0 600 700]/ItalicAngle 0/Ascent 700/Descent 0/CapHeight 700/StemV 80/FontFile 7 0 R>>",
    stream(`/Length1 ${head.length}/Length2 ${body.length}/Length3 0`, Buffer.concat([head, body])),
  ]);
}

// one 48 x 48 picture (a disc left of the middle, a box on the right) in each format that has its own decoder
const PICTURES = {
  jpx: ["/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/JPXDecode", "AAAADGpQICANCocKAAAAFGZ0eXBqcDIgAAAAAGpwMiAAAAAtanAyaAAAABZpaGRyAAAAMAAAADAAAwcHAAAAAAAPY29scgEAAAAAABAAAAEcanAyY/9P/1EALwAAAAAAMAAAADAAAAAAAAAAAAAAADAAAAAwAAAAAAAAAAAAAwcBAQcBAQcBAf9SAAwAAAABAQQEBAAB/1wAEEBASEhQSEhQSEhQSEhQ/2QAJQABQ3JlYXRlZCBieSBPcGVuSlBFRyB2ZXJzaW9uIDIuNS40/5AACgAAAAAAmAAB/5PPjDgGsEQC57UV3yiAAYKXO14haFHfKIANz8dIzD4XzcIo+ILDDBNgEw3XcScUtAHHhL5AscGAFNaM3RsolCwkEyy+x4W+MNPgEBSk98SaFNChT27pC4UNG8JIRB+jvMhGI90MZf80zh5wwADWKuRD0YsbG5BXBh6Azh5Ggc3JrUhknIyCn4CAgID/2Q=="],
  jbig2: ["/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/JBIG2Decode", "AAAAADAAAQAAABMAAAAwAAAAMAAAAAAAAAAAAAAAAAAAASYAAQAAAE0AAAAwAAAAMAAAAAAAAAAAAAEmoMn8st////yYF/zMvhBgjTLvCf9P/f9P///+v/BkWf/f//+1+vtfDQI0y7wwv4//4j/h////wAQAQA=="],
  fax: ["/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns 48/Rows 48>>", "JqDJ/LLf///8mBf8zL4QYI0y7wn/T/3/T////r/wZFn/3///tfr7Xw0CNMu8ML+P/+I/4f///8AEAEA="],
};
/** the picture at x 20 to 164, y 8 to 152 of a 200 x 160 page */
export const picture = (kind) => onePage("/XObject<</I 5 0 R>>", "q 144 0 0 144 20 8 cm /I Do Q",
  [stream(`/Type/XObject/Subtype/Image/Width 48/Height 48${PICTURES[kind][0]}`, Buffer.from(PICTURES[kind][1], "base64"))]);

/** Korean text whose font is not in the file: pdf.js needs the packed CMaps to read it */
export function korean(text, vertical = false) {
  const hex = Buffer.from(text, "utf16le").swap16().toString("hex"), cmap = vertical ? "UniKS-UTF16-V" : "UniKS-UTF16-H";
  return onePage("/Font<</K 5 0 R>>", `BT /K 14 Tf ${vertical ? "100 150" : "10 80"} Td <${hex}> Tj ET`, [
    `<</Type/Font/Subtype/Type0/BaseFont/HYGoThic-Medium-${cmap}/Encoding/${cmap}/DescendantFonts[6 0 R]>>`,
    "<</Type/Font/Subtype/CIDFontType0/BaseFont/HYGoThic-Medium/CIDSystemInfo<</Registry(Adobe)/Ordering(Korea1)/Supplement 2>>/FontDescriptor 7 0 R/DW 1000>>",
    "<</Type/FontDescriptor/FontName/HYGoThic-Medium/Flags 6/FontBBox[0 -200 1000 900]/ItalicAngle 0/Ascent 880/Descent -120/CapHeight 700/StemV 80>>",
  ]);
}
/** a page turned a quarter whose unit is 1/36 inch: sizes and places must stay in the PDF's own units */
export const turnedUserUnit = () => onePage("", "0 0 1 rg 10 20 30 40 re f", [], "/Rotate 90/UserUnit 2");
