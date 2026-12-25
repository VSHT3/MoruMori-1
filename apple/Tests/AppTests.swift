import XCTest

/// Plays in the app as a finger does. The app's settings can be given at the
/// start as arguments (`-moves`, `-white`, `-level`).
@MainActor final class AppTests: XCTestCase {
    private var app = XCUIApplication()

    override func setUp() async throws {
        continueAfterFailure = false
    }

    private func launch(_ moves: String = "", white: Bool = true, level: Int = 1, _ more: [String] = []) {
        app.launchArguments = ["-moves", moves, "-white", white ? "YES" : "NO", "-level", "\(level)"] + more
        app.launch()
    }

    private func square(_ name: String) -> XCUIElement { app.buttons[name] }

    private var status: XCUIElement { app.staticTexts["status"] }

    /// What a finger did shows a moment later, on a busy machine seconds later:
    /// so the tests ask until it is there, and never only once.
    private func soon(_ element: XCUIElement, _ format: String, _ words: String, _ seconds: Double = 5) -> Bool {
        let there = XCTNSPredicateExpectation(predicate: NSPredicate(format: format, words), object: element)
        return XCTWaiter.wait(for: [there], timeout: seconds) == .completed
    }

    private func waitFor(_ element: XCUIElement, _ format: String, _ words: String, _ seconds: Double = 5, line: UInt = #line) {
        XCTAssertTrue(soon(element, format, words, seconds), "\(format) “\(words)”, but: \(element.label)", line: line)
    }

    private func waitForStatus(_ words: String, _ seconds: Double = 30, line: UInt = #line) {
        waitFor(status, "label CONTAINS %@", words, seconds, line: line)
    }

    private func picture(_ name: String) {
        let picture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        picture.name = name
        picture.lifetime = .keepAlways
        add(picture)
    }

    func testTenMoves() {
        launch()
        picture("start")
        let plan = ["d2d4", "g1f3", "e2e3", "f1e2", "e1g1", "c2c3", "b1d2", "h2h3", "a2a3", "f1e1", "b2b3", "a1b1", "g2g3", "g1g2", "d1c2", "h3h4", "a3a4"]
        var made = 0
        var last = square("e2")
        for move in plan where made < 10 {
            let (from, to) = (square(String(move.prefix(2))), square(String(move.suffix(2))))
            from.tap()
            guard soon(from, "value == %@", "selected"), to.value as? String == "can move here" else { continue }
            if made == 2 { picture("selected") }
            // Every other move with a drag instead of a second tap.
            if made.isMultiple(of: 2) {
                to.tap()
            } else {
                from.press(forDuration: 0.05, thenDragTo: to)
            }
            made += 1
            last = from
            waitFor(from, "NOT label CONTAINS %@", "white", 20)
            waitForStatus("MoruMori played")
            XCTAssertFalse(status.label.contains("mate"), "lost already")
        }
        XCTAssertEqual(made, 10)
        picture("ten moves")
        XCUIDevice.shared.orientation = .landscapeLeft
        Thread.sleep(forTimeInterval: 1.5)
        picture("on its side")
        XCUIDevice.shared.orientation = .portrait
        Thread.sleep(forTimeInterval: 1.5)

        app.buttons["Take back"].tap()
        // The piece that moved last is back where it was.
        waitFor(last, "label CONTAINS %@", "white")
        // The game is still there after the app was ended.
        let left = status.label
        app.terminate()
        app.launchArguments = []
        app.launch()
        waitFor(status, "label == %@", left)

        app.buttons["New game"].tap()
        XCTAssertTrue(app.buttons["Start"].waitForExistence(timeout: 5))
        Thread.sleep(forTimeInterval: 1)
        picture("new game")
        app.buttons["Start"].tap()
        waitFor(square("e2"), "label == %@", "e2, white pawn")
        waitFor(status, "label == %@", "Your move.")
    }

    func testPromotion() {
        launch("a2a4 b7b5 a4b5 a7a6 b5a6 c8b7 a6b7 h7h6")
        square("b7").tap()
        square("a8").tap()
        XCTAssertTrue(app.buttons["Knight"].waitForExistence(timeout: 5))
        Thread.sleep(forTimeInterval: 1)
        picture("promotion")
        app.buttons["Knight"].tap()
        // First the player's own move: the words before it were the same.
        waitFor(square("a8"), "label == %@", "a8, white knight")
        waitForStatus("MoruMori played")
    }

    func testEndings() {
        launch("f2f3 e7e5 g2g4 d8h4")
        waitForStatus("Checkmate. Black wins.")
        picture("mate")
        app.buttons["Take back"].tap()
        waitForStatus("Your move.")
        waitFor(square("d8"), "label == %@", "d8, black queen")

        launch("g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1 f6g8")
        waitForStatus("Draw by threefold repetition.")

        launch("e2e4 f7f6 d1h5", white: false)
        waitForStatus("You are in check.")
        picture("check, as Black")
    }

    /// The system stops an app in the background; its search goes on later.
    func testBackground() {
        launch(level: 4)
        square("e2").tap()
        square("e4").tap()
        XCUIDevice.shared.press(.home)
        Thread.sleep(forTimeInterval: 10)
        XCTAssertNotEqual(app.state, .notRunning)
        app.activate()
        print("BACKGROUND back with: \(status.label)")
        waitForStatus("MoruMori played", 60)
    }

    func testLargeText() {
        launch("e2e4 e7e5", white: true, ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXL"])
        square("g1").tap()
        square("f3").tap()
        waitFor(square("f3"), "label == %@", "f3, white knight")
        waitForStatus("MoruMori played")
        picture("largest text")
    }

    /// Apple's own check for people who cannot see or tap well; its findings
    /// are printed.
    func testAccessibility() throws {
        launch("e2e4 e7e5")
        try app.performAccessibilityAudit { issue in
            print("AUDIT \(issue.compactDescription): \(issue.element?.identifier ?? "?") \(issue.element?.label ?? "")")
            return true
        }
    }
}
