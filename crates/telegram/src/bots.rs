//! Bots in a chat, as the shared `Bots`: their buttons are pressed, their
//! keyboard and commands shown, and a bot not talked to yet is started.
//! Which buttons and keys there are: `extras.rs`.

use tdlib_rs::enums::{self, ChatType, UserType};
use tdlib_rs::{functions, types};

use crm_chat_core::{BotCommand, BotMenu, ButtonAnswer, ChatKeyboard, Message};

use crate::actions::message_id;
use crate::{chat_tdlib_id, enrich, extras, message_from_td, public_error, Client};

const SILENT: &str = "The bot did not answer. Try again later.";
const GONE: &str = "This button is no longer there";

/// The bot a chat is with, with its id; none for a person or a group.
pub(crate) async fn bot_of(chat: &types::Chat, client_id: i32) -> Option<i64> {
    let ChatType::Private(private) = &chat.r#type else {
        return None;
    };
    match functions::get_user(private.user_id, client_id).await {
        Ok(enums::User::User(user)) if matches!(user.r#type, UserType::Bot(_)) => Some(user.id),
        _ => None,
    }
}

/// A command as it is sent: in a group it says whose it is.
fn command(command: &types::BotCommand, bot: Option<&str>) -> BotCommand {
    let name = command.command.trim_start_matches('/');
    BotCommand {
        command: match bot.filter(|bot| !bot.is_empty()) {
            Some(bot) => format!("/{name}@{bot}"),
            None => format!("/{name}"),
        },
        about: command.description.clone(),
    }
}

async fn username(user_id: i64, client_id: i32) -> String {
    match functions::get_user(user_id, client_id).await {
        Ok(enums::User::User(user)) => user
            .usernames
            .and_then(|names| names.active_usernames.into_iter().next())
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

impl Client {
    async fn known_chat(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<(i32, types::Chat), String> {
        let client_id = self.ready_client(id)?;
        let enums::Chat::Chat(chat) =
            functions::get_chat(chat_tdlib_id(id, chat_id)?, client_id)
                .await
                .map_err(public_error)?;
        Ok((client_id, chat))
    }

    pub async fn press_button(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        button: &str,
    ) -> Result<ButtonAnswer, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let td_message_id = message_id(message)?;
        let enums::Message::Message(found) =
            functions::get_message(td_chat_id, td_message_id, client_id)
                .await
                .map_err(public_error)?;
        let payload = extras::pressed(button, &found.content).ok_or(GONE)?;
        let answer = functions::get_callback_query_answer(
            td_chat_id,
            td_message_id,
            payload,
            client_id,
        )
        .await;
        match answer {
            Ok(enums::CallbackQueryAnswer::CallbackQueryAnswer(answer)) => Ok(ButtonAnswer {
                text: answer.text,
                alert: answer.show_alert,
                url: answer.url,
            }),
            Err(error) if error.code == 502 || error.message == "BOT_RESPONSE_TIMEOUT" => {
                Err(SILENT.to_owned())
            }
            Err(error) => Err(public_error(error)),
        }
    }

    pub async fn bot_menu(&self, id: &str, chat_id: &str) -> Result<BotMenu, String> {
        let (client_id, chat) = self.known_chat(id, chat_id).await?;
        let groups = match &chat.r#type {
            ChatType::Private(_) => {
                let Some(bot) = bot_of(&chat, client_id).await else {
                    return Ok(BotMenu::default());
                };
                let enums::UserFullInfo::UserFullInfo(full) =
                    functions::get_user_full_info(bot, client_id)
                        .await
                        .map_err(public_error)?;
                let info = full.bot_info;
                return Ok(BotMenu {
                    commands: info
                        .iter()
                        .flat_map(|info| &info.commands)
                        .map(|found| command(found, None))
                        .collect(),
                    about: info.map(|info| info.description).unwrap_or_default(),
                    start: chat.last_message.is_none() || full.block_list.is_some(),
                });
            }
            ChatType::Secret(_) => return Ok(BotMenu::default()),
            ChatType::BasicGroup(group) => {
                let enums::BasicGroupFullInfo::BasicGroupFullInfo(full) =
                    functions::get_basic_group_full_info(group.basic_group_id, client_id)
                        .await
                        .map_err(public_error)?;
                full.bot_commands
            }
            ChatType::Supergroup(group) if group.is_channel => return Ok(BotMenu::default()),
            ChatType::Supergroup(group) => {
                let enums::SupergroupFullInfo::SupergroupFullInfo(full) =
                    functions::get_supergroup_full_info(group.supergroup_id, client_id)
                        .await
                        .map_err(public_error)?;
                full.bot_commands
            }
        };
        let mut menu = BotMenu::default();
        for bot in groups {
            let name = username(bot.bot_user_id, client_id).await;
            menu.commands
                .extend(bot.commands.iter().map(|found| command(found, Some(&name))));
        }
        Ok(menu)
    }

    pub async fn chat_keyboard(
        &self,
        id: &str,
        chat_id: &str,
    ) -> Result<Option<ChatKeyboard>, String> {
        let (client_id, chat) = self.known_chat(id, chat_id).await?;
        if chat.reply_markup_message_id == 0 {
            return Ok(None);
        }
        // Deleted meanwhile: its keyboard went with it.
        Ok(
            match functions::get_message(chat.id, chat.reply_markup_message_id, client_id).await {
                Ok(enums::Message::Message(message)) => extras::keyboard_of(&message),
                Err(_) => None,
            },
        )
    }

    pub async fn start_bot(
        &self,
        id: &str,
        chat_id: &str,
        start: &str,
    ) -> Result<Message, String> {
        let (client_id, chat) = self.known_chat(id, chat_id).await?;
        let bot = bot_of(&chat, client_id)
            .await
            .ok_or("This chat is not with a bot")?;
        if chat.block_list.is_some() {
            functions::set_message_sender_block_list(
                enums::MessageSender::User(types::MessageSenderUser { user_id: bot }),
                None,
                client_id,
            )
            .await
            .map_err(public_error)?;
        }
        let enums::Message::Message(sent) =
            functions::send_bot_start_message(bot, chat.id, start.to_owned(), client_id)
                .await
                .map_err(public_error)?;
        let mut sent = vec![message_from_td(sent)];
        enrich::enrich(&mut sent, chat.id, client_id).await;
        sent.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_groups_command_says_which_bot_it_is_for() {
        let help = types::BotCommand {
            command: "help".into(),
            description: "What it does".into(),
            is_ephemeral: false,
        };
        assert_eq!(command(&help, None).command, "/help");
        assert_eq!(command(&help, Some("poll_bot")).command, "/help@poll_bot");
        assert_eq!(command(&help, Some("")).command, "/help");
    }
}
