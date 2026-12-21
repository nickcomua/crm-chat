//! People on Facebook as facebook.com's own pages ask for them: the search
//! results page (`SearchCometResultsInitialResultsQuery`, its people tab),
//! a profile's header (`ProfileCometHeaderQuery`, with its deferred action
//! bar), the friend requests page and its "sent requests" dialog, and the
//! friend buttons (`FriendingComet*Mutation`). The `doc_id`s, variables and
//! the inputs of the buttons are the web client's of 2026-12-21, read from
//! facebook.com's pages and their scripts (`FriendingCometFriendRequest*`,
//! `FriendingCometUnfriendMutation`); Comet adds `actor_id` and
//! `client_mutation_id` to every mutation's input (`RelayFBCometMutations`),
//! and so does this client.
//!
//! Reading tells nobody anything. A mutation is sent once, on the person's
//! tap only, and never again whatever becomes of it.

use std::sync::atomic::{AtomicU32, Ordering};

use serde::Deserialize;
use serde_json::{json, Value};

use crate::meta::graphql::{data_of, GraphQl, Operation};
use crate::{Client, Error};

/// The search results page, people tab.
pub const SEARCH: Operation = Operation {
    name: "SearchCometResultsInitialResultsQuery",
    doc_id: "40869598652654346",
};
/// A profile's header: name, photo; its deferred action bar says what this
/// account is to them.
pub const PROFILE_HEADER: Operation = Operation {
    name: "ProfileCometHeaderQuery",
    doc_id: "28579687685040726",
};
/// The friend requests page: those who asked this account.
pub const REQUESTS: Operation = Operation {
    name: "FriendingCometFriendRequestsRootQuery",
    doc_id: "28020143907666118",
};
/// The "sent requests" dialog: those this account asked.
pub const SENT_REQUESTS: Operation = Operation {
    name: "FriendingCometOutgoingRequestsDialogQuery",
    doc_id: "9355113201284242",
};
pub const SEND_REQUEST: Operation = Operation {
    name: "FriendingCometFriendRequestSendMutation",
    doc_id: "40863887286590881",
};
pub const CANCEL_REQUEST: Operation = Operation {
    name: "FriendingCometFriendRequestCancelMutation",
    doc_id: "24453541284254355",
};
pub const CONFIRM_REQUEST: Operation = Operation {
    name: "FriendingCometFriendRequestConfirmMutation",
    doc_id: "27351021931180810",
};
pub const DELETE_REQUEST: Operation = Operation {
    name: "FriendingCometFriendRequestDeleteMutation",
    doc_id: "27694540350183683",
};
pub const UNFRIEND: Operation = Operation {
    name: "FriendingCometUnfriendMutation",
    doc_id: "24028849793460009",
};

/// The queries the development tools may run: those that only read.
pub const READ_ONLY: [&Operation; 4] = [&SEARCH, &PROFILE_HEADER, &REQUESTS, &SENT_REQUESTS];

/// The device's pixel ratio the web page sends (`WebPixelRatio`).
const SCALE: u32 = 2;

/// What this account is to someone, as Facebook says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Friendship {
    AreFriends,
    CanRequest,
    CannotRequest,
    OutgoingRequest,
    IncomingRequest,
    /// Not said, or a state this client does not know.
    #[default]
    #[serde(other)]
    Unknown,
}

/// Someone on Facebook.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FbPerson {
    pub id: String,
    pub name: String,
    /// Their profile's address.
    pub url: String,
    /// Their profile picture: small in a list, large from the header.
    pub picture: Option<String>,
    pub friendship: Friendship,
}

/// What the friend buttons do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relate {
    /// "Add friend".
    Add,
    /// "Cancel request".
    Cancel,
    /// "Confirm" a request they sent.
    Confirm,
    /// "Delete" a request they sent.
    Delete,
    /// "Unfriend".
    Unfriend,
}

#[derive(Debug, Default, Deserialize)]
struct Picture {
    #[serde(default)]
    uri: String,
}

/// A user as the lists name them.
#[derive(Debug, Default, Deserialize)]
struct Listed {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    profile_url: Option<String>,
    #[serde(default)]
    profile_picture: Option<Picture>,
    #[serde(default)]
    friendship_status: Option<Friendship>,
}

impl Listed {
    fn person(self, otherwise: Friendship) -> FbPerson {
        FbPerson {
            id: self.id,
            name: self.name,
            url: self.url.or(self.profile_url).unwrap_or_default(),
            picture: self
                .profile_picture
                .map(|picture| picture.uri)
                .filter(|uri| !uri.is_empty()),
            friendship: self.friendship_status.unwrap_or(otherwise),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct Edges<T> {
    #[serde(default = "Vec::new")]
    edges: Vec<Edge<T>>,
}

#[derive(Debug, Deserialize)]
struct Edge<T> {
    node: Option<T>,
}

impl<T> Edges<T> {
    fn nodes(self) -> impl Iterator<Item = T> {
        self.edges.into_iter().filter_map(|edge| edge.node)
    }
}

/// Its own id for each mutation, as the page counts them.
static MUTATIONS: AtomicU32 = AtomicU32::new(1);

/// The people tab of the search results for `text`, as the web page asks
/// for its first page.
pub async fn find(graphql: &GraphQl, text: &str) -> Result<Vec<FbPerson>, Error> {
    #[derive(Deserialize)]
    struct Data {
        #[serde(rename = "serpResponse")]
        serp: Option<Serp>,
    }
    #[derive(Deserialize)]
    struct Serp {
        results: Results,
    }
    // Each result is an edge with its rendering beside its node.
    #[derive(Deserialize)]
    struct Results {
        #[serde(default)]
        edges: Vec<Value>,
    }
    #[derive(Deserialize)]
    struct Result_ {
        rendering_strategy: Option<Strategy>,
    }
    #[derive(Deserialize)]
    struct Strategy {
        view_model: Option<ViewModel>,
    }
    #[derive(Deserialize)]
    struct ViewModel {
        profile: Option<Profile>,
        #[serde(default)]
        ctas: Option<Ctas>,
    }
    #[derive(Deserialize)]
    struct Profile {
        #[serde(rename = "__typename", default)]
        typename: String,
        #[serde(flatten)]
        listed: Listed,
    }
    #[derive(Deserialize)]
    struct Ctas {
        #[serde(default)]
        primary: Vec<Cta>,
    }
    #[derive(Deserialize)]
    struct Cta {
        profile: Option<Listed>,
    }
    // The search results page's own session, made up for each search.
    let session = uuid::Uuid::new_v4().to_string();
    let variables = search_variables(text, &session);
    let data: Data = graphql.query(&SEARCH, &variables).await?;
    let Some(serp) = data.serp else {
        return Ok(Vec::new());
    };
    Ok(serp
        .results
        .edges
        .into_iter()
        .filter_map(|edge| serde_json::from_value::<Result_>(edge).ok())
        .filter_map(|edge| edge.rendering_strategy?.view_model)
        .filter_map(|model| {
            let profile = model.profile.filter(|p| p.typename == "User")?;
            let id = profile.listed.id.clone();
            // The "Add friend" button carries what this account is to them.
            let friendship = model
                .ctas
                .into_iter()
                .flat_map(|ctas| ctas.primary)
                .filter_map(|cta| cta.profile)
                .find(|button| button.id == id)
                .and_then(|button| button.friendship_status)
                .unwrap_or_default();
            Some(profile.listed.person(friendship))
        })
        .filter(|person| !person.id.is_empty())
        .collect())
}

/// The variables of the search results page's first query, its people tab,
/// as the web page sends them.
fn search_variables(text: &str, session: &str) -> Value {
    json!({
        "count": 5,
        "allow_streaming": false,
        "args": {
            "callsite": "COMET_GLOBAL_SEARCH",
            "config": {
                "exact_match": false,
                "high_confidence_config": null,
                "intercept_config": null,
                "sts_disambiguation": null,
                "watch_config": null
            },
            "context": { "bsid": session, "tsid": null },
            "experience": {
                "client_defined_experiences": ["ADS_PARALLEL_FETCH"],
                "encoded_server_defined_params": null,
                "fbid": null,
                "type": "PEOPLE_TAB"
            },
            "filters": [],
            "text": text
        },
        "cursor": null,
        "feedbackSource": 23,
        "fetch_filters": true,
        "renderLocation": "search_results_page",
        "scale": SCALE,
        "stream_initial_count": 0,
        "useDefaultActor": false,
        "__relay_internal__pv__SearchCometRelatedSearchThumbnailDesignrelayprovider": true,
        "__relay_internal__pv__GHLShouldChangeAdIdFieldNamerelayprovider": false,
        "__relay_internal__pv__GHLShouldChangeSponsoredDataFieldNamerelayprovider": false,
        "__relay_internal__pv__CometFeedStory_enable_reactor_facepilerelayprovider": false,
        "__relay_internal__pv__CometFeedStory_enable_post_permalink_white_space_clickrelayprovider": false,
        "__relay_internal__pv__CometUFICommentActionLinksRewriteEnabledrelayprovider": true,
        "__relay_internal__pv__IsWorkUserrelayprovider": false,
        "__relay_internal__pv__CometUFICommentAvatarStickerAnimatedImagerelayprovider": false,
        "__relay_internal__pv__CometUFICommentActionLinkStableIDsrelayprovider": false,
        "__relay_internal__pv__ShowWorkplaceAgentAttributionrelayprovider": false,
        "__relay_internal__pv__TestPilotShouldIncludeDemoAdUseCaserelayprovider": false,
        "__relay_internal__pv__FBReels_deprecate_short_form_video_context_gkrelayprovider": true,
        "__relay_internal__pv__CometUFI_dedicated_comment_routable_dialog_gkrelayprovider": true,
        "__relay_internal__pv__FBReels_enable_view_dubbed_audio_type_gkrelayprovider": true,
        "__relay_internal__pv__CometFeedShareMedia_shouldPrefetchShareImagerelayprovider": false,
        "__relay_internal__pv__CometImmersivePhotoCanUserDisable3DMotionrelayprovider": false,
        "__relay_internal__pv__WorkCometIsEmployeeGKProviderrelayprovider": false,
        "__relay_internal__pv__IsMergQAPollsrelayprovider": false,
        "__relay_internal__pv__FBReelsMediaFooter_comet_enable_reels_ads_gkrelayprovider": true,
        "__relay_internal__pv__CometUFIReactionsEnableShortNamerelayprovider": false,
        "__relay_internal__pv__CometUFICommentAutoTranslationTyperelayprovider": "ORIGINAL",
        "__relay_internal__pv__GeminiUFISaveToKnowledgeHubGKrelayprovider": false,
        "__relay_internal__pv__CometUFIShareActionMigrationrelayprovider": false,
        "__relay_internal__pv__CometUFISingleLineUFIrelayprovider": true,
        "__relay_internal__pv__relay_provider_comet_ufi_ssr_seo_deferrelayprovider": true,
        "__relay_internal__pv__FBReelsIFUTileContent_reelsIFUPlayOnHoverrelayprovider": true,
        "__relay_internal__pv__GroupsCometGYSJFeedItemHeightrelayprovider": 206,
        "__relay_internal__pv__StoriesShouldEnablePhotosensitiveContentWarningrelayprovider": true,
        "__relay_internal__pv__ShouldEnableBakedInTextStoriesrelayprovider": true,
        "__relay_internal__pv__StoriesShouldIncludeFbNotesrelayprovider": true
    })
}

/// Someone as their profile's header shows them, with their large picture
/// and what this account is to them (from the header's action bar, which
/// comes deferred after the rest).
pub async fn person(graphql: &GraphQl, me: &str, user: &str) -> Result<FbPerson, Error> {
    #[derive(Deserialize)]
    struct Data {
        user: Option<User>,
    }
    #[derive(Deserialize)]
    struct User {
        profile_header_renderer: Option<Renderer>,
    }
    #[derive(Deserialize)]
    struct Renderer {
        user: Option<Header>,
    }
    #[derive(Deserialize)]
    struct Header {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        url: Option<String>,
        #[serde(rename = "profilePicLarge", default)]
        large: Option<Picture>,
        #[serde(default)]
        is_viewer_friend: bool,
    }
    let variables = json!({
        "isViewingSelf": user == me,
        "scale": SCALE,
        "selectedID": user,
        "selectedSpaceType": "profile",
        "shouldUseFXIMProfilePicEditor": false,
        "userID": user,
        "__relay_internal__pv__CometStatusEnabledrelayprovider": false,
    });
    let (data, deferred): (Data, _) = graphql.query_streamed(&PROFILE_HEADER, &variables).await?;
    let header = data
        .user
        .and_then(|user| user.profile_header_renderer)
        .and_then(|renderer| renderer.user)
        .filter(|header| header.id == user)
        .ok_or_else(|| Error::Protocol(format!("{}: no such person", PROFILE_HEADER.name)))?;
    let said = deferred
        .iter()
        .find_map(|part| friendship_in(part.get("data")?, user));
    let friendship = match said {
        Some(friendship) => friendship,
        None if header.is_viewer_friend => Friendship::AreFriends,
        None => Friendship::Unknown,
    };
    Ok(FbPerson {
        id: header.id,
        name: header.name,
        url: header.url.unwrap_or_default(),
        picture: header
            .large
            .map(|picture| picture.uri)
            .filter(|uri| !uri.is_empty()),
        friendship,
    })
}

/// The `friendship_status` given for `user` somewhere in `value`: the
/// header's friend button names them with it.
fn friendship_in(value: &Value, user: &str) -> Option<Friendship> {
    match value {
        Value::Object(map) => {
            if map.get("id").and_then(Value::as_str) == Some(user) {
                if let Some(status) = map.get("friendship_status") {
                    return serde_json::from_value(status.clone()).ok();
                }
            }
            map.values().find_map(|inner| friendship_in(inner, user))
        }
        Value::Array(items) => items.iter().find_map(|inner| friendship_in(inner, user)),
        _ => None,
    }
}

/// Those who asked this account to be friends (the requests page's first
/// fifteen), then those it asked (the "sent requests" dialog's first ten).
pub async fn asking(graphql: &GraphQl) -> Result<Vec<FbPerson>, Error> {
    #[derive(Deserialize)]
    struct Asked {
        viewer: Option<AskedViewer>,
    }
    #[derive(Deserialize)]
    struct AskedViewer {
        #[serde(default)]
        friending_possibilities: Option<Edges<Listed>>,
    }
    #[derive(Deserialize)]
    struct Sent {
        viewer: Option<SentViewer>,
    }
    #[derive(Deserialize)]
    struct SentViewer {
        #[serde(default)]
        outgoing_friend_requests: Option<Edges<Listed>>,
    }
    let variables = json!({ "scale": SCALE });
    let asked: Asked = graphql.query(&REQUESTS, &variables).await?;
    let sent: Sent = graphql.query(&SENT_REQUESTS, &variables).await?;
    let asks = asked
        .viewer
        .and_then(|viewer| viewer.friending_possibilities)
        .into_iter()
        .flat_map(Edges::nodes)
        .map(|user| user.person(Friendship::IncomingRequest));
    let asked = sent
        .viewer
        .and_then(|viewer| viewer.outgoing_friend_requests)
        .into_iter()
        .flat_map(Edges::nodes)
        .map(|user| user.person(Friendship::OutgoingRequest));
    Ok(asks
        .chain(asked)
        .filter(|person| !person.id.is_empty())
        .collect())
}

/// Presses a friend button about `user`, as the web page's buttons do (the
/// profile's for adding, cancelling and unfriending; the requests page's
/// for confirming and deleting). Sent once: never again, whatever becomes
/// of it.
pub async fn relate(graphql: &GraphQl, me: &str, user: &str, how: Relate) -> Result<(), Error> {
    let mut input = match how {
        Relate::Add => json!({
            "click_proof_validation_result": null,
            "friend_requestee_ids": [user],
            "friending_channel": "PROFILE_BUTTON",
            "warn_ack_for_ids": [],
        }),
        Relate::Cancel => json!({
            "cancelled_friend_requestee_id": user,
            "click_proof_validation_result": null,
            "friending_channel": "PROFILE_BUTTON",
        }),
        Relate::Confirm => json!({
            "click_proof_validation_result": null,
            "friend_requester_id": user,
            "friending_channel": "FRIENDS_HOME_REQUESTS",
            "warn_ack": false,
        }),
        Relate::Delete => json!({
            "click_proof_validation_result": null,
            "friend_requester_id": user,
            "friending_channel": "FRIENDS_HOME_REQUESTS",
        }),
        Relate::Unfriend => json!({
            "source": "bd_profile_button",
            "unfriended_user_id": user,
        }),
    };
    input["actor_id"] = json!(me);
    input["client_mutation_id"] = json!(MUTATIONS.fetch_add(1, Ordering::Relaxed).to_string());
    let (operation, variables) = match how {
        Relate::Add => (&SEND_REQUEST, json!({ "input": input, "scale": SCALE })),
        Relate::Cancel => (&CANCEL_REQUEST, json!({ "input": input, "scale": SCALE })),
        Relate::Confirm => (
            &CONFIRM_REQUEST,
            json!({ "input": input, "refresh_num": 0, "scale": SCALE, "should_fix_banner": false }),
        ),
        Relate::Delete => (
            &DELETE_REQUEST,
            json!({ "input": input, "refresh_num": 0, "scale": SCALE }),
        ),
        Relate::Unfriend => (&UNFRIEND, json!({ "input": input, "scale": SCALE })),
    };
    let response = graphql.query_once(operation, &variables).await?;
    if response.status != 200 {
        return Err(Error::Status {
            what: operation.name,
            status: response.status,
        });
    }
    let text = response.text();
    let _: Value = data_of(operation, text.lines().next().unwrap_or_default())?;
    Ok(())
}

impl Client {
    /// The people Facebook's search finds for `text`.
    pub async fn find_people(&self, text: &str) -> Result<Vec<FbPerson>, Error> {
        find(self.graphql(), text).await
    }

    /// Someone as their profile shows them now.
    pub async fn person(&self, user: &str) -> Result<FbPerson, Error> {
        person(self.graphql(), self.user_id(), user).await
    }

    /// Friend requests to this account and from it.
    pub async fn people_asking(&self) -> Result<Vec<FbPerson>, Error> {
        asking(self.graphql()).await
    }

    /// Presses a friend button: only ever on the person's tap.
    pub async fn relate(&self, user: &str, how: Relate) -> Result<(), Error> {
        relate(self.graphql(), self.user_id(), user, how).await
    }

    /// A read-only query's raw answer, every streamed line, for development
    /// tools.
    pub async fn read_raw(
        &self,
        name: &str,
        variables: &serde_json::Value,
    ) -> Result<serde_json::Value, Error> {
        let operation = READ_ONLY
            .into_iter()
            .find(|operation| operation.name == name)
            .ok_or_else(|| Error::Protocol(format!("{name} is not a read-only query here")))?;
        let response = self.graphql().query_once(operation, variables).await?;
        let lines = response
            .text()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap_or(Value::Null))
            .collect();
        Ok(Value::Array(lines))
    }
}

#[cfg(test)]
mod tests;
