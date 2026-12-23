package com.falconoon.sealworks.scan

/**
 * The scan flow's words, Korean and English. The native frame takes its labels from the page (sw-i18n through the
 * mirror), but the scan flow is an activity of its own with no page behind it, so it carries its own, switched with
 * the app's language (SealworksSystemPlugin.lang) like the other native strings.
 */
internal class ScanStrings private constructor(val ko: Boolean) {
    val title = if (ko) "스캔" else "Scan"

    /* the camera */
    val close = if (ko) "닫기" else "Close"
    val torch = if (ko) "손전등" else "Flashlight"
    val pick = if (ko) "사진에서 고르기" else "Choose from photos"
    val shutter = if (ko) "찍기" else "Take photo"
    val auto = if (ko) "자동" else "Auto"
    val manual = if (ko) "수동" else "Manual"
    val shooting = if (ko) "찍는 방식" else "Shooting"
    val done = if (ko) "완료" else "Done"
    val refused = if (ko) "카메라를 켜면 종이를 바로 찾아 드려요" else "Turn on the camera and we'll find the paper for you"
    val allow = if (ko) "카메라 허용하기" else "Allow camera"
    val trouble = if (ko) "카메라를 열지 못했어요" else "Couldn't open the camera"
    val troubleBody = if (ko) "다른 앱이 카메라를 쓰고 있으면 닫고 다시 열어 주세요." else "If another app is using the camera, close it and open the camera again."
    /** pictures from the picker are being copied in */
    val importing = if (ko) "사진을 가져오고 있어요" else "Getting your photos"
    val reopen = if (ko) "카메라 다시 열기" else "Open camera again"
    val noCamera = if (ko) "사진을 골라 스캔해 보세요" else "Scan from your photos"
    val noCameraBody = if (ko) "이 기기에서 쓸 수 있는 카메라를 찾지 못했어요." else "We couldn't find a camera on this device."

    /* the check */
    val checkQ = if (ko) "이대로 쓸까요?" else "Use it like this?"
    val doubtful = if (ko) "모서리를 확인해 주세요" else "Check the corners"
    val use = if (ko) "이대로 쓰기" else "Use as is"
    val fix = if (ko) "고치기" else "Fix it"
    val more = if (ko) "한 장 더 찍기" else "Take another"
    val back = if (ko) "카메라로 돌아가기" else "Back to the camera"
    val working = if (ko) "다듬고 있어요" else "Tidying up"
    val fixCorners = if (ko) "모서리 맞추기" else "Adjust corners"
    val changeLook = if (ko) "색 바꾸기" else "Change color"
    val rotate = if (ko) "돌리기" else "Rotate"
    val retake = if (ko) "다시 찍기" else "Retake"
    val delete = if (ko) "이 쪽 지우기" else "Delete this page"
    val lookBody = if (ko) "모든 쪽에 적용해요" else "Applies to every page"

    /* one page's corners */
    val cornersQ = if (ko) "모서리를 종이 끝에 맞춰 주세요" else "Drag the corners to the paper's edges"
    val setCorners = if (ko) "이대로 맞추기" else "Set corners"
    val backToCheck = if (ko) "뒤로 가기" else "Back"
    val moveLeft = if (ko) "왼쪽으로 옮기기" else "Move left"
    val moveRight = if (ko) "오른쪽으로 옮기기" else "Move right"
    val moveUp = if (ko) "위로 옮기기" else "Move up"
    val moveDown = if (ko) "아래로 옮기기" else "Move down"
    /** a corner handle, by where it shows (0 top-left, clockwise) */
    val corners = if (ko) listOf("왼쪽 위 모서리", "오른쪽 위 모서리", "오른쪽 아래 모서리", "왼쪽 아래 모서리")
        else listOf("Top-left corner", "Top-right corner", "Bottom-right corner", "Bottom-left corner")

    /* questions and messages */
    val discardQ = if (ko) "스캔을 그만둘까요?" else "Stop scanning?"
    val discard = if (ko) "버리기" else "Discard"
    val keep = if (ko) "계속 찍기" else "Keep scanning"
    val deleteQ = if (ko) "이 쪽을 지울까요?" else "Delete this page?"
    val deleteBody = if (ko) "지우면 되돌릴 수 없어요." else "You can't undo this."
    val failed = if (ko) "이 사진은 쓸 수 없어요. 다시 찍어 주세요." else "This photo can't be used. Take it again."
    val tooBig = if (ko) "사진이 너무 커요(64MB 넘음). 더 작은 사진을 골라 주세요." else "This photo is too large (over 64 MB). Choose a smaller one."
    val notMade = if (ko) "이 쪽을 다듬지 못했어요. 찍은 쪽은 그대로 있으니, 저장 공간을 확인하고 다시 해 보세요." else "Couldn't tidy up this page. It's still here as it was. Check your storage space and try again."
    val again = if (ko) "다시 해 보기" else "Try again"
    /** a PDF was opened while scanning */
    val kept = if (ko) "찍은 쪽은 그대로 있어요. 스캔을 다시 열면 이어서 할 수 있어요." else "Your scanned pages are safe. Open Scan again to continue."

    /** the camera's one line */
    fun line(l: LiveLine): String = when (l) {
        LiveLine.Search -> if (ko) "종이를 비춰 주세요" else "Point at the paper"
        LiveLine.Closer -> if (ko) "조금 더 가까이 비춰 주세요" else "Move a little closer"
        LiveLine.Hold -> if (ko) "그대로 잠깐만요" else "Hold still"
        LiveLine.Shot -> if (ko) "찍었어요" else "Got it"
        LiveLine.Next -> if (ko) "다음 쪽을 비춰 주세요" else "Point at the next page"
        LiveLine.Dark -> if (ko) "어두워요. 손전등을 켜 보세요." else "It's dark. Try the flashlight."
        LiveLine.Manual -> if (ko) "셔터를 눌러 직접 찍어 주세요" else "Press the shutter to take it yourself"
        LiveLine.Missed -> if (ko) "찍지 못했어요. 다시 찍어 주세요." else "That didn't work. Take it again."
    }

    fun look(l: ScanLook): String = when (l) {
        ScanLook.ORIGINAL -> if (ko) "원본" else "Original"
        ScanLook.COLOR -> if (ko) "컬러 문서" else "Color document"
        ScanLook.GRAY -> if (ko) "회색조" else "Grayscale"
        ScanLook.BW -> if (ko) "흑백" else "Black & white"
    }

    /** 완료 and how many pages it holds, for TalkBack */
    fun donePages(n: Int) = if (ko) "완료, ${n}쪽" else "Done, $n ${if (n == 1) "page" else "pages"}"
    /** a page in the check, for TalkBack */
    fun page(i: Int, n: Int) = if (ko) "${n}쪽 중 ${i}쪽" else "Page $i of $n"
    fun discardBody(n: Int) = if (ko) "지금까지 찍은 ${n}쪽이 사라져요." else "The $n ${if (n == 1) "page" else "pages"} you took will be lost."

    companion object {
        private val KO = ScanStrings(true)
        private val EN = ScanStrings(false)
        fun of(lang: String): ScanStrings = if (lang == "ko") KO else EN
    }
}
