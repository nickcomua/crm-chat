//! Two texts at most from a test account to somebody who agreed to get them,
//! and never a third: the first by their number, the second once they
//! answered:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example send_once -- NETWORK ACCOUNT NOT_THIS_CHAT DONE first TO_FILE TEXT
//! cargo run -p crm-chat-integration-networks --example send_once -- NETWORK ACCOUNT NOT_THIS_CHAT DONE take FIRST_TEXT SECONDS
//! cargo run -p crm-chat-integration-networks --example send_once -- NETWORK ACCOUNT NOT_THIS_CHAT DONE second FIRST_TEXT TEXT
//! ```
//!
//! `TO_FILE` holds their number, which is looked up once. `take` waits for
//! their answer and sends nothing. Their chat is known by the first text in
//! it: once they answered it has to be the one of their account, not of their
//! number. Nothing goes to `NOT_THIS_CHAT` (the other test account).
//!
//! `DONE.first` and `DONE.second` are made right before the texts go: while
//! one is there, that text is not sent, whatever became of it. Nothing of the
//! person is printed.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, ensure, Context, Result};
use crm_chat_core::{ChatKind, Connection, Message, SendOptions};
use crm_chat_integration_networks::{config::default_root, registry::registry, world};
use crm_chat_network::Network;

/// How long the network may take to say that the text arrived.
const ARRIVAL: Duration = Duration::from_secs(60);
/// What waited for this account comes in one by one: this long after it
/// connected, or after a new chat came, all of it is there.
const SETTLED: Duration = Duration::from_secs(20);
/// How new their answer must be.
const HOUR: i64 = 60 * 60;

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs().cast_signed()
}

/// A plus and the digits with the country code; anything else is no number.
fn number(text: &str) -> Result<&str> {
    let text = text.trim();
    let digits = text.strip_prefix('+').unwrap_or_default();
    ensure!(
        (7..=15).contains(&digits.len())
            && !digits.starts_with('0')
            && digits.bytes().all(|digit| digit.is_ascii_digit()),
        "REFUSED: that is no number with its country code"
    );
    Ok(text)
}

/// Whether the chat goes by a number's id: Signal has not said whose account
/// it is.
fn by_number(chat: &str) -> bool {
    chat.contains("PNI:")
}

/// Notes that a text goes, before it does: only one can.
fn note(done: &str, which: &str) -> Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(format!("{done}.{which}"))
        .with_context(|| format!("REFUSED: the {which} text was sent already"))?;
    println!("sending the {which} text");
    Ok(())
}

/// The first text, to who has the number; their chat.
async fn first(
    net: &dyn Network,
    id: &str,
    other: &str,
    done: &str,
    to: &str,
    text: &str,
) -> Result<String> {
    let to = number(to)?;
    ensure!(!text.trim().is_empty(), "no text");
    let people = net.people().context("no people here")?;
    let found = people.find_people(id, to).await?;
    let [person] = &found[..] else {
        bail!("REFUSED: {} people found, not one", found.len());
    };
    let chat = people.person_chat(id, &person.user).await?.id;
    ensure!(chat != other, "REFUSED: that is the other test account");
    ensure!(
        net.messages(id, &chat, None).await?.is_empty(),
        "REFUSED: there are messages with them"
    );
    let how = if by_number(&chat) {
        "their number"
    } else {
        "their account: the second text is not needed"
    };
    println!("found by {how}");
    note(done, "first")?;
    net.send_message(id, &chat, text, None, &SendOptions::default())
        .await?;
    Ok(chat)
}

/// The chat with the first text, once it was answered; `None` before that.
async fn answered(
    net: &dyn Network,
    id: &str,
    other: &str,
    text: &str,
    now: i64,
) -> Result<Option<String>> {
    let mut rows = net.chat_previews(id).await?;
    if let Some(requests) = net.requests() {
        rows.extend(requests.message_requests(id).await?);
    }
    rows.retain(|row| row.kind == ChatKind::Dialog && row.id != other);
    let mut chats: Vec<String> = rows.into_iter().map(|row| row.id).collect();
    chats.sort();
    chats.dedup();
    let mut theirs: Vec<(String, Vec<Message>)> = Vec::new();
    for chat in chats {
        let mut page = net.messages(id, &chat, None).await?;
        page.retain(|one| !one.label);
        if page.iter().any(|one| one.outgoing && one.text == text) {
            theirs.push((chat, page));
        }
    }
    let [(chat, page)] = &theirs[..] else {
        bail!("REFUSED: the first text is in {} chats", theirs.len());
    };
    let own = page.iter().filter(|one| one.outgoing).count();
    ensure!(own == 1, "REFUSED: {own} own messages there, not one");
    // In the order they came: clocks may differ.
    let place = page.iter().position(|one| one.outgoing).unwrap_or(0);
    let Some(answer) = page.iter().skip(place + 1).last() else {
        return Ok(None);
    };
    ensure!(
        now - i64::from(answer.date) <= HOUR,
        "REFUSED: the answer is older than an hour"
    );
    Ok(Some(chat.clone()))
}

/// Waits for their answer, and then for all else that waited.
async fn take(net: &dyn Network, id: &str, other: &str, text: &str, wait: Duration) -> Result<()> {
    let end = tokio::time::Instant::now() + wait;
    while answered(net, id, other, text, now()).await?.is_none() {
        ensure!(
            tokio::time::Instant::now() < end,
            "no answer in the chat of the first text in {} seconds",
            wait.as_secs()
        );
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    tokio::time::sleep(SETTLED.min(wait)).await;
    let chat = answered(net, id, other, text, now()).await?;
    let chat = chat.context("REFUSED: the answer is gone")?;
    ensure!(
        !by_number(&chat),
        "REFUSED: they answered, and only the id of their number is known"
    );
    println!("they answered, in the chat of their account");
    Ok(())
}

/// The second text, to who answered; their chat.
async fn second(
    net: &dyn Network,
    id: &str,
    other: &str,
    done: &str,
    texts: [&str; 2],
    now: i64,
) -> Result<String> {
    ensure!(!texts[1].trim().is_empty(), "no text");
    let chat = answered(net, id, other, texts[0], now).await?;
    let chat = chat.context("REFUSED: nobody answered")?;
    ensure!(
        !by_number(&chat),
        "REFUSED: only the id of their number is known"
    );
    note(done, "second")?;
    net.send_message(id, &chat, texts[1], None, &SendOptions::default())
        .await?;
    Ok(chat)
}

/// Says what becomes of the newest of `texts` own ones.
async fn follow(net: &dyn Network, id: &str, chat: &str, texts: usize) -> Result<()> {
    let (mut said, mut left) = (String::new(), false);
    let end = tokio::time::Instant::now() + ARRIVAL;
    while tokio::time::Instant::now() < end {
        let page = net.messages(id, chat, None).await?;
        let own: Vec<_> = page
            .iter()
            .filter(|one| one.outgoing && !one.label)
            .collect();
        ensure!(
            own.len() == texts,
            "{} own messages there, not {texts}",
            own.len()
        );
        let one = own[texts - 1];
        left = one.sending.is_none();
        let rows = net.chat_previews(id).await?;
        let row = rows.iter().find(|row| row.id == chat);
        let now = format!(
            "on its way: {:?}, receipt: {:?}",
            one.sending,
            row.map(|row| row.receipt)
        );
        if now != said {
            println!("{now}");
            said = now;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(
        left,
        "the text has not left: it may go when the account is opened again"
    );
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let [network, account, other, done, what, a, b] = args[..] else {
        bail!("NETWORK ACCOUNT NOT_THIS_CHAT DONE (first TO_FILE TEXT | take FIRST_TEXT SECONDS | second FIRST_TEXT TEXT)");
    };
    // Before the account is opened.
    let sent = |which: &str| Path::new(&format!("{done}.{which}")).exists();
    let (mut to, mut wait) = (String::new(), 0);
    match what {
        "first" => {
            ensure!(!sent("first"), "REFUSED: the first text was sent already");
            to = std::fs::read_to_string(a).context("nobody to send it to")?;
            number(&to)?;
        }
        "take" => wait = b.parse().context("SECONDS is no number")?,
        "second" => ensure!(!sent("second"), "REFUSED: the second text was sent already"),
        other => bail!("first, take or second, not {other}"),
    }
    ensure!(
        what == "first" || sent("first"),
        "REFUSED: the first text was not sent"
    );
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
        let state = net.connection(&id).await?;
        ensure!(state == Connection::Ready, "REFUSED: {state:?}");
        match what {
            "first" => {
                let chat = first(net, &id, other, done, &to, b).await?;
                follow(net, &id, &chat, 1).await
            }
            "take" => take(net, &id, other, a, Duration::from_secs(wait)).await,
            _ => {
                tokio::time::sleep(SETTLED).await;
                let chat = second(net, &id, other, done, [a, b], now()).await?;
                follow(net, &id, &chat, 2).await
            }
        }
    }
    .await;
    net.close().await;
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::testing::Bare;

    /// `Bare` dates a chat's messages 10, 20, 30.
    const NOW: i64 = 100;

    /// The first text went to each of `chats`, and those with `true` answered.
    async fn after_first(chats: &[(&str, bool)]) -> Bare {
        let net = Bare::default();
        net.receive("b:a", "from the other test account");
        for (chat, answers) in chats {
            net.open(chat, "Ann", ChatKind::Dialog);
            let options = SendOptions::default();
            let sent = net.send_message("b", chat, "One", None, &options);
            sent.await.expect("sent");
            if *answers {
                net.receive(chat, "Hi");
            }
        }
        net
    }

    /// Tries the second text twice; whom it went to, and how often in all.
    async fn tried(net: &Bare, name: &str, now: i64) -> (Result<String>, usize) {
        let done = std::env::temp_dir().join(format!("send-once-{}-{name}", std::process::id()));
        let done = done.to_str().expect("a path");
        let file = format!("{done}.second");
        let sent = second(net, "b", "b:a", done, ["One", "Two"], now).await;
        assert_eq!(sent.is_ok(), Path::new(&file).exists());
        let again = second(net, "b", "b:a", done, ["One", "Two"], now).await;
        assert!(again.is_err(), "never a third one");
        let _ = std::fs::remove_file(&file);
        let mut all = 0;
        for row in net.chat_previews("b").await.expect("rows") {
            let page = net.messages("b", &row.id, None).await.expect("a page");
            all += page.iter().filter(|one| one.text == "Two").count();
        }
        (sent, all)
    }

    #[test]
    fn a_number_has_its_country_code() {
        assert_eq!(number(" +15550100\n").expect("a number"), "+15550100");
        for text in ["", "+", "15550100", "+05550100", "+1555o100", "ada.42"] {
            assert!(number(text).is_err(), "{text}");
        }
    }

    #[tokio::test]
    async fn who_answered_gets_a_second_text() {
        let net = after_first(&[("b:ann", true)]).await;
        let (sent, all) = tried(&net, "answered", NOW).await;
        assert_eq!((sent.expect("sent").as_str(), all), ("b:ann", 1));
    }

    #[tokio::test]
    async fn nobody_else_gets_one() {
        let refused = [
            ("nobody has the first", vec![], NOW),
            ("no answer", vec![("b:ann", false)], NOW),
            ("a number's id", vec![("b:PNI:1", true)], NOW),
            ("two chats", vec![("b:ann", true), ("b:bob", false)], NOW),
            ("the other account", vec![("b:a", true)], NOW),
            ("an old answer", vec![("b:ann", true)], 21 + HOUR),
        ];
        for (n, (why, chats, now)) in refused.into_iter().enumerate() {
            let net = after_first(&chats).await;
            let (sent, all) = tried(&net, &format!("refused-{n}"), now).await;
            assert!(sent.is_err() && all == 0, "{why}");
        }
    }

    #[tokio::test]
    async fn an_answer_is_waited_for() {
        let net = after_first(&[("b:ann", false)]).await;
        let wait = Duration::from_secs(1);
        assert!(take(&net, "b", "b:a", "One", wait).await.is_err());
    }
}
