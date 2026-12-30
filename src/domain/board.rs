//! Reversi board, legal move cache, scores, and corner edge helpers.

use super::Color;

const DIRECTIONS: [(isize, isize); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// Legal move marker, including ties for the largest capture count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Square is not a legal move.
    None,
    /// Legal move with fewer captures than the maximum.
    Legal,
    /// Legal move tied for the maximum capture count.
    Best,
}

/// A board coordinate in row then column order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// Row from the top.
    pub y: usize,
    /// Column from the left.
    pub x: usize,
}

/// A board with cached legal moves and stone counts for both colors.
#[derive(Clone, Debug)]
pub struct Board {
    size: usize,
    cells: Vec<Option<Color>>,
    old: Vec<Option<Color>>,
    black_marks: Vec<Mark>,
    white_marks: Vec<Mark>,
    black_counts: Vec<usize>,
    white_counts: Vec<usize>,
    black_moves: Vec<Point>,
    white_moves: Vec<Point>,
    black_stones: usize,
    white_stones: usize,
}

impl Board {
    /// Creates a board of size 6 through 20 with the four starting stones.
    pub fn new(size: usize) -> Result<Self, String> {
        if !(6..=20).contains(&size) {
            return Err(format!("board size {size} is outside 6-20"));
        }
        let mut board = Self {
            size,
            cells: vec![None; size * size],
            old: vec![None; size * size],
            black_marks: vec![Mark::None; size * size],
            white_marks: vec![Mark::None; size * size],
            black_counts: vec![0; size * size],
            white_counts: vec![0; size * size],
            black_moves: Vec::new(),
            white_moves: Vec::new(),
            black_stones: 0,
            white_stones: 0,
        };
        let c = size / 2;
        board.cells[(c - 1) * size + c - 1] = Some(Color::Black);
        board.cells[(c - 1) * size + c] = Some(Color::White);
        board.cells[c * size + c - 1] = Some(Color::White);
        board.cells[c * size + c] = Some(Color::Black);
        board.recalculate();
        board.old.clone_from(&board.cells);
        Ok(board)
    }

    /// Returns the board side length.
    pub const fn size(&self) -> usize {
        self.size
    }
    /// Returns the stone at a square, or `None` for an empty or off-board square.
    pub fn stone(&self, point: Point) -> Option<Color> {
        self.index(point).and_then(|i| self.cells[i])
    }
    /// Returns the stone at a square before the last board change.
    pub fn old_stone(&self, point: Point) -> Option<Color> {
        self.index(point).and_then(|i| self.old[i])
    }
    /// Returns whether a square is legal and whether it ties for maximum captures.
    pub fn mark(&self, color: Color, point: Point) -> Mark {
        self.index(point)
            .map_or(Mark::None, |i| self.marks(color)[i])
    }
    /// Returns the number of opponent stones captured by a move, or `None` off board.
    pub fn capture_count(&self, color: Color, point: Point) -> Option<usize> {
        self.index(point).map(|i| self.counts(color)[i])
    }
    /// Returns legal moves in the row-major order used by the Go implementation.
    pub fn legal_moves(&self, color: Color) -> &[Point] {
        match color {
            Color::Black => &self.black_moves,
            Color::White => &self.white_moves,
        }
    }
    /// Returns the number of stones of a color.
    pub const fn stone_count(&self, color: Color) -> usize {
        match color {
            Color::Black => self.black_stones,
            Color::White => self.white_stones,
        }
    }

    /// Places a legal stone and updates all move caches and counts.
    pub fn play(&mut self, color: Color, point: Point) -> Result<(), String> {
        let Some(index) = self.index(point) else {
            return Err("square is outside the board".into());
        };
        if self.marks(color)[index] == Mark::None {
            return Err("square is not a legal move".into());
        }
        let mut flips = Vec::new();
        self.flips(point, color, Some(&mut flips));
        self.old.clone_from(&self.cells);
        self.cells[index] = Some(color);
        for flipped in flips {
            self.cells[flipped] = Some(color);
        }
        self.recalculate();
        Ok(())
    }

    /// Replaces one square without flipping stones or refreshing cached moves and counts.
    pub fn set_forcibly(&mut self, color: Option<Color>, point: Point) -> Result<(), String> {
        let Some(index) = self.index(point) else {
            return Err("square is outside the board".into());
        };
        self.old.clone_from(&self.cells);
        self.cells[index] = color;
        Ok(())
    }

    /// Reports whether this square on a corner edge has a safe uninterrupted line of stones.
    pub fn check_edge(&self, color: Color, point: Point) -> bool {
        let n = self.size;
        let y = point.y;
        let x = point.x;
        let cases = [
            (y == 0 && x == 1, 0, 1),
            (y == 1 && x == 0, 1, 0),
            (y == 1 && x == 1, 1, 1),
            (y == 0 && x == n - 2, 0, -1),
            (y == 1 && x == n - 1, 1, 0),
            (y == 1 && x == n - 2, 1, -1),
            (y == n - 2 && x == 0, -1, 0),
            (y == n - 1 && x == 1, 0, 1),
            (y == n - 2 && x == 1, -1, 1),
            (y == n - 2 && x == n - 1, -1, 0),
            (y == n - 1 && x == n - 2, 0, -1),
            (y == n - 2 && x == n - 2, -1, -1),
        ];
        for (matches, dy, dx) in cases {
            if !matches {
                continue;
            }
            let (mut scan_y, mut scan_x) = (y as isize, x as isize);
            let (mut found_own, mut found_opponent) = (false, false);
            while self.in_bounds(scan_y, scan_x) {
                match self.cells[scan_y as usize * n + scan_x as usize] {
                    Some(stone) if stone == color => found_own = true,
                    None if found_own => break,
                    Some(_) if found_own => found_opponent = true,
                    _ => (),
                }
                scan_y += dy;
                scan_x += dx;
            }
            if found_own && !found_opponent {
                return true;
            }
        }
        false
    }

    /// Returns zero for a corner, one for a neighboring edge square, two for the next tier, or `None`.
    pub fn edge_tier(&self, point: Point) -> Option<u8> {
        let y = point.y;
        let x = point.x;
        let n = self.size;
        if y >= n || x >= n {
            return None;
        }
        if (y == 0 || y == n - 1) && (x == 0 || x == n - 1) {
            Some(0)
        } else if ((y == 0 || y == n - 1) && (x == 1 || x == n - 2))
            || ((x == 0 || x == n - 1) && (y == 1 || y == n - 2))
            || (y == 1 || y == n - 2) && (x == 1 || x == n - 2)
        {
            Some(1)
        } else if ((y == 0 || y == n - 1) && (x == 2 || x == n - 3))
            || ((x == 0 || x == n - 1) && (y == 2 || y == n - 3))
            || (y == 2 || y == n - 3) && (x == 2 || x == n - 3)
        {
            Some(2)
        } else if ((y == 0 || y == n - 1) && (3..=n - 4).contains(&x))
            || ((x == 0 || x == n - 1) && (3..=n - 4).contains(&y))
        {
            Some(3)
        } else {
            None
        }
    }

    fn index(&self, point: Point) -> Option<usize> {
        (point.y < self.size && point.x < self.size).then_some(point.y * self.size + point.x)
    }
    fn in_bounds(&self, y: isize, x: isize) -> bool {
        y >= 0 && x >= 0 && y < self.size as isize && x < self.size as isize
    }
    fn marks(&self, color: Color) -> &[Mark] {
        match color {
            Color::Black => &self.black_marks,
            Color::White => &self.white_marks,
        }
    }
    fn counts(&self, color: Color) -> &[usize] {
        match color {
            Color::Black => &self.black_counts,
            Color::White => &self.white_counts,
        }
    }

    fn recalculate(&mut self) {
        self.black_marks.fill(Mark::None);
        self.white_marks.fill(Mark::None);
        self.black_counts.fill(0);
        self.white_counts.fill(0);
        self.black_moves.clear();
        self.white_moves.clear();
        self.black_stones = 0;
        self.white_stones = 0;
        let mut maxima = [0, 0];
        for y in 0..self.size {
            for x in 0..self.size {
                let index = y * self.size + x;
                match self.cells[index] {
                    Some(Color::Black) => self.black_stones += 1,
                    Some(Color::White) => self.white_stones += 1,
                    None => {
                        for (slot, color) in [(0, Color::Black), (1, Color::White)] {
                            let count = self.flips(Point { y, x }, color, None);
                            if count > 0 {
                                self.marks_mut(color)[index] = Mark::Legal;
                                self.counts_mut(color)[index] = count;
                                self.moves_mut(color).push(Point { y, x });
                                maxima[slot] = maxima[slot].max(count);
                            }
                        }
                    }
                }
            }
        }
        for y in 0..self.size {
            for x in 0..self.size {
                let i = y * self.size + x;
                if self.black_marks[i] != Mark::None && self.black_counts[i] == maxima[0] {
                    self.black_marks[i] = Mark::Best;
                }
                if self.white_marks[i] != Mark::None && self.white_counts[i] == maxima[1] {
                    self.white_marks[i] = Mark::Best;
                }
            }
        }
    }
    fn marks_mut(&mut self, color: Color) -> &mut [Mark] {
        match color {
            Color::Black => &mut self.black_marks,
            Color::White => &mut self.white_marks,
        }
    }
    fn counts_mut(&mut self, color: Color) -> &mut [usize] {
        match color {
            Color::Black => &mut self.black_counts,
            Color::White => &mut self.white_counts,
        }
    }
    fn moves_mut(&mut self, color: Color) -> &mut Vec<Point> {
        match color {
            Color::Black => &mut self.black_moves,
            Color::White => &mut self.white_moves,
        }
    }
    pub(crate) fn cells(&self) -> &[Option<Color>] {
        &self.cells
    }

    fn flips(&self, point: Point, color: Color, mut captured: Option<&mut Vec<usize>>) -> usize {
        let Some(index) = self.index(point) else {
            return 0;
        };
        if self.cells[index].is_some() {
            return 0;
        }
        let mut total = 0;
        for (dy, dx) in DIRECTIONS {
            let (mut y, mut x) = (point.y as isize + dy, point.x as isize + dx);
            let mut count = 0;
            while self.in_bounds(y, x)
                && self.cells[y as usize * self.size + x as usize] == Some(color.opponent())
            {
                count += 1;
                y += dy;
                x += dx;
            }
            if count > 0
                && self.in_bounds(y, x)
                && self.cells[y as usize * self.size + x as usize] == Some(color)
            {
                total += count;
                if let Some(captured) = captured.as_deref_mut() {
                    let mut scan_y = y;
                    let mut scan_x = x;
                    for _ in 0..count {
                        scan_y -= dy;
                        scan_x -= dx;
                        captured.push(scan_y as usize * self.size + scan_x as usize);
                    }
                }
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(y: usize, x: usize) -> Point {
        Point { y, x }
    }
    #[test]
    fn initial_moves_marks_and_counts_match_go_for_even_and_odd_sizes() {
        for (size, expected) in [
            (6, vec![p(1, 3), p(2, 4), p(3, 1), p(4, 2)]),
            (7, vec![p(1, 3), p(2, 4), p(3, 1), p(4, 2)]),
            (8, vec![p(2, 4), p(3, 5), p(4, 2), p(5, 3)]),
        ] {
            let board = Board::new(size).unwrap();
            assert_eq!(board.legal_moves(Color::Black), expected);
            assert!(
                expected
                    .iter()
                    .all(|&point| board.mark(Color::Black, point) == Mark::Best
                        && board.capture_count(Color::Black, point) == Some(1))
            );
            assert_eq!(
                (
                    board.stone_count(Color::Black),
                    board.stone_count(Color::White)
                ),
                (2, 2)
            );
        }
    }
    #[test]
    fn only_moves_with_the_maximum_capture_count_are_best() {
        let mut board = Board::new(8).unwrap();
        for y in 0..8 {
            for x in 0..8 {
                board.set_forcibly(None, p(y, x)).unwrap();
            }
        }
        for (y, x, color) in [
            (3, 3, Color::Black),
            (3, 4, Color::White),
            (5, 2, Color::Black),
            (5, 3, Color::White),
            (5, 4, Color::White),
            (2, 2, Color::Black),
            (2, 3, Color::White),
            (2, 4, Color::White),
        ] {
            board.set_forcibly(Some(color), p(y, x)).unwrap();
        }
        board.recalculate();
        assert_eq!(board.capture_count(Color::Black, p(3, 5)), Some(1));
        assert_eq!(board.mark(Color::Black, p(3, 5)), Mark::Legal);
        assert_eq!(board.capture_count(Color::Black, p(5, 5)), Some(2));
        assert_eq!(board.mark(Color::Black, p(5, 5)), Mark::Best);
        assert_eq!(board.capture_count(Color::Black, p(2, 5)), Some(2));
        assert_eq!(board.mark(Color::Black, p(2, 5)), Mark::Best);
    }

    #[test]
    fn move_updates_old_board_and_white_legal_cache() {
        let mut board = Board::new(8).unwrap();
        board.play(Color::Black, p(2, 4)).unwrap();
        assert_eq!(
            board.legal_moves(Color::White),
            &[p(2, 3), p(2, 5), p(4, 5)]
        );
        assert_eq!(
            (
                board.mark(Color::White, p(2, 3)),
                board.mark(Color::White, p(2, 5)),
                board.mark(Color::White, p(4, 5))
            ),
            (Mark::Best, Mark::Best, Mark::Best)
        );
        assert_eq!(
            (
                board.stone_count(Color::Black),
                board.stone_count(Color::White)
            ),
            (4, 1)
        );
        assert_eq!(board.old_stone(p(2, 4)), None);
        assert_eq!(board.old_stone(p(3, 4)), Some(Color::White));
    }
    #[test]
    fn outside_move_is_rejected_and_forced_change_keeps_caches() {
        let mut board = Board::new(8).unwrap();
        assert!(board.play(Color::Black, p(8, 0)).is_err());
        let moves = board.legal_moves(Color::Black).to_vec();
        board.set_forcibly(Some(Color::Black), p(0, 0)).unwrap();
        assert_eq!(board.legal_moves(Color::Black), moves);
        assert_eq!(board.stone_count(Color::Black), 2);
    }
    #[test]
    fn all_edge_tiers_match_go_map() {
        let board = Board::new(8).unwrap();
        let rows = [
            "01233210", "11....11", "2.2..2.2", "3......3", "3......3", "2.2..2.2", "11....11",
            "01233210",
        ];
        for (y, row) in rows.iter().enumerate() {
            for (x, expected) in row.chars().enumerate() {
                assert_eq!(
                    board.edge_tier(p(y, x)).map(|v| char::from(b'0' + v)),
                    (expected != '.').then_some(expected)
                );
            }
        }
    }
    #[test]
    fn check_edge_covers_each_corner_direction() {
        let n = 8;
        for (target, step) in [
            (p(0, 1), (0, 1)),
            (p(1, 0), (1, 0)),
            (p(1, 1), (1, 1)),
            (p(0, 6), (0, -1)),
            (p(1, 7), (1, 0)),
            (p(1, 6), (1, -1)),
            (p(6, 0), (-1, 0)),
            (p(7, 1), (0, 1)),
            (p(6, 1), (-1, 1)),
            (p(6, 7), (-1, 0)),
            (p(7, 6), (0, -1)),
            (p(6, 6), (-1, -1)),
        ] {
            let mut board = Board::new(n).unwrap();
            for y in 0..n {
                for x in 0..n {
                    board.set_forcibly(None, p(y, x)).unwrap();
                }
            }
            let mut end_y = target.y as isize;
            let mut end_x = target.x as isize;
            while end_y + step.0 >= 0
                && end_x + step.1 >= 0
                && end_y + step.0 < n as isize
                && end_x + step.1 < n as isize
            {
                end_y += step.0;
                end_x += step.1;
            }
            let end = p(end_y as usize, end_x as usize);
            board.set_forcibly(Some(Color::Black), end).unwrap();
            assert!(board.check_edge(Color::Black, target));
            board.set_forcibly(None, end).unwrap();
            board
                .set_forcibly(
                    Some(Color::Black),
                    p((end_y - step.0) as usize, (end_x - step.1) as usize),
                )
                .unwrap();
            board.set_forcibly(Some(Color::White), end).unwrap();
            assert!(!board.check_edge(Color::Black, target));
        }
    }
}
