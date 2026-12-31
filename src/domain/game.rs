//! Runs a game: takes the moves of the players, plays for the CPU, and records
//! the events that the page has to show.
//!
//! The page carries the events out in order, so their order and number are part
//! of the contract with it.

use std::sync::Arc;

use super::board::Mark;
use super::{Assist, Board, Color, Event, Mode, Picker, Point, Setting, cpu, search};

/// One stone that was placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// The color that moved.
    pub color: Color,
    /// The square it moved to.
    pub point: Point,
}

/// A game with its settings, its moves, and the events not yet taken.
pub struct Game {
    board: Board,
    setting: Setting,
    /// The player's color against the CPU, or the color to move with two players.
    turn: Color,
    moves: Vec<Move>,
    events: Vec<Event>,
    ended: bool,
    undone: bool,
    picker: Arc<dyn Picker>,
}

impl Game {
    /// Returns a new game with the default settings and no recorded events.
    pub fn new(picker: Arc<dyn Picker>) -> Self {
        let mut game = Self::empty(Setting::default(), picker)
            .expect("the default settings are valid, as the tests check");
        game.reset();
        game.events.clear();
        game
    }

    /// Rebuilds an unfinished game from its settings and the squares of its moves.
    ///
    /// The values can come from the player's browser, so this rejects everything
    /// that cannot happen in a game.
    pub fn replay(
        setting: Setting,
        points: &[Point],
        undone: bool,
        picker: Arc<dyn Picker>,
    ) -> Result<Self, String> {
        let mut game = Self::empty(setting, picker)?;
        game.turn = game.replay_moves(points)?;
        if game.setting.mode == Mode::Cpu && game.turn != game.setting.player {
            return Err("the CPU is to move".into());
        }
        // Every reply leaves the turn with a color that can move, or ends the game.
        if !game.can_move(game.turn) {
            return Err("the game is over".into());
        }
        game.undone = undone;
        Ok(game)
    }

    fn empty(setting: Setting, picker: Arc<dyn Picker>) -> Result<Self, String> {
        setting.validate()?;
        Ok(Self {
            board: Board::new(setting.size)?,
            turn: Color::Black,
            setting,
            moves: Vec::new(),
            events: Vec::new(),
            ended: false,
            undone: false,
            picker,
        })
    }

    /// Returns the settings of the game.
    pub fn setting(&self) -> &Setting {
        &self.setting
    }

    /// Returns the moves in order.
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// Reports whether a move was taken back in this game.
    pub fn undone(&self) -> bool {
        self.undone
    }

    /// Reports whether the result has been announced. The end animation may then
    /// have replaced the board, so the game can no longer be continued.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Returns the recorded events and clears them.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Starts a new game with `setting`. An invalid setting changes nothing.
    pub fn start(&mut self, setting: Setting) -> Result<(), String> {
        setting.validate()?;
        self.setting = setting;
        self.reset();
        Ok(())
    }

    /// Starts a new game with the current settings and draws it. If the player is
    /// White against the CPU, the CPU has already made a random first move.
    pub fn reset(&mut self) {
        self.clear_board();
        self.ended = false;
        self.undone = false;
        self.turn = match self.setting.mode {
            Mode::Cpu => self.setting.player,
            Mode::TwoPlayers => Color::Black,
        };
        if self.turn == Color::White {
            let first = self.board.legal_moves(Color::Black);
            let point = first[self.picker.pick(first.len())];
            self.place(Color::Black, point);
        }
        self.draw_game(self.setting.assist);
    }

    /// Draws the current game with `setting`. Reports false and changes nothing if
    /// the game has ended, or if `setting` belongs to another game: another
    /// opponent, color or board size.
    pub fn continue_with(&mut self, setting: &Setting) -> bool {
        let current = &self.setting;
        if self.ended
            || current.mode != setting.mode
            || current.level != setting.level
            || current.player != setting.player
            || current.size != setting.size
        {
            return false;
        }
        self.setting = setting.clone();
        self.redraw();
        true
    }

    /// Draws the whole board without changing the game, with the result if it has
    /// ended: the page asks for this when it missed a reply.
    pub fn redraw(&mut self) {
        if self.ended {
            self.draw_game(Assist::Off);
            self.show_result();
        } else {
            self.draw_game(self.setting.assist);
        }
    }

    /// Plays a move for the player whose turn it is, and then the moves of the CPU.
    /// A square that is not on the board is as illegal as any other.
    pub fn play(&mut self, y: i64, x: i64) {
        if !self.ended {
            let point = usize::try_from(y)
                .and_then(|y| usize::try_from(x).map(|x| Point { y, x }))
                .ok()
                .filter(|&point| self.board.mark(self.turn, point) != Mark::None);
            match point {
                Some(point) => self.play_legal(point),
                None => self.show_message("エラー", "そのマスには置けません。"),
            }
        }
        self.show_moves();
    }

    /// Takes back the last move and draws the whole board. Against the CPU, that is
    /// the player's last move with the answers to it. An ended game stays as it is,
    /// because its result has been announced.
    pub fn undo(&mut self) {
        if let Some(keep) = self.moves_to_keep() {
            let points: Vec<Point> = self.moves[..keep].iter().map(|m| m.point).collect();
            self.turn = self
                .replay_moves(&points)
                .expect("the game accepted these moves before");
            self.undone = true;
        }
        self.redraw();
    }

    fn play_legal(&mut self, point: Point) {
        self.place(self.turn, point);
        if self.setting.assist == Assist::On {
            self.draw_all(false);
        }
        self.show_move(point);
        let other = self.turn.opponent();
        let mut cpu_moves = false;
        if self.is_over() {
            self.end();
        } else if !self.can_move(other) {
            self.show_pass(other);
            if self.setting.assist == Assist::On {
                // The same player moves again, so draw the legal moves again.
                self.draw_all(true);
            }
        } else if self.setting.mode == Mode::Cpu {
            cpu_moves = true;
        } else {
            self.turn = other;
            if self.setting.assist == Assist::On {
                self.draw_all(true);
            }
            self.draw_changes();
        }
        self.events.push(Event::Wait(if cpu_moves {
            self.setting.play_cpu_interval()
        } else {
            0
        }));
        if cpu_moves {
            self.play_cpu(other);
        }
    }

    /// Lets the CPU play until the player can move or the game is over.
    fn play_cpu(&mut self, color: Color) {
        for number in 0.. {
            let budget = search::cpu_budget(number);
            let level = self.setting.level;
            let Some(point) = cpu::choose(&self.board, level, color, budget, self.picker.as_ref())
            else {
                return;
            };
            self.place(color, point);
            self.show_move(point);
            if self.setting.assist == Assist::On {
                self.draw_all(true);
            }
            if self.is_over() {
                self.end();
                return;
            }
            if self.can_move(self.turn) {
                return;
            }
            self.show_pass(self.turn);
        }
    }

    fn end(&mut self) {
        self.ended = true;
        if self.setting.end_anim {
            self.animate_end();
        }
        self.events.push(Event::Wait(0));
        self.show_result();
        if self.setting.end_anim {
            self.show_turn_and_score();
        }
    }

    /// Clears the board and lays out the stones by color, black from the first
    /// square and white from the last. The stones on the board itself move too.
    fn animate_end(&mut self) {
        let mut black = self.board.stone_count(Color::Black);
        let mut white = self.board.stone_count(Color::White);
        self.events.push(Event::CurColMsg(String::new()));
        self.events.push(Event::CurStsMsg(String::new()));
        self.events.push(Event::Wait(self.setting.end_interval));
        for point in self.points() {
            self.replace(None, point);
        }
        self.draw_all(false);
        self.show_last_move();
        let last = self.board.size() - 1;
        for point in self.points() {
            if black == 0 && white == 0 {
                break;
            }
            // The step that places the last stone of both colors has a delay too.
            if black > 0 {
                black -= 1;
                self.replace(Some(Color::Black), point);
                self.draw(point);
            }
            if white > 0 {
                white -= 1;
                let mirrored = Point {
                    y: last - point.y,
                    x: last - point.x,
                };
                self.replace(Some(Color::White), mirrored);
                self.draw(mirrored);
            }
            self.events
                .push(Event::Wait(self.setting.end_draw_interval()));
        }
    }

    fn clear_board(&mut self) {
        self.board = Board::new(self.setting.size).expect("the settings were validated");
        self.moves.clear();
    }

    /// Plays moves from the start and returns the color to move next. It finds the
    /// color of each move itself, because a color without a legal move passes.
    fn replay_moves(&mut self, points: &[Point]) -> Result<Color, String> {
        self.clear_board();
        let mut turn = Color::Black;
        for (index, &point) in points.iter().enumerate() {
            turn = self.color_to_move(turn);
            if self.board.mark(turn, point) == Mark::None {
                return Err(format!("move {} is illegal", index + 1));
            }
            self.place(turn, point);
            turn = turn.opponent();
        }
        Ok(self.color_to_move(turn))
    }

    fn color_to_move(&self, turn: Color) -> Color {
        if self.can_move(turn) {
            turn
        } else {
            turn.opponent()
        }
    }

    fn place(&mut self, color: Color, point: Point) {
        self.board
            .play(color, point)
            .expect("callers place stones only on legal squares");
        self.moves.push(Move { color, point });
    }

    fn replace(&mut self, stone: Option<Color>, point: Point) {
        self.board
            .set_forcibly(stone, point)
            .expect("the animation stays on the board");
    }

    fn can_move(&self, color: Color) -> bool {
        !self.board.legal_moves(color).is_empty()
    }

    fn is_over(&self) -> bool {
        !self.can_move(Color::Black) && !self.can_move(Color::White)
    }

    /// Returns how many moves are left after an undo, or `None` when there is
    /// nothing to take back.
    fn moves_to_keep(&self) -> Option<usize> {
        if self.ended {
            return None;
        }
        // The CPU's answers go together with the player's move.
        self.moves
            .iter()
            .rposition(|m| self.setting.mode == Mode::TwoPlayers || m.color == self.turn)
    }

    fn points(&self) -> impl Iterator<Item = Point> + use<> {
        let size = self.board.size();
        (0..size).flat_map(move |y| (0..size).map(move |x| Point { y, x }))
    }

    fn draw(&mut self, point: Point) {
        self.events.push(Event::DrawSingle {
            point,
            stone: self.board.stone(point),
            mark: self.board.mark(self.turn, point),
            count: self.board.capture_count(self.turn, point).unwrap_or(0),
        });
    }

    fn draw_all(&mut self, with_marks: bool) {
        for point in self.points() {
            if with_marks {
                self.draw(point);
            } else {
                self.events.push(Event::DrawSingle {
                    point,
                    stone: self.board.stone(point),
                    mark: Mark::None,
                    count: 0,
                });
            }
        }
    }

    fn draw_game(&mut self, assist: Assist) {
        self.draw_all(true);
        self.draw_all(assist == Assist::On);
        self.show_last_move();
        self.show_moves();
        self.show_turn_and_score();
    }

    /// Draws the stone at `point`, and then the squares that the move changed.
    fn show_move(&mut self, point: Point) {
        self.draw(point);
        self.show_last_move();
        self.draw_changes();
    }

    fn draw_changes(&mut self) {
        for point in self.points() {
            if self.board.stone(point) != self.board.old_stone(point) {
                self.events
                    .push(Event::Wait(self.setting.play_draw_interval()));
                self.draw(point);
            }
        }
        self.show_turn_and_score();
    }

    fn show_turn_and_score(&mut self) {
        let number = self.turn.page_number();
        self.events.push(Event::CurColMsg(match self.setting.mode {
            Mode::Cpu => format!("あなたはプレイヤー{number}です "),
            Mode::TwoPlayers => format!("プレイヤー{number}の番です "),
        }));
        self.events.push(Event::CurStsMsg(self.score()));
    }

    fn score(&self) -> String {
        format!(
            "プレイヤー1 = {} プレイヤー2 = {}",
            self.board.stone_count(Color::Black),
            self.board.stone_count(Color::White)
        )
    }

    /// Marks the square of the last move. The end animation sorts the stones, so
    /// there is none after it.
    fn show_last_move(&mut self) {
        let sorted = self.ended && self.setting.end_anim;
        let last = self.moves.last().filter(|_| !sorted);
        self.events.push(Event::LastMove(last.map(|m| m.point)));
    }

    /// Lists the moves, each as the digit of its color and its square, such as
    /// "1e3 2f3".
    fn show_moves(&mut self) {
        let names: Vec<String> = self
            .moves
            .iter()
            .map(|m| {
                // A board has at most 20 columns.
                let column = char::from(b'a' + m.point.x as u8);
                format!("{}{column}{}", m.color.page_number(), m.point.y + 1)
            })
            .collect();
        self.events.push(Event::Moves {
            moves: names.join(" "),
            can_undo: self.moves_to_keep().is_some(),
        });
    }

    fn show_pass(&mut self, color: Color) {
        let text = match self.setting.mode {
            Mode::Cpu if color == self.turn => "あなたはパスです。".to_owned(),
            Mode::Cpu => "CPUはパスです。".to_owned(),
            Mode::TwoPlayers => format!("プレイヤー{}はパスです。", color.page_number()),
        };
        self.show_message("", &text);
    }

    fn show_message(&mut self, title: &str, text: &str) {
        self.events.push(Event::ViewMsgDlg {
            title: title.to_owned(),
            text: text.to_owned(),
        });
    }

    fn show_result(&mut self) {
        let black = self.board.stone_count(Color::Black);
        let white = self.board.stone_count(Color::White);
        let winner = match black.cmp(&white) {
            std::cmp::Ordering::Greater => Some(Color::Black),
            std::cmp::Ordering::Less => Some(Color::White),
            std::cmp::Ordering::Equal => None,
        };
        let against_cpu = self.setting.mode == Mode::Cpu;
        let mut text = match winner {
            None => "引き分けです。".to_owned(),
            Some(color) if !against_cpu => {
                format!("プレイヤー{}の勝ちです。", color.page_number())
            }
            Some(color) if color == self.turn => "あなたの勝ちです。".to_owned(),
            Some(_) => "あなたの負けです。".to_owned(),
        };
        if against_cpu && self.undone {
            text += "\n待ったを使ったので、戦績には数えません。";
        }
        // Without a player, the page does not count the game.
        let counts = against_cpu && !self.undone;
        self.events.push(Event::GameResult {
            winner,
            player: counts.then_some(self.turn),
            level: counts.then_some(self.setting.level),
        });
        let text = format!("{}\n{text}", self.score());
        self.show_message("ゲーム終了", &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Level, Speed};

    struct First;

    impl Picker for First {
        fn pick(&self, _: usize) -> usize {
            0
        }
    }

    fn game() -> Game {
        Game::new(Arc::new(First))
    }

    #[test]
    fn moves_event_tracks_play_illegal_move_and_undo() {
        let mut game = game();
        game.start(Setting {
            mode: Mode::TwoPlayers,
            ..Setting::default()
        })
        .unwrap();
        let mut events = game.take_events();
        assert!(events.iter().any(
            |event| matches!(event, Event::Moves { moves, can_undo: false } if moves.is_empty())
        ));
        game.play(2, 4);
        events = game.take_events();
        assert!(events.iter().any(
            |event| matches!(event, Event::Moves { moves, can_undo: true } if moves == "1e3")
        ));
        game.play(2, 5);
        events = game.take_events();
        assert!(events.iter().any(
            |event| matches!(event, Event::Moves { moves, can_undo: true } if moves == "1e3 2f3")
        ));
        game.play(0, 0);
        events = game.take_events();
        assert!(events.iter().any(
            |event| matches!(event, Event::Moves { moves, can_undo: true } if moves == "1e3 2f3")
        ));
        game.undo();
        assert!(game.take_events().iter().any(
            |event| matches!(event, Event::Moves { moves, can_undo: true } if moves == "1e3")
        ));
    }

    #[test]
    fn replay_rejects_invalid_sequences_and_restores_valid_moves() {
        let setting = Setting {
            mode: Mode::TwoPlayers,
            ..Setting::default()
        };
        assert!(
            Game::replay(
                setting.clone(),
                &[Point { y: 0, x: 0 }],
                false,
                Arc::new(First)
            )
            .is_err()
        );
        let restored =
            Game::replay(setting, &[Point { y: 2, x: 4 }], false, Arc::new(First)).unwrap();
        assert_eq!(
            restored.moves(),
            &[Move {
                color: Color::Black,
                point: Point { y: 2, x: 4 }
            }]
        );
        assert_eq!(restored.turn, Color::White);
        assert!(restored.events.is_empty());
    }

    fn fill_result_board(game: &mut Game, black: usize, white: usize) {
        for y in 0..8 {
            for x in 0..8 {
                let stone = match y * 8 + x {
                    index if index < black - 1 => Some(Color::Black),
                    index if index < black - 1 + white => Some(Color::White),
                    _ => None,
                };
                game.board.set_forcibly(stone, Point { y, x }).unwrap();
            }
        }
        // The last black stone is a move: it counts the stones again.
        game.board.play(Color::Black, Point { y: 5, x: 3 }).unwrap();
        assert_eq!(game.board.stone_count(Color::Black), black);
        assert_eq!(game.board.stone_count(Color::White), white);
    }

    #[test]
    fn result_text_and_record_fields_match_go_for_cpu_and_two_player_outcomes() {
        for (mode, black, white, player, winner, text, record) in [
            (
                Mode::TwoPlayers,
                3,
                1,
                Color::Black,
                Some(Color::Black),
                "プレイヤー1の勝ちです。",
                false,
            ),
            (
                Mode::TwoPlayers,
                1,
                3,
                Color::Black,
                Some(Color::White),
                "プレイヤー2の勝ちです。",
                false,
            ),
            (
                Mode::TwoPlayers,
                2,
                2,
                Color::Black,
                None,
                "引き分けです。",
                false,
            ),
            (
                Mode::Cpu,
                3,
                1,
                Color::Black,
                Some(Color::Black),
                "あなたの勝ちです。",
                true,
            ),
            (
                Mode::Cpu,
                1,
                3,
                Color::Black,
                Some(Color::White),
                "あなたの負けです。",
                true,
            ),
            (
                Mode::Cpu,
                1,
                3,
                Color::White,
                Some(Color::White),
                "あなたの勝ちです。",
                true,
            ),
            (Mode::Cpu, 2, 2, Color::Black, None, "引き分けです。", true),
        ] {
            let setting = Setting {
                mode,
                end_anim: false,
                ..Setting::default()
            };
            let mut game = Game::empty(setting, Arc::new(First)).unwrap();
            game.turn = player;
            fill_result_board(&mut game, black, white);
            game.end();
            let events = game.take_events();
            assert!(events.contains(&Event::GameResult {
                winner,
                player: record.then_some(player),
                level: record.then_some(Level::Normal),
            }));
            let expected = format!("プレイヤー1 = {black} プレイヤー2 = {white}\n{text}");
            assert!(events.contains(&Event::ViewMsgDlg {
                title: "ゲーム終了".into(),
                text: expected
            }));
        }
    }

    #[test]
    fn undo_result_excludes_the_cpu_game_from_records() {
        let mut game = Game::empty(
            Setting {
                end_anim: false,
                ..Setting::default()
            },
            Arc::new(First),
        )
        .unwrap();
        game.undone = true;
        fill_result_board(&mut game, 3, 1);
        game.end();
        let events = game.take_events();
        assert!(events.contains(&Event::GameResult {
            winner: Some(Color::Black),
            player: None,
            level: None
        }));
        assert!(events.contains(&Event::ViewMsgDlg { title: "ゲーム終了".into(), text: "プレイヤー1 = 3 プレイヤー2 = 1\nあなたの勝ちです。\n待ったを使ったので、戦績には数えません。".into() }));
    }

    #[test]
    fn pass_messages_use_the_mode_and_pass_keeps_the_current_turn() {
        for (mode, passed, expected) in [
            (Mode::Cpu, Color::Black, "あなたはパスです。"),
            (Mode::Cpu, Color::White, "CPUはパスです。"),
            (Mode::TwoPlayers, Color::White, "プレイヤー2はパスです。"),
        ] {
            let mut game = Game::empty(
                Setting {
                    mode,
                    ..Setting::default()
                },
                Arc::new(First),
            )
            .unwrap();
            game.show_pass(passed);
            assert_eq!(
                game.take_events(),
                [Event::ViewMsgDlg {
                    title: String::new(),
                    text: expected.into()
                }]
            );
            assert_eq!(game.turn, Color::Black);
        }
    }

    #[test]
    fn undo_against_the_cpu_takes_back_the_move_and_the_answer() {
        let mut game = Game::new(Arc::new(First));
        game.play(2, 4);
        assert!(game.moves().len() >= 2);
        game.take_events();
        game.undo();
        assert_eq!(game.turn, Color::Black);
        assert!(game.moves().is_empty());
        assert!(game.undone());

        let mut fresh = Game::new(Arc::new(First));
        fresh.undo();
        assert!(fresh.moves().is_empty());
        assert!(!fresh.undone());
    }

    #[test]
    fn undo_does_not_change_an_ended_game() {
        let mut game = Game::empty(
            Setting {
                end_anim: false,
                ..Setting::default()
            },
            Arc::new(First),
        )
        .unwrap();
        fill_result_board(&mut game, 3, 1);
        game.end();
        game.take_events();
        game.undo();
        assert!(game.ended());
        assert!(game.moves().is_empty());
        assert!(game.take_events().contains(&Event::GameResult {
            winner: Some(Color::Black),
            player: Some(Color::Black),
            level: Some(Level::Normal)
        }));
    }

    #[test]
    fn replay_restores_cpu_position_and_rejects_wrong_turn_outside_and_finished_games() {
        let setting = Setting {
            level: Level::Weak,
            end_anim: false,
            ..Setting::default()
        };
        let mut original = Game::new(Arc::new(First));
        original.start(setting.clone()).unwrap();
        original.play(2, 4);
        let points: Vec<_> = original.moves().iter().map(|m| m.point).collect();
        let restored = Game::replay(setting.clone(), &points, false, Arc::new(First)).unwrap();
        assert_eq!(restored.board.cells(), original.board.cells());
        assert_eq!(restored.turn, original.turn);
        assert_eq!(restored.moves(), original.moves());
        assert!(
            Game::replay(
                setting.clone(),
                &[Point { y: 2, x: 4 }],
                false,
                Arc::new(First)
            )
            .is_err()
        );
        assert!(
            Game::replay(
                setting.clone(),
                &[Point { y: 9, x: 9 }],
                false,
                Arc::new(First)
            )
            .is_err()
        );

        let mut finished = Game::empty(
            Setting {
                mode: Mode::TwoPlayers,
                size: 6,
                ..setting
            },
            Arc::new(First),
        )
        .unwrap();
        while !finished.ended() {
            let point = finished.board.legal_moves(finished.turn)[0];
            finished.play(point.y as i64, point.x as i64);
        }
        let points: Vec<_> = finished.moves().iter().map(|m| m.point).collect();
        assert!(Game::replay(finished.setting.clone(), &points, false, Arc::new(First)).is_err());
        let unfinished = &points[..points.len() - 2];
        assert!(Game::replay(finished.setting.clone(), unfinished, false, Arc::new(First)).is_ok());
    }

    #[test]
    fn continue_with_rejects_identity_changes_and_keeps_display_preferences() {
        let base = Setting {
            mode: Mode::TwoPlayers,
            ..Setting::default()
        };
        for altered in [
            Setting {
                mode: Mode::Cpu,
                ..base.clone()
            },
            Setting {
                level: Level::Strong,
                ..base.clone()
            },
            Setting {
                player: Color::White,
                ..base.clone()
            },
            Setting {
                size: 10,
                ..base.clone()
            },
        ] {
            let mut game = Game::empty(base.clone(), Arc::new(First)).unwrap();
            assert!(!game.continue_with(&altered));
            assert_eq!(game.setting.mode as i32, base.mode as i32);
            assert!(game.take_events().is_empty());
        }
        let mut game = Game::empty(base, Arc::new(First)).unwrap();
        let changed = Setting {
            assist: Assist::Off,
            speed: Speed::Slow,
            end_anim: false,
            ..game.setting.clone()
        };
        assert!(game.continue_with(&changed));
        assert_eq!(game.setting.assist, Assist::Off);
        assert_eq!(game.setting.speed, Speed::Slow);
        assert!(!game.setting.end_anim);
    }
}
