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

    private func waitForStatus(_ words: String, _ seconds: Double = 30, line: UInt = #line) {
        let there = NSPredicate(format: "label CONTAINS %@", words)
        let status = app.staticTexts["status"]
        let wait = XCTNSPredicateExpectation(predicate: there, object: status)
        XCTAssertEqual(XCTWaiter.wait(for: [wait], timeout: seconds), .completed, "“\(words)”, but: \(status.label)", line: line)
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
        for move in plan where made < 10 {
            let (from, to) = (square(String(move.prefix(2))), square(String(move.suffix(2))))
            from.tap()
            guard to.value as? String == "can move here" else { continue }
            if made == 2 { picture("selected") }
            // Every other move with a drag instead of a second tap.
            if made.isMultiple(of: 2) {
                to.tap()
            } else {
                from.press(forDuration: 0.05, thenDragTo: to)
            }
            made += 1
            let gone = NSPredicate(format: "NOT label CONTAINS 'white'")
            XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: gone, object: from)], timeout: 20), .completed, move)
            waitForStatus("MoruMori played")
            XCTAssertFalse(app.staticTexts["status"].label.contains("mate"), "lost already")
        }
        XCTAssertEqual(made, 10)
        XCUIDevice.shared.appearance = .light
        picture("ten moves, light")
        XCUIDevice.shared.appearance = .dark
        Thread.sleep(forTimeInterval: 1)
        picture("ten moves, dark")
        XCUIDevice.shared.orientation = .landscapeLeft
        Thread.sleep(forTimeInterval: 1.5)
        picture("on its side, dark")
        XCUIDevice.shared.appearance = .light
        XCUIDevice.shared.orientation = .portrait
        Thread.sleep(forTimeInterval: 1.5)

        let before = app.staticTexts["status"].label
        app.buttons["Take back"].tap()
        XCTAssertNotEqual(app.staticTexts["status"].label, before)
        // The game is still there after the app was ended.
        let left = app.staticTexts["status"].label
        app.terminate()
        app.launchArguments = []
        app.launch()
        XCTAssertEqual(app.staticTexts["status"].label, left)

        app.buttons["New game"].tap()
        XCTAssertTrue(app.buttons["Start"].waitForExistence(timeout: 5))
        Thread.sleep(forTimeInterval: 1)
        picture("new game")
        app.buttons["Start"].tap()
        waitForStatus("Your move.")
        XCTAssertEqual(square("e2").label, "e2, white pawn")
    }

    func testPromotion() {
        launch("a2a4 b7b5 a4b5 a7a6 b5a6 c8b7 a6b7 h7h6")
        square("b7").tap()
        square("a8").tap()
        XCTAssertTrue(app.buttons["Knight"].waitForExistence(timeout: 5))
        Thread.sleep(forTimeInterval: 1)
        picture("promotion")
        app.buttons["Knight"].tap()
        XCTAssertEqual(square("a8").label, "a8, white knight")
        waitForStatus("MoruMori played")
    }

    func testEndings() {
        launch("f2f3 e7e5 g2g4 d8h4")
        waitForStatus("Checkmate. Black wins.")
        picture("mate")
        app.buttons["Take back"].tap()
        waitForStatus("Your move.")
        XCTAssertEqual(square("d8").label, "d8, black queen")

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
        print("BACKGROUND back with: \(app.staticTexts["status"].label)")
        waitForStatus("MoruMori played", 60)
    }

    func testLargeText() {
        launch("e2e4 e7e5", white: true, ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXL"])
        square("g1").tap()
        square("f3").tap()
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
