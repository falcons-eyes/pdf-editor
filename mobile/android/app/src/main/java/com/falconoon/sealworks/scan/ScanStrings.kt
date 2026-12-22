package com.falconoon.sealworks.scan

/**
 * The scan screen's words, Korean and English. The native frame takes its labels from the page (sw-i18n through the
 * mirror), but the scan screen is an activity of its own with no page behind it, so it carries its own, switched with
 * the app's language (SealworksSystemPlugin.lang) like the other native strings.
 */
internal class ScanStrings private constructor(val ko: Boolean) {
    val title = if (ko) "스캔" else "Scan"
    val hint = if (ko) "모서리를 종이 끝에 맞추세요" else "Drag the corners to the paper's edges"
    val notFound = if (ko) "종이를 찾지 못했어요. 모서리를 직접 맞춰 주세요." else "Couldn't find the paper. Drag the corners to its edges."
    val close = if (ko) "스캔 닫기" else "Close scan"
    val rotate = if (ko) "오른쪽으로 돌리기" else "Rotate right"
    val original = if (ko) "원본" else "Original"
    val color = if (ko) "컬러" else "Color"
    val gray = if (ko) "회색조" else "Grayscale"
    val bw = if (ko) "흑백" else "B&W"
    val look = if (ko) "보이는 모양" else "Look"
    val preview = if (ko) "미리보기" else "Preview"
    val previewOpen = if (ko) "크게 보기" else "Show large"
    val retake = if (ko) "다시 찍기" else "Retake"
    val next = if (ko) "다음 쪽 찍기" else "Next page"
    val opening = if (ko) "카메라를 여는 중…" else "Opening the camera…"
    val finding = if (ko) "종이를 찾는 중…" else "Finding the paper…"
    val flattening = if (ko) "펴는 중…" else "Flattening…"
    val nothingNow = if (ko) "다음 쪽을 찍거나 완료를 누르세요" else "Take the next page, or tap Done"
    val pages = if (ko) "찍은 쪽" else "Pages taken"
    val noCamera = if (ko) "사진을 찍을 카메라 앱이 없어요" else "There's no camera app to take the photo"
    val noCameraBody = if (ko) "이 기기에서 사진을 찍는 앱을 찾지 못했어요. 카메라 앱을 켜거나 설치한 뒤 다시 해 보세요."
        else "This device has no app that takes photos. Turn on or install a camera app, then try again."
    val unavailable = if (ko) "이 기기에서는 스캔을 쓸 수 없어요" else "Scanning isn't available on this device"
    val failed = if (ko) "이 사진을 펴지 못했어요. 다시 찍어 보세요." else "Couldn't flatten this photo. Try taking it again."
    val tooBig = if (ko) "사진이 너무 커서 열 수 없어요 (64MB 넘음). 카메라 해상도를 낮춰 다시 찍어 보세요."
        else "This photo is too large to open (over 64 MB). Lower the camera's resolution and take it again."
    val ok = if (ko) "확인" else "OK"
    val discardQ = if (ko) "스캔을 그만둘까요?" else "Stop scanning?"
    val discard = if (ko) "버리기" else "Discard"
    val keep = if (ko) "계속하기" else "Keep scanning"
    /** a corner handle, by where it shows (0 top-left, clockwise) */
    val corners = if (ko) listOf("왼쪽 위 모서리", "오른쪽 위 모서리", "오른쪽 아래 모서리", "왼쪽 아래 모서리")
        else listOf("Top-left corner", "Top-right corner", "Bottom-right corner", "Bottom-left corner")
    val moveLeft = if (ko) "왼쪽으로 옮기기" else "Move left"
    val moveRight = if (ko) "오른쪽으로 옮기기" else "Move right"
    val moveUp = if (ko) "위로 옮기기" else "Move up"
    val moveDown = if (ko) "아래로 옮기기" else "Move down"

    /** 완료 with the page count: "완료 · 3쪽", "Done · 3 pages" */
    fun done(n: Int) = if (ko) "완료 · ${n}쪽" else "Done · $n ${if (n == 1) "page" else "pages"}"
    /** the strip's page [n] (1-based) and its delete button */
    fun page(n: Int) = if (ko) "${n}쪽" else "Page $n"
    fun deletePage(n: Int) = if (ko) "${n}쪽 지우기" else "Delete page $n"
    fun discardBody(n: Int) = if (ko) "찍은 ${n}쪽이 사라집니다." else "The $n ${if (n == 1) "page" else "pages"} you took will be lost."

    companion object {
        private val KO = ScanStrings(true)
        private val EN = ScanStrings(false)
        fun of(lang: String): ScanStrings = if (lang == "ko") KO else EN
    }
}
