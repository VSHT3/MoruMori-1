import SwiftUI

struct ContentView: View {
    let game: Game
    @State private var choosing = false

    var body: some View {
        screen
            .sheet(isPresented: $choosing) { NewGame(game: game) }
            .confirmationDialog("Your pawn becomes a", isPresented: promoting, titleVisibility: .visible) {
                ForEach(game.promotions, id: \.self) { move in
                    Button(pieceName(move.promotion ?? "q").capitalized) { game.play(move) }
                }
                Button("Cancel", role: .cancel) {}
            }
    }

    private var promoting: Binding<Bool> {
        Binding { !game.promotions.isEmpty } set: { if !$0 { game.promotions = [] } }
    }

    #if os(watchOS)
    private var screen: some View {
        NavigationStack {
            VStack(spacing: 2) {
                BoardView(game: game)
                Text(game.status).font(.caption2).lineLimit(1).minimumScaleFactor(0.6)
            }
            .ignoresSafeArea(edges: .bottom)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) { newGame.labelStyle(.iconOnly) }
                ToolbarItem(placement: .topBarTrailing) { takeBack.labelStyle(.iconOnly) }
            }
        }
    }
    #else
    private var screen: some View {
        GeometryReader { place in
            if place.size.width > place.size.height {
                HStack(spacing: 32) {
                    BoardView(game: game).layoutPriority(1)
                    VStack(alignment: .leading, spacing: 20) {
                        status
                        thought
                        Spacer()
                        buttons
                    }
                    .frame(minWidth: 200, maxWidth: 420, alignment: .leading)
                }
                .padding(24)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                VStack(spacing: 16) {
                    Spacer(minLength: 0)
                    status.padding(.horizontal)
                    BoardView(game: game).frame(maxWidth: 760)
                    thought.padding(.horizontal)
                    Spacer(minLength: 0)
                    buttons.padding()
                }
                .frame(maxWidth: .infinity)
            }
        }
    }

    private var status: some View {
        Text(game.status)
            .font(.title2.weight(.medium))
            .fixedSize(horizontal: false, vertical: true)
            .dynamicTypeSize(...DynamicTypeSize.accessibility3)
            .accessibilityIdentifier("status")
    }

    /// Always one line high, so that the board does not jump.
    private var thought: some View {
        Text(game.thought.isEmpty ? " " : game.thought)
            .font(.footnote)
            .foregroundStyle(.secondary)
            .lineLimit(2)
            .dynamicTypeSize(...DynamicTypeSize.accessibility1)
            .accessibilityHidden(game.thought.isEmpty)
            .accessibilityLabel("MoruMori thinks: \(game.thought)")
            .accessibilityIdentifier("thought")
    }

    private var buttons: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 16) { takeBack; newGame }
            VStack(spacing: 12) { takeBack; newGame }
        }
        // The board needs the room more than the largest letters do.
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .buttonStyle(.bordered)
        #if !os(visionOS)
        // On glass this would be white words on white.
        .tint(.primary)
        #endif
        #if !os(tvOS)
        .controlSize(.large)
        #endif
    }
    #endif

    private var takeBack: some View {
        Button("Take back", systemImage: "arrow.uturn.backward") { game.takeBack() }
            .disabled(!game.canTakeBack)
    }

    private var newGame: some View {
        Button("New game", systemImage: "plus") { choosing = true }
    }
}

/// Which side, how strong, go.
private struct NewGame: View {
    let game: Game
    @State private var white: Bool
    @State private var level: Level
    @Environment(\.dismiss) private var dismiss

    init(game: Game) {
        self.game = game
        _white = State(initialValue: game.isWhite)
        _level = State(initialValue: game.level)
    }

    var body: some View {
        NavigationStack {
            Form {
                Picker("You play", selection: $white) {
                    Text("White").tag(true)
                    Text("Black").tag(false)
                }
                Section {
                    Picker("MoruMori takes", selection: $level) {
                        ForEach(Level.allCases) { level in
                            VStack(alignment: .leading) {
                                Text(level.name)
                                Text(level.detail).font(.footnote).foregroundStyle(.secondary)
                            }
                            .tag(level)
                        }
                    }
                    .pickerStyle(.inline)
                } footer: {
                    Text("The less it looks at, the easier it is to beat.")
                }
            }
            .navigationTitle("New game")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Start") {
                        game.start(white: white, level: level)
                        dismiss()
                    }
                }
            }
        }
    }
}
