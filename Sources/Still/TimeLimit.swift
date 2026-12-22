import Foundation

/// Hands on whichever answer comes first; one that comes later is dropped.
@MainActor private final class FirstAnswer<T> {
    private var waiting: CheckedContinuation<T, Error>?
    init(_ continuation: CheckedContinuation<T, Error>) { waiting = continuation }
    /// Whether this was the first.
    @discardableResult func give(_ result: Result<T, Error>) -> Bool {
        guard let waiting else { return false }
        self.waiting = nil; waiting.resume(with: result); return true
    }
}

/// Waits for something macOS or a camera does, but no longer than `seconds`. Some of these calls never come back (after
/// waking from sleep, say), and Still was then left busy, refusing every new capture until it was quit. The call itself
/// can't be stopped, so its answer is simply not waited for any more.
@MainActor func withTimeLimit<T>(_ seconds: Double, _ what: String, _ work: @escaping @MainActor () async throws -> T) async throws -> T {
    try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<T, Error>) in
        let answer = FirstAnswer<T>(continuation)
        Task { @MainActor in
            do { answer.give(.success(try await work())) } catch { answer.give(.failure(error)) }
        }
        Task { @MainActor in
            try? await Task.sleep(for: .seconds(seconds))
            let late = NSError(domain: "Still", code: 3, userInfo: [NSLocalizedDescriptionKey: "macOS didn’t answer in time. Try again; if it keeps happening, restart your Mac."])
            if answer.give(.failure(late)) { DiagnosticLog.log("No answer within \(Int(seconds)) s: \(what)") }
        }
    }
}
