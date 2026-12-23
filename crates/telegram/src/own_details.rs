//! The account's own name, username, birthday and colour (`ownDetails`).
//!
//! TDLib facts (td_api.tl): `setName` takes 1 to 64 characters and 0 to 64;
//! `setUsername` "" gives the username up; `setBirthdate` null removes it,
//! a year of 0 is no year; `setAccentColor` wants Telegram Premium for a
//! user, so without it the colours are shown and cannot be chosen.

use crm_chat_core::{Birthday, DetailChange, DetailKey, NameColour, OwnDetails};
use tdlib_rs::{enums, functions, types};

use crate::refusals::refusal;
use crate::{public_error, Client};

const NAME_LIMIT: u32 = 64;

/// Telegram's seven built-in accent colours, by their ids 0 to 6: its
/// clients draw them each in its own shades, these are this app's.
const COLOURS: [(&str, &str); 7] = [
    ("#cc5049", "#ff8e86"),
    ("#d67722", "#ffa357"),
    ("#955cdb", "#b18fff"),
    ("#40a920", "#4dd6bf"),
    ("#309eba", "#45e8d1"),
    ("#368ad1", "#7ac9ff"),
    ("#c7508b", "#ff7fd5"),
];

fn colours() -> Vec<NameColour> {
    COLOURS
        .iter()
        .enumerate()
        .map(|(id, (day, night))| NameColour {
            id: id.to_string(),
            day: vec![(*day).into()],
            night: vec![(*night).into()],
        })
        .collect()
}

fn details(user: types::User, birthdate: Option<types::Birthdate>) -> OwnDetails {
    let username = user
        .usernames
        .map(|names| names.editable_username)
        .unwrap_or_default();
    let mut can = vec![
        DetailKey::Name,
        DetailKey::LastName,
        DetailKey::Username,
        DetailKey::Birthday,
    ];
    if user.is_premium {
        can.push(DetailKey::Colour);
    }
    OwnDetails {
        name: user.first_name,
        last_name: user.last_name,
        link: if username.is_empty() {
            String::new()
        } else {
            format!("https://t.me/{username}")
        },
        username,
        number: if user.phone_number.is_empty() {
            String::new()
        } else {
            format!("+{}", user.phone_number.trim_start_matches('+'))
        },
        birthday: birthdate.and_then(|date| {
            Some(Birthday {
                day: u32::try_from(date.day).ok()?,
                month: u32::try_from(date.month).ok()?,
                year: (date.year > 0).then_some(date.year),
            })
        }),
        colour: user.accent_color_id.to_string(),
        colours: colours(),
        can,
        name_limit: Some(NAME_LIMIT),
        note: if user.is_premium {
            String::new()
        } else {
            "Telegram lets only Premium accounts change the colour of their name.".into()
        },
    }
}

impl Client {
    async fn own_user(&self, id: &str) -> Result<types::User, String> {
        let enums::User::User(user) = functions::get_me(self.ready_client(id)?)
            .await
            .map_err(public_error)?;
        Ok(user)
    }

    pub async fn own_details(&self, id: &str) -> Result<OwnDetails, String> {
        let user = self.own_user(id).await?;
        let enums::UserFullInfo::UserFullInfo(full) =
            functions::get_user_full_info(user.id, self.ready_client(id)?)
                .await
                .map_err(public_error)?;
        Ok(details(user, full.birthdate))
    }

    pub async fn change_details(
        &self,
        id: &str,
        change: DetailChange,
    ) -> Result<OwnDetails, String> {
        let client_id = self.ready_client(id)?;
        match change {
            DetailChange::Name { name, last_name } => {
                let (name, last_name) = (name.trim(), last_name.trim());
                if name.is_empty() {
                    return Err("A name is needed.".into());
                }
                if [name, last_name]
                    .iter()
                    .any(|part| part.chars().count() > NAME_LIMIT as usize)
                {
                    return Err(format!("A name has at most {NAME_LIMIT} characters."));
                }
                functions::set_name(name.into(), last_name.into(), client_id).await
            }
            DetailChange::Username { username } => {
                let username = username.trim().trim_start_matches('@');
                functions::set_username(username.into(), client_id).await
            }
            DetailChange::Birthday { birthday } => {
                let birthdate = match birthday {
                    Some(birthday) => {
                        birthday.check()?;
                        Some(types::Birthdate {
                            day: birthday.day as i32,
                            month: birthday.month as i32,
                            year: birthday.year.unwrap_or_default(),
                        })
                    }
                    None => None,
                };
                functions::set_birthdate(birthdate, client_id).await
            }
            DetailChange::Colour { colour } => {
                let colour: i32 = colour
                    .parse()
                    .ok()
                    .filter(|id| (0..COLOURS.len() as i32).contains(id))
                    .ok_or("No such colour")?;
                // The pattern of emoji behind it stays.
                let pattern = self.own_user(id).await?.background_custom_emoji_id;
                functions::set_accent_color(colour, pattern, client_id).await
            }
        }
        .map_err(refusal)?;
        self.own_details(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(premium: bool, username: &str) -> types::User {
        types::User {
            id: 1,
            first_name: "Ann".into(),
            last_name: "Example".into(),
            usernames: (!username.is_empty()).then(|| types::Usernames {
                editable_username: username.into(),
                ..types::Usernames::default()
            }),
            phone_number: "15550001111".into(),
            status: enums::UserStatus::Empty,
            profile_photo: None,
            accent_color_id: 5,
            background_custom_emoji_id: 0,
            upgraded_gift_colors: None,
            profile_accent_color_id: -1,
            profile_background_custom_emoji_id: 0,
            emoji_status: None,
            is_contact: false,
            is_mutual_contact: false,
            is_close_friend: false,
            verification_status: None,
            is_premium: premium,
            is_support: false,
            restriction_info: None,
            active_story_state: None,
            restricts_new_chats: false,
            paid_message_star_count: 0,
            have_access: true,
            r#type: enums::UserType::Regular,
            language_code: String::new(),
            added_to_attachment_menu: false,
        }
    }

    #[test]
    fn the_colour_is_shown_and_only_premium_chooses_one() {
        let plain = details(user(false, "ann_example"), None);
        assert_eq!(plain.colour, "5");
        assert_eq!(plain.colours.len(), 7);
        assert!(!plain.can.contains(&DetailKey::Colour) && plain.note.contains("Premium"));
        assert_eq!(plain.link, "https://t.me/ann_example");
        assert_eq!(plain.number, "+15550001111");
        let premium = details(user(true, ""), None);
        assert!(premium.can.contains(&DetailKey::Colour) && premium.note.is_empty());
        assert!(premium.link.is_empty() && premium.username.is_empty());
    }

    #[test]
    fn a_birthday_without_a_year_has_none() {
        let born = |year| {
            details(
                user(false, ""),
                Some(types::Birthdate {
                    day: 3,
                    month: 4,
                    year,
                }),
            )
            .birthday
            .and_then(|birthday| birthday.year)
        };
        assert_eq!(born(0), None);
        assert_eq!(born(1990), Some(1990));
    }
}
