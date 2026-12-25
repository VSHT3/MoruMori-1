//! What the board looks like: a picture in memory that every console copies
//! to its screen, letters of 5 x 7 dots, and the six pieces, described as
//! shapes and drawn once at the size the screen asks for.

use crate::platform::rgb;

pub type Colour = u16;

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<Colour>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas { w, h, px: vec![0; (w * h) as usize] }
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Colour) {
        let (x0, x1) = (x.clamp(0, self.w), (x + w).clamp(0, self.w));
        for row in y.max(0)..(y + h).min(self.h) {
            let at = (row * self.w) as usize;
            self.px[at + x0 as usize..at + x1 as usize].fill(c);
        }
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, thick: i32, c: Colour) {
        self.fill(x, y, w, thick, c);
        self.fill(x, y + h - thick, w, thick, c);
        self.fill(x, y, thick, h, c);
        self.fill(x + w - thick, y, thick, h, c);
    }

    pub fn disc(&mut self, cx: i32, cy: i32, r: i32, c: Colour) {
        for y in -r..=r {
            let half = (0..=r).rev().find(|x| x * x + y * y <= r * r).unwrap_or(0);
            self.fill(cx - half, cy + y, 2 * half + 1, 1, c);
        }
    }

    /// Writes `text` with dots of `size` pixels; returns where it ended.
    pub fn text(&mut self, mut x: i32, y: i32, size: i32, text: &str, c: Colour) -> i32 {
        for ch in text.bytes() {
            for (col, bits) in glyph(ch).into_iter().enumerate() {
                for row in 0..8 {
                    if bits >> row & 1 != 0 {
                        self.fill(x + col as i32 * size, y + row * size, size, size, c);
                    }
                }
            }
            x += 6 * size;
        }
        x
    }
}

/// Five columns, the lowest bit on top; the eighth row is for the tails of
/// g, j, p, q and y.
fn glyph(ch: u8) -> [u8; 5] {
    const DIGITS: [[u8; 5]; 10] = [
        [0x3E, 0x41, 0x41, 0x41, 0x3E],
        [0x00, 0x42, 0x7F, 0x40, 0x00],
        [0x62, 0x51, 0x49, 0x49, 0x46],
        [0x22, 0x41, 0x49, 0x49, 0x36],
        [0x18, 0x14, 0x12, 0x7F, 0x10],
        [0x27, 0x45, 0x45, 0x45, 0x39],
        [0x3E, 0x49, 0x49, 0x49, 0x32],
        [0x01, 0x71, 0x09, 0x05, 0x03],
        [0x36, 0x49, 0x49, 0x49, 0x36],
        [0x26, 0x49, 0x49, 0x49, 0x3E],
    ];
    const UPPER: [[u8; 5]; 26] = [
        [0x7E, 0x09, 0x09, 0x09, 0x7E],
        [0x7F, 0x49, 0x49, 0x49, 0x36],
        [0x3E, 0x41, 0x41, 0x41, 0x22],
        [0x7F, 0x41, 0x41, 0x41, 0x3E],
        [0x7F, 0x49, 0x49, 0x49, 0x41],
        [0x7F, 0x09, 0x09, 0x09, 0x01],
        [0x3E, 0x41, 0x49, 0x49, 0x3A],
        [0x7F, 0x08, 0x08, 0x08, 0x7F],
        [0x00, 0x41, 0x7F, 0x41, 0x00],
        [0x20, 0x40, 0x40, 0x40, 0x3F],
        [0x7F, 0x08, 0x14, 0x22, 0x41],
        [0x7F, 0x40, 0x40, 0x40, 0x40],
        [0x7F, 0x02, 0x0C, 0x02, 0x7F],
        [0x7F, 0x06, 0x08, 0x30, 0x7F],
        [0x3E, 0x41, 0x41, 0x41, 0x3E],
        [0x7F, 0x09, 0x09, 0x09, 0x06],
        [0x3E, 0x41, 0x51, 0x21, 0x5E],
        [0x7F, 0x09, 0x19, 0x29, 0x46],
        [0x26, 0x49, 0x49, 0x49, 0x32],
        [0x01, 0x01, 0x7F, 0x01, 0x01],
        [0x3F, 0x40, 0x40, 0x40, 0x3F],
        [0x0F, 0x30, 0x40, 0x30, 0x0F],
        [0x3F, 0x40, 0x3C, 0x40, 0x3F],
        [0x63, 0x14, 0x08, 0x14, 0x63],
        [0x03, 0x04, 0x78, 0x04, 0x03],
        [0x61, 0x51, 0x49, 0x45, 0x43],
    ];
    const LOWER: [[u8; 5]; 26] = [
        [0x20, 0x54, 0x54, 0x54, 0x78],
        [0x7F, 0x44, 0x44, 0x44, 0x38],
        [0x38, 0x44, 0x44, 0x44, 0x28],
        [0x38, 0x44, 0x44, 0x44, 0x7F],
        [0x38, 0x54, 0x54, 0x54, 0x18],
        [0x00, 0x08, 0x7E, 0x09, 0x02],
        [0x18, 0xA4, 0xA4, 0xA4, 0x7C],
        [0x7F, 0x04, 0x04, 0x04, 0x78],
        [0x00, 0x44, 0x7D, 0x40, 0x00],
        [0x00, 0x80, 0x84, 0x7D, 0x00],
        [0x7F, 0x10, 0x28, 0x44, 0x00],
        [0x00, 0x41, 0x7F, 0x40, 0x00],
        [0x7C, 0x04, 0x78, 0x04, 0x78],
        [0x7C, 0x04, 0x04, 0x04, 0x78],
        [0x38, 0x44, 0x44, 0x44, 0x38],
        [0xFC, 0x24, 0x24, 0x24, 0x18],
        [0x18, 0x24, 0x24, 0x24, 0xFC],
        [0x7C, 0x08, 0x04, 0x04, 0x08],
        [0x48, 0x54, 0x54, 0x54, 0x24],
        [0x04, 0x3E, 0x44, 0x40, 0x20],
        [0x3C, 0x40, 0x40, 0x40, 0x7C],
        [0x1C, 0x20, 0x40, 0x20, 0x1C],
        [0x3C, 0x40, 0x38, 0x40, 0x3C],
        [0x44, 0x28, 0x10, 0x28, 0x44],
        [0x1C, 0xA0, 0xA0, 0xA0, 0x7C],
        [0x44, 0x64, 0x54, 0x4C, 0x44],
    ];
    match ch {
        b'0'..=b'9' => DIGITS[(ch - b'0') as usize],
        b'A'..=b'Z' => UPPER[(ch - b'A') as usize],
        b'a'..=b'z' => LOWER[(ch - b'a') as usize],
        b' ' => [0; 5],
        b'.' => [0x00, 0x60, 0x60, 0x00, 0x00],
        b',' => [0x00, 0x80, 0x60, 0x00, 0x00],
        b':' => [0x00, 0x36, 0x36, 0x00, 0x00],
        b'!' => [0x00, 0x00, 0x5F, 0x00, 0x00],
        b'+' => [0x08, 0x08, 0x3E, 0x08, 0x08],
        b'-' => [0x08, 0x08, 0x08, 0x08, 0x08],
        b'=' => [0x14, 0x14, 0x14, 0x14, 0x14],
        b'#' => [0x14, 0x3E, 0x14, 0x3E, 0x14],
        b'/' => [0x40, 0x30, 0x08, 0x06, 0x01],
        b'(' => [0x00, 0x1C, 0x22, 0x41, 0x00],
        b')' => [0x00, 0x41, 0x22, 0x1C, 0x00],
        b'<' => [0x08, 0x1C, 0x3E, 0x7F, 0x00],
        b'>' => [0x00, 0x7F, 0x3E, 0x1C, 0x08],
        b'\'' => [0x00, 0x00, 0x07, 0x00, 0x00],
        _ => [0x02, 0x01, 0x51, 0x09, 0x06],
    }
}

/// Is the point inside the polygon?
fn within(points: &[(i32, i32)], x: i32, y: i32) -> bool {
    let mut inside = false;
    let mut last = points[points.len() - 1];
    for &p in points {
        // The edge from `last` to `p` crosses the line to the right of (x, y).
        if (p.1 > y) != (last.1 > y) {
            let side = (last.0 - p.0) * (y - p.1) - (x - p.0) * (last.1 - p.1);
            inside ^= (side > 0) == (last.1 > p.1);
        }
        last = p;
    }
    inside
}

fn ball(x: i32, y: i32, cx: i32, cy: i32, rx: i32, ry: i32) -> bool {
    let [dx, dy, r] = [(x - cx) * ry, (y - cy) * rx, rx * ry].map(i64::from);
    dx * dx + dy * dy <= r * r
}

/// The pieces (pawn, knight, bishop, rook, queen, king) on a square of 1000
/// x 1000: whether a point belongs to the piece, and whether it lies on one
/// of the lines inside it.
fn shape(piece: usize, x: i32, y: i32) -> (bool, bool) {
    // Everything but the knight is as wide to the left as to the right.
    let off = (x - 500).abs();
    let slab = |top: i32, bottom: i32, half: i32| (top..bottom).contains(&y) && off <= half;
    // Sides that run straight from `a` wide at the top to `b` at the bottom.
    let skirt = |top: i32, bottom: i32, a: i32, b: i32| {
        (top..bottom).contains(&y) && (off - a) * (bottom - top) <= (b - a) * (y - top)
    };
    let foot = |half: i32| slab(800, 890, half);
    let foot_line = (786..812).contains(&y);
    match piece {
        0 => (
            ball(x, y, 500, 330, 130, 130) || slab(440, 490, 160) || skirt(480, 800, 75, 190) || foot(250),
            foot_line,
        ),
        1 => {
            const HEAD: [(i32, i32); 19] = [
                (330, 800), (345, 690), (430, 600), (480, 520), (400, 520), (320, 570), (265, 630), (205, 600),
                (170, 530), (235, 400), (290, 310), (300, 215), (350, 110), (415, 195), (520, 180), (660, 260),
                (750, 400), (785, 590), (770, 800),
            ];
            let eye = ball(x, y, 375, 325, 28, 28);
            let mane = within(&[(560, 270), (640, 370), (690, 520), (700, 700), (665, 700), (645, 530), (600, 400)], x, y);
            let foot = (800..890).contains(&y) && (260..=830).contains(&x);
            (within(&HEAD, x, y) || foot, eye || mane || (foot_line && x > 330))
        }
        2 => {
            // The cut in the bishop's hat.
            let cut = x > 500 && y < 420 && (x + y - 870).abs() < 26;
            (
                ball(x, y, 500, 125, 55, 55) || ball(x, y, 500, 390, 175, 225) || slab(600, 655, 170)
                    || skirt(650, 800, 105, 200) || foot(300),
                cut || foot_line || ((590..612).contains(&y) && off <= 165),
            )
        }
        3 => (
            (slab(170, 340, 280) && !(y < 245 && (90..160).contains(&off))) || skirt(335, 420, 270, 185)
                || slab(415, 700, 180) || skirt(695, 800, 180, 270) || foot(310),
            foot_line || (330..354).contains(&y) || ((690..712).contains(&y) && off <= 180),
        ),
        4 => {
            const CROWN: [(i32, i32); 11] = [
                (265, 700), (165, 330), (305, 500), (335, 230), (430, 470), (500, 190), (570, 470), (665, 230),
                (695, 500), (835, 330), (735, 700),
            ];
            let pearls = ball(x, y, 500, 165, 50, 50) || (ball(off, y, 170, 205, 50, 50)) || ball(off, y, 340, 305, 50, 50);
            (
                within(&CROWN, x, y) || pearls || skirt(695, 800, 235, 260) || foot(310),
                foot_line || ((688..712).contains(&y) && off <= 235),
            )
        }
        _ => (
            (slab(60, 260, 32)) || slab(115, 175, 95) || ball(off, y, 170, 440, 170, 170) || ball(x, y, 500, 340, 85, 130)
                || (skirt(470, 700, 325, 225)) || skirt(695, 800, 225, 260) || foot(310),
            foot_line || ((688..712).contains(&y) && off <= 225) || (off <= 11 && (420..690).contains(&y)),
        ),
    }
}

/// How much of a pixel is the piece's colour and how much its lines, in
/// 16ths; the rest shows the board.
#[derive(Clone, Copy, Default)]
struct Dot {
    body: u8,
    edge: u8,
    line: u8,
}

/// The six pieces, `size` pixels wide and high.
pub struct Pieces {
    size: i32,
    dots: Vec<Dot>,
}

impl Pieces {
    pub fn new(size: i32) -> Pieces {
        // Four points a pixel each way; whatever is nearer than a pixel and
        // a quarter to the outside is the edge.
        let n = size * 4;
        let mut dots = vec![Dot::default(); (6 * size * size) as usize];
        let mut points = vec![(false, false); (n * n) as usize];
        for piece in 0..6 {
            for y in 0..n {
                for x in 0..n {
                    points[(y * n + x) as usize] = shape(piece, (2 * x + 1) * 500 / n, (2 * y + 1) * 500 / n);
                }
            }
            let inside = |x: i32, y: i32| (0..n).contains(&x) && (0..n).contains(&y) && points[(y * n + x) as usize].0;
            const NEAR: [(i32, i32); 8] = [(5, 0), (-5, 0), (0, 5), (0, -5), (4, 4), (4, -4), (-4, 4), (-4, -4)];
            for y in 0..n {
                for x in 0..n {
                    if !inside(x, y) {
                        continue;
                    }
                    let dot = &mut dots[(piece as i32 * size * size + y / 4 * size + x / 4) as usize];
                    if NEAR.iter().any(|&(dx, dy)| !inside(x + dx, y + dy)) {
                        dot.edge += 1;
                    } else if points[(y * n + x) as usize].1 {
                        dot.line += 1;
                    } else {
                        dot.body += 1;
                    }
                }
            }
        }
        Pieces { size, dots }
    }

    /// Draws a piece (code as on the engine's board) on ground of one colour.
    pub fn draw(&self, to: &mut Canvas, code: usize, x: i32, y: i32, ground: (i32, i32, i32)) {
        let (body, edge, line) = if code < 6 {
            ((252, 250, 244), (38, 32, 30), (38, 32, 30))
        } else {
            ((66, 60, 62), (18, 15, 16), (205, 198, 190))
        };
        let kind = (code % 6) as i32 * self.size * self.size;
        for row in 0..self.size {
            for col in 0..self.size {
                let d = self.dots[(kind + row * self.size + col) as usize];
                let (b, e, l) = (d.body as i32, d.edge as i32, d.line as i32);
                if b + e + l == 0 {
                    continue;
                }
                let mix = |g: i32, cb: i32, ce: i32, cl: i32| (g * (16 - b - e - l) + cb * b + ce * e + cl * l) / 16;
                let c = rgb(mix(ground.0, body.0, edge.0, line.0), mix(ground.1, body.1, edge.1, line.1), mix(ground.2, body.2, edge.2, line.2));
                let (px, py) = (x + col, y + row);
                if (0..to.w).contains(&px) && (0..to.h).contains(&py) {
                    to.px[(py * to.w + px) as usize] = c;
                }
            }
        }
    }
}
