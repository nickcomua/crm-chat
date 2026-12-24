//! The runner: each picked network, once per dialog kind, through
//! cucumber, with every step going to [`steps::dispatch`]. A scenario whose
//! `@needs:` the run lacks is skipped and reported, not run.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Context as _, Result};
use crm_chat_core::Connection;
use crm_chat_network::peer::NetworkRun;
use crm_chat_network::{vocabulary, Capabilities, DialogKind, Network};
use cucumber::gherkin;
use cucumber::writer::Stats as _;
use regex::Regex;

use crate::config::{self, name_of, Config};
use crate::registry::{pick, Entry};
use crate::steps;
use crate::text::Nonce;
use crate::world::{set_current, Other, Run, World};

/// The scenarios' directory: `$CRM_CHAT_SCENARIOS`, else the repository's.
pub fn scenarios_dir() -> PathBuf {
    std::env::var_os("CRM_CHAT_SCENARIOS")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scenarios"))
}

/// The `@needs:` a scenario's (and its feature's, rule's, example's) tags
/// ask for.
pub fn needs<'a>(tags: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    tags.into_iter()
        .filter_map(|tag| {
            tag.strip_prefix("needs:")
                .or_else(|| tag.strip_prefix("@needs:"))
        })
        .map(str::to_owned)
        .collect()
}

/// Why a scenario tagged `@only:<network>` (its steps need that network's
/// test hooks) is not run on `network`.
fn only_elsewhere(tags: &[&String], network: &str) -> Option<String> {
    let mut named = tags
        .iter()
        .filter_map(|tag| tag.trim_start_matches('@').strip_prefix("only:"))
        .peekable();
    let first = *named.peek()?;
    (!named.any(|name| name == network)).then(|| format!("{first} alone"))
}

/// A scenario not run, and the capabilities it lacked.
pub type Skipped = (String, Vec<String>);

/// What one run (a network, a dialog kind) did.
#[derive(Debug, Default)]
pub struct Outcome {
    pub name: String,
    pub passed: usize,
    pub failed: usize,
    /// Scenarios not run, with the capabilities they lacked.
    pub skipped: Vec<Skipped>,
    pub errors: usize,
}

pub async fn main() -> Result<bool> {
    let root = config::default_root();
    let wanted = std::env::var("CRM_CHAT_NETWORKS").unwrap_or_default();
    let only = std::env::var("CRM_CHAT_SCENARIO").ok();
    let dir = scenarios_dir()
        .canonicalize()
        .context("the scenarios directory")?;
    let mut outcomes = Vec::new();
    let mut left_up = Vec::new();
    let list = std::env::var_os("CRM_CHAT_LIST").is_some();
    for entry in pick(&wanted, &root)? {
        let runs = prepare(&entry, &root).await?;
        if list {
            for run in runs {
                outcomes.push(run_one(run, &dir, only.as_deref(), true).await);
            }
            continue;
        }
        let watched = runs
            .first()
            .filter(|_| !entry.self_test)
            .map(|run| tokio::spawn(stop_when_stopped(run.clone())));
        let before = outcomes.len();
        for run in &runs {
            outcomes.push(run_one(run.clone(), &dir, only.as_deref(), false).await);
        }
        let failed = outcomes[before..]
            .iter()
            .any(|outcome| outcome.failed + outcome.errors > 0);
        if let Some(run) = runs.first() {
            // What the runs put up on the accounts goes, whatever the
            // scenarios did; first, as some of it is in the groups.
            for (what, error) in crate::hands::take_down(run).await {
                println!("  {what} was not taken down: {error}");
                left_up.push(format!("{}: {what}", entry.name));
            }
            // So do the groups they made.
            for (title, error) in run.groups.take_down(run).await {
                println!("  the made group {title:?} was not taken down: {error}");
                left_up.push(format!("{}: {title:?}", entry.name));
            }
            for (title, error) in run.servers.take_down(run, failed).await {
                println!("  the forum {title:?} was not taken down: {error}");
                left_up.push(format!("{}: {title:?}", entry.name));
            }
            if let Some(watched) = &watched {
                watched.abort();
            }
            // The accounts are left closed, their sessions written out.
            close(run).await;
        }
    }
    println!("\nThe network half:");
    let mut ok = true;
    for outcome in &outcomes {
        println!(
            "  {}: {} passed, {} failed, {} skipped{}",
            outcome.name,
            outcome.passed,
            outcome.failed,
            outcome.skipped.len(),
            if outcome.errors > 0 {
                format!(", {} parsing or hook errors", outcome.errors)
            } else {
                String::new()
            }
        );
        for (scenario, missing) in &outcome.skipped {
            println!("    skipped {scenario:?}: needs {}", missing.join(", "));
        }
        ok &= outcome.failed == 0 && outcome.errors == 0;
    }
    for group in &left_up {
        println!("  left up, take it down by hand: {group}");
    }
    ok &= left_up.is_empty();
    Ok(ok)
}

/// Ends the whole run as soon as the network stops one of its accounts (a
/// security check, a ban, a login it ended): nothing more may be asked for a
/// test account then, not even to tidy up.
async fn stop_when_stopped(run: Arc<Run>) {
    loop {
        let others = [Some(&run.b), run.elsewhere.as_ref(), run.third.as_ref()];
        let accounts = others
            .into_iter()
            .flatten()
            .map(|other| (&other.network, &other.id))
            .chain([(&run.a, &run.a_id)]);
        for (network, id) in accounts {
            let Ok(state) = network.connection(id).await else {
                continue;
            };
            if stopped(state) {
                println!("\nSTOPPED: {} says {state:?} of account {id}", run.network);
                let closing = close(&run);
                let _ = tokio::time::timeout(Duration::from_secs(10), closing).await;
                std::process::exit(3);
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn stopped(state: Connection) -> bool {
    matches!(
        state,
        Connection::ActionRequired
            | Connection::LoggedOut
            | Connection::Banned
            | Connection::Refused
            | Connection::Replaced
    )
}

/// Closes every account a network's runs opened (they share them).
async fn close(run: &Run) {
    run.a.close().await;
    run.b.network.close().await;
    for other in [&run.elsewhere, &run.third].into_iter().flatten() {
        other.network.close().await;
    }
}

/// The tags of what comes after the other scenarios, in this order: `@late`
/// needs what they leave (a long history), `@last` takes it away (Delete chat
/// takes the chat's history).
const LATER: [&str; 2] = ["late", "last"];

/// The scenario files of `dir` and its `live-only/` (not `ui-only/`): a
/// cucumber run of
/// those without a tag of [`LATER`], then one for each tag. With `list`, they
/// are named and not run.
pub async fn run_one(run: Arc<Run>, dir: &Path, only: Option<&str>, list: bool) -> Outcome {
    let name = format!("{} ({})", run.network, name_of(run.kind));
    println!("\n== {name}: {}", describe(&run.capabilities));
    let mut outcome = Outcome {
        name,
        ..Outcome::default()
    };
    for turn in [None, Some(LATER[0]), Some(LATER[1])] {
        let done = pass(run.clone(), dir, only, turn, list).await;
        outcome.passed += done.passed;
        outcome.failed += done.failed;
        outcome.skipped.extend(done.skipped);
        outcome.errors += done.errors;
    }
    outcome
}

/// One cucumber run: the scenarios with the tag `turn` of [`LATER`], or those
/// with none.
async fn pass(
    run: Arc<Run>,
    dir: &Path,
    only: Option<&str>,
    turn: Option<&'static str>,
    list: bool,
) -> Outcome {
    let capabilities = run.capabilities.clone();
    let network = run.network.clone();
    let cannot = run.config.cannot.clone();
    let skipped: Arc<Mutex<Vec<Skipped>>> = Arc::default();
    set_current(Some(run));
    let any = Regex::new("^.*$").expect("valid");
    let dirs = [dir.to_path_buf(), dir.join("live-only")];
    let only = only.map(str::to_owned);
    let noted = skipped.clone();
    let writer = cucumber::Cucumber::<World, _, _, _, _, _>::new()
        .max_concurrent_scenarios(Some(1))
        // A person does not go through scenarios without a break
        // (`CRM_CHAT_PAUSE`, seconds between them).
        .before(|_, _, _, _| {
            Box::pin(async {
                let pause = std::env::var("CRM_CHAT_PAUSE").ok();
                if let Some(seconds) = pause.and_then(|pause| pause.parse().ok()) {
                    tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
                }
            })
        })
        // One that failed without a network, or with B blocked, does not
        // leave the next one so.
        .after(|_, _, _, _, world| {
            Box::pin(async {
                let Some(world) = world else { return };
                steps::a::shows_b_again(world).await;
                for read in world.reading.drain(..) {
                    read.told.abort();
                }
                if world.network_lost {
                    let _ = world.a.lose_network(&world.aid, false).await;
                    let _ = world.a.network_changed(&world.aid).await;
                }
                if let Err(error) = steps::people::befriend_again(world).await {
                    println!("  A and B are not friends again: {error:#}");
                }
            })
        })
        .with_cli(cucumber::cli::Opts::<_, _, _, cucumber::cli::Empty>::default())
        .given(any.clone(), steps::dispatch)
        .when(any.clone(), steps::dispatch)
        .then(any, steps::dispatch)
        .filter_run(
            dir.to_path_buf(),
            move |feature: &gherkin::Feature,
                  rule: Option<&gherkin::Rule>,
                  scenario: &gherkin::Scenario| {
                let in_dir = feature
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .and_then(|p| p.canonicalize().ok())
                    .is_some_and(|p| dirs.contains(&p));
                if !in_dir {
                    return false;
                }
                if let Some(only) = &only {
                    // `a|b`: any of the substrings.
                    if !only.split('|').any(|part| scenario.name.contains(part)) {
                        return false;
                    }
                }
                let tags: Vec<&String> = feature
                    .tags
                    .iter()
                    .chain(rule.iter().flat_map(|r| r.tags.iter()))
                    .chain(scenario.tags.iter())
                    .collect();
                let later = tags.iter().find_map(|tag| {
                    LATER
                        .into_iter()
                        .find(|l| *l == tag.trim_start_matches('@'))
                });
                if later != turn {
                    return false;
                }
                let elsewhere = only_elsewhere(&tags, &network);
                let missing: Vec<String> = needs(tags)
                    .into_iter()
                    .filter_map(|need| match cannot.get(&need) {
                        Some(why) => Some(format!("{need} ({why})")),
                        None => (!capabilities.has(&need)).then_some(need),
                    })
                    .chain(elsewhere)
                    .collect();
                if missing.is_empty() {
                    if list {
                        println!("would run {}: {}", feature.name, scenario.name);
                    }
                    return !list;
                }
                let mut noted = noted.lock().unwrap_or_else(|e| e.into_inner());
                let label = format!("{}: {}", feature.name, scenario.name);
                if !noted.iter().any(|(l, _)| *l == label) {
                    noted.push((label, missing));
                }
                false
            },
        )
        .await;
    set_current(None);
    let stats = writer.scenarios_stats();
    let skipped = std::mem::take(&mut *skipped.lock().unwrap_or_else(|e| e.into_inner()));
    Outcome {
        name: String::new(),
        passed: stats.passed,
        failed: stats.failed + stats.skipped,
        skipped,
        errors: writer.parsing_errors() + writer.hook_errors(),
    }
}

fn describe(capabilities: &Capabilities) -> String {
    let names: Vec<&str> = capabilities.names().collect();
    format!("{} capabilities: {}", names.len(), names.join(", "))
}

/// The runs of a network: one per dialog kind.
pub async fn prepare(entry: &Entry, root: &Path) -> Result<Vec<Arc<Run>>> {
    let nonce = Nonce::run();
    if entry.self_test {
        return self_test(entry, root, nonce).await;
    }
    let dir = root.join(entry.name);
    let config = Config::load(&dir)?;
    let open = |name: &str| (entry.open)(dir.join(name));
    let a = open(&config.accounts.a).await?;
    // B's account, with the hands its network has for it: those need A's
    // address, as B's chat with A has it.
    let (b, hands) = match entry.hands {
        Some(open) => {
            let kind = config.kinds(a.dialog_kinds())?;
            let direct = kind
                .first()
                .and_then(|kind| config.direct(*kind))
                .ok_or_else(|| anyhow!("no chat between A and B is configured"))?;
            let address = crate::hands::address(&direct.b).to_owned();
            let (network, hands) = open(dir.join(&config.accounts.b), address)?;
            (network, Some(hands))
        }
        None => (open(&config.accounts.b).await?, None),
    };
    let up: Arc<tokio::sync::Mutex<crate::hands::Up>> = Arc::default();
    let elsewhere = match &config.accounts.elsewhere {
        Some(name) => Some(open(name).await?),
        None => None,
    };
    let third = match &config.accounts.third {
        Some(name) => Some(open(name).await?),
        None => None,
    };
    let a_id = account_id(a.as_ref(), &config, "a").await?;
    let b_id = account_id(b.as_ref(), &config, "b").await?;
    // What the configuration lacks, made once (`CRM_CHAT_PROVISION=1`).
    let config = if crate::provision::wanted()
        && crate::provision::provision(
            &dir,
            &config,
            crate::provision::Account {
                network: a.as_ref(),
                id: &a_id,
            },
            crate::provision::Account {
                network: b.as_ref(),
                id: &b_id,
            },
        )
        .await?
    {
        Config::load(&dir)?
    } else {
        config
    };
    // Where people are named by their number (WhatsApp) or their username
    // (Discord), A's is A's handle.
    let mut config = config;
    if config.mention.is_empty() && a.mentions() {
        let accounts = a.restore().await?;
        let own = accounts.iter().find(|account| account.id == a_id);
        let handle = own.map_or("", |account| account.handle.as_str());
        if let Some(name) = handle.strip_prefix(['+', '@']) {
            config.mention = format!("@{name}");
        }
    }
    let elsewhere_id = match &elsewhere {
        Some(n) => Some(account_id(n.as_ref(), &config, "elsewhere").await?),
        None => None,
    };
    // A's second session is open for the whole run, as a second device
    // is (A and B are opened by the scenarios; a configured account id
    // means `account_id` opened nothing).
    if let (Some(network), Some(id)) = (&elsewhere, &elsewhere_id) {
        if let Err(error) = network.restore().await {
            println!("  A's second session did not open: {error}");
        }
        crate::world::ready(network.as_ref(), id, crate::world::CONNECT).await;
    }
    let third_id = match &third {
        Some(n) => Some(account_id(n.as_ref(), &config, "third").await?),
        None => None,
    };
    let groups: Arc<crate::groups::Groups> = Arc::default();
    let servers: Arc<crate::servers::Servers> = Arc::default();
    let mut runs = Vec::new();
    let mut also = entry.also.to_vec();
    // As `steps::login::disposable` decides.
    let approves = elsewhere
        .as_ref()
        .is_some_and(|other| other.approve_login().is_some());
    if config.allow_logout || approves {
        also.push(vocabulary::SPARE_LOGIN);
    }
    if config.login.phone.is_some() {
        also.push(vocabulary::LOGIN_PHONE);
    }
    if config.login.email.is_some() {
        also.push(vocabulary::LOGIN_EMAIL);
    }
    for kind in config.kinds(a.dialog_kinds())? {
        let direct = config.direct(kind).cloned().expect("checked by kinds");
        let capabilities = NetworkRun {
            network: a.network(),
            dialog_kinds: vec![kind],
            second_session: elsewhere.is_some(),
            third_account: third.is_some(),
            peer_offline: entry.peer_offline,
            // B can send a custom emoji only when the configuration gives
            // a text with one (on Telegram, written by a Premium B).
            custom_emoji_text: config.aliases.contains_key(":test-custom-emoji:"),
            also: also.clone(),
        }
        .capabilities(a.as_ref());
        runs.push(Arc::new(Run {
            network: entry.name.to_owned(),
            kind,
            capabilities,
            dir: dir.clone(),
            samples: root.join("samples"),
            open: entry.open,
            a: a.clone(),
            a_id: a_id.clone(),
            a_direct: direct.a.clone(),
            b: Other {
                network: b.clone(),
                id: b_id.clone(),
                direct: Some(direct.b.clone()),
                name: config.names.get("b").cloned().unwrap_or_default(),
            },
            elsewhere: elsewhere.as_ref().map(|n| Other {
                network: n.clone(),
                id: elsewhere_id.clone().unwrap_or_default(),
                direct: direct.elsewhere.clone(),
                name: String::new(),
            }),
            third: third.as_ref().map(|n| Other {
                network: n.clone(),
                id: third_id.clone().unwrap_or_default(),
                // The stranger has no chat with A until it writes.
                direct: None,
                name: config.names.get("third").cloned().unwrap_or_default(),
            }),
            nonce: nonce.clone(),
            connect: crate::world::CONNECT,
            scenarios: AtomicUsize::new(0),
            groups: groups.clone(),
            servers: servers.clone(),
            hands: hands.clone(),
            up: up.clone(),
            push: std::sync::Mutex::new(None),
            config: config.clone(),
        }));
    }
    Ok(runs)
}

/// The account a directory holds: configured, else the first `restore()`
/// lists.
async fn account_id(network: &dyn Network, config: &Config, role: &str) -> Result<String> {
    if let Some(id) = config.account_ids.get(role) {
        return Ok(id.clone());
    }
    let accounts = network.restore().await?;
    accounts
        .first()
        .map(|account| account.id.clone())
        .ok_or_else(|| anyhow!("the {role} directory holds no logged-in account"))
}

/// `crm_chat_network::testing::Everything` as A and as B: every capability,
/// no test accounts.
async fn self_test(entry: &Entry, root: &Path, nonce: String) -> Result<Vec<Arc<Run>>> {
    let dir = std::env::temp_dir().join("crm-chat-network-half-self-test");
    let a = (entry.open)(dir.join("a")).await?;
    let b = (entry.open)(dir.join("b")).await?;
    let config = Config {
        mention: "@a".into(),
        ..Config::default()
    };
    let kinds: Vec<DialogKind> = a.dialog_kinds().to_vec();
    Ok(kinds
        .into_iter()
        .map(|kind| {
            let capabilities = NetworkRun {
                network: a.network(),
                dialog_kinds: vec![kind],
                second_session: false,
                third_account: false,
                peer_offline: false,
                // The mock reads `:test-custom-emoji:` as a custom emoji.
                custom_emoji_text: true,
                // Not `chatTimer`: B's hands set it.
                also: vocabulary::TEST_ONLY[5..].to_vec(),
            }
            .capabilities(a.as_ref());
            Arc::new(Run {
                network: entry.name.to_owned(),
                kind,
                capabilities,
                config: config.clone(),
                dir: dir.clone(),
                samples: root.join("samples"),
                open: entry.open,
                a: a.clone(),
                a_id: "a".into(),
                a_direct: "a:1".into(),
                b: Other {
                    network: b.clone(),
                    id: "b".into(),
                    direct: Some("b:1".into()),
                    name: String::new(),
                },
                elsewhere: None,
                third: None,
                connect: std::time::Duration::from_secs(2),
                nonce: nonce.clone(),
                scenarios: AtomicUsize::new(0),
                groups: Arc::default(),
                servers: Arc::default(),
                hands: None,
                up: Arc::default(),
                push: std::sync::Mutex::new(None),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::needs;

    #[test]
    fn needs_tags_are_read() {
        let tags = [
            "needs:polls".to_owned(),
            "serial".to_owned(),
            "@needs:push".to_owned(),
        ];
        assert_eq!(needs(tags.iter()), ["polls", "push"]);
    }
}
