// What a program in Mosaic gives to functions in Swift, and what they give back. `foreign.h` describes the bytes.

import Foundation

/// The arguments of a call. The program lends the bytes for its length.
final class MosReader {
    private var at: UnsafePointer<UInt8>?

    init(_ at: UnsafePointer<UInt8>?) {
        self.at = at
    }

    private func take(_ count: Int) -> UnsafeBufferPointer<UInt8> {
        defer { at = at.map { $0 + count } }
        return UnsafeBufferPointer(start: at, count: count)
    }

    func number<T: ExpressibleByIntegerLiteral>(_: T.Type) -> T {
        var value: T = 0
        withUnsafeMutableBytes(of: &value) { $0.copyBytes(from: take(MemoryLayout<T>.size)) }
        return value
    }

    func bool() -> Bool {
        number(UInt8.self) != 0
    }

    func char() -> Unicode.Scalar {
        Unicode.Scalar(number(UInt32.self))!
    }

    func bytes() -> [UInt8] {
        Array(take(Int(number(UInt32.self))))
    }

    func text() -> String {
        String(decoding: take(Int(number(UInt32.self))), as: UTF8.self)
    }

    func list<T>(_ item: () -> T) -> [T] {
        (0..<number(UInt32.self)).map { _ in item() }
    }

    func option<T>(_ value: () -> T) -> T? {
        bool() ? value() : nil
    }
}

/// What a call gives.
final class MosWriter {
    fileprivate var all: [UInt8] = []

    func number<T: ExpressibleByIntegerLiteral>(_ value: T) {
        withUnsafeBytes(of: value) { all.append(contentsOf: $0) }
    }

    func bool(_ value: Bool) {
        all.append(value ? 1 : 0)
    }

    func char(_ value: Unicode.Scalar) {
        number(value.value)
    }

    func bytes(_ value: [UInt8]) {
        number(UInt32(value.count))
        all.append(contentsOf: value)
    }

    func text(_ value: String) {
        bytes(Array(value.utf8))
    }

    func list<T>(_ value: [T], _ item: (T) -> Void) {
        number(UInt32(value.count))
        value.forEach(item)
    }

    func option<T>(_ value: T?, _ some: (T) -> Void) {
        bool(value != nil)
        if let value { some(value) }
    }
}

/// `mos_answer`
struct MosAnswer {
    let at: UnsafeMutableRawPointer
    let count: Int
    let room: Int
    let free: @convention(c) (UnsafeMutableRawPointer) -> Void
    let state: UInt32

    /// Calls a function and packs what it gives.
    static func give(_ to: UnsafeMutableRawPointer, _ run: (MosWriter) throws -> Void) {
        let bytes = MosWriter()
        do {
            try run(bytes)
            set(to, bytes)
        } catch {
            fail(to, error)
        }
    }

    static func set(_ to: UnsafeMutableRawPointer, _ bytes: MosWriter) {
        set(to, 0, bytes.all)
    }

    static func fail(_ to: UnsafeMutableRawPointer, _ error: Error) {
        set(to, 1, Array(text(of: error).utf8))
    }

    private static func set(_ to: UnsafeMutableRawPointer, _ state: UInt32, _ bytes: [UInt8]) {
        let at = UnsafeMutableRawPointer.allocate(byteCount: max(bytes.count, 1), alignment: 1)
        bytes.withUnsafeBytes { at.copyMemory(from: $0.baseAddress ?? UnsafeRawPointer(at), byteCount: $0.count) }
        to.initializeMemory(
            as: MosAnswer.self,
            repeating: MosAnswer(
                at: at, count: bytes.count, room: 0,
                free: { $0.assumingMemoryBound(to: MosAnswer.self).pointee.at.deallocate() }, state: state),
            count: 1)
    }

    /// What an error says about itself. The usual text for one that says nothing only has its number.
    private static func text(of error: Error) -> String {
        if let text = (error as? LocalizedError)?.errorDescription {
            return text
        }
        let isOfSystem = error is CustomNSError || type(of: error) is NSError.Type
        return isOfSystem ? error.localizedDescription : String(describing: error)
    }
}
