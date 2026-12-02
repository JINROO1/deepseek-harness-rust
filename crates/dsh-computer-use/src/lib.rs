use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum GuiAction {
    Click { x: i32, y: i32 },
    DoubleClick { x: i32, y: i32 },
    Move { x: i32, y: i32 },
    Type { text: String },
    Key { key: String },
    Screenshot,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResult {
    pub ok: bool,
    pub message: Option<String>,
}
