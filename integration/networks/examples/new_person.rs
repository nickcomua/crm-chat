//! The first text to somebody new, with two test accounts that know each
//! other: B turns A down, as the app does with a request, so A is nobody B
//! let in; A then finds B by username and writes once, and B lets A in and
//! answers once.
//!
//! ```text
//! new_person signal ACCOUNT_B NOTES down  CHAT_WITH_A
//! new_person signal ACCOUNT_B NOTES meet  CHAT_WITH_A ACCOUNT_A CHAT_WITH_B NAME_FILE TEXT ANSWER
//! new_person signal ACCOUNT_B NOTES let-in CHAT_WITH_A
//! new_person signal ACCOUNT_B NOTES open   CHAT_WITH_A
//! ```
//!
//! `let-in` lets A in where B's shared list lost that, and `open` only opens
//! B once more: these two write what the devices share, so they refuse
//! `CRM_SIGNAL_READ_ONLY`, and the others refuse to go without it.
//!
//! Each step is made once (`NOTES.*` is made right before), and nothing is
//! tried again. Only the chat of the two is touched. No name, id, number or
//! word is printed.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, ensure, Context, Result};
use crm_chat_core::{ChatPreview, Connection, Message, SendOptions, Sending};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};
use crm_chat_network::Network;

/// What waited for an account, and its shared list, are in by then.
const SETTLED: Duration = Duration::from_secs(20);
/// How long B stays connected after it turned A down.
const TOLD: Duration = Duration::from_secs(60);
/// How long a text may take from one to the other.
const ON_ITS_WAY: Duration = Duration::from_secs(120);
/// How long the receipts may take in the end.
const RECEIPTS: Duration = Duration::from_secs(30);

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

/// What the row is titled with.
fn titled(row: &ChatPreview) -> &'static str {
    let title = row.title.trim();
    if title.is_empty() {
        "nothing"
    } else if row.id.contains(title) {
        "an id"
    } else if title.chars().any(char::is_alphabetic) {
        "a name"
    } else {
        "a number"
    }
}

/// One of the two, connected; `chat` is the one with the other.
struct Side {
    who: &'static str,
    net: Arc<dyn Network>,
    id: String,
    chat: String,
}

/// What is in the chat: own texts, theirs, and whether an own one waits.
fn said(page: &[Message]) -> Result<(Vec<&str>, Vec<&str>, bool)> {
    let mut waits = false;
    let (mut own, mut theirs) = (Vec::new(), Vec::new());
    for one in page.iter().filter(|one| !one.label) {
        match &one.sending {
            Some(Sending::Failed { error, .. }) => bail!("STOP: a text was refused: {error}"),
            Some(_) => waits = true,
            None => {}
        }
        let side = if one.outgoing { &mut own } else { &mut theirs };
        side.push(one.text.as_str());
    }
    Ok((own, theirs, waits))
}

impl Side {
    async fn open(who: &'static str, account: &str, chat: &str) -> Result<Self> {
        let entry = registry().into_iter().find(|entry| entry.name == "signal");
        let entry = entry.context("built without Signal")?;
        let net = (entry.open)(default_root().join("signal").join(account)).await?;
        let mut side = Self {
            who,
            net,
            id: String::new(),
            chat: chat.to_owned(),
        };
        if let Err(error) = side.connect().await {
            side.net.close().await;
            return Err(error);
        }
        Ok(side)
    }

    async fn connect(&mut self) -> Result<()> {
        let accounts = self.net.restore().await?;
        self.id = accounts.first().context("no account there")?.id.clone();
        world::ready(self.net.as_ref(), &self.id, world::CONNECT).await;
        self.up().await?;
        println!("{} {} connected", clock(), self.who);
        Ok(())
    }

    async fn up(&self) -> Result<()> {
        let link = self.net.connection(&self.id).await?;
        ensure!(link == Connection::Ready, "STOP: {} is {link:?}", self.who);
        Ok(())
    }

    async fn page(&self) -> Result<Vec<Message>> {
        Ok(self.net.messages(&self.id, &self.chat, None).await?)
    }

    async fn listed(&self) -> Result<Option<ChatPreview>> {
        let rows = self.net.chat_previews(&self.id).await?;
        Ok(rows.into_iter().find(|row| row.id == self.chat))
    }

    async fn asking(&self) -> Result<Option<ChatPreview>> {
        let requests = self.net.requests().context("no requests here")?;
        let rows = requests.message_requests(&self.id).await?;
        Ok(rows.into_iter().find(|row| row.id == self.chat))
    }

    async fn state(&self, when: &str) -> Result<()> {
        let page = self.page().await?;
        let (own, theirs, waits) = said(&page)?;
        let (listed, asking) = (self.listed().await?, self.asking().await?);
        println!(
            "{} {} {when}: in the list: {}, a request: {}, own texts: {}, theirs: {}, waiting: {waits}, titled with {:?}, unread: {:?}, receipt: {:?}",
            clock(),
            self.who,
            listed.is_some(),
            asking.is_some(),
            own.len(),
            theirs.len(),
            asking.as_ref().or(listed.as_ref()).map(titled),
            asking.as_ref().or(listed.as_ref()).map(|row| row.unread),
            listed.as_ref().map(|row| row.receipt),
        );
        Ok(())
    }

    async fn send(&self, text: &str) -> Result<()> {
        let options = SendOptions::default();
        let sent = self
            .net
            .send_message(&self.id, &self.chat, text, None, &options);
        sent.await?;
        println!("{} {} sent its one text", clock(), self.who);
        Ok(())
    }

    /// Until the other's one text is here, and nothing else of theirs.
    async fn hears(&self, text: &str) -> Result<()> {
        let end = tokio::time::Instant::now() + ON_ITS_WAY;
        loop {
            self.up().await?;
            let page = self.page().await?;
            let (_, theirs, _) = said(&page)?;
            match theirs[..] {
                [] => {}
                [one] if one == text => break,
                _ => bail!("STOP: {} has something else there", self.who),
            }
            ensure!(
                tokio::time::Instant::now() < end,
                "STOP: nothing came to {}",
                self.who
            );
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        println!("{} {} has the text, word for word", clock(), self.who);
        Ok(())
    }
}

/// B turns A down through the app's own requests.
async fn down(b: &Side, notes: &str) -> Result<()> {
    tokio::time::sleep(SETTLED).await;
    b.up().await?;
    b.state("before").await?;
    let requests = b.net.requests().context("no requests here")?;
    note(notes, "down")?;
    requests.answer_request(&b.id, &b.chat, false).await?;
    println!("{} B turned A down", clock());
    // The phone hears it, and writes what the devices share.
    tokio::time::sleep(TOLD).await;
    b.up().await?;
    b.state("after").await?;
    let page = b.page().await?;
    ensure!(page.is_empty(), "STOP: the chat is not empty");
    Ok(())
}

/// B lets A in through the app's own requests. Nothing is sent to A.
async fn let_in(b: &Side, notes: &str) -> Result<()> {
    tokio::time::sleep(SETTLED).await;
    b.up().await?;
    b.state("before").await?;
    let requests = b.net.requests().context("no requests here")?;
    note(notes, "let-in-again")?;
    requests.answer_request(&b.id, &b.chat, true).await?;
    println!("{} B let A in", clock());
    tokio::time::sleep(TOLD).await;
    b.up().await?;
    b.state("after").await
}

/// Opens B as the app does, long enough to read and write its list.
async fn opened(b: &Side) -> Result<()> {
    b.state("opened").await?;
    tokio::time::sleep(SETTLED + SETTLED).await;
    b.up().await?;
    b.state("settled").await
}

async fn meet(a: &Side, b: &Side, notes: &str, name: &str, texts: (&str, &str)) -> Result<()> {
    tokio::time::sleep(SETTLED).await;
    a.up().await?;
    b.up().await?;
    a.state("before").await?;
    b.state("before").await?;
    ensure!(
        b.listed().await?.is_none() && b.asking().await?.is_none() && b.page().await?.is_empty(),
        "REFUSED: B still has a chat with A"
    );
    if a.listed().await?.is_some() || !a.page().await?.is_empty() {
        let chats = a.net.delete_chats().context("no deleting here")?;
        note(notes, "deleted")?;
        chats.delete_chat(&a.id, &a.chat, false).await?;
        println!("{} A deleted the chat with B", clock());
        tokio::time::sleep(Duration::from_secs(5)).await;
        a.state("after deleting").await?;
    }
    ensure!(
        a.listed().await?.is_none() && a.page().await?.is_empty(),
        "REFUSED: A still has a chat with B"
    );

    let people = a.net.people().context("no people here")?;
    note(notes, "asked")?;
    let found = people.find_people(&a.id, name).await?;
    let mut hits = found
        .iter()
        .filter(|one| one.username.eq_ignore_ascii_case(name));
    let person = hits.next().context("STOP: nobody has that username")?;
    ensure!(hits.next().is_none(), "STOP: two have that username");
    println!(
        "{} A found B by username, chat known: {}",
        clock(),
        person.chat_id.is_some()
    );
    let row = people.person_chat(&a.id, &person.user).await?;
    ensure!(row.id == a.chat, "REFUSED: that is not B");
    ensure!(a.page().await?.is_empty(), "REFUSED: it is no new chat");

    note(notes, "text")?;
    a.send(texts.0).await?;
    b.hears(texts.0).await?;
    // The row may be a moment behind its message.
    tokio::time::sleep(Duration::from_secs(3)).await;
    b.state("with the first text").await?;
    ensure!(
        b.asking().await?.is_some() && b.listed().await?.is_none(),
        "STOP: B does not show it as a request"
    );

    let requests = b.net.requests().context("no requests here")?;
    note(notes, "let-in")?;
    requests.answer_request(&b.id, &b.chat, true).await?;
    println!("{} B let A in", clock());
    b.state("after letting in").await?;
    ensure!(
        b.asking().await?.is_none() && b.listed().await?.is_some(),
        "STOP: it is still a request, or not in the list"
    );
    note(notes, "answer")?;
    b.send(texts.1).await?;
    a.hears(texts.1).await?;
    tokio::time::sleep(RECEIPTS).await;
    a.state("in the end").await?;
    b.state("in the end").await?;
    let (page_a, page_b) = (a.page().await?, b.page().await?);
    for page in [&page_a, &page_b] {
        let (own, theirs, waits) = said(page)?;
        ensure!(
            (own.len(), theirs.len(), waits) == (1, 1, false),
            "STOP: not one text each way"
        );
    }
    println!("{} PASSED", clock());
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    crm_chat_integration_networks::logs::start();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let writes = matches!(args.get(3), Some(&("let-in" | "open")));
    ensure!(
        std::env::var_os("CRM_SIGNAL_READ_ONLY").is_some() != writes,
        "REFUSED: CRM_SIGNAL_READ_ONLY is for the steps that write nothing shared"
    );
    match args[..] {
        ["signal", account_b, notes, "down", with_a] => {
            ensure!(!Path::new(&format!("{notes}.down")).exists(), "REFUSED: down already");
            let b = Side::open("B", account_b, with_a).await?;
            let done = down(&b, notes).await;
            b.net.close().await;
            done.map_err(|error| anyhow!("{}", hidden(&format!("{error:#}"), "")))
        }
        ["signal", account_b, notes, what @ ("let-in" | "open"), with_a] => {
            let again = Path::new(&format!("{notes}.let-in-again")).exists();
            ensure!(what == "open" || !again, "REFUSED: let in already");
            let b = Side::open("B", account_b, with_a).await?;
            let done = match what {
                "open" => opened(&b).await,
                _ => let_in(&b, notes).await,
            };
            b.net.close().await;
            done.map_err(|error| anyhow!("{}", hidden(&format!("{error:#}"), "")))
        }
        ["signal", account_b, notes, "meet", with_a, account_a, with_b, name, text, answer] => {
            for what in ["deleted", "asked", "text", "let-in", "answer"] {
                let there = Path::new(&format!("{notes}.{what}")).exists();
                ensure!(!there, "REFUSED: {what} already");
            }
            ensure!(account_a != account_b, "REFUSED: one account");
            ensure!(!text.trim().is_empty() && !answer.trim().is_empty(), "no text");
            let name = std::fs::read_to_string(name).context("nobody named")?;
            let name = name.trim().trim_start_matches('@');
            ensure!(!name.is_empty() && name.lines().count() == 1, "no one name");
            let a = Side::open("A", account_a, with_b).await?;
            let b = match Side::open("B", account_b, with_a).await {
                Ok(b) => b,
                Err(error) => {
                    a.net.close().await;
                    return Err(anyhow!("{}", hidden(&format!("{error:#}"), name)));
                }
            };
            let done = meet(&a, &b, notes, name, (text, answer)).await;
            b.net.close().await;
            a.net.close().await;
            done.map_err(|error| anyhow!("{}", hidden(&format!("{error:#}"), name)))
        }
        _ => bail!("signal ACCOUNT_B NOTES down | let-in | open CHAT_WITH_A | meet CHAT_WITH_A ACCOUNT_A CHAT_WITH_B NAME_FILE TEXT ANSWER"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_of_a_person_is_said() {
        let said = hidden("No Ada.42 at +380 50 1", "ada.42");
        assert_eq!(said, "no NAME at +### ## #");
    }

    #[test]
    fn each_step_is_made_once() {
        let notes = std::env::temp_dir().join(format!("new-person-{}", std::process::id()));
        let notes = notes.to_str().expect("a path");
        note(notes, "text").expect("the first time");
        assert!(note(notes, "text").is_err());
        std::fs::remove_file(format!("{notes}.text")).expect("removed");
    }
}
