//! Who may see and reach the account (`privacy`), and whom it blocked
//! (`blockedList`).
//!
//! TDLib facts (td_api.tl): `getUserPrivacySettingRules` answers a list of
//! rules, the first that fits someone counting; one for everyone ends it.
//! The page shows the audience and the people named. Rules it has nothing
//! for (members of groups, bots, Premium accounts, close friends) are kept
//! as they are when a setting changes, and told in words.
//!
//! - Finding by number may be everyone or contacts, and names nobody.
//! - Refusing voice messages wants Premium; so may refusing strangers'
//!   first messages (option `can_set_new_chat_privacy_settings`).
//! - The time of reading is a setting of its own (`readDatePrivacySettings`).

use crm_chat_core::{Audience, BlockedPage, Named, PrivacyKey, PrivacyRule, PrivacySetting};
use enums::{UserPrivacySetting as Setting, UserPrivacySettingRule as Rule};
use tdlib_rs::{enums, functions, types};

use crate::people::chat_ref;
use crate::places::{user_id, user_ref};
use crate::refusals::refusal;
use crate::{public_error, Client};

/// The settings made of rules, in the page's order.
const RULED: [(PrivacyKey, Setting); 9] = [
    (PrivacyKey::Number, Setting::ShowPhoneNumber),
    (
        PrivacyKey::FoundByNumber,
        Setting::AllowFindingByPhoneNumber,
    ),
    (PrivacyKey::LastSeen, Setting::ShowStatus),
    (PrivacyKey::Photo, Setting::ShowProfilePhoto),
    (PrivacyKey::Bio, Setting::ShowBio),
    (PrivacyKey::Birthday, Setting::ShowBirthdate),
    (PrivacyKey::Forwards, Setting::ShowLinkInForwardedMessages),
    (PrivacyKey::Calls, Setting::AllowCalls),
    (PrivacyKey::Groups, Setting::AllowChatInvites),
];

const VOICE: Setting = Setting::AllowPrivateVoiceAndVideoNoteMessages;

/// How many blocked people one page has.
const BLOCKED_PAGE: i32 = 50;

fn td_setting(key: PrivacyKey) -> Option<Setting> {
    if key == PrivacyKey::Voice {
        return Some(VOICE);
    }
    RULED
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, setting)| setting.clone())
}

/// A setting's rules, taken apart.
#[derive(Debug, Clone, PartialEq)]
struct Parts {
    audience: Audience,
    always: Vec<i64>,
    never: Vec<i64>,
    /// What the page has nothing for, in its order.
    rest: Vec<Rule>,
}

fn parts(rules: Vec<Rule>) -> Parts {
    // Nobody is let in whom no rule lets.
    let mut parts = Parts {
        audience: Audience::Nobody,
        always: Vec::new(),
        never: Vec::new(),
        rest: Vec::new(),
    };
    for rule in rules {
        match rule {
            Rule::AllowUsers(users) => parts.always.extend(users.user_ids),
            Rule::RestrictUsers(users) => parts.never.extend(users.user_ids),
            Rule::AllowContacts => parts.audience = Audience::Contacts,
            Rule::AllowAll => {
                parts.audience = Audience::Everyone;
                break;
            }
            Rule::RestrictAll => break,
            other => parts.rest.push(other),
        }
    }
    parts
}

fn rules(parts: Parts) -> Vec<Rule> {
    let mut rules = Vec::new();
    if !parts.always.is_empty() {
        rules.push(Rule::AllowUsers(types::UserPrivacySettingRuleAllowUsers {
            user_ids: parts.always,
        }));
    }
    if !parts.never.is_empty() {
        rules.push(Rule::RestrictUsers(
            types::UserPrivacySettingRuleRestrictUsers {
                user_ids: parts.never,
            },
        ));
    }
    rules.extend(parts.rest);
    rules.extend(match parts.audience {
        Audience::Everyone => vec![Rule::AllowAll],
        Audience::Contacts => vec![Rule::AllowContacts, Rule::RestrictAll],
        Audience::Nobody => vec![Rule::RestrictAll],
    });
    rules
}

/// The rules kept and not shown, in words.
fn also(rest: &[Rule]) -> String {
    let groups = |count: usize| {
        if count == 1 {
            "the members of 1 group".to_owned()
        } else {
            format!("the members of {count} groups")
        }
    };
    let words = rest
        .iter()
        .map(|rule| match rule {
            Rule::AllowChatMembers(chats) => format!("allowed: {}", groups(chats.chat_ids.len())),
            Rule::RestrictChatMembers(chats) => {
                format!("not allowed: {}", groups(chats.chat_ids.len()))
            }
            Rule::AllowBots => "allowed: bots".into(),
            Rule::RestrictBots => "not allowed: bots".into(),
            Rule::AllowPremiumUsers => "allowed: Premium accounts".into(),
            Rule::RestrictContacts => "not allowed: contacts".into(),
            _ => "one more rule".into(),
        })
        .collect::<Vec<String>>();
    if words.is_empty() {
        String::new()
    } else {
        format!(
            "Also set in Telegram's own app, and kept: {}.",
            words.join("; ")
        )
    }
}

fn choices(key: PrivacyKey, premium: bool) -> Vec<Audience> {
    match key {
        PrivacyKey::FoundByNumber => vec![Audience::Everyone, Audience::Contacts],
        PrivacyKey::Voice if !premium => Vec::new(),
        _ => vec![Audience::Everyone, Audience::Contacts, Audience::Nobody],
    }
}

fn note(key: PrivacyKey, premium: bool) -> &'static str {
    match key {
        PrivacyKey::LastSeen => {
            "Whom you do not let see it, you do not see it of either: Telegram shows both \
             sides only a rough time."
        }
        PrivacyKey::Voice if !premium => {
            "Telegram lets only Premium accounts refuse voice and video messages."
        }
        PrivacyKey::FoundByNumber => "Whoever has your number in their contacts.",
        _ => "",
    }
}

/// The user ids of the people a rule names; anything else is an error, so
/// that nobody is left out silently.
fn ids(users: &[String]) -> Result<Vec<i64>, String> {
    users
        .iter()
        .map(|user| user_id(user).ok_or_else(|| "Only people can be named here".to_owned()))
        .collect()
}

impl Client {
    async fn named_users(&self, client_id: i32, users: &[i64]) -> Vec<Named> {
        let mut named = Vec::with_capacity(users.len());
        for user in users {
            let name = match functions::get_user(*user, client_id).await {
                Ok(enums::User::User(user)) => format!("{} {}", user.first_name, user.last_name)
                    .trim()
                    .to_owned(),
                Err(_) => String::new(),
            };
            named.push(Named {
                user: user_ref(*user),
                name: if name.is_empty() {
                    "Someone".into()
                } else {
                    name
                },
            });
        }
        named
    }

    async fn setting_parts(&self, client_id: i32, setting: Setting) -> Result<Parts, String> {
        let enums::UserPrivacySettingRules::UserPrivacySettingRules(found) =
            functions::get_user_privacy_setting_rules(setting, client_id)
                .await
                .map_err(public_error)?;
        Ok(parts(found.rules))
    }

    async fn ruled(
        &self,
        client_id: i32,
        key: PrivacyKey,
        setting: Setting,
        premium: bool,
    ) -> Result<PrivacySetting, String> {
        let parts = self.setting_parts(client_id, setting).await?;
        let choices = choices(key, premium);
        let names = key != PrivacyKey::FoundByNumber && !choices.is_empty();
        Ok(PrivacySetting {
            key,
            audience: parts.audience,
            choices,
            always: self.named_users(client_id, &parts.always).await,
            never: self.named_users(client_id, &parts.never).await,
            names_always: names,
            names_never: names,
            also: also(&parts.rest),
            note: note(key, premium).into(),
        })
    }

    async fn read_times(&self, client_id: i32) -> Result<PrivacySetting, String> {
        let enums::ReadDatePrivacySettings::ReadDatePrivacySettings(now) =
            functions::get_read_date_privacy_settings(client_id)
                .await
                .map_err(public_error)?;
        Ok(PrivacySetting {
            key: PrivacyKey::ReadReceipts,
            audience: if now.show_read_date {
                Audience::Everyone
            } else {
                Audience::Nobody
            },
            choices: vec![Audience::Everyone, Audience::Nobody],
            always: Vec::new(),
            never: Vec::new(),
            names_always: false,
            names_never: false,
            also: String::new(),
            note: "The time at which you read a message in a private chat. That it was read \
                   shows all the same, unless ghost mode is on. Without it you do not see \
                   others' times either."
                .into(),
        })
    }

    async fn first_messages(&self, client_id: i32) -> Result<PrivacySetting, String> {
        let enums::NewChatPrivacySettings::NewChatPrivacySettings(now) =
            functions::get_new_chat_privacy_settings(client_id)
                .await
                .map_err(public_error)?;
        let may = matches!(
            functions::get_option("can_set_new_chat_privacy_settings".into(), client_id).await,
            Ok(enums::OptionValue::Boolean(may)) if may.value
        );
        Ok(PrivacySetting {
            key: PrivacyKey::Messages,
            audience: if now.allow_new_chats_from_unknown_users {
                Audience::Everyone
            } else {
                Audience::Contacts
            },
            choices: if may {
                vec![Audience::Everyone, Audience::Contacts]
            } else {
                Vec::new()
            },
            always: Vec::new(),
            never: Vec::new(),
            names_always: false,
            names_never: false,
            also: String::new(),
            note: if may {
                "Contacts, and Premium accounts, when it is not everyone.".into()
            } else {
                "Telegram lets only Premium accounts change this.".into()
            },
        })
    }

    async fn is_premium(&self, client_id: i32) -> bool {
        matches!(
            functions::get_me(client_id).await,
            Ok(enums::User::User(me)) if me.is_premium
        )
    }

    pub async fn privacy(&self, id: &str) -> Result<Vec<PrivacySetting>, String> {
        let client_id = self.ready_client(id)?;
        let premium = self.is_premium(client_id).await;
        let mut settings = Vec::with_capacity(RULED.len() + 3);
        for (key, setting) in RULED {
            settings.push(self.ruled(client_id, key, setting, premium).await?);
        }
        settings.push(
            self.ruled(client_id, PrivacyKey::Voice, VOICE, premium)
                .await?,
        );
        settings.push(self.first_messages(client_id).await?);
        settings.push(self.read_times(client_id).await?);
        Ok(settings)
    }

    pub async fn set_privacy(
        &self,
        id: &str,
        key: PrivacyKey,
        rule: PrivacyRule,
    ) -> Result<PrivacySetting, String> {
        let client_id = self.ready_client(id)?;
        let not_offered = || Err("Telegram does not offer this choice".to_owned());
        match key {
            PrivacyKey::ReadReceipts => {
                if rule.audience == Audience::Contacts {
                    return not_offered();
                }
                functions::set_read_date_privacy_settings(
                    types::ReadDatePrivacySettings {
                        show_read_date: rule.audience == Audience::Everyone,
                    },
                    client_id,
                )
                .await
                .map_err(refusal)?;
                self.read_times(client_id).await
            }
            PrivacyKey::Messages => {
                if rule.audience == Audience::Nobody {
                    return not_offered();
                }
                let enums::NewChatPrivacySettings::NewChatPrivacySettings(now) =
                    functions::get_new_chat_privacy_settings(client_id)
                        .await
                        .map_err(public_error)?;
                functions::set_new_chat_privacy_settings(
                    types::NewChatPrivacySettings {
                        allow_new_chats_from_unknown_users: rule.audience == Audience::Everyone,
                        ..now
                    },
                    client_id,
                )
                .await
                .map_err(refusal)?;
                self.first_messages(client_id).await
            }
            key => {
                let Some(setting) = td_setting(key) else {
                    return Err("Telegram has no such setting".into());
                };
                let premium = self.is_premium(client_id).await;
                if !choices(key, premium).contains(&rule.audience) {
                    return not_offered();
                }
                let now = self.setting_parts(client_id, setting.clone()).await?;
                let next = Parts {
                    audience: rule.audience,
                    always: ids(&rule.always)?,
                    never: ids(&rule.never)?,
                    rest: now.rest,
                };
                functions::set_user_privacy_setting_rules(
                    setting.clone(),
                    types::UserPrivacySettingRules { rules: rules(next) },
                    client_id,
                )
                .await
                .map_err(refusal)?;
                self.ruled(client_id, key, setting, premium).await
            }
        }
    }

    /// The blocked people, newest first, and channels among them.
    pub async fn blocked(&self, id: &str, from: Option<&str>) -> Result<BlockedPage, String> {
        let client_id = self.ready_client(id)?;
        let offset: i32 = from.and_then(|from| from.parse().ok()).unwrap_or(0);
        let enums::MessageSenders::MessageSenders(page) = functions::get_blocked_message_senders(
            enums::BlockList::Main,
            offset,
            BLOCKED_PAGE,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let count = page.senders.len() as i32;
        let mut blocked = Vec::with_capacity(page.senders.len());
        for sender in page.senders {
            match sender {
                enums::MessageSender::User(user) => {
                    blocked.extend(self.named_users(client_id, &[user.user_id]).await);
                }
                enums::MessageSender::Chat(chat) => {
                    let title = match functions::get_chat(chat.chat_id, client_id).await {
                        Ok(enums::Chat::Chat(chat)) => chat.title,
                        Err(_) => "A channel".into(),
                    };
                    blocked.push(Named {
                        user: chat_ref(chat.chat_id),
                        name: title,
                    });
                }
            }
        }
        let next = offset + count;
        Ok(BlockedPage {
            blocked,
            next: (count > 0 && next < page.total_count).then(|| next.to_string()),
        })
    }

    pub async fn unblock(&self, id: &str, user: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let sender = match (user_id(user), user.strip_prefix("chat:")) {
            (Some(user_id), _) => enums::MessageSender::User(types::MessageSenderUser { user_id }),
            (None, Some(chat)) => enums::MessageSender::Chat(types::MessageSenderChat {
                chat_id: chat.parse().map_err(|_| "No such person")?,
            }),
            _ => return Err("No such person".into()),
        };
        functions::set_message_sender_block_list(sender, None, client_id)
            .await
            .map(drop)
            .map_err(refusal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allow(users: &[i64]) -> Rule {
        Rule::AllowUsers(types::UserPrivacySettingRuleAllowUsers {
            user_ids: users.to_vec(),
        })
    }

    fn members(chats: &[i64]) -> Rule {
        Rule::RestrictChatMembers(types::UserPrivacySettingRuleRestrictChatMembers {
            chat_ids: chats.to_vec(),
        })
    }

    #[test]
    fn rules_come_apart_and_together_the_same() {
        let all = vec![
            allow(&[5]),
            members(&[-7, -8]),
            Rule::AllowPremiumUsers,
            Rule::AllowContacts,
            Rule::RestrictAll,
        ];
        let apart = parts(all.clone());
        assert_eq!(apart.audience, Audience::Contacts);
        assert_eq!(apart.always, [5]);
        assert_eq!(apart.rest.len(), 2);
        assert_eq!(rules(apart), all);
        assert_eq!(parts(vec![Rule::AllowAll]).audience, Audience::Everyone);
        assert_eq!(parts(vec![Rule::RestrictAll]).audience, Audience::Nobody);
        assert_eq!(parts(Vec::new()).audience, Audience::Nobody);
    }

    #[test]
    fn what_cannot_be_shown_is_told() {
        let text = also(&[members(&[-7, -8]), Rule::AllowPremiumUsers]);
        assert!(
            text.contains("not allowed: the members of 2 groups"),
            "{text}"
        );
        assert!(text.contains("allowed: Premium accounts"), "{text}");
        assert!(also(&[]).is_empty());
    }

    #[test]
    fn premium_only_settings_offer_nothing_and_say_why() {
        assert!(choices(PrivacyKey::Voice, false).is_empty());
        assert!(note(PrivacyKey::Voice, false).contains("Premium"));
        assert_eq!(choices(PrivacyKey::Voice, true).len(), 3);
        assert!(!choices(PrivacyKey::FoundByNumber, true).contains(&Audience::Nobody));
    }

    #[test]
    fn nobody_is_left_out_silently() {
        assert_eq!(ids(&["user:7".into()]), Ok(vec![7]));
        assert!(ids(&["user:7".into(), "chat:-8".into()]).is_err());
    }
}
