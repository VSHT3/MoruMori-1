import Observation
import SwiftUI

/// How long the engine looks before it moves.
enum Level: Int, CaseIterable, Identifiable {
    case glance, quick, some, careful, full

    var id: Int { rawValue }
    var positions: Int { [20, 200, 2_000, 50_000, 2_000_000][rawValue] }
    var name: String {
        ["A glance", "A quick look", "Some thought", "Careful thought", "Full concentration"][rawValue]
    }
    var detail: String { "\(positions.formatted()) positions a move" }
}

/// A piece that keeps its identity while it moves, so that it can slide.
struct Piece: Identifiable, Equatable {
    let id: Int
    let kind: Character
    var square: Int
}

/// One game against the engine. Kept after every move, so that it is still
/// there when the system has ended the app.
@MainActor @Observable final class Game {
    private(set) var board: Board
    private(set) var pieces: [Piece] = []
    private(set) var isWhite: Bool
    private(set) var level: Level
    private(set) var thinking = false
    /// What the engine thinks, in one line.
    private(set) var thought = ""
    private(set) var lastMove: Move?
    private(set) var selected: Int?
    /// The ways to promote, while the player has to choose.
    var promotions: [Move] = []

    private let engine = Engine.shared
    private var played: [String]
    private var nextPiece = 0
    /// Every `go` gets one `bestmove`, also one that was stopped: only the
    /// answer to the last question counts.
    private var asked = 0
    private var answered = 0
    private var askedAt = ContinuousClock.now

    private enum Key {
        static let moves = "moves", white = "white", level = "level"
    }

    init() {
        let kept = UserDefaults.standard
        kept.register(defaults: [Key.white: true, Key.level: Level.quick.rawValue])
        isWhite = kept.bool(forKey: Key.white)
        level = Level(rawValue: kept.integer(forKey: Key.level)) ?? .quick
        let moves = (kept.string(forKey: Key.moves) ?? "").split(separator: " ").map(String.init)
        if let board = engine.board(after: moves) {
            (self.board, played) = (board, moves)
        } else {
            (board, played) = (engine.board(after: [])!, [])
        }
        engine.heard = { [weak self] in self?.heard($0) }
        update()
        if !over, !myTurn { think() }
    }

    var over: Bool { board.end != nil }
    var myTurn: Bool { board.whiteToMove == isWhite }

    var status: String {
        if let end = board.end { return end }
        if thinking { return "MoruMori is thinking…" }
        let reply = board.played.last.map { "MoruMori played \($0). " } ?? ""
        return reply + (board.check ? "You are in check." : "Your move.")
    }

    // MARK: The player

    func canMove(from square: Int) -> Bool {
        myTurn && !thinking && board.moves.contains { $0.from == square }
    }

    func isTarget(_ square: Int) -> Bool {
        board.moves.contains { $0.from == selected && $0.to == square }
    }

    func select(_ square: Int?) {
        selected = square.flatMap { canMove(from: $0) ? $0 : nil }
    }

    /// First the piece, then where it goes.
    func tap(_ square: Int) {
        if let from = selected, isTarget(square) {
            move(from: from, to: square)
        } else {
            select(square == selected ? nil : square)
        }
    }

    func move(from: Int, to: Int) {
        guard canMove(from: from) else { return }
        let moves = board.moves.filter { $0.from == from && $0.to == to }
        guard !moves.isEmpty else { return }
        selected = nil
        if moves.count > 1 {
            promotions = moves
        } else if let move = moves.first {
            play(move)
        }
    }

    func play(_ move: Move) {
        make(move)
        if !over { think() }
    }

    /// The first of the moves that "Take back" removes: the player's last.
    private var lastOwnMove: Int? {
        played.indices.last { $0.isMultiple(of: 2) == isWhite }
    }
    var canTakeBack: Bool { lastOwnMove != nil }

    func takeBack() {
        guard let first = lastOwnMove else { return }
        stopThinking()
        played.removeSubrange(first...)
        update()
    }

    func start(white: Bool, level: Level) {
        stopThinking()
        engine.send("ucinewgame")
        (isWhite, self.level, played) = (white, level, [])
        update()
        if !myTurn { think() }
    }

    // MARK: The engine

    private func think() {
        thinking = true
        thought = ""
        asked += 1
        askedAt = .now
        // The same position does not always get the same move: up to a tenth
        // more or less to look at.
        let nodes = level.positions * Int.random(in: 90...110) / 100
        engine.send("position startpos moves " + played.joined(separator: " "))
        engine.send("go nodes \(nodes)")
    }

    private func stopThinking() {
        if thinking { engine.send("stop") }
        thinking = false
        thought = ""
        selected = nil
        promotions = []
    }

    private func heard(_ line: String) {
        let words = line.split(separator: " ")
        if words.first == "bestmove" {
            answered += 1
            guard thinking, answered == asked, words.count > 1 else { return }
            let (question, answer) = (asked, words[1])
            Task {
                // Quick answers wait until the player's own move has been seen.
                try? await Task.sleep(until: askedAt + .milliseconds(500))
                guard thinking, question == asked, let move = board.moves.first(where: { $0.uci == answer }) else { return }
                thinking = false
                let spoken = board.spoken(move)
                make(move)
                AccessibilityNotification.Announcement("MoruMori: \(spoken). \(board.end ?? "")").post()
            }
        } else if thinking, answered == asked - 1, line.hasPrefix("info depth ") {
            thought = opinion(words) ?? thought
        }
    }

    /// The score and the expected moves of an `info` line in plain words.
    private func opinion(_ words: [Substring]) -> String? {
        guard let at = words.firstIndex(of: "score"), at + 2 < words.count, let score = Int(words[at + 2]),
              let line = words.firstIndex(of: "pv") else { return nil }
        // The engine's score is from its own side.
        let better = (score > 0) != isWhite ? "White" : "Black"
        let judgement = switch (words[at + 1], abs(score)) {
        case ("mate", let moves): "\(better) mates in \(moves)"
        case (_, ..<30): "About even"
        case (_, ..<100): "\(better) is a little better"
        case (_, ..<300): "\(better) is better"
        default: "\(better) is winning"
        }
        let expected = words[(line + 1)...].prefix(3).map(String.init)
        guard let after = engine.board(after: played + expected) else { return nil }
        return judgement + " · " + after.played.dropFirst(played.count).joined(separator: " ")
    }

    // MARK: The board

    private func make(_ move: Move) {
        played.append(move.uci)
        update()
    }

    /// Shows and keeps the game as it is in `played`.
    private func update() {
        let before = engine.board(after: played.dropLast())
        lastMove = before?.moves.first { $0.uci == played.last }
        board = engine.board(after: played) ?? board
        selected = nil
        followPieces()
        let kept = UserDefaults.standard
        kept.set(played.joined(separator: " "), forKey: Key.moves)
        kept.set(isWhite, forKey: Key.white)
        kept.set(level.rawValue, forKey: Key.level)
    }

    /// Gives each piece of the new board the identity it had on the old one:
    /// first those that stayed, then for each new square one of the same kind
    /// that has left its own.
    private func followPieces() {
        var missing = board.pieces
        var stayed: [Piece] = [], left: [Piece] = []
        for piece in pieces {
            if missing[piece.square] == piece.kind {
                missing[piece.square] = nil
                stayed.append(piece)
            } else {
                left.append(piece)
            }
        }
        for (square, kind) in missing.sorted(by: { $0.key < $1.key }) {
            if let i = left.firstIndex(where: { $0.kind == kind }) {
                left[i].square = square
                stayed.append(left.remove(at: i))
            } else {
                stayed.append(Piece(id: nextPiece, kind: kind, square: square))
                nextPiece += 1
            }
        }
        pieces = stayed.sorted { $0.id < $1.id }
    }
}
