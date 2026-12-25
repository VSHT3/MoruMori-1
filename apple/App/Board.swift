import Foundation

/// Squares are numbered from a1 = 0, b1 = 1 to h8 = 63.
func squareName(_ square: Int) -> String {
    "\("abcdefgh".map(String.init)[square % 8])\(square / 8 + 1)"
}

/// The number of the square with this name.
private func squareNumber(_ name: Substring) -> Int? {
    let bytes = Array(name.utf8)
    guard bytes.count == 2, (97...104).contains(bytes[0]), (49...56).contains(bytes[1]) else { return nil }
    return Int(bytes[1] - 49) * 8 + Int(bytes[0] - 97)
}

/// "knight" for "N" and "n".
func pieceName(_ piece: Character) -> String {
    switch piece.lowercased() {
    case "p": "pawn"
    case "n": "knight"
    case "b": "bishop"
    case "r": "rook"
    case "q": "queen"
    default: "king"
    }
}

struct Move: Hashable {
    /// As the engine writes it ("g1f3", "e7e8q").
    let uci: String
    /// As people write it ("Nf3", "e8=Q+").
    let san: String
    let from: Int
    let to: Int

    init?(_ uci: Substring, san: Substring) {
        guard let from = squareNumber(uci.prefix(2)), let to = squareNumber(uci.dropFirst(2).prefix(2)) else { return nil }
        (self.uci, self.san, self.from, self.to) = (String(uci), String(san), from, to)
    }

    /// The piece a pawn becomes.
    var promotion: Character? { uci.count == 5 ? uci.last : nil }
}

/// What the engine says about a position (`board` in src/library.rs). The
/// rules of chess are all on its side.
struct Board {
    /// A letter for each piece, as in a FEN: capitals are White.
    private(set) var pieces: [Int: Character] = [:]
    let whiteToMove: Bool
    let check: Bool
    /// The legal moves; none when the game is over.
    private(set) var moves: [Move] = []
    /// The moves so far, as people write them.
    private(set) var played: [String] = []
    /// Why the game is over, in words.
    let end: String?

    init?(_ line: String) {
        let words = line.split(separator: " ")
        guard words.count >= 6, words[1] != "error" else { return nil }
        var square = 56
        for letter in words[1] {
            if letter == "/" {
                square -= 16
            } else if let empty = letter.wholeNumberValue {
                square += empty
            } else {
                pieces[square] = letter
                square += 1
            }
        }
        whiteToMove = words[2] == "w"
        check = words[3] == "check"
        var rest = words[5...]
        while let word = rest.popFirst(), word != "played" {
            let parts = word.split(separator: "=", maxSplits: 1)
            if parts.count == 2, let move = Move(parts[0], san: parts[1]) { moves.append(move) }
        }
        while let word = rest.popFirst(), word != "end" { played.append(String(word)) }
        end = rest.isEmpty ? nil : rest.joined(separator: " ")
    }

    /// The square of the king that stands in check.
    var checkedKing: Int? {
        check ? pieces.first { $0.value == (whiteToMove ? "K" : "k") }?.key : nil
    }

    /// A move from this position to be read aloud.
    func spoken(_ move: Move) -> String {
        let piece = pieces[move.from] ?? "p"
        let files = move.to % 8 - move.from % 8
        var text: String
        if piece.lowercased() == "k", abs(files) == 2 {
            text = files > 0 ? "castles short" : "castles long"
        } else {
            text = "\(pieceName(piece)) from \(squareName(move.from)) to \(squareName(move.to))"
            if let taken = pieces[move.to] {
                text += ", takes \(pieceName(taken))"
            } else if piece.lowercased() == "p", files != 0 {
                text += ", takes pawn in passing"
            }
            if let promotion = move.promotion { text += ", becomes a \(pieceName(promotion))" }
        }
        if move.san.hasSuffix("+") { text += ", check" }
        return text
    }
}
