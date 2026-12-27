# Microsoft Store listing (Sealworks, 2.1.0)

Draft of 2026-12-27; nothing has been submitted. The app is the Electron Windows build as an MSIX package
(`docs/design/msstore-build.md`). It has no live camera scan and no step-by-step mode (those are Android's), so the
text isn't a copy of `mobile/store/listing.md`. Don't put URLs in the description: they have their own fields.

Limits (Microsoft Learn, 2026-12-18): description 10,000 characters, what's new 1,500, short description 1,000 (270 shown),
features 20 × 200. A description and one screenshot are required.

## English (en-US)

**Product name**: Sealworks (must equal the reserved name)

**Short description**: Sign and stamp PDFs, cover ID and card numbers, and seal the file so later edits show. Works offline, no account.

**Description**:

```
Drag your signature or stamp onto a PDF and save it as a new file.
No printing and no uploading. Everything happens on your PC, and your files never leave it.

Three steps
1. Open a PDF: drop it on the window, or choose Open with in File Explorer.
2. Place your signature or stamp: drag it where it belongs, then adjust size, angle and opacity.
3. Press Done: the original stays untouched; you get a new copy such as "Contract_signed.pdf".

Sign & stamp
• Draw your signature with a mouse, touchpad or pen, in your choice of ink color and weight.
• Import stamps and images (PNG, JPG) or paste them. Photos of ink stamps get their white background removed.
• Make text and date stamps: your name, today's date, "Copy" and more, in several typefaces.
• Copy an item to other pages, or place it at the same spot on every page at once.
• Save the layout as a form, then make many files at once from a list.
• Sign here mode: show only the document and let the person in front of you sign.

Cover
• Find and cover: find registration, card, passport and phone numbers and cover them for good in the saved copy. Check the result before you send it.
• When a file opens, Sealworks says how many uncovered numbers it found. Nothing is covered until you confirm.
• Make a copy for one use: cover the numbers on an ID or bank-book copy and write the recipient and date across it.

Paper and scanned pages
• Straighten photos of paper: line up the four corners and each sheet becomes a straight PDF page.
• Find words in a document. The text of scanned pages is read on your PC.

Check & seal
• Seal and save: add a PDF digital signature (PAdES) so that any later edit shows as "Modified after sealing". The signing key is protected by Windows (DPAPI).
• Verify seal: check any sealed PDF and see whether it changed since it was sealed.
• Before you send: see what's easy to miss, such as empty fields, notes and hidden text.
• Pick up where you left off: opened documents and placed items are saved automatically in the Library.
• English and Korean interface.

Privacy
No account, no ads, and it works without an internet connection. The one exception is off until you turn it on: with "Add a trusted time", sealing sends only a hash of the seal to DigiCert's time server. The app does not collect usage data or the contents of your documents.

Good to know
• This app doesn't edit the text of a PDF. It adds signatures, stamps and images and saves a new PDF.
• Sealing is for detecting changes. It doesn't use a certificate from a public certificate authority, so other PDF viewers may show the signer as "not verified". If a document requires a legally recognized electronic signature, check the requirements first.

Made by Falcon Eyes Inc.
```

**What's new in this version** (leave empty on the first submission; for an update to an existing listing):

```
• Straighten photos of paper: line up the four corners and each sheet becomes a straight PDF page.
• Find words in a document with Ctrl+F, scanned pages included.
• When a file opens, Sealworks says how many uncovered registration, card and passport numbers it found. Nothing is covered until you confirm.
• Reopen a file and the notice names what is waiting in the Library. Cover boxes come back too.
• Security update for opening PDFs, and forms now show what is filled in.
• Reading text, finding and saving show how far they are.
```

## 한국어 (ko-KR)

**제품 이름**: Sealworks (예약한 이름과 같아야 함)

**간단한 설명**: PDF에 서명·도장을 넣고, 주민등록번호·카드번호를 가리고, 봉인해서 나중에 고친 흔적을 알 수 있어요. 오프라인, 계정 없이.

**설명**:

```
PDF에 서명과 도장을 끌어다 놓고, 새 PDF로 저장하세요.
출력도, 업로드도 필요 없습니다. 모든 작업은 내 PC 안에서 이루어지고, 파일은 밖으로 나가지 않습니다.

3단계면 끝
1. PDF 열기: 창에 끌어다 놓거나, 파일 탐색기에서 "연결 프로그램"를 고릅니다.
2. 서명·도장 놓기: 원하는 자리에 끌어다 놓고, 크기·각도·불투명도를 맞춥니다.
3. 완료: 원본은 그대로 두고, "계약서_서명.pdf"처럼 새 파일로 저장합니다.

서명·도장
• 직접 서명: 마우스나 터치패드, 펜으로 그립니다. 잉크 색과 굵기를 고를 수 있습니다.
• 도장·이미지: PNG·JPG를 가져오거나 붙여 넣습니다. 종이에 찍은 도장 사진은 흰 배경을 지워 줍니다.
• 글자·날짜 도장: 이름, 오늘 날짜, (인), 사본 같은 글자를 고딕·손글씨·명조로 만듭니다.
• 여러 쪽: 다른 쪽에 복사하거나, 모든 쪽의 같은 위치에 한 번에 넣습니다.
• 서식: 항목의 자리를 서식으로 저장해 두고, 목록으로 여러 파일을 한 번에 만듭니다.
• 서명 받기 모드: 문서만 화면에 띄우고 앞에 있는 사람에게 서명을 받습니다.

가리기
• 찾아서 가리기: 주민등록번호, 카드번호, 여권번호, 전화번호를 찾아 저장한 파일에서 완전히 가립니다. 보내기 전에 결과를 한 번 확인하세요.
• 파일을 열 때 알려 주기: 가리지 않은 번호가 몇 곳인지 알려 줍니다. 확정하기 전에는 아무것도 가리지 않습니다.
• 제출용 사본: 신분증이나 통장 사본의 번호를 가리고 받는 곳과 날짜를 적어 넣습니다.

종이와 스캔한 쪽
• 사진에서 문서 펴기: 종이를 찍은 사진의 네 모서리를 맞추면 반듯한 PDF 쪽이 됩니다.
• 문서에서 찾기: 낱말을 찾습니다. 스캔한 쪽의 글자는 PC 안에서 읽습니다.

점검과 봉인
• 봉인해서 저장: 저장한 PDF에 디지털 서명(PAdES)을 넣어, 이후에 누가 내용을 고치면 "봉인 뒤 수정됨"으로 드러나게 합니다. 서명 키는 Windows(DPAPI)로 보호됩니다.
• 봉인 확인: 봉인된 PDF가 봉인 뒤에 바뀌었는지 확인합니다.
• 보내기 전 점검: 빈 칸, 메모, 숨은 글자처럼 놓치기 쉬운 것을 보여 줍니다.
• 보관함: 연 문서와 놓아 둔 서명이 자동으로 저장되어, 나중에 이어서 작업할 수 있습니다.
• 한국어·영어 화면.

개인정보
계정과 광고가 없고, 인터넷 연결 없이 동작합니다. 처음에는 꺼져 있는 ‘믿을 수 있는 시각 추가’를 직접 켰을 때만, 봉인할 때 봉인의 해시값을 DigiCert 시간 서버로 보냅니다. 앱은 사용 기록이나 문서 내용을 수집하지 않습니다.

알아 두세요
• 이 앱은 PDF의 글자를 고치는 편집기가 아니라, 서명·도장·이미지를 얹어 새 PDF를 만드는 앱입니다.
• 봉인은 파일이 바뀌었는지 확인하기 위한 기능입니다. 공인된 인증기관의 인증서를 쓰지 않으므로, 다른 PDF 뷰어에서는 서명자가 "확인되지 않음"으로 보일 수 있습니다. 특정 법령상 전자서명의 효력이 필요한 문서라면 해당 기관의 요구 사항을 먼저 확인하세요.

만든 곳: 주식회사 팔콘아이즈(Falcon Eyes Inc.)
```

**이 버전의 새로운 기능** (첫 제출에서는 비워 둠):

```
• 사진에서 문서 펴기: 종이를 찍은 사진의 네 모서리를 맞추면 반듯한 PDF 쪽이 됩니다.
• 문서에서 찾기: Ctrl+F로 낱말을 찾습니다. 스캔한 쪽도 됩니다.
• 파일을 열 때 가리지 않은 주민등록번호·카드번호·여권번호가 몇 곳인지 알려 줍니다. 확정하기 전에는 아무것도 가리지 않습니다.
• 다시 연 파일에 보관함의 항목이 남아 있으면 종류별로 알려 주고, 가리기 상자도 함께 가져옵니다.
• PDF를 더 안전하게 열고, 양식에 채워진 내용도 보입니다.
• 글자 읽기, 찾기, 저장이 얼마나 됐는지 보여 줍니다.
```

## Submission answers (drafts)

- Category: Productivity · Price: free · Privacy policy: https://sealworks.falconoon.com/privacy/ ·
  Website: https://sealworks.falconoon.com · Support: support@falconoon.com
- `runFullTrust` (restricted capability, Submission options):

```
Sealworks is a Win32 desktop app built with Electron and packaged as MSIX. runFullTrust is needed to run its desktop process, which opens and saves the PDF files the user chooses and protects the user's signing key with Windows DPAPI. It installs no services or drivers and does not ask for administrator rights.
```

- Notes for certification:

```
No account is needed and the app works offline.
1. Start Sealworks. In the Library, under "Try an example", open the lease.
2. Click a sample signature or stamp in the side panel to place it on the page.
3. Click "Done", turn on "Seal and save" and save. The first time, enter any name for the sealer.
4. Use "Verify seal" on the saved PDF: it shows "Seal intact".
The only network use is opt-in: with "Add a trusted time" on in the Sealer (off by default), sealing sends a SHA-256 hash to http://timestamp.digicert.com.
```

- Publishing hold: "Don't publish this submission until I select Publish now", so approval doesn't publish by itself.

## Screenshots

PNG, 1366 × 768 or larger, up to 10 for desktop, uploaded for each language. **None are ready**:
`docs/images/windows-{editor,home,verify}.png` are 1096 × 792 (too small) and show 1.1. Take them from the 2.1.0
Windows app: the editor in Sign & stamp, Cover with Find and cover, Pages, the save window with Seal and save, Verify seal.
Optional but recommended: a 300 × 300 app tile icon.
