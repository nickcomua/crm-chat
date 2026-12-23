//! What an account finds on the real network and no test account can make:
//! the network's own bot, and long posts in public channels. The account is
//! A, and it only looks:
//!
//! ```text
//! cargo run -p crm-chat-integration-networks --example look_only -- NETWORK ACCOUNT bot LINK
//! cargo run -p crm-chat-integration-networks --example look_only -- NETWORK ACCOUNT posts LINK...
//! ```
//!
//! - `bot` (Telegram: <https://t.me/BotFather>): Start, the commands of its
//!   menu, `/help`, and the buttons it shows for `/mybots`. Those three words
//!   are all it is sent. Pressed is a bot's name in that list and the button
//!   back to it, never another: the menu between them can delete a bot or
//!   show its token.
//! - `posts`: the newest posts of public channels, not joined, until one came
//!   cut short; that one is read whole.
//!
//! What the bot writes and what its own buttons are called is not printed.

use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{ButtonDoes, LinkTarget, Message, SendOptions};
use crm_chat_integration_networks::config::default_root;
use crm_chat_integration_networks::world::{ready, CONNECT};
use crm_chat_network::{Bots, Network};

/// How long the bot may take to answer.
const ANSWER: Duration = Duration::from_secs(30);
/// Between two calls that reach the network.
const PAUSE: Duration = Duration::from_secs(4);
/// Pages of a channel's posts looked through.
const PAGES: usize = 3;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [network, account, what, links @ ..] = args.as_slice() else {
        bail!("NETWORK ACCOUNT (bot LINK | posts LINK...)");
    };
    ensure!(!links.is_empty(), "no link");
    let entry = crm_chat_integration_networks::registry::registry()
        .into_iter()
        .find(|entry| entry.name == network)
        .ok_or_else(|| anyhow!("no network {network}"))?;
    let net = (entry.open)(default_root().join(network).join(account)).await?;
    let done = look(net.as_ref(), what, links).await;
    net.close().await;
    done
}

async fn look(net: &dyn Network, what: &str, links: &[String]) -> Result<()> {
    let id = net
        .restore()
        .await?
        .first()
        .ok_or_else(|| anyhow!("no account"))?
        .id
        .clone();
    ready(net, &id, CONNECT).await;
    match what {
        "bot" => bot(net, &id, &links[0]).await,
        "posts" => posts(net, &id, links).await,
        other => bail!("bot or posts, not {other}"),
    }
}

async fn target(net: &dyn Network, id: &str, link: &str) -> Result<LinkTarget> {
    net.joining()
        .ok_or_else(|| anyhow!("the network has no join"))?
        .open_link(id, link)
        .await
        .with_context(|| format!("opening {link}"))
}

/// The newest message of the bot's after `sent`, once there is one.
async fn answer(net: &dyn Network, id: &str, chat: &str, sent: &Message) -> Result<Message> {
    let until = tokio::time::Instant::now() + ANSWER;
    loop {
        tokio::time::sleep(PAUSE).await;
        let history = net.messages(id, chat, None).await?;
        // The sent message's own id changes once the network took it.
        let mine = history
            .iter()
            .rposition(|m| m.outgoing && m.text == sent.text);
        let found = history
            .into_iter()
            .skip(mine.map_or(usize::MAX, |at| at + 1))
            .rfind(|m| !m.outgoing);
        if let Some(found) = found {
            return Ok(found);
        }
        ensure!(
            tokio::time::Instant::now() < until,
            "no answer to {:?}",
            sent.text
        );
    }
}

fn buttons(message: &Message) -> Vec<(String, String, bool)> {
    message
        .extras
        .iter()
        .flat_map(|extras| &extras.buttons)
        .flatten()
        .map(|b| {
            (
                b.id.clone(),
                b.text.clone(),
                matches!(b.does, ButtonDoes::Answer),
            )
        })
        .collect()
}

fn is_back(label: &str) -> bool {
    label.to_lowercase().contains("back to bot")
}

async fn ask(net: &dyn Network, id: &str, chat: &str, text: &str) -> Result<Message> {
    let sent = net
        .send_message(id, chat, text, None, &SendOptions::default())
        .await?;
    let found = answer(net, id, chat, &sent).await?;
    println!(
        "{text}: answered, {} letters, {} buttons, a long post: {}",
        found.text.chars().count(),
        buttons(&found).len(),
        found.extras.as_ref().is_some_and(|e| e.article.is_some())
    );
    Ok(found)
}

async fn bot(net: &dyn Network, id: &str, link: &str) -> Result<()> {
    // A link without a word to start it with is a chat's like any other.
    let chat = match target(net, id, link).await? {
        LinkTarget::Bot { chat, .. } | LinkTarget::Chat { chat, .. } => chat.id,
        _ => bail!("the link leads to no chat"),
    };
    let bots = net
        .bots()
        .ok_or_else(|| anyhow!("the network has no bots"))?;
    let menu = bots.bot_menu(id, &chat).await?;
    println!(
        "menu: not started yet: {}, says what it does: {}, {} commands: {}",
        menu.start,
        !menu.about.is_empty(),
        menu.commands.len(),
        menu.commands
            .iter()
            .map(|command| command.command.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let started = bots.start_bot(id, &chat, "").await?;
    let hello = answer(net, id, &chat, &started).await?;
    println!(
        "Start: answered, {} letters, {} buttons",
        hello.text.chars().count(),
        buttons(&hello).len()
    );
    println!(
        "after Start the page still offers it: {}",
        bots.bot_menu(id, &chat).await?.start
    );
    println!(
        "keyboard: {}",
        bots.chat_keyboard(id, &chat).await?.is_some()
    );
    ask(net, id, &chat, "/help").await?;
    let list = ask(net, id, &chat, "/mybots").await?;
    press(net, bots, id, &chat, &list).await
}

/// Opens the first bot of the list and goes back to the list.
async fn press(
    net: &dyn Network,
    bots: &dyn Bots,
    id: &str,
    chat: &str,
    list: &Message,
) -> Result<()> {
    let shown = buttons(list);
    let Some((button, _, _)) = shown
        .iter()
        .find(|(_, label, answers)| *answers && label.starts_with('@'))
    else {
        println!("/mybots: no bot to open, so no button is pressed");
        return Ok(());
    };
    bots.press_button(id, chat, &list.id, button).await?;
    let opened = changed(net, id, chat, &list.id, &shown).await?;
    let back = opened
        .iter()
        .find(|(_, label, answers)| *answers && is_back(label));
    let Some((back, _, _)) = back else {
        bail!("no button back among {}", opened.len());
    };
    println!("a bot of the list opens: {} buttons", opened.len());
    bots.press_button(id, chat, &list.id, back).await?;
    let again = changed(net, id, chat, &list.id, &opened).await?;
    ensure!(again.len() == shown.len(), "the list is another");
    println!("back to the list: {} buttons", again.len());
    Ok(())
}

/// The buttons of a message once they are others.
async fn changed(
    net: &dyn Network,
    id: &str,
    chat: &str,
    message: &str,
    before: &[(String, String, bool)],
) -> Result<Vec<(String, String, bool)>> {
    let until = tokio::time::Instant::now() + ANSWER;
    loop {
        tokio::time::sleep(PAUSE).await;
        let history = net.messages(id, chat, None).await?;
        let now = history
            .iter()
            .find(|m| m.id == message)
            .map(buttons)
            .unwrap_or_default();
        if !now.is_empty() && now != before {
            return Ok(now);
        }
        ensure!(
            tokio::time::Instant::now() < until,
            "the buttons stayed as they were"
        );
    }
}

async fn posts(net: &dyn Network, id: &str, links: &[String]) -> Result<()> {
    let articles = net
        .articles()
        .ok_or_else(|| anyhow!("the network has no articles"))?;
    let (mut seen, mut long) = (0, 0);
    for link in links {
        let LinkTarget::Chat { chat, .. } = target(net, id, link).await? else {
            println!("{link}: not a channel");
            continue;
        };
        let mut before: Option<String> = None;
        for _ in 0..PAGES {
            tokio::time::sleep(PAUSE).await;
            let page = net.messages(id, &chat.id, before.as_deref()).await?;
            let Some(oldest) = page.first() else { break };
            before = Some(oldest.id.clone());
            seen += page.len();
            for post in &page {
                let Some(article) = post.extras.as_ref().and_then(|e| e.article.as_ref()) else {
                    continue;
                };
                long += 1;
                if article.cut {
                    let whole = articles.whole_message(id, &chat.id, &post.id).await?;
                    println!(
                        "{link}: a long post of {} blocks, {} once whole, still cut: {}",
                        article.blocks.len(),
                        whole.blocks.len(),
                        whole.cut
                    );
                    return Ok(());
                }
            }
        }
    }
    println!("{seen} posts seen, {long} of them long, none cut short");
    Ok(())
}
