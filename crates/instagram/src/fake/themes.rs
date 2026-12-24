//! The stand-in's chat themes.

use serde_json::{json, Value};

use super::World;
use crate::api::themes as api;

fn all() -> Value {
    json!([
        {"id": api::USUAL[0], "name": "Default", "gradient_colors": ["FF0084FF"]},
        {"id": "501", "name": "Ocean", "gradient_colors": ["#FF112233", "#445566"],
            "alternative_themes": [{"gradient_colors": ["FFAABBCC"]}]},
        {"id": "502", "name": "Old", "is_deprecated": true, "gradient_colors": ["#111111"]},
        {"id": "503", "name": "Picture only", "gradient_colors": []},
        {"id": "504", "name": "Plain", "gradient_colors": ["#abc"], "alternative_themes": null}])
}

impl World {
    /// What a call of `api::themes` answers; `None` for any other.
    pub(super) fn theme_call(&mut self, name: &str, variables: &Value) -> Option<Value> {
        let text = |key: &str| variables[key].as_str().unwrap_or_default().to_owned();
        if name == api::THEMES.name {
            let theme = self.themes.get(&text("threadId")).cloned();
            let theme = theme.unwrap_or_else(|| api::USUAL[0].to_owned());
            return Some(json!({"direct_selectable_themes": all(),
                "ig_direct_viewer_thread_from_fbid": {"theme_data": {"theme_id": theme}}}));
        }
        if name != api::SET_THEME.name {
            return None;
        }
        let chat = text("ig_thread_igid");
        let chat = chat.strip_prefix("legacy-")?;
        self.themes.insert(chat.to_owned(), text("theme_id"));
        Some(json!({"direct_update_chat_theme": {"success": true}}))
    }
}
