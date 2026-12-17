import Foundation

/// The frame's own words (menus, tooltips, accessibility labels) in the page's two languages. Everything else the frame
/// shows is the page's text, read from the page in whatever language it is in.
enum L {
    enum Key {
        case open, addImage, openExample, library, saveAsFile, close, undo, redo, duplicate
        case zoomIn, zoomOut, actualSize, fitWidth, fitPage, showRail, hideRail, showInspector, hideInspector, modes
        case pageList, inspector, inspectorTip, example, ok, cancel, placeOnDocument, removeFromLibrary, signaturePad
        case about, support, scanFromDevice, scanFromDeviceMenu, scanDeviceHint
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
        case .fitWidth: return ko ? "폭에 맞추기" : "Fit Width"
        case .fitPage: return ko ? "쪽에 맞추기" : "Fit Page"
        case .showRail: return ko ? "썸네일 보기" : "Show Thumbnails"
        case .hideRail: return ko ? "썸네일 가리기" : "Hide Thumbnails"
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
        case .support: return ko ? "Sealworks 지원" : "Sealworks Support"
        case .scanFromDevice: return ko ? "iPhone 또는 iPad로 스캔" : "Scan with iPhone or iPad"
        case .scanFromDeviceMenu: return ko ? "iPhone 또는 iPad로 스캔…" : "Scan with iPhone or iPad…"
        case .scanDeviceHint: return ko ? "같은 Apple 계정의 iPhone이나 iPad가 근처에 있어야 합니다" : "Needs a nearby iPhone or iPad on the same Apple Account"
        }
    }
}
