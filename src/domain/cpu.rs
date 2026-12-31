//! CPU move selection for all four difficulty levels.

use super::{Board, Color, Level, Picker, Point, board::Mark, search};

/// Chooses a legal move without changing the board.
pub(crate) fn choose(
    board: &Board,
    level: Level,
    color: Color,
    budget: i64,
    picker: &dyn Picker,
) -> Option<Point> {
    let moves = board.legal_moves(color);
    if moves.is_empty() {
        return None;
    }
    let initial = picker.pick(moves.len());
    if level == Level::Weak {
        return moves.get(initial).copied();
    }
    match level {
        Level::Strong | Level::FairlyStrong => {
            let best = search::best_moves(
                board,
                color,
                search::level_budget(level, board.size(), budget),
            );
            let selected = picker.pick(best.len());
            best.get(selected).and_then(|&i| moves.get(i)).copied()
        }
        Level::Normal => choose_normal(board, color, moves, picker),
        Level::Weak => moves.get(initial).copied(),
    }
}

fn choose_normal(
    board: &Board,
    color: Color,
    moves: &[Point],
    picker: &dyn Picker,
) -> Option<Point> {
    // A move that captures all opposing stones wins at once.
    let opponent_count = board.stone_count(color.opponent());
    let takes_all = |&&point: &&Point| board.capture_count(color, point) == Some(opponent_count);
    if let Some(&point) = moves.iter().rfind(takes_all) {
        return Some(point);
    }

    // Keep the squares next to a corner apart: they can give the corner away.
    let (near_corner, regular): (Vec<Point>, Vec<Point>) = moves
        .iter()
        .partition(|&&point| board.edge_tier(point) == Some(1));
    let candidates = if regular.is_empty() {
        &near_corner
    } else {
        &regular
    };
    // Choose this even when a better square follows: the choice advances the random sequence.
    let fallback = candidates
        .iter()
        .rfind(|&&point| board.mark(color, point) == Mark::Best)
        .or_else(|| candidates.get(picker.pick(candidates.len())));

    let preferred = if regular.is_empty() {
        near_corner
            .iter()
            .rfind(|&&point| board.check_edge(color, point))
    } else {
        // A corner, then a square two steps from one, then the rest of the edge.
        [0, 2, 3].into_iter().find_map(|tier| {
            regular
                .iter()
                .rfind(|&&point| board.edge_tier(point) == Some(tier))
        })
    };
    preferred.or(fallback).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Fixed {
        value: usize,
        calls: std::sync::Mutex<Vec<usize>>,
    }
    impl Fixed {
        fn new(value: usize) -> Self {
            Self {
                value,
                calls: std::sync::Mutex::new(Vec::new()),
            }
        }
    }
    impl Picker for Fixed {
        fn pick(&self, n: usize) -> usize {
            self.calls.lock().unwrap().push(n);
            self.value.min(n.saturating_sub(1))
        }
    }

    fn p(y: usize, x: usize) -> Point {
        Point { y, x }
    }

    #[test]
    fn weak_picker_is_called_once_and_no_moves_never_picks() {
        let picker = Fixed::new(2);
        let board = Board::new(8).unwrap();
        assert_eq!(
            choose(&board, Level::Weak, Color::Black, 10, &picker),
            Some(p(4, 2))
        );
        assert_eq!(*picker.calls.lock().unwrap(), [4]);
        let mut board = Board::new(6).unwrap();
        let mut color = Color::Black;
        let mut passes = 0;
        while passes < 2 {
            if let Some(&point) = board.legal_moves(color).first() {
                board.play(color, point).unwrap();
                passes = 0;
            } else {
                passes += 1;
            }
            color = color.opponent();
        }
        let picker = Fixed::new(0);
        assert_eq!(choose(&board, Level::Weak, color, 10, &picker), None);
        assert!(picker.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn normal_uses_maximum_capture_last_and_all_take_without_pick() {
        let board = Board::new(8).unwrap();
        let picker = Fixed::new(0);
        let selected = choose(&board, Level::Normal, Color::Black, 1, &picker).unwrap();
        assert_eq!(selected, p(5, 3));
        assert_eq!(*picker.calls.lock().unwrap(), [4]);
    }

    // The recorded games in tests/golden.rs never reach this position.
    #[test]
    fn normal_takes_all_opposing_stones_rather_than_a_better_square() {
        let mut board = Board::new(8).unwrap();
        for y in 0..8 {
            for x in 0..8 {
                board.set_forcibly(None, p(y, x)).unwrap();
            }
        }
        for (color, point) in [
            (Color::Black, p(1, 2)),
            (Color::Black, p(2, 3)),
            (Color::White, p(1, 3)),
            (Color::White, p(1, 4)),
        ] {
            board.set_forcibly(Some(color), point).unwrap();
        }
        // This move turns nothing here, but it refreshes the legal moves.
        board.play(Color::Black, p(5, 3)).unwrap();
        assert_eq!(board.legal_moves(Color::Black), [p(0, 3), p(0, 5), p(1, 5)]);
        let picker = Fixed::new(0);
        assert_eq!(
            choose(&board, Level::Normal, Color::Black, 1, &picker),
            Some(p(1, 5))
        );
        assert_eq!(*picker.calls.lock().unwrap(), [3]);
    }

    #[test]
    fn stronger_levels_pick_from_search_candidates_after_initial_pick() {
        let board = Board::new(8).unwrap();
        let picker = Fixed::new(0);
        let selected = choose(&board, Level::Strong, Color::Black, 100_000, &picker).unwrap();
        assert!(board.legal_moves(Color::Black).contains(&selected));
        assert_eq!(*picker.calls.lock().unwrap(), [4, 4]);
    }

    /// A board with these stones and a lone black one on (5, 3). Placing that one
    /// as a move refreshes the legal moves, which `set_forcibly` does not.
    fn position(black: &[Point], white: &[Point]) -> Board {
        let mut board = Board::new(8).unwrap();
        for y in 0..8 {
            for x in 0..8 {
                board.set_forcibly(None, p(y, x)).unwrap();
            }
        }
        for (color, points) in [(Color::Black, black), (Color::White, white)] {
            for &point in points {
                board.set_forcibly(Some(color), point).unwrap();
            }
        }
        board.play(Color::Black, p(5, 3)).unwrap();
        board
    }

    fn assert_normal(board: &Board, legal: &[Point], expected: Point) {
        assert_eq!(board.legal_moves(Color::Black), legal);
        let picker = Fixed::new(0);
        assert_eq!(
            choose(board, Level::Normal, Color::Black, 1, &picker),
            Some(expected)
        );
    }

    #[test]
    fn normal_takes_a_corner_rather_than_more_stones() {
        let board = position(&[p(0, 2), p(2, 6)], &[p(0, 1), p(2, 4), p(2, 5)]);
        assert_normal(&board, &[p(0, 0), p(2, 3)], p(0, 0));
    }

    #[test]
    fn normal_takes_an_edge_rather_than_more_stones() {
        let board = position(&[p(0, 5), p(2, 6)], &[p(0, 4), p(2, 4), p(2, 5)]);
        assert_normal(&board, &[p(0, 3), p(2, 3)], p(0, 3));
    }

    #[test]
    fn normal_leaves_the_square_next_to_a_corner_for_an_inner_one() {
        let board = position(&[p(0, 4), p(2, 6)], &[p(0, 2), p(0, 3), p(2, 5)]);
        assert_normal(&board, &[p(0, 1), p(2, 4)], p(2, 4));
    }

    #[test]
    fn normal_plays_next_to_a_corner_when_nothing_else_is_legal() {
        let board = position(&[p(0, 3)], &[p(0, 2), p(7, 7)]);
        assert_normal(&board, &[p(0, 1)], p(0, 1));
    }
}
