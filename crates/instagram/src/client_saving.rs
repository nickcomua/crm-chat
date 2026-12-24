//! Saving the login while requests run side by side, with made-up cookies.

use std::path::PathBuf;

use crate::meta::cookies::CookieJar;
use crate::session::Session;
use crate::Client;

const COOKIES: &str = r#"{"sessionid":"s","csrftoken":"0","ds_user_id":"1001"}"#;

fn client(name: &str) -> (PathBuf, Client) {
    let dir = std::env::temp_dir().join(format!("crm-chat-ig-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cookies = CookieJar::import(COOKIES, ".instagram.com").unwrap();
    let session = Session::from_cookies(cookies, Default::default()).unwrap();
    let client = Client::login(&dir, session).unwrap();
    (dir, client)
}

fn token(client: &Client, value: impl std::fmt::Display) {
    let cookie = format!("csrftoken={value}; Domain=.instagram.com; Path=/; Secure");
    client.http().answered(&cookie);
}

fn saved(dir: &std::path::Path) -> String {
    let session = Session::load(dir).unwrap().expect("a session");
    session.cookies.get("csrftoken").unwrap().to_owned()
}

#[test]
fn answers_side_by_side_all_save_and_the_newest_cookies_stay() {
    let (dir, client) = client("many");
    std::thread::scope(|scope| {
        for thread in 0..8 {
            let client = &client;
            scope.spawn(move || {
                for turn in 0..10 {
                    token(client, format!("{thread}-{turn}"));
                    client.save_cookies().expect("saved");
                }
            });
        }
    });
    assert_eq!(saved(&dir), client.http().cookie("csrftoken").unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_failed_save_leaves_the_login_and_is_made_up_for() {
    let (dir, client) = client("fails");
    let taken = dir.join(format!("session.json.{}.tmp", std::process::id()));
    std::fs::create_dir(&taken).unwrap();
    token(&client, "renewed");
    let error = client.save_cookies().unwrap_err().to_string();
    assert!(!error.contains("renewed"), "{error}");
    assert_eq!(saved(&dir), "0");
    // The next answer changes nothing, and still the cookies are saved.
    std::fs::remove_dir(&taken).unwrap();
    client.save_cookies().unwrap();
    assert_eq!(saved(&dir), "renewed");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_client_whose_place_is_taken_leaves_the_new_login_alone() {
    let (dir, old) = client("retired");
    old.retire();
    let cookies =
        CookieJar::import(&COOKIES.replace("\"0\"", "\"new\""), ".instagram.com").unwrap();
    let session = Session::from_cookies(cookies, Default::default()).unwrap();
    let _new = Client::login(&dir, session).unwrap();
    token(&old, "late");
    old.save_cookies().unwrap();
    assert_eq!(saved(&dir), "new");
    // Nor does a removed account come back.
    std::fs::remove_dir_all(&dir).unwrap();
    old.save_cookies().unwrap();
    assert!(!dir.exists());
}
