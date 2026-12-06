# macOS 네이티브 셸 스파이크 (버릴 코드)

`web/pdf-editor.html`을 WKWebView에 그대로 띄우고, 그 바깥 틀(툴바·모드 전환·완료·메뉴)만 SwiftUI의 Liquid Glass로 바꿔 본 실험입니다. "네이티브 틀 + 웹 문서 엔진" 구조가 손에 맞는지 직접 만져 보는 게 목적이라 테스트도 없고 제품 코드도 아닙니다. 방향이 정해지면 지웁니다.

## 실행

macOS 26 이상, Xcode 26 이상(이 Mac에서는 Xcode 27.2, macOS 27.2로 확인), `python3`이 필요합니다.

```bash
spikes/mac-native-shell/run.sh
```

- `swift build -c release`로 빌드한 뒤 `build/SealworksShellSpike.app`으로 감싸 실행합니다.
- 앱이 직접 `web/dev_server.py`를 4561 포트에서 띄웁니다(포트가 차 있으면 다음 빈 포트를 쓰고 4321·4343·4386·4391은 건너뜁니다). 홈 폴더(`PDFE_DEV_HOME`)는 실행할 때마다 새 임시 폴더를 쓰고 종료하면 지웁니다. 실제 앱 데이터(`~/Library/Application Support/PDF Editor`)나 `web/.devhome/`은 건드리지 않습니다.
- 웹 저장소도 비영속(`nonPersistent`)이라 실행 사이에 남는 것이 없습니다.
- 번들에는 문서 유형(`CFBundleDocumentTypes`)을 넣지 않았으므로 PDF 처리기로 등록되지 않습니다. 종료할 때 `lsregister -u`로 LaunchServices 등록도 지웁니다. 기본 PDF 앱은 계속 `/Applications/Sealworks.app`입니다.
- 옵션: `-appearance dark|light`(스크린샷용 외관 고정), `-lang en`(영어로 시작, 기본은 한국어)

## 만든 것

| 네이티브(SwiftUI/AppKit) | 연결 방식 |
|---|---|
| 툴바 왼쪽: 보관함으로(편집 중에만), 열기 | `__pdfe.showHome()` / `NSOpenPanel` → 임시 홈에 복사 → `desktop.onOpenFile` 경로(dev server의 `__shimOpenFile`) |
| 툴바 가운데: 서명·도장 / 가리기 / 쪽 / 점검 세그먼트 | 숨긴 웹 버튼 `#mode-switch [data-mode-btn]`을 클릭 → 페이지의 `setMode`, 옆 패널 전환까지 그대로 |
| 툴바 오른쪽: 완료(강조 글래스) | 네이티브 `NSMenu`(파일로 저장 / 서식으로 저장… / 여러 개 만들기…) → 페이지의 완료 메뉴 항목 실행 |
| 문서 위에 떠 있는 실행 취소·다시 실행, 축소·배율·확대 | `GlassEffectContainer` + `.glassEffect(.regular.interactive())`, 숨긴 웹 버튼 클릭 |
| 창 제목·부제 | 페이지의 `#doc-title` / `#doc-sub`를 그대로 받아 `navigationTitle` / `navigationSubtitle`로 |
| 메뉴 막대: 파일 › 열기…(⌘O), 예제 문서 열기(⇧⌘E), 모드 › ⌘1–⌘4 | 위와 같은 경로 |

페이지 쪽은 고치지 않았습니다. 주입한 스타일로 웹 타이틀바와 폰용 모드 바를 숨기고 `--native-top`(툴바 높이)만큼 문서·썸네일·옆 패널 윗여백을 늘렸습니다. 웹뷰는 창 전체를 덮어서 문서를 올리면 툴바 글래스 밑으로 지나갑니다. 페이지 상태(보기, 모드, 제목, 완료 가능 여부, 실행 취소 가능 여부, 배율)는 주입 스크립트가 120ms마다 읽어 바뀐 경우에만 `webkit.messageHandlers.shell`로 보냅니다.

## 스크린샷 (`screenshots/`)

- `01-light-home.png`, `05-dark-home.png`: 보관함. 목록을 올리면 툴바 아래로 흐려지며 지나갑니다.
- `02-light-editor-sign.png`, `06-dark-editor-sign.png`: 예시 계약서, 서명·도장 모드
- `03-light-editor-cover.png`, `08-dark-editor-cover.png`: 네이티브 세그먼트로 가리기로 바꾼 상태(옆 패널이 가리기로 바뀜)
- `04-light-editor-pages.png`, `07-dark-editor-check.png`: 쪽, 점검 모드

모드 전환은 실제로 툴바 세그먼트를 눌러서(접근성 클릭) 확인했습니다. 라이트·다크는 `-appearance`로 바꿨고 웹 페이지도 `prefers-color-scheme`을 따라 함께 바뀌었습니다.

## 해 보니

### 네이티브답게 느껴진 것

- 툴바 버튼, 세그먼트, 강조 버튼이 시스템 글래스를 그대로 씁니다. 신호등 버튼, 제목·부제, 창 끌기, 전체 화면, 라이트·다크가 저절로 맞습니다. iOS 27에서 보도된 투명도 슬라이더 같은 OS 쪽 변화도 이 부분은 코드 없이 따라갈 것으로 봅니다.
- '투명도 줄이기'(손쉬운 사용)는 시스템 글래스가 알아서 처리합니다. 다만 시스템 설정을 바꾸지 않으려고 이번에는 켜 보고 확인하지 않았습니다.
- 메뉴 막대(파일·모드)와 단축키, `NSOpenPanel`, 완료의 `NSMenu`는 Electron 페이지 안 메뉴보다 확실히 Mac 앱답습니다.
- 문서 엔진은 한 줄도 고치지 않고 그대로 돌았습니다. 렌더링, 항목 놓기, 옆 패널, 상태 줄 모두 정상입니다. "틀만 바꾼다"는 경계가 지금 페이지 구조와 잘 맞습니다.

### 웹/네이티브 이음매에서 걸린 것

1. **공개 API가 너무 좁습니다.** 페이지 스크립트 전체가 IIFE 하나라 `window.__pdfe`에 올린 것만 바깥에서 부를 수 있습니다. 완료 메뉴(`doneItems`)는 비공개여서 항목 목록을 네이티브에 따로 베껴 두고 실행할 때는 숨긴 웹 메뉴를 같은 JS 턴에 열고 n번째 항목을 누르는 식으로 우회했습니다. 모드·실행 취소·배율도 숨긴 웹 버튼을 클릭하는 방식입니다. 실제로 하려면 페이지에 `shell.getState()`, `shell.on("state")`, `shell.run(command)` 같은 작은 명시적 브리지가 먼저 있어야 합니다.
2. **상태 동기화가 폴링입니다.** 120ms 폴링으로도 체감 지연은 없지만 페이지가 바뀔 때 이벤트를 밀어 주는 쪽이 맞습니다.
3. **스크롤 가장자리 효과가 웹뷰에는 붙지 않습니다.** macOS 26 툴바의 흐림·페이드(scroll edge effect)는 `NSScrollView`만 따라가고 WKWebView는 해당되지 않습니다. 그래서 툴바 배경을 숨기고(`toolbarBackgroundVisibility(.hidden)`, 숨기지 않으면 불투명한 막대가 생김) SwiftUI 그라데이션으로 흉내 냈습니다. 라이트에서는 자연스럽지만 다크에서는 흰 종이 위에 어두운 띠가 생겨 무겁게 보입니다(`06`, `08`). 제대로 하려면 웹 쪽 스크롤 위치를 받아 효과를 조절하거나 시스템 효과를 쓸 수 있는 구조(예: 문서 영역만 네이티브 스크롤)를 고민해야 합니다.
4. **여백을 CSS로 맞춰야 합니다.** 툴바 높이를 CSS 변수로 넘겨도 웹 안의 sticky·fixed 요소(예시 안내 막대 등)는 하나씩 손봐야 했습니다. 페이지의 고정 요소를 전부 훑어야 합니다.
5. **언어가 엇갈립니다.** `.lproj` 없는 번들의 WKWebView는 `navigator.language`를 영어로 보고합니다. 스파이크에서는 덮어썼고 실제로는 OS 언어를 브리지로 넘겨야 합니다.
6. **틀 안쪽은 여전히 웹입니다.** 옆 패널, 상태 줄, 저장 대화상자, 페이지 안 메뉴는 웹 그대로라 네이티브 틀과 질감이 다릅니다. 옆 패널(속성 검사기)까지 네이티브로 옮기면 훨씬 자연스럽겠지만 일이 크게 늘어납니다. 다크에서 흰 문서 위에 뜬 글래스 컨트롤이 회색으로 보이는 것도 이 경계에서 생깁니다.
7. **SwiftUI 쪽 잔손질이 있습니다.** 툴바의 `Menu`는 `.glassProminent`를 무시해서, 완료는 강조 글래스 `Button`이 `NSMenu`를 띄우는 방식으로 만들었습니다. 웹뷰는 다른 Space에 있는 동안 그리기를 멈춥니다. 스크린샷 때문에 비공개 설정(`_setWindowOcclusionDetectionEnabled:`)을 껐습니다. 제품에는 필요 없습니다.
8. **단축키 주인이 둘입니다.** ⌘O, ⌘Z 같은 단축키를 페이지와 네이티브 메뉴가 둘 다 들을 수 있습니다. 실제로는 한쪽(네이티브)만 갖게 정리해야 합니다. 이번에 이중 실행 여부는 따로 확인하지 않았습니다.
9. **완료 메뉴는 클릭 테스트를 하지 못했습니다.** `NSMenu`를 띄우면 앱이 앞으로 나와서 자동 조작으로는 누르지 않았습니다. 메뉴 구성과 연결 코드는 들어 있습니다.

### 앞으로의 작업량(대략)

이 스파이크는 반나절 남짓 걸렸습니다. "틀만 네이티브"를 macOS 제품 수준으로 가져가려면 대략 이렇습니다.

| 일 | 대략 |
|---|---|
| 페이지에 명시적 셸 브리지(상태 이벤트, 명령, 언어·외관 전달) 넣고 Electron 경로와 같이 쓰기 | 3–5일 |
| 네이티브 틀: 툴바, 모드, 완료, 메뉴 막대·단축키 일원화, 창 상태 복원, 스크롤 가장자리 처리, 홈·설정 진입점 | 1–2주 |
| Electron `desktop` API(파일 읽기·쓰기, 대화상자, 보안 범위 북마크, 열기 이벤트, 저장소, 기본 앱 확인)를 Swift로 대체. 지금 `desktop/src`가 약 3,200줄 | 2–3주 |
| 봉인(서명): `desktop/src`의 Node 구현(`pdfsig.js`, `pki.js`, `tsa.js` 등)을 Swift로 옮기거나 `rust/crates/sw-seal`을 C ABI로 연결 | 2–4주(가장 위험) |
| OCR: `rust/crates/sw-ocr`을 Swift에서 쓰도록 브리지(지금은 napi·JNI 브리지만 있음) | 약 1주 |
| 서명·공증, App Store 샌드박스 빌드, 테스트 이전 | 1–2주 |

합치면 macOS 하나에 2–3달 정도로, 전에 잡은 "몇 달" 추정과 크게 다르지 않습니다. 가장 큰 덩어리는 화면이 아니라 Electron이 지금 맡은 네이티브 기능(파일 접근과 봉인)을 Swift로 옮기는 일입니다. 화면 틀 자체는 이번 스파이크를 보면 생각보다 가볍습니다.

## 파일

- `Sources/SealworksShell/App.swift`: 앱, 메뉴 막대, 종료·시그널 때 dev server 정리
- `Sources/SealworksShell/ContentView.swift`: 툴바, 모드 세그먼트, 완료, 떠 있는 글래스 컨트롤, 상단 페이드
- `Sources/SealworksShell/Shell.swift`: 페이지 상태 모델, JS 호출, 주입 스크립트·CSS, WKWebView
- `Sources/SealworksShell/DevServer.swift`: 임시 홈으로 `web/dev_server.py` 띄우기
- `run.sh`: 빌드 → `.app`으로 감싸기 → 실행 → 종료 시 LaunchServices 등록 해제
