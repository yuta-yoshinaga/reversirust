//! Serializes domain events in the page's JSON format.

use serde::Serialize;

use crate::domain::{Event, Mark};
use crate::usecase::Presenter;

#[derive(Serialize)]
struct Response {
    #[serde(rename = "Auth")]
    auth: &'static str,
    #[serde(rename = "Callbacks")]
    callbacks: Callbacks,
}

#[derive(Serialize)]
struct Callbacks {
    #[serde(rename = "Funcs")]
    funcs: Vec<Function>,
}

#[derive(Default, Serialize)]
struct Function {
    #[serde(rename = "Function")]
    function: String,
    #[serde(rename = "Param1")]
    param1: String,
    #[serde(rename = "Param2")]
    param2: String,
    #[serde(rename = "Param3")]
    param3: String,
    #[serde(rename = "Param4")]
    param4: String,
    #[serde(rename = "Param5")]
    param5: String,
}

/// Presents game events as compact JSON replies.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebPresenter;

impl WebPresenter {
    /// Creates a web presenter.
    pub const fn new() -> Self {
        Self
    }
}

impl Presenter for WebPresenter {
    fn output(&self, events: &[Event]) -> String {
        let funcs = events.iter().map(format_event).collect();
        serde_json::to_string(&Response {
            auth: "[SUCCESS]",
            callbacks: Callbacks { funcs },
        })
        .expect("response contains only serializable strings")
    }

    fn output_unknown(&self) -> String {
        serde_json::to_string(&Response {
            auth: "",
            callbacks: Callbacks { funcs: Vec::new() },
        })
        .expect("response contains only serializable strings")
    }
}

fn format_event(event: &Event) -> Function {
    let mut out = Function::default();
    match event {
        Event::DrawSingle {
            point,
            stone,
            mark,
            count,
        } => {
            out.function = "DrawSingle".into();
            out.param1 = point.y.to_string();
            out.param2 = point.x.to_string();
            out.param3 = stone.map_or(0, |color| color.page_number()).to_string();
            let (mark, count) = match mark {
                Mark::None => (0, 0),
                Mark::Legal => (1, *count),
                Mark::Best => (2, *count),
            };
            out.param4 = mark.to_string();
            out.param5 = count.to_string();
        }
        Event::CurColMsg(text) => {
            out.function = "CurColMsg".into();
            out.param1.clone_from(text);
        }
        Event::CurStsMsg(text) => {
            out.function = "CurStsMsg".into();
            out.param1.clone_from(text);
        }
        Event::ViewMsgDlg { title, text } => {
            out.function = "ViewMsgDlg".into();
            out.param1.clone_from(title);
            out.param2.clone_from(text);
        }
        Event::Wait(ms) => {
            out.function = "Wait".into();
            out.param1 = ms.to_string();
        }
        Event::LastMove(point) => {
            out.function = "LastMove".into();
            out.param1 = point.map_or(-1, |p| p.y as i64).to_string();
            out.param2 = point.map_or(-1, |p| p.x as i64).to_string();
        }
        Event::GameResult {
            winner,
            player,
            level,
        } => {
            out.function = "GameResult".into();
            out.param1 = winner.map_or(0, |color| color.page_number()).to_string();
            out.param2 = player.map_or(0, |color| color.page_number()).to_string();
            out.param3 = level.map_or(0, i32::from).to_string();
        }
        Event::Moves { moves, can_undo } => {
            out.function = "Moves".into();
            out.param1.clone_from(moves);
            if *can_undo {
                out.param2 = "1".into();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Color, Level, Point};

    #[test]
    fn output_preserves_field_order_string_numbers_and_defaults() {
        let presenter = WebPresenter::new();
        let got = presenter.output(&[
            Event::ViewMsgDlg {
                title: "t".into(),
                text: "m".into(),
            },
            Event::DrawSingle {
                point: Point { y: 1, x: 2 },
                stone: Some(Color::White),
                mark: Mark::Best,
                count: 3,
            },
            Event::LastMove(None),
            Event::GameResult {
                winner: None,
                player: None,
                level: None,
            },
            Event::GameResult {
                winner: Some(Color::Black),
                player: Some(Color::White),
                level: Some(Level::Strong),
            },
        ]);
        assert_eq!(
            got,
            r#"{"Auth":"[SUCCESS]","Callbacks":{"Funcs":[{"Function":"ViewMsgDlg","Param1":"t","Param2":"m","Param3":"","Param4":"","Param5":""},{"Function":"DrawSingle","Param1":"1","Param2":"2","Param3":"2","Param4":"2","Param5":"3"},{"Function":"LastMove","Param1":"-1","Param2":"-1","Param3":"","Param4":"","Param5":""},{"Function":"GameResult","Param1":"0","Param2":"0","Param3":"0","Param4":"","Param5":""},{"Function":"GameResult","Param1":"1","Param2":"2","Param3":"2","Param4":"","Param5":""}]}}"#
        );
        assert_eq!(
            presenter.output_unknown(),
            r#"{"Auth":"","Callbacks":{"Funcs":[]}}"#
        );
    }
}
