//! One text from a test account to somebody who agreed to get it, found by
//! their username as the app finds them, and then only listening:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example by_name -- NETWORK ACCOUNT NOT_THIS_CHAT NOTES NAME_FILE TEXT MINUTES
//! ```
//!
//! Or one answer to somebody new who wrote first:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example by_name -- NETWORK ACCOUNT NOT_THIS_CHAT NOTES listen SINCE MINUTES
//! cargo run -p crm-chat-integration-networks --example by_name -- NETWORK ACCOUNT NOT_THIS_CHAT NOTES answer SINCE MINUTES TEXT
//! ```
//!
//! `listen` waits for the one private chat that has nothing in it from before
//! `SINCE` (Unix seconds) or from this account, and changes nothing. `answer`
//! finds that chat again, accepts it where it is a request, sends the text
//! once (`NOTES.sent`) and goes on listening. With a second new chat nothing
//! is done. No other chat is touched.
//!
//! With a username:
//!
//! They are looked up once (`NOTES.asked` is made right before) and their chat
//! is opened. Then it waits until `NOTES.go` is there, ten minutes at most,
//! and sends the text once (`NOTES.sent` is made right before). Nothing is
//! sent to `NOT_THIS_CHAT`, or to somebody this account has messages with.
//! Whoever they are, what they are called and what they answer is not
//! printed: only what became of the text and what kind of name is shown.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, ensure, Context, Result};
use crm_chat_core::{ChatKind, ChatPreview, Connection, Message, Person, SendOptions, Sending};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};
use crm_chat_network::Network;

/// How long the word to send may take.
const WORD: Duration = Duration::from_secs(10 * 60);
/// How long it goes on listening after an answer.
const AFTER: Duration = Duration::from_secs(120);

/// What waited for this account comes in one by one: this long after a new
/// chat came, all of it is there.
const SETTLED: Duration = Duration::from_secs(8);

/// The time of day, in UTC.
fn clock() -> String {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let day = since.unwrap_or_default().as_secs() % 86400;
    format!("{:02}:{:02}:{:02}", day / 3600, day / 60 % 60, day % 60)
}

/// Makes the file; it is an error when it is there.
fn note(notes: &str, what: &str) -> Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(format!("{notes}.{what}"))
        .map(drop)
        .with_context(|| format!("REFUSED: {what} already"))
}

/// Without the username, and without digits, which could be a number.
fn hidden(text: &str, name: &str) -> String {
    let bare = name.split('.').next().unwrap_or_default();
    let mut said = text.to_lowercase();
    for part in [name, bare] {
        if !part.is_empty() {
            said = said.replace(&part.to_lowercase(), "NAME");
        }
    }
    said.replace(|c: char| c.is_ascii_digit(), "#")
}

/// The one who has that very username.
fn pick<'a>(found: &'a [Person], name: &str) -> Result<&'a Person> {
    let mut all = found
        .iter()
        .filter(|person| person.username.eq_ignore_ascii_case(name));
    let one = all.next().context("NOT FOUND: nobody has that username")?;
    ensure!(all.next().is_none(), "REFUSED: two have that username");
    Ok(one)
}

/// What kind of name is shown for them.
fn kind(shown: &str, name: &str, user: &str) -> &'static str {
    if shown.trim().is_empty() {
        "nothing"
    } else if shown.eq_ignore_ascii_case(name) {
        "their username"
    } else if user.contains(shown) || shown.contains(user) {
        "an id"
    } else if shown
        .chars()
        .all(|c| "+ ()-".contains(c) || c.is_ascii_digit())
    {
        "a number"
    } else {
        "a name of their own"
    }
}

fn look(row: &ChatPreview, name: &str, user: &str) -> String {
    format!(
        "chat {:?}, titled with {}, photo: {}, archived: {}, muted: {}, unread: {}",
        row.kind,
        kind(&row.title, name, user),
        row.photo.is_some() || row.mini.is_some(),
        row.archived,
        row.muted,
        row.unread
    )
}

/// What became of the one text, and how many answers there are.
fn state(page: &[Message], row: Option<&ChatPreview>) -> Result<(String, usize)> {
    let said = page.iter().filter(|one| !one.label);
    let (own, theirs): (Vec<_>, Vec<_>) = said.partition(|one| one.outgoing);
    let [one] = own[..] else {
        bail!("{} own messages there, not one", own.len());
    };
    let way = match &one.sending {
        None => "gone out".to_owned(),
        Some(Sending::Failed { error, .. }) => bail!("STOP: the text was refused: {error}"),
        Some(sending) => format!("{sending:?}"),
    };
    let receipt = row.map(|row| row.receipt);
    let lines = page.iter().filter(|one| one.label).count();
    let words = theirs.iter().map(|one| one.text.split_whitespace().count());
    let words: Vec<usize> = words.collect();
    let state = format!(
        "text: {way}, receipt on the row: {receipt:?}, answers: {} (words {words:?}), grey lines: {lines}",
        theirs.len()
    );
    Ok((state, theirs.len()))
}

/// Watches the chat, sends nothing.
async fn listen(
    net: &dyn Network,
    id: &str,
    chat: &str,
    (name, user): (&str, &str),
    (time, had): (Duration, usize),
) -> Result<()> {
    let mut end = tokio::time::Instant::now() + time;
    let (mut before, mut answered) = (String::new(), false);
    let mut link_before = Connection::Ready;
    while tokio::time::Instant::now() < end {
        let page = net.messages(id, chat, None).await?;
        let rows = net.chat_previews(id).await?;
        let row = rows.iter().find(|row| row.id == chat);
        let (text, answers) = state(&page, row)?;
        let shown = row.map_or("chat NOT in the list".into(), |row| look(row, name, user));
        let link = net.connection(id).await?;
        let now = format!("{text}; {shown}; connection {link:?}");
        if now != before {
            println!("{} {now}", clock());
            before = now;
        }
        ensure!(
            !matches!(link, Connection::LoggedOut | Connection::Banned),
            "STOP: {link:?}"
        );
        // A text cannot come while the connection is away: it is said.
        if link != link_before {
            println!("{} LINK: {link:?}", clock());
            link_before = link;
        }
        if answers > had && !answered {
            answered = true;
            end = end.min(tokio::time::Instant::now() + AFTER);
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    println!("{} listened to the end, answered: {answered}", clock());
    Ok(())
}

/// Finds them, opens the chat, waits for the word, sends, listens.
async fn go(
    net: &dyn Network,
    id: &str,
    other: &str,
    notes: &str,
    (name, text): (&str, &str),
    time: Duration,
) -> Result<()> {
    let people = net.people().context("no people here")?;
    note(notes, "asked")?;
    let found = people.find_people(id, name).await?;
    let person = pick(&found, name)?;
    println!(
        "{} FOUND: shown by {}, chat known before: {}",
        clock(),
        kind(&person.name, name, &person.user),
        person.chat_id.is_some()
    );
    let row = people.person_chat(id, &person.user).await?;
    ensure!(row.id != other, "REFUSED: that is the other test account");
    let page = net.messages(id, &row.id, None).await?;
    ensure!(page.is_empty(), "REFUSED: there are messages with them");
    println!("{} OPENED: {}", clock(), look(&row, name, &person.user));
    println!("{} WAITING for the word to send", clock());
    let end = tokio::time::Instant::now() + WORD;
    while !Path::new(&format!("{notes}.go")).exists() {
        ensure!(
            tokio::time::Instant::now() < end,
            "nothing sent: no word came"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let page = net.messages(id, &row.id, None).await?;
    ensure!(page.is_empty(), "REFUSED: there are messages with them");
    let link = net.connection(id).await?;
    ensure!(link == Connection::Ready, "REFUSED: {link:?}");
    note(notes, "sent")?;
    println!("{} SENDING", clock());
    net.send_message(id, &row.id, text, None, &SendOptions::default())
        .await?;
    listen(net, id, &row.id, (name, &person.user), (time, 0)).await
}

/// The one private chat with only messages of theirs, all since `since`; and
/// whether it waits among the requests.
async fn somebody_new(
    net: &dyn Network,
    id: &str,
    other: &str,
    since: i64,
) -> Result<Option<(ChatPreview, bool, usize)>> {
    let mut rows: Vec<(ChatPreview, bool)> = Vec::new();
    if let Some(requests) = net.requests() {
        let asking = requests.message_requests(id).await?;
        rows.extend(asking.into_iter().map(|row| (row, true)));
    }
    for row in net.chat_previews(id).await? {
        if !rows.iter().any(|(known, _)| known.id == row.id) {
            rows.push((row, false));
        }
    }
    let mut new = Vec::new();
    for (row, asks) in rows {
        // The row has the date of the newest message: older ones are not read.
        if row.kind != ChatKind::Dialog || row.id == other || i64::from(row.date) < since {
            continue;
        }
        let page = net.messages(id, &row.id, None).await?;
        let said = page.iter().filter(|one| !one.label).count();
        let theirs = page
            .iter()
            .all(|one| i64::from(one.date) >= since && (one.label || !one.outgoing));
        if said > 0 && theirs {
            new.push((row, asks, said));
        }
    }
    ensure!(new.len() < 2, "REFUSED: {} new chats, not one", new.len());
    Ok(new.pop())
}

/// Waits for somebody new, and for all else that waited to come in.
async fn wait_for(
    net: &dyn Network,
    id: &str,
    other: &str,
    since: i64,
    time: Duration,
) -> Result<(ChatPreview, bool, usize)> {
    let end = tokio::time::Instant::now() + time;
    let mut link_before = Connection::Ready;
    while somebody_new(net, id, other, since).await?.is_none() {
        let link = net.connection(id).await?;
        ensure!(
            !matches!(link, Connection::LoggedOut | Connection::Banned),
            "STOP: {link:?}"
        );
        // A text cannot come while the connection is away: it is said.
        if link != link_before {
            println!("{} LINK: {link:?}", clock());
            link_before = link;
        }
        ensure!(tokio::time::Instant::now() < end, "NOBODY wrote in time");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    tokio::time::sleep(SETTLED.min(time)).await;
    let new = somebody_new(net, id, other, since).await?;
    let new = new.context("REFUSED: the new chat is gone")?;
    ensure!(
        !new.0.id.contains("PNI:"),
        "REFUSED: only the id of their number is known"
    );
    let (row, asks, said) = &new;
    println!(
        "{} ARRIVED: a request: {asks}, messages: {said}, {}",
        clock(),
        look(row, "", &row.id)
    );
    Ok(new)
}

/// Accepts who wrote, answers once, listens.
async fn answer(
    net: &dyn Network,
    id: &str,
    (other, notes): (&str, &str),
    since: i64,
    text: &str,
    time: Duration,
) -> Result<()> {
    let (row, asks, said) = wait_for(net, id, other, since, Duration::from_secs(60)).await?;
    note(notes, "sent")?;
    if asks {
        let requests = net.requests().context("no requests here")?;
        requests.answer_request(id, &row.id, true).await?;
        println!("{} ACCEPTED", clock());
    }
    let rows = net.chat_previews(id).await?;
    ensure!(
        rows.iter().any(|one| one.id == row.id),
        "REFUSED: accepted, and not in the list"
    );
    println!("{} SENDING", clock());
    net.send_message(id, &row.id, text, None, &SendOptions::default())
        .await?;
    listen(net, id, &row.id, ("", &row.id), (time, said)).await
}

/// `listen` and `answer`.
async fn new_people(
    (network, account): (&str, &str),
    (other, notes): (&str, &str),
    (what, text): (&str, Option<&str>),
    since: i64,
    time: Duration,
) -> Result<()> {
    let sent = Path::new(&format!("{notes}.sent")).exists();
    ensure!(!sent, "REFUSED: sent already");
    let text = text.unwrap_or_default();
    ensure!(what == "listen" || !text.trim().is_empty(), "no text");
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .context("no such network")?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let done = async {
        let accounts = net.restore().await?;
        let id = accounts.first().context("no account there")?.id.clone();
        let net = net.as_ref();
        world::ready(net, &id, world::CONNECT).await;
        let link = net.connection(&id).await?;
        ensure!(link == Connection::Ready, "REFUSED: {link:?}");
        println!("{} LISTENING", clock());
        if what == "listen" {
            return wait_for(net, &id, other, since, time).await.map(drop);
        }
        answer(net, &id, (other, notes), since, text, time).await
    }
    .await;
    net.close().await;
    done.map_err(|error| anyhow!("{}", hidden(&format!("{error:#}"), "")))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let [network, account, other, notes, what @ ("listen" | "answer"), since, minutes, ..] =
        args[..]
    {
        return new_people(
            (network, account),
            (other, notes),
            (what, args.get(7).copied()),
            since.parse().context("SINCE is no time")?,
            Duration::from_secs(minutes.parse::<u64>().context("MINUTES")? * 60),
        )
        .await;
    }
    let [network, account, other, notes, name, text, minutes] = args[..] else {
        bail!("NETWORK ACCOUNT NOT_THIS_CHAT NOTES NAME_FILE TEXT MINUTES");
    };
    // Before the account is opened.
    for what in ["asked", "sent", "go"] {
        let there = Path::new(&format!("{notes}.{what}")).exists();
        ensure!(!there, "REFUSED: {what} already");
    }
    ensure!(!text.trim().is_empty(), "no text");
    let minutes: u64 = minutes.parse().context("MINUTES is no number")?;
    let name = std::fs::read_to_string(name).context("nobody named")?;
    let name = name.trim().trim_start_matches('@');
    ensure!(!name.is_empty() && name.lines().count() == 1, "no one name");
    let entry = registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .context("no such network")?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let done = async {
        let accounts = net.restore().await?;
        let id = accounts.first().context("no account there")?.id.clone();
        world::ready(net.as_ref(), &id, world::CONNECT).await;
        let link = net.connection(&id).await?;
        ensure!(link == Connection::Ready, "REFUSED: {link:?}");
        println!("{} connected", clock());
        let time = Duration::from_secs(minutes * 60);
        go(net.as_ref(), &id, other, notes, (name, text), time).await
    }
    .await;
    net.close().await;
    done.map_err(|error| anyhow!("{}", hidden(&format!("{error:#}"), name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::testing::Bare;

    fn person(username: &str) -> Person {
        Person {
            username: username.into(),
            ..Person::default()
        }
    }

    #[test]
    fn only_that_very_username_will_do() {
        let ada = [person(""), person("ada.43"), person("Ada.42")];
        assert_eq!(pick(&ada, "ada.42").expect("found").username, "Ada.42");
        assert!(pick(&ada[..2], "ada.42").is_err());
        assert!(pick(&[person("ada.42"), person("ada.42")], "ada.42").is_err());
    }

    #[test]
    fn nothing_of_them_is_said() {
        let said = hidden("no Ada.42 at /v1/ADA or +15550100", "ada.42");
        assert_eq!(said, "no NAME at /v#/NAME or +########");
        for (shown, what) in [
            ("", "nothing"),
            ("Ada.42", "their username"),
            ("0a-1b", "an id"),
            ("+1 555 0100", "a number"),
            ("Ada", "a name of their own"),
        ] {
            assert_eq!(kind(shown, "ada.42", "0a-1b"), what);
        }
    }

    #[tokio::test]
    async fn an_answer_is_counted_and_not_shown() {
        let net = Bare::default();
        let options = SendOptions::default();
        let sent = net.send_message("b", "b:ann", "One", None, &options);
        sent.await.expect("sent");
        let read = |net: &Bare| {
            let page = futures::executor::block_on(net.messages("b", "b:ann", None));
            state(&page.expect("a page"), None).expect("one text")
        };
        assert_eq!(read(&net).1, 0);
        net.receive("b:ann", "Secret words");
        let (said, answers) = read(&net);
        assert!(answers == 1 && said.contains("words [2]") && !said.contains("Secret"));
        let again = net.send_message("b", "b:ann", "Two", None, &options);
        again.await.expect("sent");
        let page = net.messages("b", "b:ann", None).await.expect("a page");
        assert!(state(&page, None).is_err(), "never two");
    }

    #[test]
    fn each_step_is_done_once() {
        let notes = std::env::temp_dir().join(format!("by-name-{}", std::process::id()));
        let notes = notes.to_str().expect("a path");
        note(notes, "sent").expect("the first time");
        assert!(note(notes, "sent").is_err());
        let _ = std::fs::remove_file(format!("{notes}.sent"));
    }

    #[tokio::test]
    async fn only_somebody_new_is_answered() {
        // `Bare` dates a chat's messages 10, 20, 30.
        let new = |net: Bare, since: i64| async move {
            let found = somebody_new(&net, "b", "b:a", since).await;
            found.map(|found| found.map(|(row, ..)| row.id))
        };
        let net = |chats: &[(&str, ChatKind)]| {
            let net = Bare::default();
            for (chat, kind) in chats {
                net.open(chat, "Ann", *kind);
                net.receive(chat, "Hi");
            }
            net
        };
        let ann = ("b:ann", ChatKind::Dialog);
        let found = new(net(&[ann, ("b:a", ChatKind::Dialog)]), 5).await;
        assert_eq!(found.expect("one").as_deref(), Some("b:ann"));
        assert!(new(net(&[]), 5).await.expect("nobody").is_none());
        let old = new(net(&[ann]), 11).await;
        assert!(old.expect("from before").is_none());
        let group = new(net(&[("b:g", ChatKind::Group)]), 5).await;
        assert!(group.expect("a group").is_none());
        let two = net(&[ann, ("b:bob", ChatKind::Dialog)]);
        assert!(new(two, 5).await.is_err(), "two new ones");
        let known = net(&[ann]);
        let options = SendOptions::default();
        let own = known.send_message("b", "b:ann", "Hello", None, &options);
        own.await.expect("sent");
        assert!(new(known, 5).await.expect("written to").is_none());
    }
}
