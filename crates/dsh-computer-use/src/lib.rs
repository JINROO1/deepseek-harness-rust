use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum UiAction {
    Tap { x: i32, y: i32 },
    TypeText { text: String },
    Swipe { x1: i32, y1: i32, x2: i32, y2: i32 },
}
