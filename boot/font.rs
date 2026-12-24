//! The program's own letters, drawn by hand in font.txt: a line that names
//! eight characters, then nine rows of dots for them, five to a letter. The
//! last two rows hang below the line.

const DRAWN: &str = include_str!("font.txt");
/// Dots of a letter with the gap to the next one, and of a line.
pub const WIDE: usize = 6;
pub const HIGH: usize = 11;

/// The rows of a letter; bit 4 is the dot on the left. Unknown ones are empty.
pub type Letter = [u8; 9];

pub struct Font(Vec<(char, Letter)>);

impl Font {
    pub fn new() -> Font {
        let lines: Vec<&str> = DRAWN.lines().collect();
        let mut letters = Vec::new();
        for band in lines.chunks(10) {
            for (i, c) in band[0].chars().step_by(2).enumerate() {
                let row = |line: &&str| line.bytes().skip(i * 6).take(5).fold(0, |row, dot| row << 1 | (dot == b'#') as u8);
                let mut letter = [0; 9];
                for (to, line) in letter.iter_mut().zip(&band[1..]) {
                    *to = row(line);
                }
                letters.push((c, letter));
            }
        }
        letters.sort_unstable();
        Font(letters)
    }

    pub fn letter(&self, c: char) -> Letter {
        self.0.binary_search_by_key(&c, |l| l.0).map_or([0; 9], |i| self.0[i].1)
    }
}
