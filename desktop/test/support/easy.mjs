// The phone app starts one step at a time (the easy flow, pref `easy`); suites that test the editor, the Library and
// the dialogs directly turn it off, as 간편하게 쓰기 in the ⋮ menu does. workflows-easy.mjs tests the steps themselves.
import fs from "node:fs";
import path from "node:path";

/** Set prefs in a throwaway home folder (the app's prefs.json there) before a page loads from it. */
export function setPrefs(home, prefs) {
  const file = path.join(home, "Library", "Application Support", "PDF Editor", "prefs.json");
  let have = {}; try { have = JSON.parse(fs.readFileSync(file, "utf8")); } catch {}
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, JSON.stringify({ ...have, ...prefs }));
}
export const easyOff = (home) => setPrefs(home, { easy: false });
