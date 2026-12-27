//! One text from a test account to somebody who agreed to get it, found by
//! their username as the app finds them, and then only listening:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example by_name -- NETWORK ACCOUNT NOT_THIS_CHAT NOTES NAME_FILE TEXT MINUTES
//! ```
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
use crm_chat_core::{ChatPreview, Connection, Message, Person, SendOptions, Sending};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};
use crm_chat_network::Network;

/// How long the word to send may take.
const WORD: Duration = Duration::from_secs(10 * 60);
/// How long it goes on listening after an answer.
const AFTER: Duration = Duration::from_secs(120);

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
    time: Duration,
) -> Result<()> {
    let mut end = tokio::time::Instant::now() + time;
    let (mut before, mut answered) = (String::new(), false);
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
        if answers > 0 && !answered {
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
    listen(net, id, &row.id, (name, &person.user), time).await
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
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
}
