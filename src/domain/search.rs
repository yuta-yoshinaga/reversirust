//! Budgeted alpha-beta search used by the stronger CPU levels.

use super::{Board, Color, Point};

/// Work budget for a strong CPU reply.
pub(crate) const SEARCH_BUDGET: i64 = 300_000;
const FAIR_BUDGET_PER_SQUARE: i64 = 100;
const INFINITY: i32 = 1 << 30;
const STONE_VALUE: i32 = 100_000;

#[derive(Clone, Copy, Debug)]
struct Square {
    at: usize,
    value: i32,
    corner: Option<usize>,
}

struct Search {
    board: Vec<Option<Color>>,
    width: usize,
    squares: Vec<Square>,
    flipped: Vec<usize>,
    budget: i64,
    exhausted: bool,
}

/// Returns the per-move CPU budget, shrinking subsequent moves in a reply.
pub(crate) fn cpu_budget(move_number: usize) -> i64 {
    SEARCH_BUDGET >> move_number.min(62)
}

/// Returns the search budget assigned to a CPU level.
pub(crate) fn level_budget(level: super::Level, size: usize, budget: i64) -> i64 {
    if level == super::Level::FairlyStrong {
        budget.min(FAIR_BUDGET_PER_SQUARE * size as i64 * size as i64)
    } else {
        budget
    }
}

/// Returns the candidate indexes with the best completed iterative search.
pub(crate) fn best_moves(board: &Board, color: Color, budget: i64) -> Vec<usize> {
    let mut search = Search::new(board, budget);
    let moves: Vec<usize> = board
        .legal_moves(color)
        .iter()
        .map(|p| search.at(*p))
        .collect();
    search.best(&moves, color)
}

impl Search {
    fn new(board: &Board, budget: i64) -> Self {
        let size = board.size();
        let width = size + 2;
        let mut cells = vec![None; width * width];
        let mut squares = Vec::with_capacity(size * size);
        for y in 0..size {
            for x in 0..size {
                let at = (y + 1) * width + x + 1;
                cells[at] = board.cells()[y * size + x];
                squares.push(Self::square(y, x, size, width));
            }
        }
        squares.sort_by_key(|square| std::cmp::Reverse(square.value));
        Self {
            board: cells,
            width,
            squares,
            flipped: Vec::new(),
            budget,
            exhausted: false,
        }
    }

    fn at(&self, point: Point) -> usize {
        (point.y + 1) * self.width + point.x + 1
    }

    fn square(y: usize, x: usize, size: usize, width: usize) -> Square {
        let dy = y.min(size - 1 - y);
        let dx = x.min(size - 1 - x);
        let near = dy.min(dx);
        let far = dy.max(dx);
        let at = (y + 1) * width + x + 1;
        let mut corner = None;
        let value = if far == 0 {
            100
        } else if far == 1 {
            let cy = if y > dy { size - 1 } else { 0 };
            let cx = if x > dx { size - 1 } else { 0 };
            corner = Some((cy + 1) * width + cx + 1);
            if near == 1 { -50 } else { -25 }
        } else if near == 0 {
            8
        } else if near == 1 {
            -2
        } else {
            1
        };
        Square { at, value, corner }
    }

    fn best(&mut self, moves: &[usize], color: Color) -> Vec<usize> {
        let empty = self
            .squares
            .iter()
            .filter(|square| self.board[square.at].is_none())
            .count();
        let mut order: Vec<usize> = (0..moves.len()).collect();
        let mut best = Vec::new();
        for depth in 0..empty {
            let mut equal = Vec::new();
            let mut value = -INFINITY;
            for &index in &order {
                let at = moves[index];
                let mark = self.flipped.len();
                self.play(at, color);
                let score = -self.search(color.opponent(), depth, -INFINITY, -(value - 1));
                self.undo(at, color, mark);
                if self.exhausted && depth > 0 {
                    return best;
                }
                if score > value {
                    value = score;
                    equal.clear();
                }
                if score == value {
                    equal.push(index);
                }
            }
            best = equal;
            let old = order;
            order = best.clone();
            order.extend(old.into_iter().filter(|i| !best.contains(i)));
            if self.exhausted {
                break;
            }
        }
        best
    }

    fn search(&mut self, color: Color, depth: usize, mut alpha: i32, beta: i32) -> i32 {
        if depth == 0 {
            return self.estimate(color);
        }
        self.spend();
        if self.exhausted {
            return 0;
        }
        let mut value = -INFINITY;
        let mut moved = false;
        for square_index in 0..self.squares.len() {
            let at = self.squares[square_index].at;
            let mark = self.flipped.len();
            if self.board[at].is_some() || !self.play(at, color) {
                continue;
            }
            moved = true;
            value = value.max(-self.search(color.opponent(), depth - 1, -beta, -alpha));
            self.undo(at, color, mark);
            if self.exhausted {
                return 0;
            }
            alpha = alpha.max(value);
            if alpha >= beta {
                break;
            }
        }
        if moved {
            return value;
        }
        if self.can_move(color.opponent()) {
            return -self.search(color.opponent(), depth, -beta, -alpha);
        }
        self.stones(color) * STONE_VALUE
    }

    fn spend(&mut self) {
        self.budget -= self.squares.len() as i64;
        self.exhausted |= self.budget < 0;
    }

    fn estimate(&mut self, color: Color) -> i32 {
        self.spend();
        let (mut value, mut own, mut other) = (0, 0, 0);
        for square_index in 0..self.squares.len() {
            let square = self.squares[square_index];
            match self.board[square.at] {
                None => {
                    own += usize::from(self.legal(square.at, color));
                    other += usize::from(self.legal(square.at, color.opponent()));
                }
                Some(stone) if stone == color => value += self.square_value(square),
                Some(_) => value -= self.square_value(square),
            }
        }
        if own == 0 && other == 0 {
            self.stones(color) * STONE_VALUE
        } else {
            value + 6 * (own as i32 - other as i32)
        }
    }

    fn square_value(&self, square: Square) -> i32 {
        if square.corner.is_some_and(|at| self.board[at].is_some()) {
            8
        } else {
            square.value
        }
    }

    fn stones(&self, color: Color) -> i32 {
        self.squares
            .iter()
            .map(|square| match self.board[square.at] {
                None => 0,
                Some(stone) if stone == color => 1,
                Some(_) => -1,
            })
            .sum()
    }

    fn can_move(&self, color: Color) -> bool {
        self.squares
            .iter()
            .any(|s| self.board[s.at].is_none() && self.legal(s.at, color))
    }

    fn legal(&self, at: usize, color: Color) -> bool {
        for dy in [-1isize, 0, 1] {
            for dx in [-1isize, 0, 1] {
                if dy == 0 && dx == 0 {
                    continue;
                }
                let step = dy * self.width as isize + dx;
                let mut i = (at as isize + step) as usize;
                if self.board[i] != Some(color.opponent()) {
                    continue;
                }
                while self.board[i] == Some(color.opponent()) {
                    i = (i as isize + step) as usize;
                }
                if self.board[i] == Some(color) {
                    return true;
                }
            }
        }
        false
    }

    fn play(&mut self, at: usize, color: Color) -> bool {
        let mark = self.flipped.len();
        for dy in [-1isize, 0, 1] {
            for dx in [-1isize, 0, 1] {
                if dy == 0 && dx == 0 {
                    continue;
                }
                let step = dy * self.width as isize + dx;
                let mut i = (at as isize + step) as usize;
                while self.board[i] == Some(color.opponent()) {
                    i = (i as isize + step) as usize;
                }
                if self.board[i] != Some(color) {
                    continue;
                }
                i = (i as isize - step) as usize;
                while i != at {
                    self.board[i] = Some(color);
                    self.flipped.push(i);
                    i = (i as isize - step) as usize;
                }
            }
        }
        if self.flipped.len() == mark {
            return false;
        }
        self.board[at] = Some(color);
        true
    }

    fn undo(&mut self, at: usize, color: Color, mark: usize) {
        for &i in &self.flipped[mark..] {
            self.board[i] = Some(color.opponent());
        }
        self.flipped.truncate(mark);
        self.board[at] = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_and_opening_ties_match_go() {
        assert_eq!(cpu_budget(0), SEARCH_BUDGET);
        assert!((0..64).map(cpu_budget).sum::<i64>() <= SEARCH_BUDGET * 2);
        assert_eq!(
            level_budget(super::super::Level::FairlyStrong, 8, SEARCH_BUDGET),
            6_400
        );
        let board = Board::new(8).unwrap();
        assert_eq!(best_moves(&board, Color::Black, 100_000).len(), 4);
    }

    #[test]
    fn fast_rules_match_board_moves_and_undo_restores_the_position() {
        let board = Board::new(8).unwrap();
        let mut search = Search::new(&board, 0);
        let before = search.board.clone();
        for color in [Color::Black, Color::White] {
            for y in 0..8 {
                for x in 0..8 {
                    let point = Point { y, x };
                    let at = search.at(point);
                    let expected = board.legal_moves(color).contains(&point);
                    assert_eq!(search.legal(at, color), expected);
                    if expected {
                        let mark = search.flipped.len();
                        assert!(search.play(at, color));
                        assert_eq!(
                            search.flipped.len() - mark,
                            board.capture_count(color, point).unwrap()
                        );
                        search.undo(at, color, mark);
                        assert_eq!(search.board, before);
                    }
                }
            }
        }
    }

    #[test]
    fn reply_budget_and_level_caps_match_go_values() {
        let total: i64 = (0..400).map(cpu_budget).sum();
        assert_eq!(cpu_budget(0), SEARCH_BUDGET);
        assert!(total <= 2 * SEARCH_BUDGET);
        assert_eq!(
            level_budget(super::super::Level::FairlyStrong, 6, SEARCH_BUDGET),
            3_600
        );
        assert_eq!(
            level_budget(super::super::Level::FairlyStrong, 16, SEARCH_BUDGET),
            25_600
        );
        assert_eq!(
            level_budget(super::super::Level::FairlyStrong, 16, 1_000),
            1_000
        );
        assert_eq!(
            level_budget(super::super::Level::Strong, 8, SEARCH_BUDGET),
            SEARCH_BUDGET
        );
    }

    #[test]
    fn estimate_prefers_go_reference_positions() {
        let estimate = |stones: &[(usize, usize, Color)]| {
            let mut board = Board::new(8).unwrap();
            for y in 0..8 {
                for x in 0..8 {
                    board.set_forcibly(None, Point { y, x }).unwrap();
                }
            }
            for &(y, x, color) in stones {
                board.set_forcibly(Some(color), Point { y, x }).unwrap();
            }
            Search::new(&board, SEARCH_BUDGET).estimate(Color::Black)
        };
        let better = estimate(&[
            (3, 2, Color::White),
            (3, 3, Color::Black),
            (3, 4, Color::White),
            (5, 5, Color::Black),
        ]);
        let worse = estimate(&[
            (3, 2, Color::Black),
            (3, 3, Color::White),
            (3, 4, Color::Black),
            (5, 5, Color::White),
        ]);
        assert!(better > worse);
    }

    #[test]
    fn estimate_covers_all_go_reference_positions_and_is_symmetric() {
        let position = |stones: &[(usize, usize, Option<Color>)]| {
            let mut board = Board::new(8).unwrap();
            for y in 0..8 {
                for x in 0..8 {
                    board.set_forcibly(None, Point { y, x }).unwrap();
                }
            }
            for &(y, x, color) in stones {
                board.set_forcibly(color, Point { y, x }).unwrap();
            }
            let black = Search::new(&board, SEARCH_BUDGET).estimate(Color::Black);
            let white = Search::new(&board, SEARCH_BUDGET).estimate(Color::White);
            assert_eq!(black, -white);
            black
        };
        for (better, worse) in [
            (
                &[
                    (3, 2, Some(Color::White)),
                    (3, 3, Some(Color::Black)),
                    (3, 4, Some(Color::White)),
                    (5, 5, Some(Color::Black)),
                ][..],
                &[
                    (3, 2, Some(Color::Black)),
                    (3, 3, Some(Color::White)),
                    (3, 4, Some(Color::Black)),
                    (5, 5, Some(Color::White)),
                ][..],
            ),
            (
                &[
                    (2, 5, Some(Color::Black)),
                    (4, 3, Some(Color::Black)),
                    (4, 4, Some(Color::White)),
                ][..],
                &[
                    (1, 1, Some(Color::Black)),
                    (4, 3, Some(Color::Black)),
                    (4, 4, Some(Color::White)),
                ][..],
            ),
            (
                &[
                    (0, 0, Some(Color::White)),
                    (1, 1, Some(Color::Black)),
                    (4, 3, Some(Color::Black)),
                    (4, 4, Some(Color::White)),
                ][..],
                &[
                    (0, 0, Some(Color::White)),
                    (1, 6, Some(Color::Black)),
                    (4, 3, Some(Color::Black)),
                    (4, 4, Some(Color::White)),
                ][..],
            ),
        ] {
            assert!(position(better) > position(worse));
        }
    }

    #[test]
    fn shallow_search_takes_a_corner_from_both_sides_and_board_sizes() {
        for size in [6, 8, 16] {
            let last = size - 1;
            for (corner, line) in [
                (
                    Point { y: 0, x: 0 },
                    [Point { y: 0, x: 1 }, Point { y: 0, x: 2 }],
                ),
                (
                    Point { y: last, x: last },
                    [
                        Point {
                            y: last - 1,
                            x: last,
                        },
                        Point {
                            y: last - 2,
                            x: last,
                        },
                    ],
                ),
            ] {
                let mut board = Board::new(size).unwrap();
                for y in 0..size {
                    for x in 0..size {
                        board.set_forcibly(None, Point { y, x }).unwrap();
                    }
                }
                board.set_forcibly(Some(Color::Black), line[0]).unwrap();
                board.set_forcibly(Some(Color::White), line[1]).unwrap();
                let mut search = Search::new(&board, 1);
                let moves: Vec<_> = (0..size)
                    .flat_map(|y| (0..size).map(move |x| Point { y, x }))
                    .filter(|&point| search.legal(search.at(point), Color::White))
                    .map(|point| search.at(point))
                    .collect();
                let chosen = search.best(&moves, Color::White);
                assert_eq!(chosen.len(), 1);
                let at = moves[chosen[0]];
                assert_eq!(
                    (at / search.width - 1, at % search.width - 1),
                    (corner.y, corner.x)
                );
            }
        }
    }

    #[test]
    fn exact_endgame_search_returns_only_moves_with_maximum_final_stone_difference() {
        let mut board = Board::new(6).unwrap();
        let mut turn = Color::Black;
        while board.cells().iter().filter(|cell| cell.is_none()).count() > 5 {
            if let Some(&point) = board.legal_moves(turn).first() {
                board.play(turn, point).unwrap();
            }
            turn = turn.opponent();
        }
        if board.legal_moves(turn).is_empty() {
            turn = turn.opponent();
        }
        let moves = board.legal_moves(turn).to_vec();
        assert!(!moves.is_empty());

        fn final_difference(board: &Board, turn: Color) -> i32 {
            let legal = board.legal_moves(turn);
            if legal.is_empty() {
                if board.legal_moves(turn.opponent()).is_empty() {
                    return board.stone_count(turn) as i32
                        - board.stone_count(turn.opponent()) as i32;
                }
                return -final_difference(board, turn.opponent());
            }
            legal
                .iter()
                .map(|&point| {
                    let mut next = board.clone();
                    next.play(turn, point).unwrap();
                    -final_difference(&next, turn.opponent())
                })
                .max()
                .unwrap()
        }

        let values: Vec<_> = moves
            .iter()
            .map(|&point| {
                let mut next = board.clone();
                next.play(turn, point).unwrap();
                -final_difference(&next, turn.opponent())
            })
            .collect();
        let best = *values.iter().max().unwrap();
        assert!(values.iter().any(|&value| value < best));
        let expected: Vec<_> = values
            .iter()
            .enumerate()
            .filter_map(|(i, &v)| (v == best).then_some(i))
            .collect();
        assert_eq!(best_moves(&board, turn, SEARCH_BUDGET), expected);
    }
}
