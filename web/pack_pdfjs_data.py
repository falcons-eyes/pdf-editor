"""Copy pdf.js beside the page, with its CMaps and standard fonts packed into JSON.

The artifact host serves only web file types, so the binary .bcmap / .pfb
files pdf.js loads on demand are shipped as base64 inside two JSON files.
The page reads them through its own BinaryDataFactory. For the same reason the
.mjs files are named .js; their bytes are the npm package's (desktop/scripts/build-page.mjs
checks that against the installed version).

    python3 web/pack_pdfjs_data.py desktop/node_modules/pdfjs-dist

The legacy build is the one to use: the other needs newer browser features than
the Android System WebView of Android 8 and 9 has (it stopped at version 138).
The two *_nowasm_fallback.js files decode JPEG 2000, JBIG2 and fax images
without WebAssembly, which the page's policy doesn't allow.

Only Korean CMaps are kept (Adobe-Korea1, KSC*, UniKS*); add prefixes to
CMAP_PREFIXES if other CJK documents must render without embedded fonts.
"""

import base64
import json
import pathlib
import sys

CMAP_PREFIXES = ("Adobe-Korea1-", "KSC", "UniKS-")
# file in the package -> file beside the page
SCRIPTS = {
    "legacy/build/pdf.min.mjs": "pdf.min.js",
    "legacy/build/pdf.worker.min.mjs": "pdf.worker.min.js",
    "wasm/openjpeg_nowasm_fallback.js": "openjpeg_nowasm_fallback.js",
    "wasm/jbig2_nowasm_fallback.js": "jbig2_nowasm_fallback.js",
}
OUT = pathlib.Path(__file__).resolve().parent / "vendor" / "pdfjs"


def pack(files):
    return {f.name: base64.b64encode(f.read_bytes()).decode("ascii") for f in sorted(files)}


def main(pkg: pathlib.Path):
    cmaps = [f for f in (pkg / "cmaps").glob("*.bcmap") if f.name.startswith(CMAP_PREFIXES)]
    cmap_data = {k.removesuffix(".bcmap"): v for k, v in pack(cmaps).items()}
    fonts = [f for f in (pkg / "standard_fonts").iterdir() if f.suffix in (".pfb", ".ttf")]
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "cmaps-ko.json").write_text(json.dumps(cmap_data, separators=(",", ":")))
    (OUT / "standard-fonts.json").write_text(json.dumps(pack(fonts), separators=(",", ":")))
    for name, out in SCRIPTS.items():
        (OUT / out).write_bytes((pkg / name).read_bytes())
    licenses = {
        "LICENSE": "LICENSE.txt",  # pdf.js (Apache-2.0)
        "cmaps/LICENSE": "LICENSE_CMAPS.txt",  # Adobe CMaps (BSD-3-Clause)
        "standard_fonts/LICENSE_FOXIT": "LICENSE_FOXIT.txt",
        "standard_fonts/LICENSE_LIBERATION": "LICENSE_LIBERATION.txt",
        "wasm/LICENSE_OPENJPEG": "LICENSE_OPENJPEG.txt",
        "wasm/LICENSE_JBIG2": "LICENSE_JBIG2.txt",
    }
    for name, out in licenses.items():
        (OUT / out).write_text((pkg / name).read_text())
    print(f"{len(cmap_data)} CMaps, {len(fonts)} fonts -> {OUT}")


if __name__ == "__main__":
    main(pathlib.Path(sys.argv[1]))
