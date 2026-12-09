# The native frame's screenshot set

Thirty-six pictures of the debug app (`com.falconoon.sealworks.dev`, native frame on), the same nine scenes as the
spike's set in `spikes/android-native-shell/screenshots/`, so the two can be compared name for name. Every scene comes
in `-light` and `-dark`; `cover-screen-*` are the same scenes at the Flip4 cover screen's size (260×512dp).

Taken by `node test/frame-shots.mjs --serial emulator-5584` on the Pixel 7 emulator (1080×2400, 420dpi; the cover
size is `wm size 683x1344`). The script clears the app's data before each of the four passes, sets the page to Korean,
and opens only the app's own example contract, so no personal data appears. It captures each scene once the frame
shows it, crops off the status bar and halves the picture. It puts the night mode and the window size back when it
ends, even after a failure. It refuses any serial that isn't an emulator, because it clears the app's data.

- `home`: the Library of a fresh install, with the native top bar and the bottom bar's 새 PDF 열기 button.
- `editor-sign`: the example contract in 서명·도장 mode, with the native mode bar at the bottom.
- `done-menu`: 완료's native menu (파일로 저장, 서식으로 저장, 여러 개 만들기).
- `save-sheet`: 파일로 저장 as a native sheet, with the page's own form inside it.
- `saved-snackbar`: the snackbar after saving (in test mode the file goes to the app's private test folder).
- `inspector`: the newest item on page 1 selected and its inspector (X·Y·W·H, rotation, opacity, ink) open.
- `signature-pad`: the native signature pad with one wave drawn by `input motionevent`.
- `page-sorter`: 쪽 정리's native cards. A dot on a card means that page has a signature or stamp. On the cover
  screen the sheet is scrolled to the cards, which come one to a row there so each keeps its four buttons.
- `cover-mode`: 가리기 picked from the native mode bar, with its sheet open.

To take the set again (about four minutes), build the frame-on debug app, install it on the emulator, and run the
script with `--out <dir>` if the pictures should go somewhere other than this folder.
