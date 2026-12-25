import SwiftUI

/// The board, played on by tap or drag, or with the remote of a television.
struct BoardView: View {
    let game: Game
    @Environment(\.accessibilityReduceMotion) private var still
    /// The piece under the finger.
    @GestureState private var held: (from: Int, at: CGPoint)?

    var body: some View {
        GeometryReader { place in
            let size = min(place.size.width, place.size.height) / 8
            ZStack(alignment: .topLeading) {
                squares(size)
                pieces(size)
            }
            .frame(width: 8 * size, height: 8 * size)
            #if !os(tvOS)
            .gesture(touch(size))
            #endif
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .aspectRatio(1, contentMode: .fit)
        // A board is not mirrored where people read from right to left.
        .environment(\.layoutDirection, .leftToRight)
    }

    private func squares(_ size: CGFloat) -> some View {
        VStack(spacing: 0) {
            ForEach(0..<8) { row in
                HStack(spacing: 0) {
                    ForEach(0..<8) { column in
                        button(square(row: row, column: column), size, corner: (row == 7, column == 0))
                    }
                }
            }
        }
    }

    @ViewBuilder private func button(_ square: Int, _ size: CGFloat, corner: (bottom: Bool, left: Bool)) -> some View {
        let picture = SquareView(game: game, square: square, size: size, corner: corner)
        #if os(tvOS)
        Button { game.tap(square) } label: { picture }
            .buttonStyle(SquareStyle())
            .accessibilityLabel(label(square))
            .accessibilityValue(value(square))
            .accessibilityIdentifier(squareName(square))
        #else
        // A button only for VoiceOver: fingers are the board's (`touch`).
        picture
            .accessibilityElement(children: .ignore)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { game.tap(square) }
            .accessibilityLabel(label(square))
            .accessibilityValue(value(square))
            .accessibilityIdentifier(squareName(square))
        #endif
    }

    private func pieces(_ size: CGFloat) -> some View {
        ZStack(alignment: .topLeading) {
            ForEach(game.pieces) { piece in
                let lifted = held?.from == piece.square
                PieceView(kind: piece.kind)
                    .frame(width: size, height: size)
                    .scaleEffect(lifted ? 1.6 : 1)
                    .position(lifted ? raised(held!.at, size) : middle(piece.square, size))
                    .zIndex(lifted ? 1 : 0)
                    .transition(.opacity)
            }
        }
        .animation(still ? nil : .easeInOut(duration: 0.22), value: game.pieces)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    #if !os(tvOS)
    /// One gesture for tap and drag. A finger that hardly moves is a tap.
    private func touch(_ size: CGFloat) -> some Gesture {
        func isDrag(_ touch: DragGesture.Value) -> Bool {
            hypot(touch.translation.width, touch.translation.height) > 0.3 * size
        }
        return DragGesture(minimumDistance: 0)
            .updating($held) { touch, held, _ in
                guard held != nil || isDrag(touch), let from = square(at: touch.startLocation, size), game.canMove(from: from) else { return }
                held = (from, touch.location)
            }
            .onChanged { touch in
                if isDrag(touch), let from = square(at: touch.startLocation, size), game.selected != from { game.select(from) }
            }
            .onEnded { touch in
                guard let from = square(at: touch.startLocation, size) else { return }
                if !isDrag(touch) {
                    game.tap(from)
                } else if let to = square(at: touch.location, size) {
                    game.move(from: from, to: to)
                }
            }
    }
    #endif

    // MARK: Where the squares are; the player's side is below

    private func square(row: Int, column: Int) -> Int {
        game.isWhite ? (7 - row) * 8 + column : row * 8 + 7 - column
    }

    private func square(at point: CGPoint, _ size: CGFloat) -> Int? {
        let (row, column) = (Int((point.y / size).rounded(.down)), Int((point.x / size).rounded(.down)))
        return (0..<8).contains(row) && (0..<8).contains(column) ? square(row: row, column: column) : nil
    }

    private func middle(_ square: Int, _ size: CGFloat) -> CGPoint {
        let (file, rank) = (square % 8, square / 8)
        let (row, column) = game.isWhite ? (7 - rank, file) : (rank, 7 - file)
        return CGPoint(x: (CGFloat(column) + 0.5) * size, y: (CGFloat(row) + 0.5) * size)
    }

    /// Above the finger, which would hide it.
    private func raised(_ point: CGPoint, _ size: CGFloat) -> CGPoint {
        CGPoint(x: point.x, y: point.y - 0.7 * size)
    }

    // MARK: For VoiceOver

    private func label(_ square: Int) -> String {
        guard let piece = game.board.pieces[square] else { return squareName(square) }
        return "\(squareName(square)), \(piece.isUppercase ? "white" : "black") \(pieceName(piece))"
    }

    private func value(_ square: Int) -> String {
        if game.selected == square { return "selected" }
        if game.isTarget(square) { return "can move here" }
        if game.board.checkedKing == square { return "in check" }
        return game.lastMove?.to == square ? "last move" : ""
    }
}

private struct SquareView: View {
    let game: Game
    let square: Int
    let size: CGFloat
    /// Whether the square is in the lowest row and in the leftmost column,
    /// which carry the names of the files and ranks.
    let corner: (bottom: Bool, left: Bool)
    @Environment(\.colorScheme) private var scheme

    private var isLight: Bool { (square / 8 + square % 8) % 2 == 1 }
    private var light: Color { scheme == .dark ? Color(red: 0.62, green: 0.67, blue: 0.65) : Color(red: 0.91, green: 0.92, blue: 0.88) }
    private var dark: Color { scheme == .dark ? Color(red: 0.32, green: 0.41, blue: 0.40) : Color(red: 0.53, green: 0.64, blue: 0.60) }

    var body: some View {
        let isLast = game.lastMove.map { $0.from == square || $0.to == square } ?? false
        ZStack {
            isLight ? light : dark
            if isLast { Color.yellow.opacity(0.32) }
            if game.selected == square { Color.yellow.opacity(0.6) }
            if game.board.checkedKing == square {
                Circle().fill(Color.red.opacity(0.65)).padding(0.03 * size)
            }
            if game.isTarget(square) {
                if game.board.pieces[square] == nil {
                    Circle().fill(.black.opacity(0.35)).frame(width: 0.3 * size)
                } else {
                    Circle().strokeBorder(.black.opacity(0.4), lineWidth: 0.09 * size)
                }
            }
            names
        }
        .frame(width: size, height: size)
        .contentShape(Rectangle())
    }

    @ViewBuilder private var names: some View {
        #if !os(watchOS)
        let name = Array(squareName(square))
        ZStack {
            if corner.left {
                Text(String(name[1])).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
            if corner.bottom {
                Text(String(name[0])).frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
            }
        }
        .font(.system(size: 0.2 * size, weight: .semibold))
        .foregroundStyle(isLight || scheme == .light ? Color.black.opacity(0.55) : Color.white.opacity(0.7))
        .padding(0.04 * size)
        #endif
    }
}

#if os(tvOS)
/// Nothing of a button but the picture, and a frame where the remote is.
private struct SquareStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Focused { configuration.label }
    }

    private struct Focused<Label: View>: View {
        @Environment(\.isFocused) private var focused
        @ViewBuilder let label: Label

        var body: some View {
            label.overlay {
                if focused { Rectangle().strokeBorder(Color.accentColor, lineWidth: 6) }
            }
        }
    }
}
#endif
