# One app on the phone and the desk: the editor in four modes (design, 2026-12-06)

Status: direction A picked and this design approved by the owner on 2026-12-06, with the
signature-spot suggestion in scope. Mockups: https://claude.ai/artifact/4D6Db5aBX4zBLeJoYmS3PG
(private canvas, four rows of mobile 390×844 next to desktop 1280×800).

## Why

The owner wants the mobile app's layout, look and flow redone from the ground up. Two things
bother them. It looks like something an AI produced, and the phone and the desktop app don't
feel like one product. They want it to become much easier to use. Today both run the same page,
`web/pdf-editor.html`, but the phone layout grew by folding desktop controls into a bottom bar and
a ⋮ menu, so the two diverge exactly where people work.

What's wrong today, from the device screenshots (`mobile/test/out`, `desktop/test/out`):

- **The phone hides the product in ⋮.** `moreItems()` lists about twenty commands in one column:
  open, pages, cover, find and cover, pre-send check, copy for one use, save as form, three slot
  kinds, request signatures, make many, five zoom commands, verify, sealer, language, about.
  Find and cover, a headline feature, is the fourth item in an overflow menu.
- **The phone editor stacks chrome.** The selection bar (`#sel-bar`: 조정/복제/쪽 이동/간인/지우기)
  sits on top of the bottom bar (`#bottombar`), and a long press opens a third menu that repeats
  조정. With the sample banner on top, about a quarter of the screen is controls.
- **Home is mostly explanation.** The empty state is a dashed box with three
  paragraphs and two buttons, and the bottom bar repeats both buttons. The desktop Library shows
  a three-line glossary (Library / Original / Saved file) above the table. Filter tabs appear before
  there is anything to filter. The examples gallery sits inline on the phone.
- **Find and cover makes you shuttle.** Setup is a nine-checkbox form. Review is a checkbox list
  where each row has a "Show" button that leaves the dialog for a peek mode, with a dark tip saying
  "go back to the list".
- **The desktop toolbar is a strip of fifteen controls.** Labels drop out below 1360 px, and the
  right panel ends in a keyboard-shortcut list.

What's already right and stays: the tokens have a voice (`--accent` "ballpoint ink" #2446c7,
`--seal` "인주" #c3302a, paper on a cool stage), IBM Plex Sans KR and Plex Mono, the honest copy
rules in `docs/design/workflows.md`, and the offline, original-untouched model.

## Goals

1. One map of the app, identical on phone and desktop: the same four editor modes, with the same
   names, order and icons, and the same panel content in the same order.
2. Every command reachable within two taps of the mode it belongs to. Nothing important lives
   only in ⋮.
3. On the phone, the page gets the screen. At most one bar of chrome at the bottom, plus whatever
   panel the person opened.
4. Tools appear where the eye already is. A selected item's actions sit next to the item. A found
   number is reviewed on the page, not in a list.
5. It looks like Sealworks: the product's own tokens and words, with no explanation walls,
   duplicated buttons or decoration that has no job.

## Non-goals

- No new features, except the one marked below (the signature-spot suggestion). Every existing
  command keeps working, just from a new place.
- No change to what gets written to a PDF, to sealing, OCR, find logic, the Library's storage or
  the write allowlist.
- No new native code on Android or desktop. Capacitor and Electron shims stay as they are.
- No iOS app. "Mobile" here is the Android app on Capacitor, plus any narrow desktop window.

## Anti-goals (failure even if it works)

- Desktop users get slower. Every current keyboard shortcut keeps working, and every desktop
  command stays one click or one shortcut away.
- A feature becomes harder to find than it is today.
- A restyle in trendy clothes: gradients, glass, emoji, eyebrow labels, three equal cards as
  layout.
- Tests are deleted to make a phase pass. A test changes only when the place a command lives has
  changed, and the change says so.

## Constraints

- One page (`web/pdf-editor.html`, about 11,500 lines), two shells: Electron (`desktop/`) and
  Capacitor (`mobile/`, Android). The compact layout switches on today at `max-width: 879px` or
  `pointer: coarse and max-height: 520px`. That stays the switch.
- Every string goes through the `data-i18n` dictionary in Korean and English.
- UI ids are tested. `mobile/test/android.mjs` (46 checks on a Galaxy Flip4) and
  `mobile/test/device-touch.mjs`, plus `desktop/test/workflows-*.mjs`, which run each flow in a
  desktop window and an Android-sized window and save screenshots. They reach `#bottombar`,
  `#bb-*`, `#sel-bar`, `#sb-*`, `#btn-more`, `#btn-find`, `#btn-cover` and the dialogs.
- Seal features exist only where `S.seal` is set (`has-seal`). Their entries hide elsewhere, as
  today.
- Store builds in review are frozen (workflows.md rule 7). This work goes into the next version
  after 1.4.0.

## Approaches considered

- **A. Four modes, one set of parts (picked).** The editor gets four modes: 서명·도장 / 가리기 /
  쪽 / 점검. On the phone they form the bottom bar. On the desktop they are a segmented control in
  the title bar. Each mode has one panel, shown as a bottom sheet on the phone and as the right
  panel on the desktop, with the same content. Save, seal and share-out move to one 완료 button.
  This has the biggest payoff and the most work, and many test selectors move.
- **B. Task wizards.** Home offers tasks and each one runs as steps. It's easy the first time,
  slow for free editing, and leaves two ways to do everything.
- **C. Restyle in place.** Spacing, wording and menu order only. Cheapest, but ⋮ stays the problem.

The owner picked A on 2026-12-06. Home borrows B's one good idea: starting from a task.

## The design

### 1. The map

| Where | What lives there (current command → new home) |
|---|---|
| **Home** | recent documents; PDF 열기 (⌘O); three task starts; search; examples (one link); 내 서명·도장 (the library: add, draw, text, rename, without a document); 저장한 서식 (open one, 여러 개 만들기, sign-here, without a document; shown when any exist); settings (language, about, sealer, store info) |
| **Mode 서명·도장** | signature, stamp, text & date, image, draw (`dlg-draw`, `dlg-text`, image picker); fields for others to fill (서명 칸 / 체크 칸 / 사진 칸, `slotMenuItems`); request signatures; saved forms (use one) |
| **Mode 가리기** | draw a cover box (`startCover`); find and cover (`openFind`); copy for one use (`openKit`) |
| **Mode 쪽** | everything in `dlg-pages` (add from PDF or images, reorder, rotate, remove, range). Phase 1: the panel offers add-from-PDF, add-from-images and "쪽 정리…", which opens today's dialog. Phase 5: a page sorter replaces the dialog (see §3) |
| **Mode 점검** | pre-send check (`openSaveDialog({check:true})`), hidden text (`dlg-hidden`); at the bottom, "받은 PDF 봉인 확인…" (`openVerify`, which still checks a PDF the person picks, as today) |
| **완료** | save as file (`dlg-save`, with its seal option), save as form (`openFormDialog`), make many (`openMany`) |
| **On the item** | duplicate, 간인, move to page, delete, plus ⋯ for center, all pages, adjust |
| **View** | zoom: pinch and double-tap on the phone; desktop keeps ⌘+ ⌘− ⌘0 ⌘8 ⌘9 and a zoom menu in the title bar |

⋮ goes away in the editor. On home it becomes a settings button.

### 2. The shell

**Phone (compact).** The title bar holds back, the document name with its save state ("자동
저장됨"), and 완료. Below is the page. At the bottom is the mode bar (four items, icon and label,
≥56 px tall, inside the safe area). Undo and redo float bottom-left above the mode bar, shown only
when there's history. The page indicator floats bottom-right. `#bottombar` is retired, and
`#sel-bar` goes in phase 2 (§4). The sample banner becomes a slim line under the title bar, never over the page.

**Desktop.** The title bar holds back to Library, the name and state, the mode switch in the
middle, then undo/redo, a zoom menu and 완료. Left, the page rail as today. Right, the mode panel
(300 px). The status bar keeps page number, language and "files stay on this device". The
shortcut list leaves the panel and opens with `?`.

**Width in between.** A tablet in landscape or a desktop window ≥880 px gets the desktop shell.
Below that, the phone shell. Same switch as today.

### 3. Mode panels

One panel per mode, built once and placed by layout. On the phone it's a bottom sheet with three
heights: peek (title and first row), half, and full. The existing sheet code (`openSheet`,
`.sheet-grip`) grows a third stop. Opening a mode on the phone shows the sheet at peek, and
tapping the active mode again hides it. On the desktop the panel is always open on the right and
the rail toggle stays.

The 서명·도장 panel ("무엇을 넣을까요?") holds tiles for the person's saved signatures and
stamps (most recent first), today's date, then "+ 새로 그리기" and "+ 이미지에서" (photo of a paper
stamp, background removed by the existing `removeBg`), a primary action that places the selected
tile, and below it "상대에게 받을 칸" chips. A tap places the item at the suggested spot, or in view
when there isn't one. On the desktop, dragging a tile onto the page also works.

When an item is selected, the panel shows that item's settings at the top (size, ink, opacity,
rotation, as in today's inspector), and the tiles move below.

**What a mode changes** (builder-check answers, the designer's call):

- A mode changes the panel and one gesture: in 가리기 with a mouse, dragging on an empty part of
  the page draws a cover box (today's `startCover` toggle becomes "being in 가리기"). A finger
  still scrolls in every mode, so on touch the 가리기 panel's "상자 놓기" places a box in view, as
  `placeCover()` does today, and the person drags its handles. In every other mode an empty drag
  pans or scrolls, as today.
- Placed items can be selected, moved and deleted in any mode. Selecting one never switches mode.
  Its settings (today's inspector) show at the top of whichever panel is open; on the phone,
  ⋯ → 조정 opens them in the sheet.
- A document opens in 서명·도장, or in the mode its task start chose (가리기 for "번호 가리고
  제출하기"). Each document remembers its last mode.
- On the phone a mode is always active. Hiding the sheet keeps the mode, and the bar still shows
  it.
- **쪽 as a sorter (phase 5).** In 쪽 mode the stage shows all pages as a grid of thumbnails you
  drag to reorder, with rotate and delete on each; the panel keeps add-from-PDF/images, images per
  page, and save a range. The desktop rail hides while the sorter is up, because the stage is now
  the rail. Until phase 5, 쪽's panel opens today's `dlg-pages`.

### 4. Acting on an item

A selected item gets a small dark action bar just above it: 복제 · 간인 · 다른 쪽 · delete, and ⋯
for the rest. It flips below the item near the top edge and stays inside the page column. Handles
are 16 px circles with a 44 px hit area on touch. This replaces `#sel-bar` and the long-press
menu. Keyboard behaviour on the desktop is unchanged.

### 5. 완료

완료 opens a short sheet (phone) or popover (desktop): **파일로 저장** (the current save dialog,
seal toggle included), **서식으로 저장**, **여러 개 만들기**. ⌘S still opens save directly. The
title bar shows the document's state the way home does (파일 저장 전 / 파일로 저장됨 / 봉인됨).

### 6. Find and cover

Setup becomes a sheet or panel: kind chips (the same kinds, last choice remembered, business
number off by default as today), the half-cover option, your own words, and 찾기.

Review happens on the page. Covered spots are drawn solid, ones you kept show struck through,
the current one has a thick 인주 outline, and pending ones are dashed. A card shows "4 / 9 · 1쪽 ·
계좌번호", the masked value in Plex Mono, and two buttons: **그대로 두기** and **가리기** (desktop
keys N and Space, ← → to move). Below are "남은 n곳 한꺼번에 가리기" and a 목록 toggle that shows
the full list (phone: full sheet; desktop: always under the card). A progress strip shows done,
kept, current and pending. Pages read by OCR show a quiet note to look at that page again.
Nothing changes in what gets found or how covering is applied (`applyFind`). Only the review
surface and its order change.

**When covers land** (the designer's call, keeping today's safe default): review stays opt-out.
Every found spot starts as "will be covered". 가리기 and 그대로 두기 only mark a spot, and the page
previews marked spots as solid or struck through. Nothing is written until the card's finish
button, "n곳 가리기", runs `applyFind()` once, as one undo step, the way `#find-apply` does today.
"남은 n곳 한꺼번에 가리기" marks the rest and finishes. Leaving review any other way (closing it,
switching mode, going back to Library) asks "n곳을 아직 가리지 않았어요" with 가리고 나가기 /
가리지 않고 나가기.

### 7. Home

Home has, in order: recent documents (thumbnail, name, one line of facts, a state chip); "새 PDF로
시작" with three tasks (서명하고 돌려보내기 → 서명·도장; 번호 가리고 제출하기 → today's copy for
one use, `openKit`, which works without a document, as it does now; 받은 PDF 봉인 확인 → verify,
only with `S.seal`); then 내 서명·도장 and 저장한 서식 as two rows that open today's home side
panel content (library, forms list) as a sheet on the phone and the right panel on the desktop;
"예시 문서로 먼저 해 보기" as one link to the gallery. PDF 열기 is the one primary button: bottom of the screen on the phone,
the title bar on the desktop. The glossary block goes. Its three facts move into the empty state
(one sentence) and About. Filter tabs move behind search and show only when there are more than
eight documents. The empty state is one line and the open button; the dashed card goes.

### 8. Look

- Keep the tokens. Ink blue is the only action color. 인주 red means seal or cover and nothing
  else. Amber marks "changed after sealing" and "look again". Green means saved.
- Ink as a material: signatures in ink blue, stamps as 인주 rings, covered text as solid bars.
  This is the one signature detail, and nothing else is decorative.
- Type: Plex Sans KR for UI, Plex Mono for numbers, masks, page numbers and shortcuts. Sentence
  case, no eyebrow labels, no explanatory paragraphs where a control can teach.
- Shape: 10 to 14 px radii on touch controls, 8 px on desktop controls, hairline dividers over
  boxed cards, one shadow for floating things.
- Dark mode reaches parity with every new surface. Contrast is 4.5:1 for text.

### 9. Seamless rules

These rules hold for every surface: same noun, same icon, same order, same first action. A
feature added later gets its home in the map (§1) on both form factors in the same change.

## New capability (in scope, owner's decision 2026-12-06)

**Suggesting where to sign.** When the 서명·도장 panel opens, look for "(인)", "서명", "날인" or a
signature line in the page's text (text layer, or OCR text where a page was read). Offer the
nearest match as a dashed target: "(인) 자리에 서명 놓기". Nothing is placed until the person taps it.
This reuses `pageText` and find's word matching. It's the only new behaviour in this design.
It never starts an OCR read on its own: it uses a page's text layer, or OCR text only if that page
was already read (for example by find). A scanned page that hasn't been read gets no suggestion.

## Order of work

Each phase ships on its own, behind no flag, with its tests updated in the same change.

1. **Shell and map.** Mode bar (phone), mode switch (desktop), the four panels hosting today's
   controls as they are (쪽 opens `dlg-pages`), 가리기's drag-to-cover, and 완료. ⋮ is
   retired in the editor and `#bottombar` leaves the editor (home keeps it until phase 5). `#sel-bar` stays until phase 2, so the phone never
   loses 복제/간인/다른 쪽/삭제. This is the biggest win and the biggest test churn.
2. **Item action bar** next to the selection, replacing `#sel-bar` and the long-press menu.
3. **Find and cover on the page.** Review card, progress strip, list toggle, keys, the leave
   prompt.
4. **서명·도장 panel** unified on both, with the photo-stamp entry and the spot suggestion.
5. **Home and the page sorter.** Recent first, task starts, library and forms rows, glossary out;
   쪽 becomes a sorter in the stage.
6. **Polish.** States (empty, loading, OCR reading, error), dark mode, accessibility, and a
   390/1440 pass on every screen with the existing screenshot runs.

## Testing

- Existing suites stay green after each phase: `desktop` `npm test`, `workflows-*.mjs` in desktop
  and Android-sized windows, `mobile/test/android.mjs` and `device-touch.mjs` on the Flip4 using
  only `com.falconoon.sealworks.dev`.
- Where a test opens a command through ⋮ or `#bb-*`, it opens it through the mode instead. Each
  such change is listed in the phase's commit message.
- Each phase saves before/after screenshots at 390×844 and 1440×900 to `*/test/out`.

## Left to the builder

The exact CSS and breakpoints inside the compact range, sheet physics, icon drawing (one stroke
weight, the existing 16-unit set), motion (short, eased out, respecting reduced motion), how the
mode panels are factored in the code, and new i18n keys with Korean and English text in the
style of the existing dictionary.
