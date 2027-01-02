import Foundation

/// The frame's own words (menus, tooltips, accessibility labels) in the page's two languages. Everything else the frame
/// shows is the page's text, read from the page in whatever language it is in.
enum L {
    enum Key {
        case open, addImage, openExample, library, saveAsFile, close, undo, redo, duplicate
        case zoomIn, zoomOut, actualSize, fitWidth, fitPage, showRail, hideRail, showInspector, hideInspector, modes
        case pageList, inspector, inspectorTip, example, ok, cancel, placeOnDocument, removeFromLibrary, signaturePad
        case expanded, collapsed, find, findNext, findPrevious, print, printFailed, printFailedHint, openRecent, clearMenu, tools, findCover, presend, kit
        case saveForm, makeMany, verify, sealer, settings, language, defaultApp, help, privacy, loadFailed, tryAgain, moveUp, moveDown, pageMenu, signed, empty
        case about, scanFromDevice, scanFromDeviceMenu, scanDeviceHint
    }

    static func text(_ key: Key, _ lang: String) -> String {
        let ko = lang == "ko"
        switch key {
        case .open: return ko ? "열기…" : "Open…"
        case .addImage: return ko ? "이미지 넣기…" : "Add Image…"
        case .openExample: return ko ? "예제 문서 열기" : "Open Example"
        case .library: return ko ? "보관함" : "Library"
        case .saveAsFile: return ko ? "파일로 저장…" : "Save as File…"
        case .close: return ko ? "닫기" : "Close"
        case .undo: return ko ? "실행 취소" : "Undo"
        case .redo: return ko ? "다시 실행" : "Redo"
        case .duplicate: return ko ? "복제" : "Duplicate"
        case .zoomIn: return ko ? "확대" : "Zoom In"
        case .zoomOut: return ko ? "축소" : "Zoom Out"
        case .actualSize: return ko ? "실제 크기" : "Actual Size"
        case .fitWidth: return ko ? "폭 맞춤" : "Fit Width"
        case .fitPage: return ko ? "쪽 맞춤" : "Fit Page"
        case .showRail: return ko ? "쪽 목록 보기" : "Show Pages"
        case .hideRail: return ko ? "쪽 목록 가리기" : "Hide Pages"
        case .showInspector: return ko ? "속성 보기" : "Show Inspector"
        case .hideInspector: return ko ? "속성 가리기" : "Hide Inspector"
        case .modes: return ko ? "모드" : "Mode"
        case .pageList: return ko ? "쪽 목록" : "Pages"
        case .inspector: return ko ? "속성" : "Inspector"
        case .inspectorTip: return ko ? "속성 패널 보기/가리기" : "Show or hide the inspector"
        case .example: return ko ? "예제 문서" : "Example"
        case .ok: return ko ? "확인" : "OK"
        case .cancel: return ko ? "취소" : "Cancel"
        case .placeOnDocument: return ko ? "문서에 놓기" : "Place on Document"
        case .removeFromLibrary: return ko ? "보관함에서 빼기" : "Remove from Library"
        case .signaturePad: return ko ? "서명 칸" : "Signature pad"
        case .about: return ko ? "Sealworks 정보" : "About Sealworks"
        case .expanded: return ko ? "펼쳐짐" : "Expanded"
        case .collapsed: return ko ? "접힘" : "Collapsed"
        case .find: return ko ? "찾기…" : "Find…"
        case .findNext: return ko ? "다음 찾기" : "Find Next"
        case .findPrevious: return ko ? "이전 찾기" : "Find Previous"
        case .print: return ko ? "프린트…" : "Print…"
        case .printFailed: return ko ? "프린트할 수 없습니다" : "Can’t Print This Document"
        case .printFailedHint: return ko ? "파일로 저장한 다음, 저장한 PDF를 프린트해 보세요." : "Save it as a file first, then print the saved PDF."
        case .openRecent: return ko ? "최근 사용 열기" : "Open Recent"
        case .clearMenu: return ko ? "메뉴 지우기" : "Clear Menu"
        case .tools: return ko ? "도구" : "Tools"
        case .findCover: return ko ? "찾아서 가리기…" : "Find and Cover…"
        case .presend: return ko ? "보내기 전 점검…" : "Before You Send…"
        case .kit: return ko ? "제출용 사본 만들기…" : "Make a Copy for One Use…"
        case .saveForm: return ko ? "서식으로 저장…" : "Save as Form…"
        case .makeMany: return ko ? "여러 개 만들기…" : "Make Many…"
        case .verify: return ko ? "봉인 확인…" : "Verify Seal…"
        case .sealer: return ko ? "봉인하는 사람…" : "Sealer…"
        case .settings: return ko ? "설정" : "Settings"
        case .language: return ko ? "언어" : "Language"
        case .defaultApp: return ko ? "PDF 기본 앱으로 설정…" : "Make Default PDF App…"
        case .help: return ko ? "Sealworks 도움말" : "Sealworks Help"
        case .privacy: return ko ? "개인정보 처리방침" : "Privacy Policy"
        case .loadFailed: return ko ? "화면을 열지 못했습니다" : "Sealworks Couldn’t Open"
        case .tryAgain: return ko ? "다시 시도" : "Try Again"
        case .moveUp: return ko ? "앞으로 옮기기" : "Move Up"
        case .moveDown: return ko ? "뒤로 옮기기" : "Move Down"
        case .pageMenu: return ko ? "쪽 메뉴" : "Page Menu"
        case .signed: return ko ? "그린 것 있음" : "Signed"
        case .empty: return ko ? "비어 있음" : "Empty"
        case .scanFromDevice: return ko ? "iPhone 또는 iPad로 스캔" : "Scan with iPhone or iPad"
        case .scanFromDeviceMenu: return ko ? "iPhone 또는 iPad로 스캔…" : "Scan with iPhone or iPad…"
        case .scanDeviceHint: return ko ? "같은 Apple 계정의 iPhone이나 iPad가 근처에 있어야 합니다" : "Needs a nearby iPhone or iPad on the same Apple Account"
        }
    }
}
