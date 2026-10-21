import AppKit
import CoreImage
import XCTest
@testable import Weakbox

final class QRCodeTests: XCTestCase {
    func testReadsGeneratedQRCode() throws {
        let uri = "otpauth://totp/Ex:alice?secret=GEZDGNBVGY3TQOJQ&issuer=Ex"
        let filter = try XCTUnwrap(CIFilter(name: "CIQRCodeGenerator"))
        filter.setValue(Data(uri.utf8), forKey: "inputMessage")
        // scaled up with a white border, as on a screenshot
        let code = try XCTUnwrap(filter.outputImage).transformed(by: CGAffineTransform(scaleX: 8, y: 8))
        let white = CIImage(color: .white).cropped(to: code.extent.insetBy(dx: -40, dy: -40))
        let rep = NSCIImageRep(ciImage: code.composited(over: white))
        let image = NSImage(size: rep.size)
        image.addRepresentation(rep)
        XCTAssertEqual(QRCode.read(image), uri)

        XCTAssertNil(QRCode.read(NSImage(size: NSSize(width: 50, height: 50), flipped: false) { rect in
            NSColor.white.setFill()
            rect.fill()
            return true
        }))
    }
}
