<div align="center">

# Sealworks (씰웍스)

**PDF에 서명과 도장을 놓고 새 파일로 저장하세요. 봉인해 두면 나중에 고친 티가 납니다.**

Mac·Windows·Android용 무료 소스 공개 앱입니다. 1.3부터는 쪽 정리, 가리기, 수료증 여러 장 만들기, 손님 서명 받기까지 합니다. Android 앱은 [Google Play](https://play.google.com/store/apps/details?id=com.falconoon.sealworks)에서 받을 수 있고, Mac App Store와 Microsoft Store 버전은 곧 나옵니다. 출력도, 스캔도, 업로드도, 계정도 필요 없습니다. 파일은 내 기기 밖으로 나가지 않습니다.

[**다운로드 (macOS · Windows)**](https://github.com/falcons-eyes/pdf-editor/releases/latest) · [웹사이트](https://sealworks.falconoon.com/ko/) · [사용법](#3단계면-끝) · [예시](#이럴-때-쓰세요) · [서류 정리](#서명-말고도-서류-일을-해요) · [봉인](#봉인-고치면-티가-나는-pdf) · [처음 열 때 안내](#처음-열-때-안내) · [English](README.md)

<img src="docs/images/demo-ko.gif" alt="집주인이 보낸 월세 계약서를 보관함에서 열고, 서명과 도장을 끌어다 놓은 뒤 간인을 찍고 새 파일로 저장하는 모습" width="900">

</div>

## 이런 분께

계약서 한 장에 서명하려고 이런 일을 하고 있다면, Sealworks가 도와 드립니다.

- 출력해서 펜으로 서명하고 다시 스캔해서 보내고 있다.
- 서명 하나 넣자고 유료 프로그램을 쓰기는 아깝다.
- 미리보기나 PDF 뷰어로 도장 이미지를 넣으려니 번거롭다.
- 회사 서류를 처음 보는 웹사이트에 올리기가 꺼려진다.

<img src="docs/images/before-after-ko.png" alt="이전: 출력, 서명, 스캔, 보내기. Sealworks: 열고, 놓고, 저장" width="900">

## 3단계면 끝

<img src="docs/images/steps-ko.png" alt="1 PDF 열기, 2 서명·도장 놓기, 3 새 파일로 저장" width="900">

1. **PDF 열기**: `새 PDF 열기`를 누르거나 PDF를 창에 끌어다 놓습니다.
2. **서명·도장 놓기**: 오른쪽 `서명 · 도장` 목록에서 하나를 누르거나 원하는 자리로 끌어다 놓습니다. 모서리를 끌면 크기가, 위쪽 동그라미를 끌면 각도가 바뀝니다.
3. **새 파일로 저장**: `파일로 저장`을 누르면 원본 옆에 `계약서_서명.pdf`처럼 이름 뒤에 `_서명`이 붙은 새 PDF가 생깁니다. 원본은 그대로입니다. 나중에 고친 티가 나게 하려면 `봉인해서 저장`을 켭니다.

## 이럴 때 쓰세요

보관함 첫 화면의 예시 갤러리에서 열여덟 가지 상황을 한국어·영어 예시 문서로 바로 열어 볼 수 있습니다. 아래는 그중 여섯 가지에 서명과 도장을 넣은 모습입니다.

<table>
  <tr>
    <td width="50%"><img src="site/assets/uses/lease-ko.webp" alt="임대인과 임차인의 서명이 들어간 월세 계약서"><br><b>집주인이 월세 계약서를 메일로 보냈을 때</b><br>출력하지 않고 서명과 도장을 넣어서 바로 돌려보내요.</td>
    <td width="50%"><img src="site/assets/uses/parttime-ko.webp" alt="사업주와 근로자가 서명한 근로계약서"><br><b>알바생 근로계약서를 받아야 할 때</b><br>매장 태블릿에서 바로 서명받고 사장님 도장까지 찍어요.</td>
  </tr>
  <tr>
    <td><img src="site/assets/uses/quote-ko.webp" alt="공급자 칸에 회사 직인을 찍은 견적서"><br><b>견적서를 오늘 안에 보내야 할 때</b><br>회사 직인 사진의 흰 배경을 지우고 깔끔하게 찍어요.</td>
    <td><img src="site/assets/uses/school-ko.webp" alt="동의 칸에 체크하고 보호자가 서명한 현장체험학습 신청서"><br><b>아이 현장체험학습 신청서를 낼 때</b><br>사진 찍어 보내지 말고 체크 표시와 보호자 서명을 깔끔하게 넣어요.</td>
  </tr>
  <tr>
    <td><img src="site/assets/uses/expense-ko.webp" alt="결재란 담당 칸에 도장을 찍은 문서"><br><b>지출결의서에 결재 도장을 찍을 때</b><br>여러 쪽의 같은 자리에 도장을 한 번에 찍어요.</td>
    <td><img src="site/assets/uses/freelance-ko.webp" alt="을의 서명과 회사 도장이 들어간 용역 계약서"><br><b>용역 계약서를 주고받을 때</b><br>서명하고 봉인해 두면 나중에 고쳐진 곳이 있는지 바로 알 수 있어요.</td>
  </tr>
</table>

## 서명 말고도 서류 일을 해요

1.3부터는 서명 앞뒤로 생기는 일도 Sealworks에서 끝냅니다. 기능 하나를 여러 서류에 두루 쓸 수 있고 아래 여덟 가지는 보관함 첫 화면의 예시로 바로 열어 볼 수 있습니다. 그림을 누르면 짧은 영상이 열립니다.

<table>
  <tr><td width="50%"><a href="docs/media/workflows/receipts-ko.mp4"><img src="docs/media/workflows/receipts-ko.webp" alt="영수증 사진 네 장을 A4 한 쪽에 모은 지출 증빙서"></a><br><b>영수증 네 장을 A4 한 장에</b><br><b>쪽 정리</b>에서 사진을 한 쪽에 2·4·6장씩 모아요. 다른 PDF를 붙이거나 순서를 바꾸고 일부 쪽만 따로 저장할 수도 있어요.</td><td width="50%"><a href="docs/media/workflows/idcopy-ko.mp4"><img src="docs/media/workflows/idcopy-ko.webp" alt="주민번호 뒷자리를 가리고 은행 대출 서류 제출용 무늬를 넣은 신분증 견본"></a><br><b>신분증 사본은 주민번호 뒷자리를 가리고</b><br><b>가리기</b> 상자를 놓고 저장하면 그 쪽은 이미지로 바뀌어서 상자 아래 글자가 정말로 사라져요. 쪽 전체에 ‘제출용’ 무늬도 깔 수 있어요.</td></tr>
  <tr><td width="50%"><a href="docs/media/workflows/bundle-ko.mp4"><img src="docs/media/workflows/bundle-ko.webp" alt="쪽 번호와 원본대조필을 넣어 한 파일로 묶은 증거 서류"></a><br><b>증거 서류를 한 파일로 묶고 쪽 번호까지</b><br>여러 PDF를 합친 뒤 모든 쪽에 ‘1 / 3’ 같은 쪽 번호와 원본대조필 도장을 한 번에 넣어요.</td><td width="50%"><a href="docs/media/workflows/certificates-ko.mp4"><img src="docs/media/workflows/certificates-ko.webp" alt="명단으로 이름만 바꿔 만든 수료증"></a><br><b>수료증 다섯 장을 이름만 바꿔서</b><br>배치를 <b>서식</b>으로 저장해 두고 명단을 붙여 넣으면 한 줄에 한 장씩 PDF가 생겨요. 엑셀에서 복사해 와도 되고 봉인해서 만들 수도 있어요.</td></tr>
  <tr><td width="50%"><a href="docs/media/workflows/consent-ko.mp4"><img src="docs/media/workflows/consent-ko.webp" alt="서명 받기 모드에서 손님이 이름과 연락처를 적고 체크한 뒤 서명한 피부 관리 동의서"></a><br><b>매장 태블릿에서 손님마다 동의서 받기</b><br><b>서명 받기 모드</b>에서 손님이 이름을 적고 체크하고 서명하면 그 사람 파일이 저장돼요. 화면이 비워져서 다음 손님 차례가 되고 앞사람 내용은 남지 않아요.</td><td width="50%"><a href="docs/media/workflows/inspection-ko.mp4"><img src="docs/media/workflows/inspection-ko.webp" alt="방 사진을 쪽으로 넣고 양쪽이 서명한 입주 상태 확인서"></a><br><b>이사 들어가는 날 집 상태를 사진과 함께</b><br>방 사진을 쪽으로 넣고 체크 표시를 한 다음 세입자와 집주인이 같이 서명해요. 봉인해 두면 나중에 고친 데가 있는지 알 수 있어요.</td></tr>
  <tr><td width="50%"><a href="docs/media/workflows/noai-ko.mp4"><img src="docs/media/workflows/noai-ko.webp" alt="봉인 확인에서 AI 사용 거부 표시가 봉인으로 보호되고 있다고 나오는 화면"></a><br><b>AI 학습에 쓰지 말라고 표시하고 봉인하기</b><br><b>AI 사용 거부 표시</b>를 켜면 기계가 읽는 권리 표시를 파일에 넣어요. 봉인해서 저장하면 누가 표시를 지웠을 때 봉인이 깨져요.</td><td width="50%"><a href="docs/media/workflows/aiguard-ko.mp4"><img src="docs/media/workflows/aiguard-ko.webp" alt="입사 지원서에 흰 글자로 숨겨 둔 문장을 찾아낸 숨은 글자 검사"></a><br><b>받은 서류에 숨은 글자가 있는지 보기</b><br>흰 글자나 아주 작은 글자처럼 사람 눈에는 안 보이고 AI만 읽는 글자를 찾아 어디에 무슨 내용이 있는지 보여 줘요.</td></tr>
</table>

### AI가 읽어 가는 문서

요즘은 받은 PDF를 AI에 넣어 읽히는 일이 많습니다. Sealworks는 실제로 할 수 있는 만큼만 돕고, 할 수 없는 것은 그렇다고 말합니다.

- **글자 없는 사본**: 모든 쪽을 이미지로 저장합니다. PDF의 글자를 읽어 가는 도구는 아무것도 얻지 못합니다. 이미지를 읽는 AI나 OCR까지 막지는 못하고, 화면 낭독기도 읽지 못합니다.
- **AI 사용 거부 표시**: AI 학습과 분석에 쓰지 말라는 권리 표시(W3C TDMRep, IPTC PLUS)를 파일의 XMP 메타데이터에 넣고 원하면 쪽마다 아래에 한 줄을 적습니다. 봉인해서 저장하면 표시도 봉인에 들어가서, 누가 지우면 `봉인 확인`에 드러납니다. 기술적인 잠금이 아니라 권리를 밝혀 두는 표시입니다.
- **숨은 글자 검사**: 받은 PDF를 열거나 봉인을 확인할 때, 투명하거나 흰 글자, 아주 작은 글자, 쪽 밖의 글자처럼 사람은 못 보고 기계만 읽는 글자를 찾아 알려 줍니다.

문서 안에 AI를 속이는 숨은 지시를 넣는 기능은 일부러 만들지 않았습니다. 받는 사람의 도구를 공격하는 일이고, 화면 낭독기를 쓰는 사람에게는 그 문장이 그대로 읽히며, 메일 보안 검사에서 악성 파일로 걸리기 때문입니다.

## 봉인: 고치면 티가 나는 PDF

<img src="docs/images/seal-ko.gif" alt="서명한 합의서를 '봉인해서 저장'하고 '봉인 확인'하면 '봉인 그대로', 고쳐서 돌아온 파일은 '봉인 뒤 수정됨'" width="900">

**무엇을 하나요.** `봉인해서 저장`으로 저장하면 완성된 PDF에 디지털 서명(PAdES)을 넣습니다. 봉인은 파일의 모든 바이트를 덮습니다. 그 뒤로 누가 파일을 한 글자라도 고치면 봉인이 맞지 않게 되어 바로 드러납니다. 봉인이 사본을 고치지 못하게 막지는 못합니다. 고친 것을 숨길 수 없게 할 뿐입니다.

처음 봉인할 때 이름(원하면 소속도)을 묻습니다. 그러면 Sealworks가 이 컴퓨터에 봉인하는 사람 정보, 곧 개인 키와 그 이름이 든 인증서를 만듭니다. 이 이름은 봉인하는 모든 파일에 들어갑니다.

<img src="docs/images/seal-states-ko.png" alt="봉인 확인의 세 가지 결과: 봉인 그대로, 봉인 뒤 수정됨, 봉인 없음" width="900">

**Sealworks에서 확인하기.** 제목 막대(또는 보관함 화면)의 `봉인 확인`을 누르고 PDF를 창에 끌어다 놓거나 `파일 고르기…`를 누릅니다. 확인만 하고 보관함에는 넣지 않습니다. 결과는 다음 중 하나입니다.

| 결과 | 뜻 |
| --- | --- |
| **봉인 그대로** | 봉인한 뒤로 파일이 한 글자도 바뀌지 않았습니다. |
| **봉인 뒤 수정됨** | 봉인한 뒤에 파일이 바뀌었습니다. 다른 앱에서 고쳐 다시 저장했을 수 있습니다. 보낸 사람에게 파일을 다시 받으세요. |
| **봉인이 올바르지 않음** | 봉인이 파일 내용과 맞지 않거나 손상되었습니다. 이 파일을 그대로 믿지 마세요. |
| **봉인 없음** | 봉인이 없어서 파일이 바뀌었는지 알 수 없습니다. |

결과에는 누가, 언제 봉인했는지와 인증서 **지문**도 나옵니다.

**Adobe Acrobat에서 확인하기.** Acrobat이나 무료 Acrobat Reader에서 PDF를 열고 서명 패널을 엽니다. 서명한 뒤에 문서가 바뀌었는지 보여 줍니다. 서명자 신원은 확인할 수 없다고도 나오는데, 정상입니다. 인증서를 인증기관에서 받은 것이 아니라 보낸 사람의 컴퓨터에서 Sealworks가 만들었기 때문입니다.

**누가 봉인했는지 확인하기.** 인증서를 직접 만들었기 때문에 봉인에 든 이름은 봉인한 사람이 적은 이름일 뿐입니다. 특정한 사람이 보낸 파일인지 확인하려면 지문을 비교하세요. 보내는 사람은 `봉인하는 사람…`에서 자기 지문을 보고(‘봉인 확인’에도 나옵니다), 전화로 또는 직접 만나서 한 번 알려 줍니다. 파일의 지문이 같으면 그 사람의 키로 봉인한 파일입니다.

**알아 두세요**

- 봉인은 위·변조를 드러낼 뿐 막지는 않습니다. 누군가 봉인을 떼어 내고 봉인 없는 보통 PDF로 넘기는 것도 막을 수 없습니다. 봉인이 중요하다면 봉인이 있는지부터 확인하세요.
- 봉인한 PDF를 다른 앱에서 다시 저장하면 대개 봉인이 깨집니다. macOS 미리보기는 메모나 형광펜만 더해도 파일을 다시 저장할 수 있습니다. 받은 파일은 받은 그대로 두세요.
- 봉인은 파일이 바뀌었는지 확인하는 기능입니다. 어떤 법령상 인정된 전자서명도 아닙니다. 특정한 전자서명이 필요한 문서라면 받는 곳이나 관련 법령의 요구 사항을 먼저 확인하세요.
- **봉인 키를 백업하세요.** 봉인하는 사람 정보는 이 컴퓨터에만 있습니다. `봉인하는 사람…` › `백업…`으로 암호를 건 `.p12` 파일로 저장해 두세요. 백업 없이 컴퓨터를 잃어버리거나 초기화하면 새로 만들어야 하고 지문도 바뀝니다. `가져오기…`로 백업을 되살리거나 이미 가진 `.p12`·`.pfx` 인증서를 쓸 수 있습니다.

## 할 수 있는 일

<img src="docs/images/features-ko.png" alt="서명 그리기, 도장 배경 지우기, 봉인, 글자·날짜 도장, 보관함, 한국어·영어 전환" width="900">

| | |
| --- | --- |
| **직접 서명** | 마우스나 트랙패드로 그립니다. 잉크는 검정·파랑·빨강, 굵기는 세 가지. |
| **도장·이미지** | PNG·JPG를 가져오거나 붙여넣기(⌘V / Ctrl+V). 종이에 찍은 도장 사진은 흰 배경을 지워 줍니다. |
| **글자·날짜 도장** | 이름, 오늘 날짜, `(인)`, `사본` 같은 글자를 고딕·손글씨·명조로 만듭니다. |
| **자리 맞추기** | 크기, 회전, 불투명도, 잉크 색. mm 단위로 위치를 적을 수도 있고 맞춤선이 도와 줍니다. |
| **여러 쪽** | 고른 항목을 다른 쪽에 복사하거나 `모든 쪽의 같은 위치에 넣기`로 한 번에 넣습니다. |
| **간인** | 쪽 경계에 걸쳐 도장을 찍으면 쪽마다 반쪽씩 들어가고 저장한 PDF에도 그대로 남습니다. |
| **체크 표시** | 글자 도장 창의 ✓ ✗ ○ 버튼으로 서식의 체크 칸 크기에 맞춰 넣습니다. |
| **예시 갤러리** | 보관함 첫 화면에서 월세 계약서부터 손님 동의서까지 열여덟 가지 예시 문서를 바로 열어 봅니다. [위의 예시](#이럴-때-쓰세요)를 보세요. |
| **쪽 정리** | 다른 PDF나 사진을 쪽으로 넣고, 끌어서 순서를 바꾸고, 돌리고, 지웁니다. 일부 쪽만 따로 저장하고 사진을 한 쪽에 2·4·6장씩 모읍니다. |
| **가리기** | 가리기 상자가 있는 쪽은 저장할 때 이미지로 다시 만들어서 상자 아래 내용이 새 파일에 남지 않습니다. |
| **반복 무늬·원본대조필** | "제출용, 다른 용도 사용 금지" 같은 문구를 쪽 전체에 비스듬히 깔고 원본대조필 도장을 찍습니다. |
| **자동으로 채우는 칸** | 글자 도장에 `{쪽} / {전체쪽}`, `{날짜}`, `{이름}` 같은 칸을 넣으면 쪽마다, 사람마다 알아서 채웁니다. |
| **서식과 여러 개 만들기** | 놓은 배치를 서식으로 저장하고 명단 한 줄마다 PDF를 하나씩 만듭니다. 여러 PDF에 같은 항목을 한 번에 넣을 수도 있습니다. |
| **서명 받기 모드** | 태블릿을 전체 화면으로 두고 한 사람씩 서명을 받아 사람마다 새 파일로 저장합니다. 나가려면 길게 누른 다음 직원 번호를 넣어야 합니다. |
| **AI 읽기 대응** | 글자 없는 사본, 봉인과 묶이는 AI 사용 거부 표시, 받은 파일의 숨은 글자 검사. [위의 설명](#ai가-읽어-가는-문서)을 보세요. |
| **믿는 사람·사용 기록** | 자주 받는 사람의 봉인을 이름으로 저장하고 봉인해서 저장한 기록을 CSV로 내보냅니다. 회사 직인은 쓸 때마다 기록하게 할 수 있습니다. |
| **한 번 등록하면 계속** | 등록한 서명·도장은 남아 있어서 다음 문서에서 바로 다시 씁니다. |
| **봉인해서 저장** | 위·변조를 확인할 수 있는 디지털 서명을 넣어 나중에 고치면 티가 나게 합니다. [위의 설명](#봉인-고치면-티가-나는-pdf)을 보세요. |
| **보관함이 자동 저장** | 연 문서와 놓아 둔 서명은 앱에 자동으로 저장됩니다. 나중에 이어서 고칠 수 있습니다. 문서마다 `저장 전` · `파일 저장됨` · `확인 필요`로 상태를 보여 줍니다. |
| **원본이 바뀌면 알려 줌** | Finder·탐색기에서 원본이나 저장한 파일을 옮기거나, 이름을 바꾸거나, 고치면 알려 줍니다. 옮긴 원본은 다시 연결할 수 있습니다. |
| **실행 취소** | 실수해도 ⌘Z / Ctrl+Z로 되돌립니다. |
| **한국어·영어** | 언제든 바꿀 수 있습니다. [아래](#언어)를 보세요. |
| **내 컴퓨터 안에서만** | 인터넷 연결 없이 동작합니다. 업로드도, 계정도, 사용 기록 수집도 없습니다. |

## 화면

macOS

<img src="docs/images/hero-ko.png" alt="macOS에서 월세 계약서에 서명과 도장, 간인을 넣은 편집 화면" width="900">

Windows (1.1 버전, Windows 빌드 서버에서 찍은 영어 화면)

<table>
  <tr>
    <td><img src="docs/images/windows-home.png" alt="Windows의 보관함 화면"></td>
    <td><img src="docs/images/windows-editor.png" alt="Windows의 편집 화면: 서명과 도장을 넣고 봉인한 계약서"></td>
    <td><img src="docs/images/windows-verify.png" alt="Windows에서 봉인 확인: 봉인 그대로"></td>
  </tr>
</table>

## 다운로드

[**최신 버전 받기 →**](https://github.com/falcons-eyes/pdf-editor/releases/latest)

| 컴퓨터 | 받을 파일 |
| --- | --- |
| Mac (Apple Silicon: M1, M2, M3, M4…), macOS 13 이상 | `Sealworks-1.3.1-arm64.dmg` |
| Mac (Intel), macOS 13 이상 | `Sealworks-1.3.1-x64.dmg` |
| Windows 10 · 11 (64비트) | `Sealworks-1.3.1-setup-x64.exe` (설치형) |
| Windows, 설치 없이 | `Sealworks-1.3.1-portable-x64.exe` (바로 실행) |

[Google Play](https://play.google.com/store/apps/details?id=com.falconoon.sealworks)(Android 8 이상): 지금 받을 수 있습니다(1.2 버전). Mac App Store, Microsoft Store: 곧 나옵니다. 스토어 버전은 다른 앱처럼 설치하고 업데이트합니다.

> 내 Mac이 어느 쪽인지 모르겠다면: 화면 왼쪽 위 사과 메뉴 › **이 Mac에 관하여**에서 `칩`이 Apple M…이면 Apple Silicon, `프로세서`가 Intel…이면 Intel입니다.

## 처음 열 때 안내

DMG와 EXE는 Apple·Microsoft의 유료 인증서로 서명하지 않았습니다. 그래서 처음 한 번은 경고가 뜹니다. 아래처럼 한 번만 허락하면 그다음부터는 그냥 열립니다.

### macOS

1. 받은 DMG를 열고 **Sealworks**를 `응용 프로그램` 폴더로 끌어다 놓습니다.
2. 응용 프로그램에서 Sealworks를 엽니다. Apple이 악성 코드 검사를 하지 못해 **"Sealworks"이(가) 열리지 않음** 창이 뜹니다. **완료**를 누르세요. **휴지통으로 이동**을 누르면 앱이 휴지통으로 갑니다. (눌렀다면 휴지통에서 Sealworks를 응용 프로그램 폴더로 다시 끌어다 놓으면 됩니다.)
3. **시스템 설정 › 개인정보 보호 및 보안**을 열고 아래쪽 **보안** 항목까지 내립니다. Sealworks가 차단되었다는 안내 옆의 **그래도 열기**를 누릅니다.

   <img src="docs/images/macos-open-anyway.png" alt="시스템 설정의 개인정보 보호 및 보안: 보안 항목에 Sealworks.app이 차단되었다는 안내와 그 옆의 그래도 열기 버튼 (영문 macOS 화면)" width="727">

   (영문 macOS 화면입니다. 한국어 macOS에서는 ① 개인정보 보호 및 보안, ② 그래도 열기입니다.)

4. 다시 묻는 창에서 **그래도 열기**를 누르고 암호나 Touch ID로 확인합니다. Sealworks가 열리고 그다음부터는 다른 앱처럼 그냥 열립니다.

macOS 14 Sonoma 이하에서는 Finder › 응용 프로그램에서 **Sealworks를 우클릭(control-클릭) › 열기**로도 열 수 있습니다.

<details>
<summary>"손상되었기 때문에 열 수 없습니다"라고 나올 때</summary>

인터넷에서 받은 파일에 붙는 표시 때문입니다. 터미널에 아래를 붙여넣고 엔터를 누른 뒤 다시 열어 보세요.

```sh
xattr -dr com.apple.quarantine "/Applications/Sealworks.app"
```

</details>

### Windows

1. 받은 `…-setup-x64.exe`를 실행합니다.
2. "Windows의 PC 보호" 파란 창이 뜨면 **추가 정보**를 누르고 **실행**을 누릅니다.
3. 설치가 끝나면 시작 메뉴에서 **Sealworks**를 엽니다. PDF 파일을 우클릭 › 연결 프로그램에서도 고를 수 있습니다.

## 개인정보와 데이터

- PDF와 이미지는 **이 컴퓨터 안에서만** 처리됩니다. 앱은 파일을 어디로도 보내지 않고 인터넷을 쓰지 않습니다.
- 원본 PDF는 **바꾸지 않습니다**. 앱은 보관함에 넣어 둔 사본으로 작업하고 `파일로 저장`을 할 때만 새 PDF를 만듭니다.
- 보관함(문서 사본, 놓아 둔 서명 위치, 등록한 서명·도장, 저장한 서식, 사용 기록, 믿는 사람 목록, 설정)은 아래 폴더에 저장됩니다.

| 운영체제 | 저장 위치 |
| --- | --- |
| macOS | `~/Library/Application Support/PDF Editor` |
| Windows | `%APPDATA%\PDF Editor` |

앱 이름이 PDF Editor였을 때의 폴더 이름을 그대로 씁니다. 그래서 1.0에서 업데이트해도 문서가 모두 남아 있습니다. 보관함을 완전히 지우려면 앱을 닫고 이 폴더를 지우면 됩니다. 앱을 삭제해도 이 폴더는 남아 있습니다.

- Android에서는 보관함이 앱 전용 저장공간에 있어서 다른 앱은 읽을 수 없고, 앱을 삭제하면 함께 지워집니다.
- 봉인 키는 macOS 키체인, Windows(DPAPI), Android 키 저장소(Keystore)가 지키는 키로 암호화해서 이 폴더 안의 `seal` 폴더에 저장합니다. 기기 밖으로 나가지 않습니다. 다만 봉인한 PDF에는 내 이름, 인증서 지문, 봉인 시각이 들어가므로 파일을 받는 사람도 볼 수 있습니다.

자세한 내용은 [개인정보 처리방침](PRIVACY.md#한국어)과 [이용약관](https://sealworks.falconoon.com/ko/terms/)을 보세요.

## 언어

Sealworks는 한국어와 영어를 지원합니다. 처음 열 때는 컴퓨터의 언어를 따릅니다. 바꾸려면 창 오른쪽 아래 상태 막대의 `한국어` 또는 `English`를 누르거나 **보기 › 언어**를 고릅니다. 다시 열지 않고 그 자리에서 바뀌며 하던 작업도 그대로입니다. 고른 언어는 기억합니다.

## 직접 빌드

[Node.js](https://nodejs.org/) LTS가 필요합니다.

```sh
cd desktop
npm ci
npm start           # 개발용으로 실행
npm run dist:mac    # desktop/dist/ 에 DMG (Apple Silicon, Intel)
npm run dist:win    # desktop/dist/ 에 설치형·실행형 EXE
```

자세한 내용은 [desktop/README.md](desktop/README.md)를 보세요.

Android 앱은 같은 화면을 감싼 작은 Capacitor 앱입니다. JDK 21(Android Studio에 들어 있는 것도 됩니다)과 Android SDK가 필요합니다.

```sh
cd mobile
npm ci
npm run apk         # mobile/android/app/build/outputs/apk/debug/ 에 디버그 APK
```

자세한 내용은 [mobile/README.md](mobile/README.md)를 보세요.

- 화면은 [web/pdf-editor.html](web/pdf-editor.html) 한 파일입니다. `python3 web/dev_server.py`로 브라우저에서 미리 볼 수 있습니다.
- README 이미지는 [docs/tools/render.sh](docs/tools/render.sh)로 실제 화면에서 한국어·영어 두 벌을 다시 만들 수 있습니다. 가상의 문서만 씁니다.
- 예전 Python(Tkinter) 시제품은 삭제했습니다. v1.1.0까지의 git 기록에 남아 있습니다.

## 라이선스

Sealworks는 **소스 공개** 소프트웨어입니다. 코드는 모두 여기서 볼 수 있지만 오픈소스는 아닙니다. 소스 코드의 라이선스는 [PolyForm Strict License 1.0.0](LICENSE)이고, 공식 앱에는 [추가 권한](LICENSE-PERMISSIONS.md#한국어)을 드립니다.

Copyright (c) 2026 Falcon Eyes Inc. (주식회사 팔콘아이즈). Sealworks — https://sealworks.falconoon.com

간단히 정리하면 이렇습니다. 효력이 있는 것은 [LICENSE](LICENSE)와 [LICENSE-PERMISSIONS.md](LICENSE-PERMISSIONS.md)의 영문 원문입니다.

- **공식 앱은 누구나, 어떤 목적으로든 무료로 쓸 수 있습니다.** 회사를 포함해 누구나 GitHub Releases, Mac App Store, Microsoft Store, Google Play에서 받은 고치지 않은 공식 Sealworks 앱을 설치해 쓸 수 있습니다. 계약서 서명 같은 업무용도 됩니다.
- **공식 앱은 나눠 줄 수 있습니다.** 공식 앱 파일을 고치지 않은 그대로, 무료로, 라이선스와 함께, Sealworks 이름과 아이콘을 그대로 둔 채 나눠 줄 수 있습니다.
- **소스 코드는 비상업적 목적으로만 쓸 수 있습니다.** 개인 공부·취미·연구·실험, 그리고 자선단체, 교육기관, 공공 연구기관, 공공 안전·보건 기관, 환경보호 단체, 정부기관의 사용이 여기에 해당합니다.
- **따로 라이선스가 필요한 것:** Sealworks를 고치거나 이를 바탕으로 새 저작물을 만드는 것(다시 포장하거나 이름을 바꾼 빌드 포함), 소스 코드나 고친 사본을 나눠 주는 것, 사본에 돈을 받는 것, 소스 코드의 상업적 사용, [TRADEMARKS.md](TRADEMARKS.md#한국어) 범위를 넘어 Sealworks 이름과 아이콘을 쓰는 것. [COMMERCIAL.md](COMMERCIAL.md#한국어)를 보거나 support@falconoon.com으로 문의하세요.
- **기여:** 이슈와 풀 리퀘스트를 환영합니다. [CONTRIBUTING.md](CONTRIBUTING.md#한국어)를 보세요. 보안 문제를 찾았다면 [SECURITY.md](SECURITY.md#한국어)를 보세요.

**이전 버전은 MIT였습니다.** v1.1.0까지의 버전과, 라이선스를 바꾸기 전에 이 저장소에 공개된 모든 내용은 MIT 라이선스로 배포되었습니다. MIT로 받은 사본에는 계속 MIT 조건이 적용됩니다. v1.1.0 다음 릴리스부터 Sealworks의 라이선스는 PolyForm Strict 1.0.0과 위의 추가 권한입니다. MIT 라이선스는 저작권에 관한 것이라 처음부터 Sealworks라는 이름이나 아이콘을 쓸 권리는 주지 않았습니다.

Sealworks가 쓰는 오픈소스 구성 요소입니다. 각자 원래 라이선스를 따르며 자세한 내용은 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)에 있습니다.

- [PDF.js](https://github.com/mozilla/pdf.js) (Apache-2.0)
- [pdf-lib](https://github.com/Hopding/pdf-lib) (MIT)
- [Electron](https://www.electronjs.org/) (MIT)
- [node-forge](https://github.com/digitalbazaar/forge) (BSD-3-Clause 라이선스로 사용)
- [@signpdf](https://github.com/vbuch/node-signpdf) (MIT)
- 글꼴: IBM Plex Sans KR, IBM Plex Mono, 나눔명조, 나눔손글씨 펜 (SIL Open Font License 1.1)

개인정보 처리방침: [PRIVACY.md](PRIVACY.md#한국어) · 문의·버그 신고: [GitHub Issues](https://github.com/falcons-eyes/pdf-editor/issues)
