# Easy flow: live scan and one step at a time — design, 2026-12-22

Owner's request (2026-12-22): follow Scanner Pro's scan flow as closely as we can, live, including what comes after the
shot; and the app as a whole is too complicated: instead of everything on one screen, go through each job in order like
Toss, detecting what matters and asking only for a tap on "confirm" or "other".

This replaces two earlier decisions: "no camera permission, the system camera takes the photo" (2026-12-16) and "no live
camera screen" (2026-12-20). A live outline is impossible without our own camera screen, and that needs CAMERA. Still
in force: no network, no ML Kit, no Play services, nothing leaves the device.

## Rules for every step

1. One question on a screen, as its large title. One wide button at the bottom, whose words say what it does.
2. What can be detected is detected first and shown as the answer; the person confirms it.
3. Everything else is behind one quiet second button that opens a bottom sheet (그 외, 고치기).
4. Tapping a single choice moves on. Back goes one step back and keeps what was done. Only losing pages is asked about.
5. 해요체, active, short. A button is a verb phrase that stands alone. Errors say what to do next and offer it.
6. Nothing forced: a step with nothing to decide is skipped. The full editor stays, one tap away, for everything else.

## A. Scan (Android, native)

### A1. Camera
Black, edge to edge, portrait phone first; also a Flip's cover screen, landscape and the unfolded sizes.
- Top: 닫기 (left), 손전등 (right, hidden without a flash).
- The preview (4:3, whole frame visible, so what is outlined is what is taken) with the live outline: translucent
  brand fill and a 2.5dp line, corners moving smoothly between frames; it fades when the paper is lost.
- One state line in a pill above the controls:
  종이를 비춰 주세요 → 그대로 잠깐만요 → 찍었어요 → 다음 쪽을 비춰 주세요. Dark: 어두워요. 손전등을 켜 보세요.
  No paper for 8 s: 셔터를 눌러 직접 찍어 주세요. Paper under ~20 % of the frame: 조금 더 가까이 비춰 주세요.
- Bottom: 사진에서 고르기 (left, the system photo picker, no permission), the shutter (centre) with a ring that fills
  while the paper is steady, and the pages taken (right): last thumbnail, count badge and 완료. Below: 자동 / 수동,
  remembered.
- Auto shot: every corner within 2 % of the frame's long side over 900 ms, at least 5 looks, focus and exposure
  settled, the paper ≥ 20 % of the frame and not cut by its edge. After a shot it re-arms only once the paper went away
  or clearly moved/changed (so one page isn't taken twice). The shutter and both volume keys always shoot.
- A shot: short haptic, the frame blinks, the page flies to the thumbnail; the camera is ready again at once. Finding
  in the full photo, flattening and the look run behind it, in order.
- No permission yet: the system asks as the camera opens. Refused: 카메라를 켜면 종이를 바로 찾아 드려요, button
  카메라 허용하기 (asks again, or the app's settings), second 사진에서 고르기.

### A2. Check ("이대로 쓸까요?")
Opened by 완료. The page large (swipe between pages, "2 / 3"), the bottom button **이대로 쓰기**, second **고치기**, and
한 장 더 찍기 as a quiet button at the top end.
- 고치기 opens a sheet: 모서리 맞추기, 색 바꾸기 (원본, 컬러 문서, 회색조, 흑백), 돌리기, 다시 찍기, 이 쪽 지우기.
  색 바꾸기 applies to every page and is remembered; the first default is 컬러 문서.
- A page whose paper wasn't found (or doubtful) opens first, titled **모서리를 확인해 주세요**, with **모서리 맞추기**
  as the big button and 이대로 쓰기 as the second.
- 모서리 맞추기: today's corner screen (handles, loupe, TalkBack moves), button **이대로 맞추기**.
- The flow still answers with flattened JPEGs in its folder (ScanFiles.writeDone): the page's side doesn't change.
- Process death: pages (photo, corners, turns, look) come back.

### A3. Not here
Book, count, measure, QR and translate modes, page curl, eraser.

## B. The app, one step at a time (phones)

On 2026-12-06 "task wizards" were turned down: easy once, slow for people who edit freely, and two ways to do
everything. The owner now wants them. The answer to those objections: the four-mode editor stays whole, as **직접 편집**,
one tap from every step; the steps call the editor's own functions, so there is one way things are done underneath; and
**간편하게 쓰기** in the ⋮ menu turns the steps off for good (pref `easy`, on by default in the phone app only).
Desktop, tablets in the wide layout, sign-here (kiosk) and the frame-off build's editor don't change.

### B1. How it is drawn
The page draws the steps (as kiosk does), so they work with and without the native frame and are tested in a browser.
`FLOW` holds `{ goal, step, history }`. Two shapes:
- **sheet step**: a full screen of its own: 뒤로 at the top left, 직접 편집 as quiet text at the top right, the question,
  the answer (a preview, choices or one input), the bottom button and at most one quiet second button.
- **stage step**: the same top and bottom, with the real editor page between them, so placing and dragging are the
  editor's own.
While a step shows, the mirror posts `view: "flow"` and the native frame draws no chrome. Android's back goes through
`handleBack`. Steps with 3 or more parts have a thin progress bar. Moving slides 200 ms, not at all with reduced motion.
Everything done in a step is on the editor's undo stack.

### B2. Home
Title **무엇을 할까요?** Then:
1. **종이 찍기** — the wide bottom button (scan → B3).
2. Four rows, icon and one line: **PDF 열기**, **서명·도장 넣기**, **번호 가리기**, **신분증 사본 만들기**. A row that needs a
   document opens the picker and goes straight to its job (B4, B5, B6).
3. **최근 문서**: the last three, one line each, and 모두 보기 (today's library with search, filters and examples).
봉인 확인 and the rest stay in ⋮. The native library bar isn't shown here; today's library keeps it.

### B3. After a document arrives (opened, shared in, scanned)
Looked for in the background, never blocking: ID numbers (text only), places to sign, an ID-card-shaped scan, items not
saved yet. The first that holds is the question; the others follow in the list.
| Found | Title | Button | Second |
|---|---|---|---|
| ID-card-shaped scan | 신분증을 찍었네요. 제출용 사본을 만들까요? | 사본 만들기 | 다른 일 하기 |
| ID numbers | {주민등록번호} {n}곳을 찾았어요. 가릴까요? | 가리기 | 다른 일 하기 |
| places to sign | {n}쪽에 서명할 곳이 있어요 | 서명하기 | 다른 일 하기 |
| nothing, scanned | {n}쪽짜리 PDF를 만들었어요 | 저장하기 | 다른 일 하기 |
| nothing, opened | 이 문서로 무엇을 할까요? | (rows) | |
The rows (also behind 다른 일 하기): 서명·도장 넣기, 번호 가리기, 저장하고 보내기, 직접 편집. A preview of the first page is
above. S5's toast is quiet while the steps are on: this screen asks instead. Detection that finishes late updates the
screen only while the person hasn't touched it.

### B4. 서명·도장 넣기
1. **무엇을 넣을까요?** Saved signatures and stamps as large tiles, the last used first; a tap moves on. None saved: this
   step is **서명을 그려 주세요** with the pad straight away. 그 외 sheet: 새로 그리기, 도장 사진 고르기, 글자로 만들기.
2. **여기에 넣을까요?** (stage) The item already on the best place found, else the visible page's middle:
   **여기에 넣기**. More places: 다음 자리 as the second button. Drag and pinch still move and size it.
3. A stamp in a document of 2 pages or more: **쪽 사이에 간인도 찍을까요?** 간인 찍기 / 건너뛰기.
4. **하나 더 넣을까요?** is not asked: the save step has 더 넣기 as its second button.

### B5. 번호 가리기
1. Finding, with progress for scans (OCR), and 그만 찾기.
2. **{n}곳을 가릴까요?** Each find as a card: a crop of the page with the cover drawn on it, its kind and page, on by
   default; a tap turns it off. **{n}곳 가리기**. Second: 직접 고르기 (stage, draw a cover box).
3. None: **가릴 번호를 찾지 못했어요** with 직접 고르기, second 저장하기.

### B6. 신분증 사본 만들기
**신분증을 찍어 주세요** (scan; 사진에서 고르기 as the second; skipped when the open scan is the card) → **어디에 낼까요?** (one
input, recent recipients as chips; kind 신분증 chosen, 그 외 for the other kinds) → finding → **이대로 만들까요?** (preview with
the number covered and the watermark) → B7. It uses the copy maker's own functions.

### B7. 저장
**이 이름으로 저장할까요?** Name filled in, the summary in one line (서명 1개, 가린 곳 2개). **저장하기**. 그 외 sheet: 봉인하기
(on/off, remembered), 파일 크기, the rest of today's save sheet as 자세히. The before-send check runs by itself; if it
finds something that must be looked at, that is asked first, one at a time, with its fix as the button.
Then **저장했어요**: **보내기** (Android's share sheet), second 처음으로. 열기 in 그 외.

### B8. Pieces shared between builders
- `findSignSpots(pages?) → Promise<Spot[]>`, best first: `{ page, x, y, w, h, kind: "sign"|"stamp", label, mine }`, page
  as an index into `S.pages`, the box in the same page coordinates as a placed item. From text with positions (서명, 서명란,
  날인, 성명 … (인), (서명), signature lines, Signature:) and empty signature form fields. No OCR started for it (words
  already read from scans count). `mine` is true/false where the label tells (을, 임차인, 근로자, 신청인 … against 갑, 임대인,
  사업주), else null.
- `desktop.shareFile(doc)`: ACTION_SEND of the saved PDF with a read grant, like `openWith`; present only where it works.
