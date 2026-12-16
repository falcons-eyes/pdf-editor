#if os(iOS)
import AVFoundation
import UIKit
import VisionKit

/// VisionKit's document camera: it finds the paper's corners, lets the person fix them, flattens each page and takes
/// as many pages as they like. Each page comes back upright; ScanEncoder makes it a 2400 px JPEG. The photos never
/// leave the device: VisionKit runs here, and nothing in the app sends anything anywhere. (VisionKit calls the delegate
/// on the main thread; its protocol just isn't marked so.)
@MainActor final class IOSScanner: NSObject, @preconcurrency VNDocumentCameraViewControllerDelegate {
    static var supported: Bool { VNDocumentCameraViewController.isSupported }

    /// Pages that arrive with no call waiting (never on iOS: every scan has its caller). ScanPlugin sets it.
    var unasked: (([ScanPage]) -> Void)?
    /// The view controller the camera is presented from: the top of the app's key window.
    var presenter: () -> UIViewController? = {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first { $0.activationState == .foregroundActive }
            ?? UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        var top = scene?.keyWindow?.rootViewController
        while let next = top?.presentedViewController, !next.isBeingDismissed { top = next }
        return top
    }
    private var pending: CheckedContinuation<[ScanPage], Error>?

    func scan() async throws -> [ScanPage] {
        guard Self.supported else { throw BridgeError("unavailable", "this device has no document camera") }
        guard pending == nil else { throw BridgeError("EBUSY", "the document camera is already open") }
        guard let from = presenter() else { throw BridgeError("failed", "nothing to show the camera from") }
        let camera = VNDocumentCameraViewController()
        camera.delegate = self
        // a sheet on iPad would crop the camera: full screen, as the Notes app shows it
        camera.modalPresentationStyle = .fullScreen
        print("scan: camera up"); fflush(stdout)
        return try await withCheckedThrowingContinuation { c in
            pending = c
            from.present(camera, animated: true)
        }
    }

    private func finish(_ controller: VNDocumentCameraViewController, _ result: Result<[ScanPage], Error>) {
        controller.dismiss(animated: true)
        guard let c = pending else { return }
        pending = nil
        c.resume(with: result)
    }

    func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
        let count = scan.pageCount
        print("scan: \(count) page(s)"); fflush(stdout)
        controller.dismiss(animated: true)
        guard let c = pending else { return }
        pending = nil
        // the camera goes away at once; the pages are made ready meanwhile (about a tenth of a second each), off the
        // main thread and one at a time: each full-size page is loaded only when its turn comes and let go before the
        // next (all of a 20-page scan at once would be hundreds of MB). The scan is only read from here on.
        nonisolated(unsafe) let scan = scan
        Task.detached(priority: .userInitiated) {
            let result = Result {
                try (0..<count).map { i in try autoreleasepool { try Self.encode(scan.imageOfPage(at: i)) } }
            }
            c.resume(with: result.mapError { e in e as? BridgeError ?? BridgeError("failed", "\(e)") })
        }
    }

    func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) {
        print("scan: cancelled"); fflush(stdout)
        finish(controller, .success([]))
    }

    func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFailWithError error: Error) {
        print("scan: failed \(error)"); fflush(stdout)
        // camera access turned off (VisionKit has already said so, with a way to Settings): EPERM, as a file the app
        // may not read, so the page can say what to change rather than "failed"
        let ns = error as NSError
        if ns.domain == AVFoundationErrorDomain, ns.code == AVError.Code.applicationIsNotAuthorizedToUseDevice.rawValue {
            finish(controller, .failure(BridgeError("EPERM", "camera access is turned off for this app (Settings ▸ Privacy & Security ▸ Camera)")))
            return
        }
        finish(controller, .failure(BridgeError("failed", error.localizedDescription)))
    }

    /// A page as VisionKit gave it, drawn upright at no more than 2400 px on its long side, then JPEG.
    nonisolated static func encode(_ image: UIImage) throws -> ScanPage {
        let px = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        if image.imageOrientation == .up, let cg = image.cgImage { return try ScanEncoder.page(cg) }
        let (w, h) = ScanEncoder.fit(Int(px.width.rounded()), Int(px.height.rounded()))
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let upright = UIGraphicsImageRenderer(size: CGSize(width: w, height: h), format: format).image { _ in
            image.draw(in: CGRect(x: 0, y: 0, width: w, height: h))
        }
        guard let cg = upright.cgImage else { throw BridgeError("failed", "a page could not be drawn") }
        return try ScanEncoder.page(cg)
    }
}
#endif
