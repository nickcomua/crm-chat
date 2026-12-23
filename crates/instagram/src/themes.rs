//! A chat's theme (`api::themes` names the calls).

use crate::api::themes as api;
use crate::{Client, Error};

impl Client {
    /// The themes a chat can have, and the id of the one `chat_id` has.
    pub(crate) async fn themes(
        &self,
        chat_id: &str,
    ) -> Result<(Vec<api::Theme>, Option<String>), Error> {
        let asked = api::ThemesVariables { thread_id: chat_id };
        let data: api::ThemesData = self.graphql(api::THEMES, &asked).await?;
        let themes = data.direct_selectable_themes;
        let themes =
            themes.ok_or_else(|| Error::Protocol("Instagram sent no chat themes".into()))?;
        let thread = data.ig_direct_viewer_thread_from_fbid;
        let theme = thread.and_then(|thread| thread.theme_data);
        Ok((themes, theme.and_then(|theme| theme.theme_id)))
    }

    /// Gives a chat a theme, for everyone in it.
    pub(crate) async fn set_theme(&self, chat_id: &str, theme: &str) -> Result<(), Error> {
        let thread = self.legacy_id(chat_id).await?;
        let asked = api::SetThemeVariables {
            ig_thread_igid: &thread,
            theme_id: theme,
        };
        let data: api::SetThemeData = self.graphql(api::SET_THEME, &asked).await?;
        match data.direct_update_chat_theme {
            Some(_) => Ok(()),
            None => Err(Error::Protocol("Instagram did not take the theme".into())),
        }
    }
}
