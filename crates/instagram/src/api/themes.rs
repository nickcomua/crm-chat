//! Direct's chat themes: those a chat can have, the one it has, and setting
//! it. As Instagram's own public page code has them (2026-12-23);
//! *unverified* here until a live run says otherwise.

use serde::{Deserialize, Serialize};

use super::lenient;
use crate::meta::graphql::Operation;

pub const THEMES: Operation = Operation {
    name: "IGDInboxInfoThemesDialogQuery",
    doc_id: "28642704502069764",
};
pub const SET_THEME: Operation = Operation {
    name: "useIGDUpdateChatThemeOffMsysMutation",
    doc_id: "40992701023654377",
};

/// The themes of a chat nobody gave one: "Default", then "Default Blue",
/// which came before it. Instagram's page code takes either for no theme.
pub const USUAL: [&str; 2] = ["3259963564026002", "196241301102133"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemesVariables<'a> {
    /// The thread's `thread_fbid`.
    pub thread_id: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct ThemesData {
    #[serde(default)]
    pub direct_selectable_themes: Option<Vec<Theme>>,
    #[serde(default)]
    pub ig_direct_viewer_thread_from_fbid: Option<ThemedThread>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Theme {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub is_deprecated: Option<bool>,
    #[serde(default, deserialize_with = "lenient")]
    pub gradient_colors: Option<Vec<String>>,
    /// The first is the one for the night.
    #[serde(default, deserialize_with = "lenient")]
    pub alternative_themes: Option<Vec<Variant>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Variant {
    #[serde(default, deserialize_with = "lenient")]
    pub gradient_colors: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct ThemedThread {
    #[serde(default)]
    pub theme_data: Option<ThemeData>,
}

/// A chat's theme; also what a live change of it brings.
#[derive(Debug, Clone, Deserialize)]
pub struct ThemeData {
    #[serde(default)]
    pub theme_id: Option<String>,
}

#[derive(Serialize)]
pub struct SetThemeVariables<'a> {
    /// The thread's long id, not its `thread_fbid`.
    pub ig_thread_igid: &'a str,
    pub theme_id: &'a str,
}

#[derive(Debug, Deserialize)]
pub struct SetThemeData {
    /// Null where Instagram did not take it.
    #[serde(default)]
    pub direct_update_chat_theme: Option<serde::de::IgnoredAny>,
}
