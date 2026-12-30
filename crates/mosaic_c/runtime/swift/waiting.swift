// For `async` functions. A program has this only if it calls one, because older systems have nothing of it.

import Dispatch

extension MosAnswer {
    /// Calls one, and waits for it: the program has given a thread for that.
    static func wait(_ to: UnsafeMutableRawPointer, _ run: @escaping (MosWriter) async throws -> Void) {
        let isOver = DispatchSemaphore(value: 0)
        Task.detached {
            let bytes = MosWriter()
            do {
                try await run(bytes)
                set(to, bytes)
            } catch {
                fail(to, error)
            }
            isOver.signal()
        }
        isOver.wait()
    }
}
