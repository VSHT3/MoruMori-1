import SwiftUI

@main struct MoruMoriApp: App {
    /// Here and not in a view, because views are made again and again.
    private let game = Game()

    var body: some Scene {
        WindowGroup { ContentView(game: game) }
    }
}
