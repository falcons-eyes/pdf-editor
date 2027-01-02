import PDFKit
import WebKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// 인쇄: the document as it would be saved (the page's own `buildPdf`: what was placed is in it, what was covered is
/// gone), never the web view and never the untouched source. Nothing is written: the PDF goes straight to the printer
/// panel.
@MainActor enum PrintDocument {
    static func run(_ webView: WKWebView, title: String) async throws {
        let js = """
        const P = window.__pdfe; if (!P?.S?.doc || P.S.view !== "editor") return null;
        const bytes = await P.buildPdf();
        return await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(",")[1]); r.onerror = () => no(r.error); r.readAsDataURL(new Blob([bytes])); });
        """
        guard let b64 = try await webView.callAsyncJavaScript(js, arguments: [:], in: nil, contentWorld: .page) as? String,
              let data = Data(base64Encoded: b64) else { return }
        #if os(macOS)
        guard let pdf = PDFDocument(data: data), let window = webView.window else { return }
        let info = NSPrintInfo.shared.copy() as! NSPrintInfo
        info.topMargin = 0; info.bottomMargin = 0; info.leftMargin = 0; info.rightMargin = 0
        guard let op = pdf.printOperation(for: info, scalingMode: .pageScaleToFit, autoRotate: true) else { return }
        op.jobTitle = title
        op.printPanel.options.formUnion([.showsPaperSize, .showsOrientation])
        op.runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
        #else
        guard UIPrintInteractionController.canPrint(data) else { return }
        let c = UIPrintInteractionController.shared
        let info = UIPrintInfo.printInfo()
        info.jobName = title
        c.printInfo = info
        c.printingItem = data
        await c.present(animated: true)
        #endif
    }
}
