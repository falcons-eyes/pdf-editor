# Android 네이티브 셸 스파이크 (버릴 코드)

`web/pdf-editor.html`을 Android WebView에 그대로 띄우고 바깥 틀(위 앱 바, 모드 전환, 완료, 메뉴), 편집기 옆 패널(폰에서는 아래 시트), 페이지 안 메뉴와 대화상자, 저장 뒤 알림을 Jetpack Compose와 Material 3로 바꿔 본 실험입니다. `spikes/mac-native-shell`에서 쓴 방식, 곧 "페이지가 문서 일을 다 하고 네이티브는 그리기와 입력 전달만 한다"는 주입 미러 방식이 Android에서도 그대로 통하는지 보려고 만들었습니다. 테스트도 없고 제품 코드도 아닙니다. 방향이 정해지면 지웁니다.

## 실행

Mac에 Android SDK(compileSdk 36), JDK 17, `adb`, `python3`이 있어야 하고 폰은 Android 10(API 29) 이상이어야 합니다. Galaxy Z Flip4(SM-F721N, Android 16, One UI 8)의 펼친 화면에서 확인했습니다.

```bash
SERIAL=R3CT80TPMNV spikes/android-native-shell/run.sh
```

- Mac에서 `web/dev_server.py`를 4563 포트로 띄우고 `adb reverse tcp:4563 tcp:4563`로 폰의 `localhost:4563`을 Mac에 잇습니다. 4321·4343·4386·4391·4561은 다른 세션 포트라 거부합니다(`SPIKE_PORT`로 바꿀 수 있음).
- dev server의 홈(`PDFE_DEV_HOME`)은 실행할 때마다 새 임시 폴더를 쓰고 끝나면 지웁니다. 실제 앱 데이터(`~/Library/Application Support/PDF Editor`)와 `web/.devhome/`은 건드리지 않습니다.
- 그다음 `./gradlew installDebug`로 디버그 서명 APK를 깔고 실행합니다. Ctrl-C로 끄면 dev server, `adb reverse`, 임시 홈을 정리합니다.
- 앱 id는 `dev.spike.sealworks.androidshell`, 런처 이름과 아이콘은 실제 앱과 같은 "Sealworks"입니다. 아이콘은 `mobile/android`의 mipmap을 복사했습니다. Sealworks 2.0은 새 앱이 아니라 같은 앱의 메이저 업데이트라서 이렇게 맞췄습니다. 폰에 있는 실제 Sealworks 앱(`com.falconoon.sealworks`, `.dev`)과 따로 깔리며 PDF 인텐트 필터가 없어서 파일 처리기나 기본 앱이 되지 않습니다.
- 페이지 주소는 `http://localhost:4563/?desktop=1&standalone=1&sandboxed=1&os=android&mobile=1`입니다. dev server의 Android 대역(`/android/<id>/<name>` 경로, 뒤로 가기, 파일 열기)을 그대로 씁니다.
- 지우려면 `adb uninstall dev.spike.sealworks.androidshell`.

## 만든 것

| 네이티브(Compose·Material 3) | 연결 방식 |
|---|---|
| 편집기 위 앱 바: ← 보관함, 제목·부제, 열기, 완료 | `__pdfe.showHome()` 대신 페이지의 `handleBack`(dev shim의 `__shimBack`) / 시스템 문서 선택기(`ACTION_OPEN_DOCUMENT`) → content URI를 WebView에 `/__native/blob/<id>`로 내주고 → 임시 홈에 복사 → `__shimOpenFile` / 숨긴 `#btn-done`을 눌러 페이지가 연 완료 메뉴를 버튼 아래 `DropdownMenu`로 |
| 보관함 위 앱 바: Sealworks, ⋮ | 숨긴 `#btn-more`를 눌러 페이지가 연 메뉴(서명·도장, 서식, 제출용 사본, 봉인 확인, 언어, 정보)를 `DropdownMenu`로 |
| 아래 모드 바(64dp, `NavigationBarItem`): 서명·도장 / 가리기 / 쪽 / 점검. 폭이 600dp 이상이면(가로 화면 등) 왼쪽 `NavigationRail` | 숨긴 폰용 모드 바(`#mode-bar [data-mode-btn]`)를 클릭. 페이지가 모드를 바꾸고 아래 시트를 여는 것까지 그대로 |
| 보관함 아래 막대(72dp): 서명·도장, 봉인 확인, 새 PDF 열기(`ExtendedFloatingActionButton`) | 숨긴 `#bb-lib`, `#bb-verify`, 위와 같은 열기 |
| 화면 크기에 맞추기 | 아래 "화면 크기에 맞춘 것" 참고 |
| 아래 시트(`BottomSheetScaffold`): 모드별 패널, 선택 항목 검사기(조정), 보관함의 서명·도장 | 페이지가 지금 연 시트(`__pdfe.SHEET.side`: `#ed-side`나 `#home-side`)를 노드로 읽어 그림. 페이지가 시트를 열고 닫으면 따라가며 사용자가 끌어 내리면 `closeSheet()` |
| 선택 막대(조정, 복제, 옮기기, 간인, 지우기) | 숨긴 `#sel-bar`의 버튼을 읽어 떠 있는 알약 모양 막대로. 네 개가 넘으면 아이콘만 |
| 떠 있는 실행 취소·다시 실행, 쪽 알약(2 / 2), 축소·배율·확대 | `SmallFloatingActionButton`과 알약. 아래 시트가 올라오면 같이 올라감 |
| 페이지 메뉴 전부(`openMenu`) | 메뉴가 DOM에 들어오는 순간 읽어 `DropdownMenu`로. 구분선, 그룹 머리, 체크, 사용 불가, 빨간 항목 유지. 앱 바 단추에서 연 메뉴는 그 단추 아래, 문서 안에서 연 메뉴는 누른 자리에 |
| 페이지 대화상자 14개: 파일로 저장, 다른 쪽으로 옮기기, 글자·날짜 도장, 서식으로 저장, 여러 개 만들기, 봉인 확인, 봉인하는 사람, 숨은 글자 검사, 정보, 라이선스, 서명 그리기, 쪽 정리, 찾아서 가리기, 제출용 사본 | `ModalBottomSheet`. 본문은 아래 시트와 같은 노드, 바닥 버튼은 페이지처럼 왼쪽·오른쪽으로 나눔. 글자는 한 자씩 웹 칸으로 넘어가 페이지의 검사가 그대로 돎 |
| 서명 그리기 | 시트 안의 서명 칸. 손가락 입력을 점마다 `__shellPad`로 페이지 캔버스에 포인터 이벤트로 넘기며 긋는 동안의 선은 페이지의 `strokePath`와 같은 식으로 네이티브가 그림 |
| 쪽 정리 | 두 줄 카드 격자(`FlowRow`). 카드마다 앞으로·뒤로·돌리기·지우기, 길게 눌러 끌면 `__shellPageDrop`으로 페이지의 끌어다 놓기와 같은 길 |
| 페이지 알림(`toast()`) | `Snackbar`. 오류는 `errorContainer` 색, 페이지의 동작 버튼(열기 등)은 숨은 웹 버튼을 누름 |
| 파일 고르기: `desktop.dialog.open`(PDF에서 쪽 추가, 사진 등), 폴더, `<input type=file>` | 시스템 문서 선택기(`OpenMultipleDocuments`) → 임시 홈에 복사해 경로로 넘김 / 폴더는 임시 홈의 Downloads·Documents·Desktop 중에서 고르는 `AlertDialog` / `onShowFileChooser`가 `accept`를 MIME으로 바꿔 선택기에 넘김 |
| 시스템 뒤로 가기 | `BackHandler` → 페이지의 `handleBack`. 페이지가 더 갈 곳이 없다고 하면(보관함) 앱을 닫음 |
| 라이트·다크, 색 | DayNight 테마와 Material You 동적 색. 페이지는 `prefers-color-scheme`을 따르며 문서 밑 바탕은 프레임의 `surfaceContainer` 색을 CSS 변수로 받음 |

페이지는 고치지 않았습니다. `?mobile=1`로 페이지가 폰 배치(아래 모드 바, 아래 시트, 선택 막대)로 뜨게 한 다음 주입한 CSS로 웹 타이틀바, 모드 바, 아래 막대, 선택 막대, 떠 있는 버튼, 메뉴, 알림, 미러하는 대화상자를 감췄습니다. 웹 옆 패널은 화면 밖으로 밀어 두고 DOM은 살려 둡니다. 웹뷰는 앱 바 밑까지 화면 전체를 덮고 `--native-top`(앱 바 높이)만큼 문서와 보관함 윗여백을 늘렸습니다.

### 화면 크기에 맞춘 것

처음 만든 프레임은 Flip4 펼친 화면(411×917dp)에서 위아래로 자리를 많이 썼습니다. 상태 표시줄, 64dp 앱 바, 80dp `NavigationBar`가 있었고 3버튼 내비게이션 밑에는 시스템이 깐 흰 띠가 따로 있었습니다. 지금은 이렇게 맞춥니다.

- 시스템 내비게이션 바를 투명하게 두고(`SystemBarStyle.auto(TRANSPARENT, TRANSPARENT)`, `isNavigationBarContrastEnforced = false`) 앱의 아래 막대가 그 밑까지 칠합니다. 그래서 흰 띠가 사라집니다.
- 앱 바는 56dp, 모드 바는 64dp, 보관함 막대는 72dp입니다. Material 기본값(64·80·80dp)보다 낮습니다.
- 문서나 보관함을 아래로 읽어 내려가면 앱 바와 떠 있는 실행 취소·확대 버튼이 비켜 섭니다. 위로 올리거나 맨 위로 가면 돌아옵니다. 공유 스크립트 `core.js`가 `.stage`와 `.home-main`의 스크롤 방향을 알려 줍니다. 웹뷰는 원래 앱 바 밑까지 깔려 있어서 숨겨도 페이지 배치는 다시 계산되지 않습니다. 페이지의 예시 문서 안내 띠는 `--native-bar`를 따라 상태 표시줄 바로 밑으로 올라갑니다. 시트, 대화상자, 메뉴가 열려 있거나 화면을 돌리면 다시 보입니다.
- 아래 시트가 멈추는 높이는 남은 공간의 40%(240–360dp)입니다. 펼친 Flip4에서는 서명·도장 타일과 안내 글까지 한 번에 보입니다. 남은 높이가 480dp보다 낮으면(가로 화면, 커버 화면) 그 절반입니다.
- 폭이 600dp 이상이면 모드를 왼쪽 레일로 옮겨 세로 공간을 문서에 줍니다. 가로 화면의 내비게이션 바나 카메라 구멍 자리는 프레임 바탕색으로 비워 둡니다(`safeDrawing`의 좌우).
- 360dp보다 좁으면(커버 화면) 아래 16번처럼 줄입니다.

### macOS에서 가져온 것

페이지를 읽는 스크립트 세 개(`core.js`, `panel.js`, `overlays.js`)는 이제 저장소의 `web/native-frame/`에 있고 Mac 스파이크와 같이 씁니다. Gradle이 그 폴더를 assets로 묶고, 앞에 이 앱의 어댑터 `assets/shell.js`를 넣습니다(계약 테스트: `cd desktop && npm run test:native-frame`). 처음 Mac 스파이크에서 옮겨 올 때 바꾼 곳은 다음과 같습니다.

- `webkit.messageHandlers.*.postMessage` 대신 `addJavascriptInterface`로 건 `SealworksShell.post(name, json)` 하나를 씁니다. 답이 필요한 호출(파일 고르기)은 `SealworksShell.ask(name, id, json)`으로 묻고 네이티브가 `evaluateJavascript("__nativeResolve(id, …)")`로 답합니다.
- 패널 스크립트는 `#ed-side` 하나가 아니라 페이지가 지금 연 시트(`SHEET.side`)를 읽습니다. 폰에서는 보관함에도 시트가 있기 때문입니다.
- 미러하는 대화상자에 서명 그리기, 쪽 정리, 찾아서 가리기, 제출용 사본을 더했습니다.
- 파일 고르기는 고른 문서를 WebView가 `/__native/blob/<id>`로 받아 dev server의 파일 API(`/__fs`)로 임시 홈에 쓴 뒤 그 경로를 페이지에 넘깁니다.
- 다른 섹션 안에서 컨트롤 없이 글과 링크만 있는 구역(보관함의 서식, 저장 공간, Sealworks 정보)은 머리와 줄로 나눠 읽게 했습니다. Mac 쪽에도 같은 문제가 있을 수 있습니다.

노드 종류와 Compose 뷰는 Mac의 SwiftUI 뷰를 하나씩 옮겼습니다. 숫자 칸은 `OutlinedTextField`, 슬라이더는 `Slider`, 색 견본은 `FilterChip`, 세그먼트는 `SingleChoiceSegmentedButtonRow`, 체크는 `Switch`, 선택은 `ExposedDropdownMenuBox`, 보관함 타일은 두 줄 카드입니다.

## 스크린샷 (`screenshots/`)

Flip4 펼친 화면(1080×2640)을 `adb exec-out screencap`으로 찍고 상태 표시줄을 잘라 낸 뒤 절반 크기로 줄였습니다. 이름마다 `-light`, `-dark` 두 장이 있습니다. 찍을 때마다 스파이크 앱의 데이터와 임시 홈의 보관함·저장 파일을 비우고 시작해서 아홉 장면이 같은 상태에서 나옵니다. 누를 곳은 좌표 대신 `uiautomator dump`로 네이티브 컨트롤의 글자를 찾아 정합니다. 다크는 `adb shell cmd uimode night yes`로 바꿔 찍고 `no`로 되돌렸습니다.

- `home`: 보관함. 위는 네이티브 앱 바, 아래는 `BottomAppBar`와 새 PDF 열기 버튼입니다. 목록은 페이지 그대로입니다.
- `editor-sign`: 예시 계약서, 서명·도장 모드. 아래 시트에 보관함 타일, 이미지·직접 서명·글자·날짜 버튼이 있습니다.
- `done-menu`: 완료를 누르면 버튼 아래로 내려오는 `DropdownMenu`(파일로 저장, 서식으로 저장, 여러 개 만들기)
- `save-sheet`: 파일로 저장 시트. 이름 칸, 저장 위치, '저장한 뒤 바로 열기', '보내기 전 점검', '봉인해서 저장', '설정 더 보기'가 페이지가 그린 그대로 들어옵니다.
- `saved-snackbar`: 저장 뒤 `Snackbar`. '열기'는 페이지의 버튼입니다.
- `inspector`: 도장을 고르고 '조정'을 누른 선택 항목 검사기(X·Y·W·H, 회전, 불투명도, 잉크 색, 동작 버튼)
- `signature-pad`: 서명 그리기 시트에 adb로 그은 물결 한 획
- `page-sorter`: 쪽 정리 시트. 두 줄 카드, 2쪽의 점은 그 쪽에 서명·도장이 있다는 뜻입니다.
- `cover-mode`: 아래 모드 바로 가리기 모드로 바꾼 상태

`cover-screen-*`는 같은 아홉 장면을 커버 화면 크기(260×512dp)에서 찍은 것입니다. 아래 16번 참고.

화면 오른쪽 가장자리의 얇은 손잡이는 Samsung Edge 패널(시스템 UI)입니다. 문서 선택기 화면은 계정 이름과 다른 파일이 보여서 넣지 않았습니다.

Flip4에서 직접 눌러 확인한 것:

- 아래 `NavigationBar`로 네 모드를 바꾸면 페이지 모드와 아래 시트가 같이 바뀝니다.
- 가리기의 '상자 놓기'로 상자를 놓은 다음 검사기의 '흰색' 세그먼트로 색을 바꾸고 X 칸에 120을 넣고 키보드의 완료를 누르면 키보드가 닫히고 문서에 120.0mm로 들어갑니다.
- 완료 › 파일로 저장 › 저장을 누르면 임시 홈 `~/Documents/예시_용역계약서_서명.pdf`(251KB)가 실제로 써지고 `Snackbar`가 뜹니다. 같은 이름으로 다시 저장하면 페이지가 덮어쓰기를 묻는 흐름도 그대로입니다.
- 서명 그리기에 손가락(adb `motionevent`)으로 그으면 '보관함에 추가'가 켜집니다. 누르면 서명이 문서에 놓이고 실행 취소가 켜집니다.
- 쪽 정리의 ↓ 버튼, 그리고 길게 눌러 끌기로 쪽 순서가 바뀝니다.
- 보관함 ⋮ 메뉴, 보관함의 서명·도장 시트, 편집기에서 시스템 뒤로 가기로 보관함 돌아가기, 새 PDF 열기 → 시스템 문서 선택기 → 편집기 열기를 모두 해 봤습니다. 선택기 시험에 쓴 PDF는 폰의 Download에 잠깐 넣었다가 지웠습니다.

## 해 보니

### 네이티브답게 느껴진 것

- 위 앱 바, 아래 `NavigationBar`, FAB, 아래 시트가 Material 3 그대로라 Android 앱다운 첫인상은 Mac보다 쉽게 나옵니다. 동적 색(Material You)을 쓰니 배경화면 색에 맞춰 버튼 색이 바뀌고 다크 모드도 시스템 설정을 따라갑니다.
- 시스템 뒤로 가기가 페이지의 뒤로 가기(시트 닫기 → 보관함 → 앱 나가기)와 자연스럽게 이어집니다. 페이지가 이미 Android 앱용 `handleBack`을 갖고 있어서 따로 짤 것이 거의 없었습니다.
- 아래 시트는 웹 시트보다 확실히 낫습니다. 끌어 올리고 내리는 손맛, 시트가 올라올 때 실행 취소·배율이 같이 올라가는 움직임, 키보드가 뜨면 칸이 위로 밀리는 것이 시스템 동작 그대로입니다.
- 대화상자가 `ModalBottomSheet`로 뜨니 폰에서는 웹 `<dialog>`보다 손에 잘 맞습니다. 저장 시트처럼 긴 것도 시트 안에서 스크롤됩니다.
- 문서 엔진은 한 줄도 고치지 않고 돌았습니다. Mac에서 만든 JS 미러도 거의 그대로 통했는데, 이번에 가장 반가웠던 대목입니다. 두 플랫폼이 같은 페이지 쪽 브리지 하나를 나눠 쓸 수 있습니다.

### 웹/네이티브 이음매에서 걸린 것

1. **Compose의 `AndroidView`는 WebView를 WRAP_CONTENT로 붙입니다.** 그러면 페이지 안에서 `100vh`가 0이 되고 `body` 높이도 0이 되어 화면이 비었습니다. WebView에 MATCH_PARENT를 직접 주고 `FrameLayout`에 한 번 감싸서 풀었습니다.
2. **WebView의 다크 모드는 만든 Context의 테마를 봅니다.** 처음에 `applicationContext`로 WebView를 만들었더니 다크 모드에서도 `prefers-color-scheme: dark`가 거짓이었습니다. DayNight 테마를 가진 Activity로 만들어야 합니다. 또 `configChanges`에 `uiMode`를 넣어 두어서 앱을 켠 채 다크 모드를 바꾸면 Compose 쪽은 바뀌지만 페이지는 다시 띄워야 바뀝니다. 제품이라면 테마 변화를 브리지로 넘겨야 합니다.
3. **주입 CSS의 고정 색이 다크에서 드러났습니다.** 문서 밑 바탕을 밝은 회색으로 박아 두었더니 다크에서 보관함 제목(밝은 글자)이 보이지 않았습니다. 지금은 네이티브가 `surfaceContainer` 색을 `--native-under`로 넘깁니다. Mac의 시스템 색 키워드 문제(10번)와 같은 뿌리입니다. 결국 색은 네이티브가 넘겨야 맞습니다.
4. **아래 시트 제목과 페이지의 첫 구역 머리가 겹칩니다.** 페이지는 폰 시트에 자기 제목(`서명·도장`)을 따로 두고 그 아래 구역 머리(`서명 · 도장`, 띄어쓰기가 다름)를 또 둡니다. 공백을 빼고 같으면 구역 머리를 숨기고 그 머리의 힌트(예시, 1개, 2쪽)는 시트 제목 옆으로 올렸습니다.
5. **Compose 제스처의 키를 잘못 잡으면 오래된 목록을 봅니다.** 쪽 정리 격자의 끌기 제스처를 카드 개수로만 다시 만들게 했더니, 쪽을 한 번 옮긴 뒤(페이지가 카드를 새로 그려 노드 번호가 바뀜) 끌기가 옛 번호를 보내 아무 일도 일어나지 않았습니다. `rememberUpdatedState`로 최신 목록을 읽게 고쳤습니다. 미러 방식에서는 노드 번호가 자주 바뀌므로 이런 실수가 쉽게 생깁니다.
6. **키보드 완료와 값 확정.** 처음에는 완료를 눌러도 키보드가 그대로였습니다. 완료에서 포커스를 풀고 포커스가 풀릴 때 한 번만 값을 보내게 했습니다.
7. **폰 폭에서 버튼 글자가 줄바꿈됩니다.** 세 개가 한 줄인 버튼(이미지, 직접 서명, 글자·날짜)은 기본 안쪽 여백으로는 '직접 서명'이 두 줄이 됐습니다. 세 개일 때만 여백을 줄였습니다. 쪽 정리 카드도 폭을 정확히 반으로 나누면 픽셀 반올림으로 한 줄에 하나씩 떨어져서 1dp를 덜어 냈습니다.
8. **Gradle 파일 감시가 `.claude/` 밑의 수정을 놓쳤습니다.** 이 워크트리가 `.claude/worktrees/` 안에 있는데, 테마 XML을 고쳐도 `mergeDebugResources`가 UP-TO-DATE로 끝나 옛 테마(액션 바가 있는 DayNight)가 계속 들어갔습니다. `gradle.properties`에 `org.gradle.vfs.watch=false`를 넣고 데몬을 다시 띄워 풀었습니다.
9. **Compose BOM 최신판은 compileSdk 37을 요구합니다.** 2026.12 BOM은 compileSdk 37과 AGP 9.1이 필요해서 이 Mac에 있는 SDK 36과 AGP 8.13에 맞는 2026.03(material3 1.4, ui 1.10)을 썼습니다. `mobile/android`도 compileSdk 36, AGP 8.13이라 같은 조합입니다(Compose는 아직 쓰지 않음).
10. **보안 한계.** 스파이크는 페이지를 `http://localhost:4563`(평문)에서 받고 그 출처에 JavaScript 인터페이스를 겁니다. `adb reverse`가 열려 있는 동안에는 폰의 다른 앱도 같은 포트로 Mac의 dev server에 닿을 수 있습니다. WebView 디버깅도 켜 두었습니다. 처음에 넣었던 시험용 JS 실행 인텐트는 검토에서 걸려 뺐습니다. 페이지 확인은 문자열 앞부분 비교 대신 scheme·host·port를 하나씩 비교하게 바꿨습니다. 제품은 지금 Capacitor 앱처럼 페이지를 APK 안에 넣고 브리지는 그 출처에만 열어야 합니다.
11. **고른 파일을 dev server를 거쳐 넘깁니다.** 문서 선택기가 준 content URI를 WebView가 받아 base64로 dev server의 임시 홈에 쓰는 우회로라, 큰 PDF는 느릴 것입니다. 제품에서는 지금 Capacitor 앱의 `SealworksFilesPlugin`이 하듯 SAF를 직접 씁니다.
12. **첫 저장이 한 번 멈춘 적이 있습니다.** 처음 네이티브 경로로 저장했을 때 완료 버튼이 계속 꺼진 채 다음 저장이 시작되지 않은 적이 한 번 있었습니다. 페이지를 다시 띄운 뒤로는 몇 번을 해도 재현되지 않아 원인을 찾지 못했습니다.
13. **알림 아이콘은 글로 짐작합니다.** Mac과 같습니다. 페이지 알림에 종류가 없어서 "저장했"·"Saved"가 있으면 체크 아이콘을 붙입니다. 손가락을 올렸을 때 타이머를 멈추는 것(`holdToast`)은 만들어 두었지만 눌러 보지 못했습니다.
14. **adb로 조작하며 걸린 것.** 화면이 둘인 폰이라 `screencap`에 디스플레이 id(`-d`)를 주지 않으면 경고가 PNG 앞에 섞여 파일이 깨집니다. `input draganddrop`은 누르고 바로 움직여서 길게 누르기로 인식되지 않아 `motionevent`로 누르고 0.8초 쉰 뒤 움직였습니다. 한 번은 보관함에서 뒤로 가기를 눌러 앱이 닫힌 줄 모르고 다음 좌표를 눌러 런처의 설정 앱이 열렸습니다(아무것도 바꾸지 않고 닫았습니다). 그 뒤로 스크립트는 누르기 전마다 스파이크 앱이 앞에 있는지 확인합니다.
15. **확인하지 못한 것.** 접었다 펴는 동안 상태가 이어지는지, 반쯤 접은 상태(Flex 모드), 가로 화면, 태블릿 두 칸 배치도 보지 않았습니다. TalkBack도 켜 보지 않았습니다. 라이선스 시트(dev 빌드에 고지 파일 없음), 봉인 확인 결과, 찾아서 가리기·제출용 사본 시트는 열어 보지 않았습니다. 서명 시트의 SVG 아이콘은 그리지 못해 회색 칸으로 나옵니다.
16. **커버 화면은 크기만 흉내 내 봤습니다.** Flip4의 커버 화면은 디스플레이 1번, 260×512dp(160dpi)입니다. `cmd device_state state 0`으로 접힌 상태를 강제하고 `am start --display 1`로 띄우면 작업은 그 화면에 올라가지만, 커버 잠금 화면이 덮고 있어 보이지 않았고(`visibleRequested=false`) 캡처도 검게 나왔습니다. Flip4는 원래 커버에서 일반 앱을 돌리지 않고, 열려면 Good Lock 같은 별도 앱이 필요합니다. 그래서 `wm size 780x1536`·`wm density 480`으로 펼친 화면을 같은 260×512dp로 줄여 레이아웃만 봤습니다. 끝난 뒤 접힘 상태는 `reset`으로, 화면 크기는 `wm size reset`·`wm density 420`(원래 값)으로 되돌렸습니다. 이 폭에서 걸린 것은 다음과 같습니다.
    - 보관함의 한 칸짜리 grid가 가장 넓은 자식의 최소 폭(295px)으로 늘어나 오른쪽이 잘렸습니다. 페이지 버그이지만 주입 CSS(`grid-template-columns: minmax(0, 1fr)`)로 막았습니다.
    - 선택 항목 빠른 동작 다섯 개가 넘쳐 삭제가 가려졌습니다. 폭이 360dp보다 좁으면 모두 40dp 아이콘으로 바꿨습니다.
    - 실행 취소·다시 실행이 확대 알약 밑으로 들어갔습니다. 좁으면 확대 버튼을 40dp로 줄이고 쪽 번호 알약은 숨깁니다.
    - 시트 높이 260dp가 문서를 다 덮었습니다. 남은 높이가 480dp보다 낮으면 그 절반으로 줄이고, 시트 위 공간이 220dp보다 적으면 떠 있는 버튼을 숨깁니다.
    - 이미지·직접 서명·글자·날짜 세 버튼은 한 줄에 둘씩 놓았습니다. 보관함 아래 막대는 서명·도장을 아이콘만 남기고 봉인 확인은 뺐습니다(보관함 화면에도 있습니다). 그래야 새 PDF 열기가 한 줄에 들어갑니다.
    - 완료 메뉴와 저장 시트는 고치지 않아도 들어맞았습니다. 예시 문서 안내 띠(페이지 것)가 위쪽을 많이 차지하는 것은 그대로 두었습니다.

### 앞으로의 작업량(대략)

이 스파이크는 Mac 스파이크의 JS를 옮겨 온 덕에 반나절 남짓 걸렸습니다. Android는 Mac과 사정이 다릅니다. `mobile/android`는 이미 Capacitor 앱이고 파일(SAF), 봉인, 시스템, OCR이 Kotlin 플러그인(약 1,240줄)으로 들어 있습니다. Mac처럼 Electron이 하던 네이티브 기능을 새로 옮길 필요가 없으니 일의 대부분은 화면 틀과 브리지입니다.

| 일 | 대략 |
|---|---|
| 페이지에 명시적 셸 브리지(상태 이벤트, 명령, 패널·메뉴·대화상자를 데이터로 내보내기, 언어·외관 전달). Mac과 같이 씀 | 1–2주(Mac과 나눔) |
| Capacitor의 WebView를 Compose 화면 안에 넣기: `BridgeActivity` 대신 Compose 액티비티, 가장자리까지 그리기, 인셋, 뒤로 가기, 공유·열기 인텐트 | 1–2주 |
| Compose 틀: 앱 바, 모드, 완료, 아래 시트, 떠 있는 컨트롤, 선택 막대 | 1주 |
| 노드 종류별 Compose 뷰, 대화상자 시트 14개, 서명 칸, 쪽 정리, 알림 | 2–3주 |
| 폰다운 마무리: 키보드·IME, 폴더블(커버 화면 실기기 확인, 접힘·Flex 모드), 태블릿 두 칸, TalkBack, 큰 글꼴 | 1–2주 |
| 테스트 이전, Play 배포 확인 | 약 1주 |

합치면 Android 하나에 1달 반에서 2달쯤으로, Mac(3–4달)보다 가볍습니다. 페이지 쪽 브리지를 먼저 만들어 두 플랫폼이 같이 쓰면 둘 다 미러 스크립트(DOM 읽기)를 버리고 데이터를 받아 그리게 되므로, 그 일을 가장 먼저 하는 편이 맞습니다.

## 파일

- `run.sh`: dev server(임시 홈) → `adb reverse` → 설치 → 실행, 끝나면 정리
- `app/src/main/java/.../MainActivity.kt`: 액티비티, 문서 선택기와 파일 입력용 선택기, DayNight·동적 색 테마
- `app/src/main/java/.../Shell.kt`: WebView, 주입, `SealworksShell` 브리지, 페이지 호출(`press`, `act`), 고른 문서 내주기(`/__native/blob/`), 인셋·바탕색 전달
- `app/src/main/java/.../Model.kt`: 페이지 상태, 패널 노드, 메뉴·알림·대화상자 미러 모델
- `app/src/main/java/.../ShellScreen.kt`: 위 앱 바, 아래 시트, 떠 있는 컨트롤, 선택 막대, `NavigationBar`, 보관함 `BottomAppBar`, 폴더 고르기
- `app/src/main/java/.../Panel.kt`: 노드 → Compose 뷰(칸, 슬라이더, 견본, 세그먼트, 버튼, 보관함 타일 등)
- `app/src/main/java/.../PadAndPages.kt`: 서명 칸, 쪽 정리 격자와 끌기
- `app/src/main/java/.../Overlays.kt`: 메뉴 → `DropdownMenu`, 대화상자 → `ModalBottomSheet`, 알림 → `Snackbar`
- `app/src/main/assets/shell.js`: 공유 스크립트용 어댑터(`__nativePost`, `__nativeAsk`, `__nativePick`), 주입 CSS, 고른 파일을 임시 홈에 쓰기
- `../../web/native-frame/` (`core.js`, `panel.js`, `overlays.js`): Mac 스파이크와 같이 쓰는 상태 폴링·패널·메뉴·대화상자·알림·서명 칸·쪽 정리 미러
- `screenshots/`: 위 스크린샷 36장(펼친 화면 18장, 커버 크기 18장)
