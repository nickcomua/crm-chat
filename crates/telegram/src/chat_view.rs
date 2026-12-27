//! What the open chat asks Telegram for (`crm_chat_network::chat_view`):
//! the unread mentions and reactions, whom a message can name, who reacted,
//! the double tap's reaction, files read while they come, saved and found
//! GIFs, and the message a reply answers.

use std::io::{Read, Seek, SeekFrom};
use std::time::{Duration, Instant};

use crm_chat_core::{
    GifItem, GifPage, MediaKind, Mentionable, Quote, Reactor, ReactorPage, UnseenKind, VideoQuality,
};
use crm_chat_network::FilePiece;
use tdlib_rs::enums::{self, MessageContent, TextEntityType};
use tdlib_rs::{functions, types};

use crate::actions::reaction_emoji;
use crate::rt::blocking;
use crate::{
    chat_tdlib_id, enrich, media, message_from_td, public_error, rich, schedule, sender_ref,
    stickers, threads, Client, Message, SendOptions,
};

/// How many unseen messages are listed at most, as Telegram's apps ask.
const UNSEEN: i32 = 100;

/// People named while typing.
const NAMED: i32 = 20;

/// Hashtags offered while typing.
const TAGS: i32 = 20;

/// People on a page of who reacted.
const REACTORS: i32 = 50;

/// Before Telegram said which reaction the account's double tap gives.
const FIRST_QUICK: &str = "❤";

/// A player's file goes before anything else TDLib downloads.
const PLAYED_FIRST: i32 = 32;

/// How long a player waits for a piece to come before it is told of a
/// failure; it asks again.
const PIECE_WAIT: Duration = Duration::from_secs(30);

/// Before TDLib is asked again for a place it does not fetch.
const ASK_AGAIN: Duration = Duration::from_secs(1);

/// How far past the place played the file is fetched. Not to its end: a
/// video closed after a minute is not downloaded whole.
const AHEAD: i64 = 16 * 1024 * 1024;

/// The most bytes one piece has.
const PIECE: u64 = 4 * 1024 * 1024;

fn message_id(message: &str) -> Result<i64, String> {
    message
        .parse()
        .map_err(|_| "message id is not a Telegram id".to_owned())
}

/// The part of `text` a quote names, with the formatting Telegram allows in
/// one. `None` when the message has no such words: Telegram would refuse it.
fn quoted(text: &types::FormattedText, quote: &Quote) -> Option<types::InputTextQuote> {
    let wanted: Vec<u16> = quote.text.encode_utf16().collect();
    let all: Vec<u16> = text.text.encode_utf16().collect();
    if wanted.is_empty() {
        return None;
    }
    let is_at = |at: usize| all.get(at..at + wanted.len()) == Some(&wanted[..]);
    let near = usize::try_from(quote.position).unwrap_or(0);
    // The nearest place with these words, when the text moved a little.
    let start = (0..all.len())
        .filter(|at| is_at(*at))
        .min_by_key(|at| at.abs_diff(near))?;
    let (from, to) = (start as i32, (start + wanted.len()) as i32);
    let entities = text
        .entities
        .iter()
        .filter(|entity| {
            matches!(
                entity.r#type,
                TextEntityType::Bold
                    | TextEntityType::Italic
                    | TextEntityType::Underline
                    | TextEntityType::Strikethrough
                    | TextEntityType::Spoiler
                    | TextEntityType::CustomEmoji(_)
            )
        })
        .filter_map(|entity| {
            let start = entity.offset.max(from);
            let end = (entity.offset + entity.length).min(to);
            (start < end).then(|| types::TextEntity {
                offset: start - from,
                length: end - start,
                r#type: entity.r#type.clone(),
            })
        })
        .collect();
    Some(types::InputTextQuote {
        text: types::FormattedText {
            text: quote.text.clone(),
            entities,
        },
        rich_texts: Vec::new(),
        position: from,
    })
}

/// A name inside `[name](link)`: its brackets would end it early.
fn link_name(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c => c,
        })
        .collect()
}

fn gif_of(id: String, animation: &types::Animation) -> GifItem {
    let media = media::animation(animation, &media::no_caption());
    GifItem {
        id,
        file_id: media.file_id,
        thumb_file_id: stickers::still(animation.thumbnail.as_ref()),
        mini: media.mini,
        mime: media.mime,
        width: media.width,
        height: media.height,
        duration: media.duration,
        size: media.size,
    }
}

/// A found GIF's place in its search: `query:<query id>:<result id>`.
fn found_id(id: &str) -> Option<(i64, String)> {
    let (query, result) = id.strip_prefix("query:")?.split_once(':')?;
    Some((query.parse().ok()?, result.to_owned()))
}

/// The bytes a file has here from `offset` on, and whether TDLib is
/// fetching it there now.
fn here(file: &types::File, offset: i64) -> (i64, bool) {
    let local = &file.local;
    if local.is_downloading_completed {
        return ((file.size - offset).max(0), true);
    }
    let end = local.download_offset + local.downloaded_prefix_size;
    let inside = offset >= local.download_offset && offset <= end;
    (
        if inside { end - offset } else { 0 },
        inside && local.is_downloading_active,
    )
}

/// A piece of a file that is whole on disk.
async fn kept_piece(
    path: std::path::PathBuf,
    offset: u64,
    length: u64,
) -> Result<FilePiece, String> {
    blocking(move || -> std::io::Result<FilePiece> {
        let mut file = std::fs::File::open(path)?;
        let total = file.metadata()?.len();
        let mut bytes = Vec::new();
        if offset < total {
            file.seek(SeekFrom::Start(offset))?;
            file.take(length).read_to_end(&mut bytes)?;
        }
        Ok(FilePiece { bytes, total })
    })
    .await
    .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())
}

impl Client {
    /// The message a reply answers, for `sendMessage`: in this chat or, by
    /// `options.reply_chat`, in another, and maybe only a part of it.
    pub(crate) async fn reply_target(
        &self,
        id: &str,
        chat_id: &str,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Option<enums::InputMessageReplyTo>, String> {
        let Some(answered) = reply_to.filter(|id| !id.is_empty()) else {
            return Ok(None);
        };
        let message_id = message_id(answered)?;
        let client_id = self.ready_client(id)?;
        let here = chat_tdlib_id(id, chat_id)?;
        let there = match &options.reply_chat {
            Some(chat) => chat_tdlib_id(id, chat)?,
            None => here,
        };
        let mut quote = None;
        if let Some(asked) = &options.quote {
            if let Ok(enums::Message::Message(message)) =
                functions::get_message(there, message_id, client_id).await
            {
                quote = rich::formatted(&message.content).and_then(|text| quoted(text, asked));
            }
        }
        Ok(Some(if there == here {
            enums::InputMessageReplyTo::Message(types::InputMessageReplyToMessage {
                message_id,
                quote,
                checklist_task_id: 0,
                poll_option_id: String::new(),
            })
        } else {
            enums::InputMessageReplyTo::ExternalMessage(types::InputMessageReplyToExternalMessage {
                chat_id: there,
                message_id,
                quote,
                checklist_task_id: 0,
                poll_option_id: String::new(),
            })
        }))
    }

    pub async fn unseen(
        &self,
        id: &str,
        chat_id: &str,
        kind: UnseenKind,
    ) -> Result<Vec<String>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let filter = match kind {
            UnseenKind::Mention => enums::SearchMessagesFilter::UnreadMention,
            UnseenKind::Reaction => enums::SearchMessagesFilter::UnreadReaction,
        };
        let enums::FoundChatMessages::FoundChatMessages(found) = functions::search_chat_messages(
            td_chat_id,
            threads::topic_of(chat_id),
            String::new(),
            None,
            0,
            0,
            UNSEEN,
            Some(filter),
            client_id,
        )
        .await
        .map_err(public_error)?;
        let newest_first = found.messages.iter().map(|m| m.id.to_string());
        Ok(newest_first.rev().collect())
    }

    pub async fn see_all(&self, id: &str, chat_id: &str, kind: UnseenKind) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let chat = chat_tdlib_id(id, chat_id)?;
        let topic = match threads::topic_of(chat_id) {
            Some(enums::MessageTopic::Forum(topic)) => Some(topic.forum_topic_id),
            _ => None,
        };
        let seen = async {
            match (kind, topic) {
                (UnseenKind::Mention, None) => {
                    functions::read_all_chat_mentions(chat, client_id).await
                }
                (UnseenKind::Mention, Some(topic)) => {
                    functions::read_all_forum_topic_mentions(chat, topic, client_id).await
                }
                (UnseenKind::Reaction, None) => {
                    functions::read_all_chat_reactions(chat, client_id).await
                }
                (UnseenKind::Reaction, Some(topic)) => {
                    functions::read_all_forum_topic_reactions(chat, topic, client_id).await
                }
            }
            .map_err(public_error)
        };
        let told = self.telling(id, chat_id, client_id, seen);
        told.await.map(drop)
    }

    /// A group's people for a mention, as Telegram ranks them; its bots too.
    pub async fn mentionable(
        &self,
        id: &str,
        chat_id: &str,
        query: &str,
    ) -> Result<Vec<Mentionable>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Chat::Chat(chat) = functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        // In a private chat there is nobody to call, and a channel does
        // not say who is in it.
        if !matches!(
            &chat.r#type,
            enums::ChatType::BasicGroup(_)
                | enums::ChatType::Supergroup(types::ChatTypeSupergroup {
                    is_channel: false,
                    ..
                })
        ) {
            return Ok(Vec::new());
        }
        let filter = enums::ChatMembersFilter::Mention(types::ChatMembersFilterMention {
            topic_id: threads::topic_of(chat_id),
        });
        let enums::ChatMembers::ChatMembers(found) = functions::search_chat_members(
            td_chat_id,
            query.trim().to_owned(),
            NAMED,
            Some(filter),
            client_id,
        )
        .await
        .map_err(public_error)?;
        let me = self.me_id(client_id).await;
        let mut people = Vec::new();
        for member in found.members {
            let enums::MessageSender::User(sender) = member.member_id else {
                continue;
            };
            if sender.user_id == me
                || matches!(
                    member.status,
                    enums::ChatMemberStatus::Left | enums::ChatMemberStatus::Banned(_)
                )
            {
                continue;
            }
            if let Ok(enums::User::User(user)) =
                functions::get_user(sender.user_id, client_id).await
            {
                people.push(named(&user));
            }
        }
        Ok(people)
    }

    pub async fn hashtags(&self, id: &str, prefix: &str) -> Result<Vec<String>, String> {
        let client_id = self.ready_client(id)?;
        let enums::Hashtags::Hashtags(found) =
            functions::search_hashtags(prefix.to_owned(), TAGS, client_id)
                .await
                .map_err(public_error)?;
        Ok(found.hashtags)
    }

    pub async fn who_reacted(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
        emoji: Option<&str>,
        from: Option<&str>,
    ) -> Result<ReactorPage, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let kind = emoji.filter(|emoji| !emoji.is_empty()).map(|emoji| {
            enums::ReactionType::Emoji(types::ReactionTypeEmoji {
                emoji: reaction_emoji(emoji),
            })
        });
        let enums::AddedReactions::AddedReactions(page) = functions::get_message_added_reactions(
            td_chat_id,
            message_id(message)?,
            kind,
            from.unwrap_or_default().to_owned(),
            REACTORS,
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut names = enrich::Names::default();
        let mut people = Vec::new();
        for added in page.reactions {
            let (emoji, custom) = match added.r#type {
                enums::ReactionType::Emoji(emoji) => (emoji.emoji, None),
                enums::ReactionType::CustomEmoji(custom) => {
                    (String::new(), Some(custom.custom_emoji_id.to_string()))
                }
                enums::ReactionType::Paid => ("⭐".to_owned(), None),
            };
            let reference = sender_ref(&added.sender_id);
            let photo = match &added.sender_id {
                enums::MessageSender::User(user) => {
                    match functions::get_user(user.user_id, client_id).await {
                        Ok(enums::User::User(user)) => user.profile_photo.map(|p| p.small.id),
                        Err(_) => None,
                    }
                }
                enums::MessageSender::Chat(chat) => {
                    match functions::get_chat(chat.chat_id, client_id).await {
                        Ok(enums::Chat::Chat(chat)) => chat.photo.map(|photo| photo.small.id),
                        Err(_) => None,
                    }
                }
            };
            people.push(Reactor {
                name: names.of(&reference, client_id).await,
                id: reference,
                photo,
                emoji,
                custom,
                date: added.date,
            });
        }
        Ok(ReactorPage {
            total: page.total_count,
            people,
            next: Some(page.next_offset).filter(|next| !next.is_empty()),
        })
    }

    /// As Telegram last said (`updateDefaultReactionType`).
    pub async fn quick_reaction(&self, id: &str) -> Result<String, String> {
        let client_id = self.ready_client(id)?;
        let quick = self.shared.quick.lock().expect("quick");
        Ok(quick
            .get(&client_id)
            .cloned()
            .unwrap_or_else(|| FIRST_QUICK.to_owned()))
    }

    pub async fn set_quick_reaction(&self, id: &str, emoji: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let emoji = reaction_emoji(emoji);
        functions::set_default_reaction_type(
            enums::ReactionType::Emoji(types::ReactionTypeEmoji {
                emoji: emoji.clone(),
            }),
            client_id,
        )
        .await
        .map_err(public_error)?;
        let mut quick = self.shared.quick.lock().expect("quick");
        quick.insert(client_id, emoji);
        Ok(())
    }

    /// A piece of a file, fetched from where it starts and on from there
    /// (`AHEAD`): what a player asks for next is on its way before it asks.
    pub async fn file_piece(
        &self,
        id: &str,
        file_id: i32,
        offset: u64,
        length: u64,
    ) -> Result<FilePiece, String> {
        let client_id = self.ready_client(id)?;
        if file_id < 0 {
            // A file this client keeps itself (`kept.rs`): a downloaded
            // link's video, a secret or deleted message's media. TDLib knows
            // none of them.
            crate::valid_account_id(id)?;
            let path = crate::kept::file_path(&self.root, id, file_id);
            return kept_piece(path, offset, length.min(PIECE)).await;
        }
        let from = i64::try_from(offset).map_err(|_| "no such place in the file".to_owned())?;
        let wanted = i64::try_from(length.min(PIECE)).unwrap_or(i64::MAX);
        let started = Instant::now();
        let mut asked: Option<Instant> = None;
        loop {
            let enums::File::File(file) = functions::get_file(file_id, client_id)
                .await
                .map_err(public_error)?;
            let total = if file.size > 0 {
                file.size
            } else {
                file.expected_size
            };
            let left = (total - from).max(0);
            if left == 0 && total > 0 {
                return Ok(FilePiece {
                    bytes: Vec::new(),
                    total: total as u64,
                });
            }
            let (ready, coming) = here(&file, from);
            if ready >= wanted.min(left) && ready > 0 {
                let path = file.local.path.clone();
                let count = wanted.min(ready) as u64;
                let bytes = blocking(move || -> std::io::Result<Vec<u8>> {
                    let mut file = std::fs::File::open(path)?;
                    file.seek(SeekFrom::Start(offset))?;
                    let mut bytes = Vec::with_capacity(count as usize);
                    file.take(count).read_to_end(&mut bytes)?;
                    Ok(bytes)
                })
                .await
                .map_err(|_| "FILE_NOT_DOWNLOADED".to_owned())?;
                let next = from + bytes.len() as i64;
                if !file.local.is_downloading_completed
                    && next - file.local.download_offset > AHEAD / 2
                    && next < total
                {
                    // On from here, before the player comes to its end.
                    functions::download_file(file_id, PLAYED_FIRST, next, AHEAD, false, client_id)
                        .await
                        .map_err(public_error)?;
                }
                return Ok(FilePiece {
                    bytes,
                    total: total as u64,
                });
            }
            if !coming && asked.is_none_or(|at| at.elapsed() > ASK_AGAIN) {
                asked = Some(Instant::now());
                functions::download_file(file_id, PLAYED_FIRST, from, AHEAD, false, client_id)
                    .await
                    .map_err(public_error)?;
            }
            if started.elapsed() > PIECE_WAIT {
                return Err("FILE_NOT_DOWNLOADED".to_owned());
            }
            crate::rt::sleep(Duration::from_millis(40)).await;
        }
    }

    pub async fn stop_streaming(&self, id: &str, file_id: i32) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        if file_id < 0 {
            return Ok(());
        }
        functions::cancel_download_file(file_id, false, client_id)
            .await
            .map_err(public_error)
    }

    pub async fn video_qualities(
        &self,
        id: &str,
        chat_id: &str,
        message: &str,
    ) -> Result<Vec<VideoQuality>, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Message::Message(message) =
            functions::get_message(td_chat_id, message_id(message)?, client_id)
                .await
                .map_err(public_error)?;
        let MessageContent::MessageVideo(video) = message.content else {
            return Ok(Vec::new());
        };
        Ok(qualities(&video))
    }

    pub async fn saved_gifs(&self, id: &str) -> Result<Vec<GifItem>, String> {
        let client_id = self.ready_client(id)?;
        let enums::Animations::Animations(saved) = functions::get_saved_animations(client_id)
            .await
            .map_err(public_error)?;
        let saved = saved.animations.iter();
        Ok(saved
            .map(|gif| gif_of(format!("file:{}", gif.animation.id), gif))
            .collect())
    }

    pub async fn save_gif(&self, id: &str, chat_id: &str, message: &str) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        let enums::Message::Message(message) =
            functions::get_message(td_chat_id, message_id(message)?, client_id)
                .await
                .map_err(public_error)?;
        let media = media::media_from_content(&message.content)
            .filter(|media| media.kind == MediaKind::Animation)
            .ok_or_else(|| "this message has no GIF".to_owned())?;
        let file = enums::InputFile::Id(types::InputFileId { id: media.file_id });
        functions::add_saved_animation(file, client_id)
            .await
            .map_err(public_error)
    }

    pub async fn unsave_gif(&self, id: &str, gif: &GifItem) -> Result<(), String> {
        let client_id = self.ready_client(id)?;
        let file = enums::InputFile::Id(types::InputFileId { id: gif.file_id });
        functions::remove_saved_animation(file, client_id)
            .await
            .map_err(public_error)
    }

    /// Asks the bot Telegram searches GIFs through (`@gif`), as its apps do.
    pub async fn search_gifs(
        &self,
        id: &str,
        query: &str,
        from: Option<&str>,
    ) -> Result<GifPage, String> {
        let client_id = self.ready_client(id)?;
        let bot = match functions::get_option("animation_search_bot_username".to_owned(), client_id)
            .await
        {
            Ok(enums::OptionValue::String(name)) if !name.value.is_empty() => name.value,
            _ => "gif".to_owned(),
        };
        let enums::Chat::Chat(bot) = functions::search_public_chat(bot, client_id)
            .await
            .map_err(public_error)?;
        let me = self.me_id(client_id).await;
        let enums::Chat::Chat(own) = functions::create_private_chat(me, false, client_id)
            .await
            .map_err(public_error)?;
        // A private chat's id is the user's.
        let enums::InlineQueryResults::InlineQueryResults(found) =
            functions::get_inline_query_results(
                bot.id,
                own.id,
                None,
                query.trim().to_owned(),
                from.unwrap_or_default().to_owned(),
                client_id,
            )
            .await
            .map_err(public_error)?;
        let query_id = found.inline_query_id;
        Ok(GifPage {
            gifs: found
                .results
                .iter()
                .filter_map(|result| match result {
                    enums::InlineQueryResult::Animation(gif) => Some(gif_of(
                        format!("query:{query_id}:{}", gif.id),
                        &gif.animation,
                    )),
                    _ => None,
                })
                .collect(),
            next: Some(found.next_offset).filter(|next| !next.is_empty()),
        })
    }

    /// Sends a GIF by its place in the search it was found by, or by its
    /// file when it is a saved one or that search is too old.
    pub async fn send_gif(
        &self,
        id: &str,
        chat_id: &str,
        gif: &GifItem,
        reply_to: Option<&str>,
        options: &SendOptions,
    ) -> Result<Message, String> {
        let client_id = self.ready_client(id)?;
        let td_chat_id = chat_tdlib_id(id, chat_id)?;
        functions::get_chat(td_chat_id, client_id)
            .await
            .map_err(public_error)?;
        let reply = self.reply_target(id, chat_id, reply_to, options).await?;
        let topic = threads::topic_of(chat_id);
        let found = match found_id(&gif.id) {
            Some((query, result)) => functions::send_inline_query_result_message(
                td_chat_id,
                topic.clone(),
                reply.clone(),
                schedule::send_options(options),
                query,
                result,
                true,
                client_id,
            )
            .await
            .ok(),
            None => None,
        };
        let enums::Message::Message(sent) = match found {
            Some(sent) => sent,
            None => {
                let content = enums::InputMessageContent::InputMessageAnimation(
                    types::InputMessageAnimation {
                        animation: types::InputAnimation {
                            animation: enums::InputFile::Id(types::InputFileId { id: gif.file_id }),
                            thumbnail: None,
                            added_sticker_file_ids: Vec::new(),
                            duration: gif.duration,
                            width: gif.width,
                            height: gif.height,
                        },
                        caption: Some(media::no_caption()),
                        show_caption_above_media: false,
                        has_spoiler: false,
                    },
                );
                functions::send_message(
                    td_chat_id,
                    topic,
                    reply,
                    schedule::send_options(options),
                    content,
                    client_id,
                )
                .await
                .map_err(public_error)?
            }
        };
        let mut sent = vec![message_from_td(sent)];
        enrich::enrich(&mut sent, td_chat_id, client_id).await;
        sent.pop().ok_or_else(|| "REQUEST_FAILED".to_owned())
    }
}

/// How a message names someone: by their username, or by a link to them.
fn named(user: &types::User) -> Mentionable {
    let name = format!("{} {}", user.first_name, user.last_name)
        .trim()
        .to_owned();
    let username = user
        .usernames
        .as_ref()
        .and_then(|names| names.active_usernames.first().cloned())
        .unwrap_or_default();
    Mentionable {
        user: format!("user:{}", user.id),
        photo: user.profile_photo.as_ref().map(|photo| photo.small.id),
        insert: if username.is_empty() {
            format!("[{}](tg://user?id={})", link_name(&name), user.id)
        } else {
            format!("@{username}")
        },
        name,
        username,
    }
}

/// The sizes of a video this webview may play, largest first: H.264 of each
/// height, or another codec where there is none; the video as sent among
/// them. None when it is the only one.
fn qualities(message: &types::MessageVideo) -> Vec<VideoQuality> {
    let video = &message.video;
    let size = |file: &types::File| {
        if file.size > 0 {
            file.size
        } else {
            file.expected_size
        }
    };
    let mut all = vec![VideoQuality {
        file_id: video.video.id,
        width: video.width,
        height: video.height,
        size: size(&video.video),
        mime: video.mime_type.clone(),
    }];
    let mut others: Vec<&types::AlternativeVideo> = message.alternative_videos.iter().collect();
    others.sort_by_key(|other| (std::cmp::Reverse(other.height), other.codec != "h264"));
    for other in others {
        if !all.iter().any(|known| known.height == other.height) {
            all.push(VideoQuality {
                file_id: other.video.id,
                width: other.width,
                height: other.height,
                size: size(&other.video),
                mime: "video/mp4".to_owned(),
            });
        }
    }
    all.sort_by_key(|quality| std::cmp::Reverse(quality.height));
    if all.len() == 1 {
        all.clear();
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str, entities: Vec<types::TextEntity>) -> types::FormattedText {
        types::FormattedText {
            text: text.into(),
            entities,
        }
    }

    fn quote(words: &str, position: i32) -> Quote {
        Quote {
            text: words.into(),
            position,
        }
    }

    #[test]
    fn a_quote_is_the_nearest_place_with_its_words_and_formatting() {
        let bold = |offset, length| types::TextEntity {
            offset,
            length,
            r#type: TextEntityType::Bold,
        };
        let link = types::TextEntity {
            offset: 0,
            length: 9,
            r#type: TextEntityType::Url,
        };
        let message = text("😀 tea or tea", vec![link, bold(8, 5)]);
        let second = quoted(&message, &quote("tea", 9)).expect("a quote");
        assert_eq!(second.position, 10);
        assert_eq!(second.text.entities, [bold(0, 3)]);
        let first = quoted(&message, &quote("tea", 3)).expect("a quote");
        assert_eq!((first.position, first.text.entities.len()), (3, 0));
        assert!(quoted(&message, &quote("coffee", 0)).is_none());
        assert!(quoted(&message, &quote("", 0)).is_none());
    }

    #[test]
    fn a_kept_file_is_given_by_pieces() {
        let path = std::env::temp_dir().join(format!("crm-chat-piece-{}", std::process::id()));
        std::fs::write(&path, b"0123456789").expect("file");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime");
        let piece = |offset, length| runtime.block_on(kept_piece(path.clone(), offset, length));
        assert_eq!(piece(2, 4).expect("a piece").bytes, b"2345");
        let last = piece(8, 4).expect("a piece");
        assert_eq!((last.bytes, last.total), (b"89".to_vec(), 10));
        // Past the end: only the size, which a player's server asks first.
        let end = piece(i64::MAX as u64, 1).expect("the size");
        assert_eq!((end.bytes.len(), end.total), (0, 10));
        std::fs::remove_file(&path).expect("cleanup");
        assert!(piece(0, 1).is_err());
    }

    #[test]
    fn a_found_gif_goes_by_its_search() {
        assert_eq!(found_id("query:12:a:b"), Some((12, "a:b".into())));
        assert_eq!(found_id("file:12"), None);
    }

    #[test]
    fn what_is_here_counts_from_the_place_asked_for() {
        let file: types::File = serde_json::from_value(serde_json::json!({
            "@type": "file", "id": 1, "size": 1000, "expected_size": 1000,
            "local": {"@type": "localFile", "path": "/x", "can_be_downloaded": true,
                "can_be_deleted": false, "is_downloading_active": true,
                "is_downloading_completed": false, "download_offset": 100,
                "downloaded_prefix_size": 50, "downloaded_size": 50},
            "remote": {"@type": "remoteFile", "id": "", "unique_id": "",
                "is_uploading_active": false, "is_uploading_completed": true, "uploaded_size": 1000}
        }))
        .expect("a file");
        assert_eq!(here(&file, 120), (30, true));
        assert_eq!(here(&file, 0), (0, false));
        assert_eq!(here(&file, 151), (0, false));
        let mut whole = file;
        whole.local.is_downloading_completed = true;
        assert_eq!(here(&whole, 900), (100, true));
    }

    #[test]
    fn a_name_in_a_link_keeps_the_link_whole() {
        assert_eq!(link_name("Ann [work]"), "Ann (work)");
    }
}
