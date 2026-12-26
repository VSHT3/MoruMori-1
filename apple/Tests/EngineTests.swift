import MoruMoriDoor
import XCTest

/// Everything the engine has said, for tests that wait for a line.
private final class Lines: @unchecked Sendable {
    static let shared = Lines()
    private let lock = NSCondition()
    private var all: [String] = []

    func add(_ line: String) {
        lock.withLock { all.append(line); lock.broadcast() }
    }

    /// Takes the lines up to the first that `isIt`; nil after `seconds`.
    func until(_ seconds: Double, _ isIt: (String) -> Bool) -> [String]? {
        let end = Date(timeIntervalSinceNow: seconds)
        return lock.withLock {
            while true {
                if let i = all.firstIndex(where: isIt) {
                    defer { all.removeFirst(i + 1) }
                    return Array(all[...i])
                }
                if !lock.wait(until: end) { return nil }
            }
        }
    }
}

private let hear: @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<CChar>?) -> Void = { _, line in
    if let line { Lines.shared.add(String(cString: line)) }
}

final class EngineTests: XCTestCase {
    override func setUp() { morumori_start(hear, nil) }
    override func tearDown() { morumori_stop() }

    private func answer(_ line: String, within seconds: Double = 10, _ isIt: (String) -> Bool) throws -> String {
        morumori_send(line)
        return try XCTUnwrap(Lines.shared.until(seconds, isIt)?.last, "no answer to \(line)")
    }

    /// Memory the system counts against this process, in MB.
    private func footprint() -> Double {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) {
            $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        return result == KERN_SUCCESS ? Double(info.phys_footprint) / 1e6 : .nan
    }

    /// The fingerprint of the search, the same as on every other system.
    func testBench() throws {
        let last = try answer("bench", within: 120) { $0.hasSuffix(" nps") && !$0.hasPrefix("info") }
        print("BENCH \(last)")
        XCTAssertTrue(last.hasPrefix("1132896 nodes "), last)
    }

    /// A search ends when told to, and thinks in a phone's memory.
    func testStopAndMemory() throws {
        let idle = footprint()
        morumori_send("setoption name Hash value 16")
        morumori_send("position startpos")
        morumori_send("go infinite")
        Thread.sleep(forTimeInterval: 5)
        let thinking = footprint()
        let asked = Date()
        _ = try answer("stop") { $0.hasPrefix("bestmove ") }
        print("MEMORY idle \(idle) MB, thinking \(thinking) MB; STOP \(Date().timeIntervalSince(asked)) s")
        // Of this the engine has 40 MB, and 19 more for each further network in its file.
        XCTAssertLessThan(thinking, 120)
        XCTAssertLessThan(Date().timeIntervalSince(asked), 0.5)
    }

    /// The engine tells moves and endings, also while it thinks.
    func testBoard() throws {
        morumori_send("go infinite")
        let isBoard: (String) -> Bool = { $0.hasPrefix("board ") }
        let start = try answer("board", isBoard)
        XCTAssertTrue(start.hasPrefix("board rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w quiet moves "), start)
        XCTAssertEqual(start.split(separator: "=").count - 1, 20)
        XCTAssertTrue(try answer("board f2f3 e7e5 g2g4 d8h4", isBoard)
            .hasSuffix(" w check moves played f3 e5 g4 Qh4# end Checkmate. Black wins."))
        XCTAssertTrue(try answer("board e2e5", isBoard).hasPrefix("board error "))
    }

    /// `quit` ends the engine and not the program; it can start again.
    func testQuit() throws {
        morumori_send("go infinite")
        morumori_send("quit")
        _ = try XCTUnwrap(Lines.shared.until(10) { $0.hasPrefix("bestmove ") })
        morumori_send("isready")
        XCTAssertNil(Lines.shared.until(0.5) { $0 == "readyok" })
        morumori_start(hear, nil)
        _ = try answer("isready") { $0 == "readyok" }
    }
}
