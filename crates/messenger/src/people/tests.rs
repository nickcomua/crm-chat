//! People against a stand-in for facebook.com's GraphQL on this machine,
//! answering as the web page's queries were answered on 2026-12-21. Every
//! person, id and address is made up.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::*;
use crate::meta::graphql::PageTokens;
use crate::meta::http::Http;
use crate::{BrowserIdentity, CookieJar};

const ME: &str = "9";
const CAROL: &str = "5000";
const DAN: &str = "5001";

/// What was asked: each operation's name and variables.
type Asked = Arc<Mutex<Vec<(String, Value)>>>;

/// Reads one request: its form.
async fn request(stream: &mut TcpStream) -> Option<String> {
    let mut bytes = Vec::new();
    loop {
        if stream.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
        let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
        assert!(head.starts_with("post /api/graphql/ "), "{head}");
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .and_then(|n| n.trim().parse::<usize>().ok())
            .expect("a length");
        while bytes.len() < end + 4 + length {
            if stream.read_buf(&mut bytes).await.ok()? == 0 {
                return None;
            }
        }
        return Some(String::from_utf8_lossy(&bytes[end + 4..]).into_owned());
    }
}

fn user(id: &str, name: &str, status: &str) -> Value {
    json!({
        "__typename": "User",
        "id": id,
        "name": name,
        "url": format!("https://www.facebook.com/people/{name}/{id}/"),
        "profile_picture": { "uri": format!("https://cdn.example/{id}.jpg"), "width": 60, "height": 60 },
        "friendship_status": status,
    })
}

/// A search result as the people tab lists one.
fn result(profile: Value, button: Option<Value>) -> Value {
    json!({
        "node": { "role": "ENTITY_USER", "__typename": "SearchRenderable" },
        "rendering_strategy": {
            "__typename": "XFBSearchListCellProfileRenderingStrategy",
            "view_model": {
                "__typename": "SearchProfileViewModel",
                "profile": profile,
                "ctas": { "primary": button.map(|profile| json!({
                    "__typename": "SearchCTATypeUserFriendRenderingStrategy",
                    "profile": profile,
                })).into_iter().collect::<Vec<_>>() },
            }
        },
        "cursor": null,
    })
}

/// The answer to an operation: its lines.
fn answer(operation: &str, variables: &Value) -> Vec<Value> {
    match operation {
        "SearchCometResultsInitialResultsQuery" => {
            let mut carol = user(CAROL, "Carol", "CAN_REQUEST");
            carol.as_object_mut().map(|o| o.remove("friendship_status"));
            let page = json!({ "__typename": "Page", "id": "7000", "name": "Carol's Bakery" });
            vec![json!({ "data": { "serpResponse": { "results": { "edges": [
                result(carol, Some(json!({ "__typename": "User", "id": CAROL, "friendship_status": "OUTGOING_REQUEST" }))),
                result(page, None),
                result(json!({ "__typename": "User", "id": DAN, "name": "Dan" }), None),
            ] } } } })]
        }
        "ProfileCometHeaderQuery" => {
            let id = variables["userID"].as_str().unwrap_or_default();
            let header = json!({ "data": { "user": { "id": id, "profile_header_renderer": {
                "__typename": "XFBProfileEntityConvergenceHeaderRenderer",
                "user": {
                    "__typename": "User",
                    "id": id,
                    "name": if id == CAROL { "Carol" } else { "Dan" },
                    "url": format!("https://www.facebook.com/{id}"),
                    "profilePicLarge": { "uri": format!("https://cdn.example/{id}-large.jpg") },
                    "profilePicSmall": { "uri": format!("https://cdn.example/{id}.jpg") },
                    "is_viewer_friend": id == DAN,
                }
            } } } });
            let mut lines = vec![header];
            if id == CAROL {
                lines.push(json!({
                    "label": "ProfileCometProfilePicture_user$defer$ProfileCometLockedProfilePopover_user",
                    "path": ["user", "profile_header_renderer", "user"],
                    "data": { "id": CAROL },
                }));
                lines.push(json!({
                    "label": "ProfileCometEntityConvergenceHeader_profileHeaderRenderer$defer$ProfileCometHeaderPrimaryActionBar_actor_2hi43j",
                    "path": ["user", "profile_header_renderer", "user"],
                    "data": { "primaryActions": [{
                        "__typename": "ProfileActionFriendRequest",
                        "client_handler": { "profile_action": {
                            "profile_owner": { "id": CAROL },
                            "restrictable_profile_owner": {
                                "__typename": "User", "id": CAROL, "friendship_status": "INCOMING_REQUEST",
                            },
                        } },
                    }] },
                }));
            }
            lines
        }
        "FriendingCometFriendRequestsRootQuery" => vec![json!({ "data": { "viewer": {
            "friend_requests": { "count": 1 },
            "friending_possibilities": { "count": 1, "edges": [
                { "node": user(CAROL, "Carol", "INCOMING_REQUEST"), "cursor": "a" },
            ], "page_info": { "has_next_page": false, "end_cursor": null } },
        } } })],
        "FriendingCometOutgoingRequestsDialogQuery" => {
            let mut dan = user(DAN, "Dan", "OUTGOING_REQUEST");
            dan.as_object_mut().map(|o| o.remove("friendship_status"));
            vec![
                json!({ "data": { "viewer": { "outgoing_friend_requests": { "count": 1, "edges": [
                { "node": dan, "cursor": "b" },
            ], "page_info": { "has_next_page": false, "end_cursor": null } } } } }),
            ]
        }
        "FriendingCometUnfriendMutation" => vec![json!({
            "errors": [{ "message": "A server error field_exception occured." }],
            "data": null,
        })],
        _ => vec![json!({ "data": { "done": true } })],
    }
}

async fn serve(listener: TcpListener, asked: Asked) {
    while let Ok((mut stream, _)) = listener.accept().await {
        let Some(form) = request(&mut stream).await else {
            continue;
        };
        let fields: HashMap<String, String> = url::form_urlencoded::parse(form.as_bytes())
            .into_owned()
            .collect();
        let operation = fields["fb_api_req_friendly_name"].clone();
        let variables: Value = serde_json::from_str(&fields["variables"]).expect("JSON");
        let lines = answer(&operation, &variables);
        asked.lock().expect("asked").push((operation, variables));
        let body = lines
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\r\n");
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes()).await;
        let _ = stream.write_all(body.as_bytes()).await;
    }
}

async fn stand_in() -> (GraphQl, Asked) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = listener.local_addr().expect("an address");
    let asked = Asked::default();
    tokio::spawn(serve(listener, asked.clone()));
    let origin = url::Url::parse(&format!("http://{address}/")).expect("a URL");
    let http = Http::new(CookieJar::default(), BrowserIdentity::default(), origin);
    let tokens = PageTokens {
        user_id: ME.to_owned(),
        dtsg: "dtsg".to_owned(),
        lsd: "lsd".to_owned(),
        revision: 1,
        haste_session: String::new(),
        hsi: String::new(),
        spin_t: 1,
    };
    (GraphQl::new(http.expect("an HTTP client"), tokens), asked)
}

fn names(asked: &Asked) -> Vec<String> {
    asked
        .lock()
        .expect("asked")
        .iter()
        .map(|(name, _)| name.clone())
        .collect()
}

#[tokio::test]
async fn search_is_the_results_pages_people_tab() {
    let (graphql, asked) = stand_in().await;
    let found = find(&graphql, "car").await.expect("found");
    // The page is not a person; the friend button says what Carol is.
    assert_eq!(
        found,
        [
            FbPerson {
                id: CAROL.into(),
                name: "Carol".into(),
                url: format!("https://www.facebook.com/people/Carol/{CAROL}/"),
                picture: Some(format!("https://cdn.example/{CAROL}.jpg")),
                friendship: Friendship::OutgoingRequest,
            },
            FbPerson {
                id: DAN.into(),
                name: "Dan".into(),
                ..FbPerson::default()
            },
        ]
    );
    let asked = asked.lock().expect("asked");
    let (name, variables) = &asked[0];
    assert_eq!(name, "SearchCometResultsInitialResultsQuery");
    assert_eq!(variables["args"]["text"], "car");
    assert_eq!(variables["args"]["experience"]["type"], "PEOPLE_TAB");
    assert_eq!(variables["args"]["callsite"], "COMET_GLOBAL_SEARCH");
    assert!(!variables["args"]["context"]["bsid"]
        .as_str()
        .unwrap_or_default()
        .is_empty());
}

#[tokio::test]
async fn a_profile_says_what_this_account_is_to_them_in_its_action_bar() {
    let (graphql, asked) = stand_in().await;
    let carol = person(&graphql, ME, CAROL).await.expect("Carol");
    assert_eq!(carol.friendship, Friendship::IncomingRequest);
    assert_eq!(
        carol.picture.as_deref(),
        Some("https://cdn.example/5000-large.jpg")
    );
    // Without an action bar, the header's own word.
    let dan = person(&graphql, ME, DAN).await.expect("Dan");
    assert_eq!(dan.friendship, Friendship::AreFriends);
    let asked = asked.lock().expect("asked");
    assert_eq!(asked[0].1["userID"], CAROL);
    assert_eq!(asked[0].1["selectedID"], CAROL);
    assert_eq!(asked[0].1["isViewingSelf"], false);
}

#[tokio::test]
async fn requests_are_those_asking_then_those_asked() {
    let (graphql, asked) = stand_in().await;
    let people = asking(&graphql).await.expect("requests");
    let found: Vec<_> = people
        .iter()
        .map(|person| (person.id.as_str(), person.friendship))
        .collect();
    assert_eq!(
        found,
        [
            (CAROL, Friendship::IncomingRequest),
            (DAN, Friendship::OutgoingRequest)
        ]
    );
    assert_eq!(
        names(&asked),
        [
            "FriendingCometFriendRequestsRootQuery",
            "FriendingCometOutgoingRequestsDialogQuery"
        ]
    );
}

#[tokio::test]
async fn the_friend_buttons_send_the_web_pages_inputs_once() {
    let (graphql, asked) = stand_in().await;
    for how in [Relate::Add, Relate::Cancel, Relate::Confirm, Relate::Delete] {
        relate(&graphql, ME, CAROL, how).await.expect("pressed");
    }
    // A refusal is told, and the button is not pressed again.
    assert!(relate(&graphql, ME, CAROL, Relate::Unfriend).await.is_err());
    let asked = asked.lock().expect("asked").clone();
    let names: Vec<&str> = asked.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "FriendingCometFriendRequestSendMutation",
            "FriendingCometFriendRequestCancelMutation",
            "FriendingCometFriendRequestConfirmMutation",
            "FriendingCometFriendRequestDeleteMutation",
            "FriendingCometUnfriendMutation",
        ]
    );
    let inputs: Vec<Value> = asked
        .iter()
        .map(|(_, variables)| {
            let mut input = variables["input"].clone();
            assert_eq!(input["actor_id"], ME);
            assert!(input["client_mutation_id"].is_string());
            let input = input.as_object_mut().expect("an object");
            input.remove("actor_id");
            input.remove("client_mutation_id");
            Value::Object(input.clone())
        })
        .collect();
    assert_eq!(
        inputs,
        [
            json!({ "click_proof_validation_result": null, "friend_requestee_ids": [CAROL], "friending_channel": "PROFILE_BUTTON", "warn_ack_for_ids": [] }),
            json!({ "cancelled_friend_requestee_id": CAROL, "click_proof_validation_result": null, "friending_channel": "PROFILE_BUTTON" }),
            json!({ "click_proof_validation_result": null, "friend_requester_id": CAROL, "friending_channel": "FRIENDS_HOME_REQUESTS", "warn_ack": false }),
            json!({ "click_proof_validation_result": null, "friend_requester_id": CAROL, "friending_channel": "FRIENDS_HOME_REQUESTS" }),
            json!({ "source": "bd_profile_button", "unfriended_user_id": CAROL }),
        ]
    );
    assert_eq!(asked[2].1["should_fix_banner"], false);
    assert_eq!(asked[3].1["refresh_num"], 0);
}
