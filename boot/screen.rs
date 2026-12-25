//! A picture in memory and its way to the screen, in one of the modes the
//! firmware offers.

use super::efi;
use super::font::{self, Font};

pub type Colour = u32;

pub struct Screen {
    card: *mut efi::Graphics,
    pub width: usize,
    pub height: usize,
    picture: Vec<Colour>,
    /// What the screen shows, so that only what is new has to go there.
    shown: Vec<Colour>,
    font: Font,
}

fn mix(under: Colour, over: Colour, part: u32) -> Colour {
    let channel = |shift: u32| {
        let (a, b) = (under >> shift & 255, over >> shift & 255);
        ((a * (16 - part) + b * part) / 16) << shift
    };
    channel(0) | channel(8) | channel(16)
}

impl Screen {
    /// None on a computer without a picture (a serial line only).
    pub fn new() -> Option<Screen> {
        let card = efi::find::<efi::Graphics>(efi::table().out_handle, &efi::GRAPHICS)?;
        // SAFETY: the firmware's object and what it points to, read at once.
        let (width, height) = unsafe {
            let size = || ((*(*(*card).mode).info).width as usize, (*(*(*card).mode).info).height as usize);
            let fits = |(w, h): (usize, usize)| w >= 1280 && h >= 720;
            if !fits(size()) {
                let mut best = None;
                for mode in 0..(*(*card).mode).count {
                    let (mut bytes, mut info) = (0, std::ptr::null());
                    if ((*card).query)(card, mode, &mut bytes, &mut info) != 0 {
                        continue;
                    }
                    let (w, h) = ((*info).width as usize, (*info).height as usize);
                    if fits((w, h)) && best.is_none_or(|(area, _)| w * h < area) {
                        best = Some((w * h, mode));
                    }
                }
                if let Some((_, mode)) = best {
                    ((*card).set)(card, mode);
                }
            }
            size()
        };
        if width < 640 || height < 400 {
            return None;
        }
        // A shown picture of no colour: the first one goes out whole.
        Some(Screen {
            card,
            width,
            height,
            picture: vec![0; width * height],
            shown: vec![!0; width * height],
            font: Font::new(),
        })
    }

    pub fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, colour: Colour) {
        let (right, bottom) = ((x + w).min(self.width), (y + h).min(self.height));
        for row in y..bottom {
            self.picture[row * self.width + x.min(right)..row * self.width + right].fill(colour);
        }
    }

    pub fn disc(&mut self, x: usize, y: usize, r: usize, colour: Colour, part: u32) {
        for dy in 0..2 * r {
            for dx in 0..2 * r {
                let (a, b) = (2 * dx as i32 + 1 - 2 * r as i32, 2 * dy as i32 + 1 - 2 * r as i32);
                if a * a + b * b < 4 * (r * r) as i32 {
                    let at = &mut self.picture[(y + dy - r) * self.width + x + dx - r];
                    *at = mix(*at, colour, part);
                }
            }
        }
    }

    pub fn sprite(&mut self, x: usize, y: usize, size: usize, dots: &[(u8, u8)], fill: Colour, edge: Colour) {
        for (i, &(inside, line)) in dots.iter().enumerate() {
            if inside + line > 0 {
                let at = &mut self.picture[(y + i / size) * self.width + x + i % size];
                let both = mix(edge, fill, inside as u32 * 16 / (inside + line) as u32);
                *at = mix(*at, both, (inside + line) as u32);
            }
        }
    }

    /// Writes one line; every dot of a letter is `scale` pixels wide.
    /// Returns where the next letter would go.
    pub fn text(&mut self, mut x: usize, y: usize, scale: usize, colour: Colour, text: &str) -> usize {
        for c in text.chars() {
            let rows = self.font.letter(c);
            let dot = |r: i32, d: i32| (0..9).contains(&r) && (0..5).contains(&d) && rows[r as usize] >> (4 - d) & 1 == 1;
            for (r, d) in (0..9).flat_map(|r| (0..5).map(move |d| (r, d))) {
                let (at_x, at_y) = (x + d as usize * scale, y + r as usize * scale);
                if dot(r, d) {
                    self.fill(at_x, at_y, scale, scale, colour);
                    continue;
                }
                // Dots that touch at a corner only are joined by a slope.
                for (up, left) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                    if !(dot(r + up, d) && dot(r, d + left)) || dot(r + up, d + left) {
                        continue;
                    }
                    for row in 0..scale / 2 {
                        let long = scale / 2 - row;
                        let from_x = if left < 0 { at_x } else { at_x + scale - long };
                        let from_y = if up < 0 { at_y + row } else { at_y + scale - 1 - row };
                        self.fill(from_x, from_y, long, 1, colour);
                    }
                }
            }
            x += font::WIDE * scale;
        }
        x
    }

    /// Brings what has changed to the screen.
    pub fn show(&mut self) {
        const BAND: usize = 8;
        let width = self.width;
        for top in (0..self.height).step_by(BAND) {
            let high = BAND.min(self.height - top);
            let (mut from, mut to) = (width, 0);
            for row in top..top + high {
                let line = row * width..(row + 1) * width;
                let (new, old) = (&self.picture[line.clone()], &self.shown[line]);
                if let Some(first) = new.iter().zip(old).position(|(a, b)| a != b) {
                    from = from.min(first);
                    to = to.max(width - new.iter().rev().zip(old.iter().rev()).position(|(a, b)| a != b).unwrap());
                }
            }
            if from < to {
                let (card, picture) = (self.card, self.picture.as_ptr());
                // SAFETY: the rectangle lies in the picture and on the screen.
                unsafe {
                    ((*card).copy)(card, picture, efi::TO_SCREEN, from, top, from, top, to - from, high, width * 4);
                }
            }
        }
        self.shown.copy_from_slice(&self.picture);
    }
}
