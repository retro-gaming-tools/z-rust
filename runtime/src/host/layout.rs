//! How a screen larger than the game's own is put together for the window.
//!
//! A mod can give a game a larger display than 640x480. The game then draws at
//! its own scale into a larger surface, and parts such as a control panel would
//! become small on the player's screen. A `Layout` says which part of the
//! surface goes where in the window's picture and how large, so a mod can show
//! the battlefield pixel for pixel and enlarge the panel beside it.
//! The mouse goes the other way, from the picture to the surface.

/// A rectangle, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Area {
        Area { x, y, width, height }
    }

    fn holds(&self, x: u32, y: u32) -> bool {
        x >= self.x && x - self.x < self.width && y >= self.y && y - self.y < self.height
    }
}

/// A part of the game's surface, and where the picture shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub from: Area,
    pub to: Area,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// The picture's size.
    pub size: (u32, u32),
    /// Together they cover the picture; the first that holds a point counts.
    pub pieces: Vec<Piece>,
}

/// Where a point of one area is in the other.
fn map((x, y): (u32, u32), from: &Area, to: &Area) -> (u32, u32) {
    (to.x + (x - from.x) * to.width / from.width, to.y + (y - from.y) * to.height / from.height)
}

impl Layout {
    /// The point of the game's surface shown at this place of the picture.
    pub fn to_game(&self, x: u32, y: u32) -> (u32, u32) {
        let point = (x.min(self.size.0 - 1), y.min(self.size.1 - 1));
        self.pieces.iter().find(|piece| piece.to.holds(point.0, point.1)).map_or(point, |piece| map(point, &piece.to, &piece.from))
    }

    /// The place in the picture of a point of the game's surface. A point no
    /// piece shows gives the nearest corner's side of the picture.
    pub fn to_picture(&self, x: u32, y: u32) -> (u32, u32) {
        let point = self.pieces.iter().find(|piece| piece.from.holds(x, y)).map_or((x, y), |piece| map((x, y), &piece.from, &piece.to));
        (point.0.min(self.size.0 - 1), point.1.min(self.size.1 - 1))
    }

    /// Where the window shows a part of the picture, which itself is `shown`
    /// there: left, top, width and height in the window's pixels. Parts that
    /// touch in the picture touch in the window.
    pub fn in_window(&self, part: &Area, shown: (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        let edge = |at: u32, size: u32, start: i32, length: i32| {
            start + ((at as i64 * length as i64 * 2 + size as i64) / (size as i64 * 2)) as i32
        };
        let (left, right) = (edge(part.x, self.size.0, shown.0, shown.2), edge(part.x + part.width, self.size.0, shown.0, shown.2));
        let (top, bottom) = (edge(part.y, self.size.1, shown.1, shown.3), edge(part.y + part.height, self.size.1, shown.1, shown.3));
        (left, top, right - left, bottom - top)
    }

    /// The picture, from the surface's 8-bit pixels with `pitch` bytes a row.
    pub fn compose(&self, surface: &[u8], pitch: u32) -> Vec<u8> {
        let mut picture = vec![0u8; (self.size.0 * self.size.1) as usize];
        // The first piece lies on top, as it does for the pointer.
        for Piece { from, to } in self.pieces.iter().rev() {
            let columns: Vec<usize> = (0..to.width).map(|x| (from.x + x * from.width / to.width) as usize).collect();
            for y in 0..to.height {
                let row = ((from.y + y * from.height / to.height) * pitch) as usize;
                let source = &surface[row..row + pitch as usize];
                let start = ((to.y + y) * self.size.0 + to.x) as usize;
                let target = &mut picture[start..start + to.width as usize];
                if from.width == to.width {
                    target.copy_from_slice(&source[from.x as usize..(from.x + from.width) as usize]);
                } else {
                    for (pixel, &column) in target.iter_mut().zip(&columns) {
                        *pixel = source[column];
                    }
                }
            }
        }
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4x3 view beside a panel one pixel wide, which is shown twice as large.
    fn small() -> Layout {
        Layout {
            size: (6, 4),
            pieces: vec![
                Piece { from: Area::new(0, 0, 4, 4), to: Area::new(0, 0, 4, 4) },
                Piece { from: Area::new(4, 0, 1, 2), to: Area::new(4, 0, 2, 4) },
            ],
        }
    }

    /// A menu window, enlarged over the view.
    #[test]
    fn the_first_piece_lies_on_top() {
        let mut layout = small();
        layout.pieces.insert(0, Piece { from: Area::new(1, 1, 1, 1), to: Area::new(1, 1, 2, 2) });
        let mut surface = [1u8; 20];
        surface[5 + 1] = 9;
        let picture = layout.compose(&surface, 5);
        assert_eq!(picture[6..12], [1, 9, 9, 1, 1, 1]);
        assert_eq!(picture[12..18], [1, 9, 9, 1, 1, 1]);
        assert_eq!(layout.to_game(2, 2), (1, 1));
    }

    #[test]
    fn a_piece_is_enlarged_and_the_rest_stays() {
        #[rustfmt::skip]
        let surface = [
            1, 2, 3, 4, 90,
            5, 6, 7, 8, 91,
            9, 10, 11, 12, 0,
            13, 14, 15, 16, 0,
        ];
        #[rustfmt::skip]
        let expected = [
            1, 2, 3, 4, 90, 90,
            5, 6, 7, 8, 90, 90,
            9, 10, 11, 12, 91, 91,
            13, 14, 15, 16, 91, 91,
        ];
        assert_eq!(small().compose(&surface, 5), expected);
    }

    #[test]
    fn parts_meet_in_the_window_without_a_gap() {
        let layout = small();
        for (width, height) in [(6, 4), (9, 6), (100, 67), (1440, 1080), (1919, 1279)] {
            let shown = (240, 7, width, height);
            let view = layout.in_window(&layout.pieces[0].to, shown);
            let panel = layout.in_window(&layout.pieces[1].to, shown);
            assert_eq!((view.0, view.1), (240, 7));
            assert_eq!(view.0 + view.2, panel.0, "{width}x{height}");
            assert_eq!(panel.0 + panel.2, 240 + width, "{width}x{height}");
            assert_eq!((view.3, panel.3), (height, height));
        }
    }

    #[test]
    fn the_mouse_finds_the_pixel_under_it() {
        let layout = small();
        assert_eq!(layout.to_game(3, 3), (3, 3));
        assert_eq!(layout.to_game(5, 1), (4, 0));
        assert_eq!(layout.to_game(4, 2), (4, 1));
        // Beyond the picture counts as its edge.
        assert_eq!(layout.to_game(50, 50), (4, 1));
    }

    #[test]
    fn a_game_position_comes_back_from_the_picture() {
        let layout = small();
        for (x, y) in [(0, 0), (3, 2), (4, 0), (4, 1)] {
            let (across, down) = layout.to_picture(x, y);
            assert_eq!(layout.to_game(across, down), (x, y));
        }
    }
}
