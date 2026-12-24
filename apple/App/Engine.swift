import Foundation
import MoruMoriDoor

/// The engine inside the app, through the three C functions of its library.
@MainActor final class Engine {
    static let shared = Engine()

    /// Gets every line the engine prints, in order, on the main thread.
    var heard: (String) -> Void = { _ in }
    fileprivate var answer = ""

    private init() {
        morumori_start(hear, nil)
    }

    func send(_ line: String) {
        morumori_send(line)
    }

    /// The board after these moves from the start; nil if one is not legal.
    func board(after moves: [String]) -> Board? {
        morumori_send("board " + moves.joined(separator: " "))
        return Board(answer)
    }
}

private let hear: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?) -> Void = { _, line in
    guard let line else { return }
    let text = String(cString: line)
    if text.hasPrefix("board ") {
        // The answer to `board(after:)`, which waits for it on this thread.
        MainActor.assumeIsolated { Engine.shared.answer = text }
    } else {
        DispatchQueue.main.async { Engine.shared.heard(text) }
    }
}
