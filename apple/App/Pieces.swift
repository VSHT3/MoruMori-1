import SwiftUI

/// Our own pieces, drawn on a field of 45 by 45 with y down. The parts of a
/// piece may overlap, all drawn clockwise: only its outer edge gets a line.
struct PieceShape: Shape {
    let kind: Character

    func path(in rect: CGRect) -> Path {
        var p = Path()
        func at(_ x: Double, _ y: Double) -> CGPoint { CGPoint(x: x, y: y) }
        func ball(_ x: Double, _ y: Double, _ r: Double) {
            p.addEllipse(in: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r))
        }
        func bar(_ x: Double, _ y: Double, _ width: Double, _ height: Double, round: Double = 1.2) {
            p.addRoundedRect(in: CGRect(x: x - width / 2, y: y, width: width, height: height), cornerSize: CGSize(width: round, height: round))
        }
        func lines(_ points: [(Double, Double)]) {
            p.addLines(points.map { at($0.0, $0.1) })
            p.closeSubpath()
        }
        /// A body that narrows from the foot at y = 36 to a neck.
        func body(foot: Double, neck: Double, top: Double) {
            p.move(to: at(22.5 + neck, top))
            p.addQuadCurve(to: at(22.5 + foot, 36), control: at(22.5 + neck, 30))
            p.addLine(to: at(22.5 - foot, 36))
            p.addQuadCurve(to: at(22.5 - neck, top), control: at(22.5 - neck, 30))
            p.closeSubpath()
        }
        switch kind.lowercased() {
        case "p":
            ball(22.5, 14.5, 5.5)
            bar(22.5, 19, 13, 3)
            body(foot: 9.5, neck: 3.5, top: 20)
            bar(22.5, 35, 22, 4.5)
        case "r":
            lines([(12, 8), (16.5, 8), (16.5, 11), (20.2, 11), (20.2, 8), (24.8, 8), (24.8, 11), (28.5, 11), (28.5, 8), (33, 8), (33, 15.5), (30, 18), (15, 18), (12, 15.5)])
            lines([(15.5, 17), (29.5, 17), (31, 36), (14, 36)])
            bar(22.5, 35, 25, 4.5)
        case "b":
            ball(22.5, 7.5, 2.4)
            p.move(to: at(22.5, 8.5))
            p.addCurve(to: at(27, 26), control1: at(32, 15), control2: at(32, 22))
            p.addLine(to: at(18, 26))
            p.addCurve(to: at(22.5, 8.5), control1: at(13, 22), control2: at(13, 15))
            p.closeSubpath()
            bar(22.5, 25, 14, 3)
            body(foot: 10, neck: 4, top: 27)
            bar(22.5, 35, 24, 4.5)
        case "n":
            p.move(to: at(13.5, 36))
            // Up the chest to the jaw, round the mouth and the nose.
            p.addCurve(to: at(22, 21.5), control1: at(13.5, 29), control2: at(20.5, 27))
            p.addCurve(to: at(14.5, 24.5), control1: at(19, 22.5), control2: at(17, 23))
            p.addCurve(to: at(9.5, 22), control1: at(12.5, 26), control2: at(9.5, 24.5))
            p.addCurve(to: at(15, 13), control1: at(9.5, 19.5), control2: at(13, 16.5))
            // Forehead, ear, mane and back.
            p.addLine(to: at(16, 6.5))
            p.addLine(to: at(20.5, 9.5))
            p.addCurve(to: at(32.5, 36), control1: at(31, 11), control2: at(34, 22))
            p.closeSubpath()
            bar(22.5, 35, 25, 4.5)
        case "q":
            lines([(8, 13), (15, 22), (15.5, 10), (20, 20.5), (22.5, 8.5), (25, 20.5), (29.5, 10), (30, 22), (37, 13), (32.5, 30), (12.5, 30)])
            for (x, y) in [(8.0, 12.5), (15.3, 9.5), (22.5, 7.8), (29.7, 9.5), (37, 12.5)] { ball(x, y, 2.1) }
            lines([(12.5, 29), (32.5, 29), (31, 36), (14, 36)])
            bar(22.5, 35, 25, 4.5)
        default:
            bar(22.5, 4.5, 3, 11, round: 0.8)
            bar(22.5, 7, 9, 3, round: 0.8)
            p.move(to: at(22.5, 15))
            p.addCurve(to: at(31, 31), control1: at(29, 9), control2: at(44, 17))
            p.addLine(to: at(14, 31))
            p.addCurve(to: at(22.5, 15), control1: at(1, 17), control2: at(16, 9))
            p.closeSubpath()
            lines([(13, 29.5), (32, 29.5), (31, 36), (14, 36)])
            bar(22.5, 35, 25, 4.5)
        }
        return p.applying(CGAffineTransform(translationX: rect.minX, y: rect.minY).scaledBy(x: rect.width / 45, y: rect.height / 45))
    }

    /// Lines inside the piece.
    func marks(in rect: CGRect) -> Path {
        var p = Path()
        switch kind.lowercased() {
        case "b":
            p.move(to: CGPoint(x: 22.5, y: 14))
            p.addLine(to: CGPoint(x: 22.5, y: 21))
            p.move(to: CGPoint(x: 19.5, y: 17.5))
            p.addLine(to: CGPoint(x: 25.5, y: 17.5))
        case "n":
            p.addEllipse(in: CGRect(x: 17.3, y: 14.3, width: 1.4, height: 1.4))
        case "r":
            p.move(to: CGPoint(x: 16.5, y: 18))
            p.addLine(to: CGPoint(x: 28.5, y: 18))
        case "q", "k":
            p.move(to: CGPoint(x: 14.5, y: 30.5))
            p.addLine(to: CGPoint(x: 30.5, y: 30.5))
        default: break
        }
        return p.applying(CGAffineTransform(scaleX: rect.width / 45, y: rect.height / 45))
    }
}

struct PieceView: View {
    let kind: Character

    var body: some View {
        Canvas { context, size in
            let rect = CGRect(origin: .zero, size: size)
            let shape = PieceShape(kind: kind)
            let white = kind.isUppercase
            let fill = white ? Color(red: 0.98, green: 0.97, blue: 0.94) : Color(red: 0.16, green: 0.17, blue: 0.18)
            let line = white ? Color(red: 0.16, green: 0.17, blue: 0.18) : Color(red: 0.86, green: 0.87, blue: 0.84)
            let outline = shape.path(in: rect), unit = size.width / 45
            context.stroke(outline, with: .color(line), style: StrokeStyle(lineWidth: (white ? 2.6 : 1.8) * unit, lineJoin: .round))
            context.fill(outline, with: .color(fill))
            context.stroke(shape.marks(in: rect), with: .color(line), style: StrokeStyle(lineWidth: 1.4 * unit, lineCap: .round))
        }
    }
}
