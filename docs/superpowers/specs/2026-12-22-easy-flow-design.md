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
