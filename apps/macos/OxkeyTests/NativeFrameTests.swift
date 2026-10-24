import XCTest
@testable import Oxkey

final class NativeFrameTests: XCTestCase {
    func testRoundTrip() throws {
        let payload = Data(#"{"a":1}"#.utf8)
        let frame = try NativeFrame.encode(payload)
        XCTAssertEqual(Array(frame.prefix(4)), [7, 0, 0, 0])
        var buffer = frame
        XCTAssertEqual(try NativeFrame.next(from: &buffer), payload)
        XCTAssertTrue(buffer.isEmpty)
    }

    func testNextKeepsTheRest() throws {
        let first = try NativeFrame.encode(Data("first".utf8))
        let second = try NativeFrame.encode(Data("second".utf8))
        let rest = second.prefix(second.count / 2)
        var buffer = first + rest
        XCTAssertEqual(try NativeFrame.next(from: &buffer), Data("first".utf8))
        XCTAssertEqual(buffer, rest)
        XCTAssertNil(try NativeFrame.next(from: &buffer))
        XCTAssertEqual(buffer, rest)
    }

    func testIncompleteHeader() throws {
        var buffer = Data([5, 0, 0])
        XCTAssertNil(try NativeFrame.next(from: &buffer))
        XCTAssertEqual(buffer, Data([5, 0, 0]))
    }

    func testEmptyFrame() throws {
        var buffer = try NativeFrame.encode(Data())
        XCTAssertEqual(try NativeFrame.next(from: &buffer), Data())
        XCTAssertTrue(buffer.isEmpty)
    }

    func testEncodeRejectsOversize() {
        XCTAssertThrowsError(try NativeFrame.encode(Data(count: NativeFrame.maxLength + 1))) { error in
            guard case NativeFrame.Failure.tooLarge(let length) = error else { return XCTFail("\(error)") }
            XCTAssertEqual(length, NativeFrame.maxLength + 1)
        }
    }

    func testOversizeHeaderThrowsBeforePayload() {
        let length = UInt32(NativeFrame.maxLength + 1)
        var buffer = withUnsafeBytes(of: length.littleEndian) { Data($0) }
        XCTAssertThrowsError(try NativeFrame.next(from: &buffer)) { error in
            guard case NativeFrame.Failure.tooLarge = error else { return XCTFail("\(error)") }
        }
    }

    func testSocketPathFitsSunPath() {
        XCTAssertLessThan(BridgePaths.socket.path.utf8.count, 104)
        XCTAssertTrue(BridgePaths.socket.path.hasSuffix("Oxkey/Browser/bridge.sock"))
    }
}
