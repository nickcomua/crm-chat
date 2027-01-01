//! People, stories and posts as www.instagram.com's search box, profile
//! page, follow requests and stories viewer load them (`api.rs` names the
//! queries). Every call here is one tap of the person's.
//!
//! Stories are read only: the viewer's `PolarisAPIReelSeenMutation` and
//! `PolarisAPIForceStorySeenMutation` are never sent, and loading a
//! story's media from the CDN tells its author nothing, so a story is
//! seen unseen.

use crate::api::{self, IgUser, MediaItem};
use crate::{Client, Error};

/// What a relation change asks of Instagram.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relate {
    Follow,
    /// Unfollows, or takes a follow request back.
    Unfollow,
    /// Lets someone who asked follow this account.
    Approve,
    /// Turns down someone who asked to follow this account.
    Ignore,
    /// They can neither write to this account nor see it, and are not told.
    Block,
    Unblock,
}

/// A page of someone's posts and where the next starts.
#[derive(Debug, Clone, Default)]
pub struct Posts {
    pub posts: Vec<MediaItem>,
    pub next: Option<String>,
}

/// How many posts the profile's grid loads at a time.
pub const POST_PAGE: u32 = 12;

impl Client {
    /// The people the search box finds, the best first.
    pub async fn find_people(&self, query: &str) -> Result<Vec<IgUser>, Error> {
        let data: api::TopsearchResponse = self
            .graphql(
                api::TOPSEARCH,
                &api::TopsearchVariables {
                    data: api::TopsearchData {
                        context: "blended",
                        include_reel: "true",
                        query,
                        rank_token: "",
                        search_session_id: "",
                        search_surface: "web_top_search",
                    },
                },
            )
            .await?;
        Ok(data
            .found
            .map(|found| found.users.into_iter().map(|ranked| ranked.user).collect())
            .unwrap_or_default())
    }

    /// Someone as their card shows them, with what this account is to them.
    pub async fn person(&self, user: &str) -> Result<IgUser, Error> {
        let data: api::HoverCardResponse = self
            .graphql(api::HOVER_CARD, &api::HoverCardVariables { user_id: user })
            .await?;
        data.xig_user_by_igid_v2
            .map(|card| card.user_dict)
            .ok_or_else(|| Error::Protocol(format!("Instagram has no user {user}")))
    }

    /// Someone's bio, which only their profile page has; "" when they have
    /// none.
    pub async fn bio(&self, user: &str) -> Result<String, Error> {
        let data: api::ProfilePageResponse = self
            .graphql(
                api::PROFILE_PAGE,
                &api::ProfilePageVariables {
                    enable_integrity_filters: true,
                    id: user,
                    render_surface: "PROFILE",
                    ..Default::default()
                },
            )
            .await?;
        let user = data
            .user
            .ok_or_else(|| Error::Protocol("Instagram's profile page has no user".into()))?;
        // Named, if only as "": left out, it is not known to be empty.
        user.biography
            .ok_or_else(|| Error::Protocol("Instagram's profile page names no bio".into()))
    }

    /// Follows, unfollows, or answers a follow request.
    pub async fn relate(&self, user: &str, how: Relate) -> Result<(), Error> {
        let follow = |operation| async move {
            let _: serde_json::Value = self
                .graphql(
                    operation,
                    &api::FollowVariables {
                        container_module: "profile",
                        nav_chain: "",
                        target_user_id: user,
                    },
                )
                .await?;
            Ok::<_, Error>(())
        };
        let answer = |operation| async move {
            let _: serde_json::Value = self
                .graphql(
                    operation,
                    &api::TargetUserVariables {
                        target_user_id: user,
                    },
                )
                .await?;
            Ok::<_, Error>(())
        };
        match how {
            Relate::Follow => follow(api::FOLLOW).await,
            Relate::Unfollow => follow(api::UNFOLLOW).await,
            Relate::Approve => answer(api::APPROVE_FOLLOW).await,
            Relate::Ignore => answer(api::IGNORE_FOLLOW).await,
            Relate::Unblock => answer(api::UNBLOCK).await,
            Relate::Block => {
                let asked = api::BlockVariables {
                    target_user_id: user,
                    surface: None,
                    is_auto_block_enabled: false,
                };
                let _: serde_json::Value = self.graphql(api::BLOCK, &asked).await?;
                Ok(())
            }
        }
    }

    /// Those who asked to follow this account, as the activity feed's
    /// follow requests list them.
    pub async fn follow_requests(&self) -> Result<Vec<IgUser>, Error> {
        let data: api::FollowRequestsResponse = self
            .graphql(
                api::FOLLOW_REQUESTS,
                &api::FollowRequestsVariables {
                    _request_data: serde_json::Map::new(),
                    first: 10,
                },
            )
            .await?;
        Ok(data
            .xdt_friendships_pending_users
            .map(|pending| pending.users.edges.into_iter().map(|e| e.node).collect())
            .unwrap_or_default())
    }

    /// Whom this account sees stories of, as the home page's tray lists
    /// them.
    pub async fn story_tray(&self) -> Result<Vec<api::Reel>, Error> {
        let data: api::StoryTrayResponse = self
            .graphql(
                api::STORY_TRAY,
                &api::StoryTrayVariables {
                    data: api::StoryTrayData {
                        is_following_feed: false,
                        reason: "web_home",
                    },
                },
            )
            .await?;
        Ok(data.tray.map(|tray| tray.tray).unwrap_or_default())
    }

    /// Someone's stories now, oldest first; none when they have none.
    pub async fn stories(&self, user: &str) -> Result<Vec<MediaItem>, Error> {
        let data: api::StoriesResponse = self
            .graphql(
                api::STORIES,
                &api::StoriesVariables {
                    media_id: None,
                    reel_ids_arr: [user],
                    community_notes: false,
                    legal_report: false,
                },
            )
            .await?;
        Ok(data
            .reels
            .into_iter()
            .flat_map(|reels| reels.reels_media)
            .filter(|reel| reel.user.pk == user)
            .flat_map(|reel| reel.items)
            .collect())
    }

    /// A page of the posts on `username`'s profile, newest first.
    pub async fn posts(&self, username: &str, after: Option<&str>) -> Result<Posts, Error> {
        let data: api::ProfilePostsResponse = self
            .graphql(
                api::PROFILE_POSTS,
                &api::ProfilePostsVariables {
                    after,
                    before: None,
                    data: api::ProfilePostsData {
                        count: POST_PAGE,
                        include_reel_media_seen_timestamp: true,
                        include_relationship_info: true,
                        latest_besties_reel_media: true,
                        latest_reel_media: true,
                    },
                    first: POST_PAGE,
                    last: None,
                    username,
                    product_tags: false,
                    links_in_media: false,
                    multi_caption: false,
                    short_drama: false,
                    view_count: false,
                    crawler: false,
                    threads_comments: false,
                    reco_debug: false,
                },
            )
            .await?;
        let Some(connection) = data.posts else {
            return Ok(Posts::default());
        };
        let next = connection
            .page_info
            .filter(|page| page.has_next_page)
            .and_then(|page| page.end_cursor);
        Ok(Posts {
            posts: connection.edges.into_iter().map(|edge| edge.node).collect(),
            next,
        })
    }
}

impl Client {
    /// Answers `user`'s story `story` (its media pk) in a DM, with `text`
    /// or a reaction `emoji`; answers the message's id and its time in
    /// milliseconds. Nothing here marks the story seen.
    pub async fn reply_to_story(
        &self,
        user: &str,
        story: &str,
        text: Option<&str>,
        emoji: Option<&str>,
    ) -> Result<(String, i64), Error> {
        let otid = crate::client::offline_threading_id();
        let media_id = format!("{story}_{user}");
        let data: api::StoryReplyResponse = self
            .graphql(
                api::STORY_REPLY,
                &api::StoryReplyVariables {
                    data: api::StoryReplyData {
                        is_shh_mode: false,
                        media_id: &media_id,
                        reaction_emoji: emoji,
                        reel_id: user,
                        sampled: false,
                        share_client_context: &otid,
                        text: text.map(|text| api::SensitiveString {
                            sensitive_string_value: text,
                        }),
                    },
                    send_data: api::StoryReplySendData {
                        forwarded_from_thread_id: None,
                        is_forwarded_from_own_message: None,
                        offline_threading_id: &otid,
                        recipient_users: Some(serde_json::json!([user]).to_string()),
                        thread_id: None,
                    },
                },
            )
            .await?;
        let sent = data
            .direct_story_share_reply_with_slide_message_response
            .ok_or_else(|| Error::Protocol("Instagram did not take the answer".into()))?;
        Ok((
            sent.message_id,
            sent.timestamp_ms.parse().unwrap_or_default(),
        ))
    }
}
