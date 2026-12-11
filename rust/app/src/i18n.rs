//! UI strings: sw-i18n (the current app's keys, Korean and English) plus the few strings only this UI has.

use sw_i18n::{Arg, Lang};

/// Strings the Rust UI needs that the web page words differently or doesn't have.
fn local(lang: Lang, key: &str) -> Option<&'static str> {
    let ko = lang == Lang::Ko;
    Some(match key {
        "cancel" => if ko { "취소" } else { "Cancel" },
        "close" => if ko { "닫기" } else { "Close" },
        "draw.short" => if ko { "서명 그리기" } else { "Draw" },
        "txt.short" => if ko { "글자·날짜" } else { "Text" },
        "img.short" => if ko { "이미지" } else { "Image" },
        "txt.title" => if ko { "글자·날짜 도장" } else { "Text or date stamp" },
        "txt.ph" => if ko { "예: 홍길동, 확인함" } else { "e.g. Jordan Lee, Approved" },
        "txt.today" => if ko { "오늘 날짜" } else { "Today" },
        "txt.font" => if ko { "글꼴" } else { "Font" },
        "txt.font.sans" => if ko { "고딕" } else { "Sans" },
        "txt.font.pen" => if ko { "손글씨" } else { "Handwriting" },
        "txt.font.serif" => if ko { "명조" } else { "Serif" },
        "ov.opacity" => if ko { "투명도" } else { "Opacity" },
        "ov.rotate" => if ko { "회전" } else { "Rotate" },
        "ov.delete" => if ko { "삭제" } else { "Delete" },
        "ov.removeBg" => if ko { "흰 배경 지우기" } else { "Remove white background" },
        "about.title" => if ko { "Sealworks 정보" } else { "About Sealworks" },
        "about.body" => if ko {
            "PDF에 서명과 도장을 넣고 봉인해서 저장하는 앱입니다. 모든 작업을 이 기기 안에서 하고, 인터넷은 쓰지 않습니다."
        } else {
            "Sign and stamp PDFs, and seal them so later edits show. Everything stays on this device, and the app never goes online."
        },
        "about.limits" => if ko {
            "봉인은 수정을 막지는 못하고, 누가 고치면 티가 나게 합니다. 법령상 인정된 전자서명은 아닙니다."
        } else {
            "A seal can't stop anyone from editing a copy, but it makes edits impossible to hide. It isn't a certified electronic signature under any law."
        },
        "about.fonts" => if ko {
            "글꼴: IBM Plex Sans KR, 나눔명조, 나눔손글씨 펜 (SIL Open Font License 1.1). UI: Slint (Royalty-free License 2.0). JPEG 저장은 Independent JPEG Group의 작업에 일부 기반합니다."
        } else {
            "Fonts: IBM Plex Sans KR, Nanum Myeongjo, Nanum Pen Script (SIL Open Font License 1.1). UI: Slint (Royalty-free License 2.0). JPEG output is based in part on the work of the Independent JPEG Group."
        },
        "android.pick" => if ko { "Android에서는 아직 파일을 고를 수 없어서 예시 문서를 열었습니다." } else { "You can't pick files on Android yet, so the example document is open." },
        "home.status.saved" => if ko { "파일로 저장됨" } else { "Saved as a file" },
        "home.status.work" => if ko { "아직 파일로 저장 안 함" } else { "Not saved as a file yet" },
        "verify.sealedBy" => if ko { "봉인한 사람" } else { "Sealed by" },
        _ => return None,
    })
}

pub fn tr(lang: Lang, key: &str) -> String {
    tr_args(lang, key, &[])
}

pub fn tr_args(lang: Lang, key: &str, args: &[(&str, Arg)]) -> String {
    if let Some(s) = local(lang, key) {
        return s.to_string();
    }
    let platform = sw_i18n::Platform::current();
    // {fm}: the file manager's name, which many of the page's strings mention
    let fm = match platform {
        sw_i18n::Platform::Android | sw_i18n::Platform::Ios => sw_i18n::raw(lang, "os.fmAndroid").unwrap_or("Files").to_string(),
        sw_i18n::Platform::Windows => sw_i18n::raw(lang, "os.fmWin").unwrap_or("File Explorer").to_string(),
        _ => "Finder".to_string(),
    };
    let mut all: Vec<(&str, Arg)> = args.to_vec();
    if !all.iter().any(|(k, _)| *k == "fm") {
        all.push(("fm", Arg::from(fm)));
    }
    sw_i18n::try_t(platform, lang, key, &all).or_else(|| sw_i18n::try_t(platform, lang, key, args)).map(|s| plain(&s)).unwrap_or_else(|| key.to_string())
}

/// "**bold** rest" markers of the page's strings are dropped for plain text.
pub fn plain(s: &str) -> String {
    s.replace("**", "")
}
