# No canvas

`pdfjs-dist` 3 lists the native `canvas` package as an optional dependency, for drawing pages in Node. Sealworks only
runs PDF.js in a browser window, so it never loads `canvas`. Installing it still downloaded a prebuilt native library on
every `npm ci`, and unpacked it with an old `tar` that has known security problems and no fixed release that works there.

`desktop/package.json` and `mobile/package.json` list this empty package as `canvas` instead, and npm uses it for
`pdfjs-dist` too. Its version is the one it stands in for: npm only accepts it in the range `pdfjs-dist` asks for, and
advisories for older `canvas` versions don't match it. When `pdfjs-dist` is updated to a version that no longer asks for
`canvas`, remove this folder and those lines.
