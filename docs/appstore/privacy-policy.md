# 개인정보 처리방침 초안 / Privacy Policy (draft)

> 게시 전 메모 (게시본에서는 지우세요)
> - `<…>` 자리를 채웁니다: 회사 법인명, 주소, 연락 이메일, 시행일, 앱 이름.
> - 한국에서 서비스하므로 「개인정보 보호법」 제30조의 기재 사항을 법무가 확인합니다. 이 앱은 개인정보를 수집·처리하지 않으므로 대부분 "해당 없음"이지만, 그 사실과 연락처는 적어야 합니다.
> - App Store Review Guideline 5.1.1(i)이 요구하는 세 가지(수집하는 데이터와 그 사용, 제3자와 공유 시 같은 수준의 보호, 보관·삭제와 동의 철회 방법)를 모두 담았습니다.
> - 봉인(디지털 서명) 기능과 나중의 타임스탬프 기능은 `[조건부]`. 출시 빌드에 있을 때만 남깁니다.
> - 이 URL을 App Store Connect의 "개인정보 처리방침 URL"과 앱 안 도움말 메뉴에 모두 넣습니다.

---

## 한국어

**<앱 이름> 개인정보 처리방침**

시행일: <YYYY-MM-DD>

<회사 법인명>(이하 "회사")은 Mac용 앱 <앱 이름>(이하 "앱")을 제공합니다. 이 방침은 앱이 이용자의 정보를 어떻게 다루는지 설명합니다.

### 1. 수집하는 개인정보

**회사는 앱을 통해 어떠한 개인정보도 수집하지 않습니다.**

- 앱에는 회원 가입이나 로그인이 없습니다.
- 앱은 인터넷에 연결하지 않으며, 사용 기록·분석 정보·오류 보고·광고 식별자를 회사나 제3자에게 보내지 않습니다. 예외는 이용자가 켜는 ‘믿을 수 있는 시각 추가’(기본값 꺼짐)뿐입니다. 이 기능은 봉인할 때 서명값의 해시(32바이트)만 DigiCert 시간 인증 서버로 보냅니다.
- 앱에는 분석, 광고, 오류 수집용 제3자 도구가 들어 있지 않습니다.

### 2. 내 Mac에만 저장되는 정보

앱이 동작하려면 다음 정보를 **이용자의 Mac 안에서만** 저장합니다. 이 정보는 회사로 전송되지 않으며 회사는 이를 볼 수 없습니다.

| 정보 | 저장 위치 | 목적 |
|---|---|---|
| 연 PDF의 사본, 쪽 썸네일, 놓아 둔 서명·도장의 위치 | 앱 전용 폴더(macOS 앱 컨테이너) | 보관함에서 이어서 작업하기 |
| 등록한 서명·도장 이미지 | 앱 전용 폴더 | 다음 문서에서 다시 쓰기 |
| 원본·저장 파일의 위치, 크기, 수정 시각, 내용 해시 | 앱 전용 폴더 | 파일이 앱 밖에서 옮겨지거나 바뀌었는지 알려 주기 |
| 이용자가 고른 파일·폴더에 대한 접근 권한 정보(보안 북마크) | 앱 전용 폴더 | 다음 실행에서도 같은 파일을 확인하기 |
| 화면 설정(언어, 창 크기 등) | 앱 전용 폴더 | 설정 유지 |
| [조건부] 봉인하는 사람 정보(이름, 선택적으로 조직·이메일)와 서명 키 | 앱 전용 폴더와 macOS 키체인 | PDF 봉인(디지털 서명) |

- 이 정보는 이용자가 앱에서 지우거나 앱을 삭제하면 함께 지워집니다. macOS에서 앱을 휴지통으로 옮긴 뒤에도 앱 전용 폴더(`~/Library/Containers/<번들 ID>`)가 남을 수 있으며, 이 폴더를 지우면 모든 정보가 삭제됩니다. 키체인 항목은 "키체인 접근" 앱에서 지울 수 있습니다.
- 앱은 이용자가 직접 고르거나 끌어다 놓은 파일만 읽고, 이용자가 고른 위치에만 새 파일을 저장합니다.

### 3. [조건부] 봉인한 PDF에 들어가는 정보

"봉인해서 저장"을 쓰면, 이용자가 입력한 봉인하는 사람 정보(이름, 선택적으로 조직·이메일)와 인증서 지문, 봉인 시각이 **그 PDF 파일 안에** 들어갑니다. 이 파일을 다른 사람에게 보내면 받는 사람도 이 정보를 볼 수 있습니다. 이 정보는 회사로 전송되지 않습니다.

### 4. 제3자 제공 및 처리 위탁

회사는 개인정보를 수집하지 않으므로 제3자에게 제공하거나 처리를 맡기지 않습니다.

앱은 Apple의 Mac App Store를 통해 배포됩니다. 앱 구매·설치·업데이트 과정에서 Apple이 처리하는 정보에는 Apple의 개인정보 처리방침이 적용됩니다.

### 5. 외부 링크

앱의 도움말 메뉴 등에서 링크를 누르면 이용자의 기본 웹 브라우저가 열립니다. 그 웹사이트에는 해당 사이트의 방침이 적용됩니다.

### 6. 아동

앱은 연령과 관계없이 사용할 수 있으며, 아동을 포함한 누구의 개인정보도 수집하지 않습니다.

### 7. 이용자의 권리

회사는 이용자의 개인정보를 보관하지 않으므로 열람·정정·삭제를 요청할 대상 정보가 없습니다. 내 Mac에 저장된 정보는 2항의 방법으로 언제든 직접 지울 수 있습니다. 궁금한 점은 아래로 문의해 주세요.

### 8. 방침의 변경

이 방침이 바뀌면 이 페이지에 새 시행일과 함께 게시합니다. 앱이 새로 정보를 보내게 되는 경우(예: [조건부] 봉인 시각을 외부 타임스탬프 서버에서 받는 기능)에는 그 기능을 켜기 전에 앱 안에서 알리고, 이 방침에 무엇을 어디로 보내는지 적습니다.

### 9. 문의처 (개인정보 보호책임자)

- 회사: <회사 법인명>
- 주소: <주소>
- 이메일: <privacy@회사 도메인>
- 담당: <부서 또는 직책>

---

## English

**<App Name> Privacy Policy**

Effective date: <YYYY-MM-DD>

<Company legal name> ("we") provides <App Name> (the "app") for Mac. This policy explains how the app handles your information.

### 1. Information we collect

**We do not collect any personal information through the app.**

- The app has no account or sign-in.
- The app does not connect to the internet. It does not send usage data, analytics, crash reports or advertising identifiers to us or to anyone else.
- The app contains no third-party analytics, advertising or crash-reporting tools.

### 2. Information stored only on your Mac

To work, the app stores the following **only on your Mac**. It is never sent to us, and we cannot see it.

| Information | Where | Why |
|---|---|---|
| Copies of PDFs you open, page thumbnails, positions of placed signatures and stamps | The app's own folder (its macOS app container) | So you can continue in the Library |
| Signature and stamp images you add | The app's own folder | To reuse them in later documents |
| Location, size, modification time and a content hash of originals and saved files | The app's own folder | To tell you when a file was moved or changed outside the app |
| Access permissions for files and folders you chose (security-scoped bookmarks) | The app's own folder | To check the same files in later sessions |
| Preferences (language, window size, etc.) | The app's own folder | To keep your settings |
| [conditional] Sealer details (name, and optionally organization and email) and the signing key | The app's own folder and the macOS keychain | To seal (digitally sign) PDFs |

- This information is removed when you delete it in the app or remove the app. After you move the app to the Trash, its folder (`~/Library/Containers/<bundle ID>`) may remain; deleting that folder removes everything. Keychain items can be deleted in Keychain Access.
- The app reads only files you choose or drop onto it, and saves new files only where you choose.

### 3. [conditional] Information inside sealed PDFs

When you use "Seal and save", the sealer details you entered (name, and optionally organization and email), the certificate fingerprint and the sealing time are written **into that PDF**. Anyone you send the file to can see them. This information is not sent to us.

### 4. Sharing

Because we collect no personal information, we do not share or sell any, and no one processes it on our behalf.

The app is distributed through Apple's Mac App Store. Information Apple processes when you download, install or update the app is covered by Apple's privacy policy.

### 5. External links

Links in the app (for example in the Help menu) open in your default web browser. Those websites have their own policies.

### 6. Children

The app is suitable for all ages and collects no personal information from anyone, including children.

### 7. Your choices

We hold no personal information about you, so there is nothing for us to access, correct or delete. You can delete the information stored on your Mac at any time as described in section 2. Contact us with any questions.

### 8. Changes

If this policy changes, we will post the new version here with a new effective date. If the app ever starts sending information off your Mac (for example, a [conditional] option to get a sealing time from an external timestamp server), we will tell you in the app before that feature is turned on, and list here what is sent and where.

### 9. Contact

- Company: <Company legal name>
- Address: <Address>
- Email: <privacy@company domain>
