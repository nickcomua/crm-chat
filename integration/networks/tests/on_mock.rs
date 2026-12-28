//! The network half on made-up accounts: scenarios whose meaning changed run
//! here on the mock's world, with no network and no account. A is the mock
//! behind the trait, as the shells have it; B is its other side, which is a
//! [`Peer`] and no [`Network`], so [`BSide`] gives the few calls the steps
//! ask B's account for. What it lacks says so.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use crm_chat_core::{
    Account, AuthStep, ChatPreview, Connection, LiveEvent, Message, PushAddress, SendOptions,
    Upload,
};
use crm_chat_integration_networks::config::Config;
use crm_chat_integration_networks::run::{run_one, scenarios_dir};
use crm_chat_integration_networks::text::Nonce;
use crm_chat_integration_networks::world::{Other, Run};
use crm_chat_mock_network::{MockNetwork, MockPeer};
use crm_chat_network::peer::{Conversation, NetworkRun, Peer};
use crm_chat_network::{
    Backfill, DialogKind, Error, Jump, LoginInput, LoginKind, LoginMethod, Network, Result,
};

const A: &str = "a";
const B: &str = "b";
/// The direct chat between them, as A and as B name it.
const A_CHAT: &str = "a:b";
const B_CHAT: &str = "b";

/// B's account: its chat with A, and nothing else.
struct BSide(MockPeer);

impl BSide {
    fn all(&self) -> Result<Vec<Message>> {
        self.0.history(&Conversation::Direct)
    }

    fn lacks<T>(&self, what: &str) -> Result<T> {
        Err(Error::new(format!("B on the mock has no {what}")))
    }
}

#[async_trait]
impl Network for BSide {
    fn network(&self) -> crm_chat_core::Network {
        crm_chat_core::Network::Telegram
    }

    async fn restore(&self) -> Result<Vec<Account>> {
        self.0.go_online().await?;
        Ok(Vec::new())
    }

    async fn close(&self) {
        let _ = self.0.go_offline().await;
    }

    async fn logout(&self, _: &str) -> Result<()> {
        self.lacks("logout")
    }

    async fn load_account(&self, _: &str) -> Result<Account> {
        self.lacks("load_account")
    }

    fn login_kinds(&self) -> &'static [LoginKind] {
        &[]
    }

    async fn begin_login(&self, _: &str, _: LoginMethod) -> Result<AuthStep> {
        self.lacks("begin_login")
    }

    async fn submit(&self, _: &str, _: LoginInput) -> Result<AuthStep> {
        self.lacks("submit")
    }

    async fn poll(&self, _: &str) -> Result<AuthStep> {
        self.lacks("poll")
    }

    async fn connection(&self, _: &str) -> Result<Connection> {
        Ok(Connection::Ready)
    }

    async fn chat_previews(&self, _: &str) -> Result<Vec<ChatPreview>> {
        Ok(vec![self.0.view(&Conversation::Direct).await?.preview])
    }

    async fn messages(&self, _: &str, _: &str, before: Option<&str>) -> Result<Vec<Message>> {
        const PAGE: usize = 30;
        let mut all = self.all()?;
        if let Some(before) = before {
            let at = all.iter().position(|m| m.id == before);
            all.truncate(at.ok_or_else(|| Error::new(format!("B has no message {before}")))?);
        }
        Ok(all.split_off(all.len().saturating_sub(PAGE)))
    }

    /// Nothing of B's is followed here: the steps look at the chat.
    async fn updates(&self, _: &str, _: bool) -> Result<Vec<LiveEvent>> {
        tokio::time::sleep(Duration::from_millis(200)).await;
        Ok(Vec::new())
    }

    async fn send_message(
        &self,
        _: &str,
        _: &str,
        text: &str,
        _: Option<&str>,
        _: &SendOptions,
    ) -> Result<Message> {
        let id = self.0.send(&Conversation::Direct, text).await?;
        let sent = self.all()?.into_iter().find(|m| m.id == id);
        sent.ok_or_else(|| Error::new("B's message is not in the chat"))
    }

    async fn mark_read(&self, _: &str, _: &str, _: &[String]) -> Result<()> {
        self.0.read(&Conversation::Direct).await
    }

    async fn react(&self, _: &str, _: &str, _: &str, _: &str, _: bool) -> Result<()> {
        self.lacks("react")
    }

    async fn set_draft(&self, _: &str, _: &str, _: &str) -> Result<()> {
        self.lacks("set_draft")
    }

    async fn file(&self, _: &str, _: i32) -> Result<String> {
        self.lacks("file")
    }

    async fn file_path(&self, _: &str, _: i32) -> Result<String> {
        self.lacks("file_path")
    }

    async fn upload_part(&self, _: &str, _: Option<&str>, _: u64, _: &str) -> Result<String> {
        self.lacks("upload_part")
    }

    async fn upload_abort(&self, _: &str, _: &str) -> Result<()> {
        self.lacks("upload_abort")
    }

    async fn send_media(&self, _: &str, _: &str, _: Upload) -> Result<Message> {
        self.lacks("send_media")
    }

    async fn set_push_address(&self, _: &str, _: Option<PushAddress>) -> Result<()> {
        Ok(())
    }

    fn backfill(&self) -> Option<&dyn Backfill> {
        Some(self)
    }

    fn jump(&self) -> Option<&dyn Jump> {
        Some(self)
    }
}

#[async_trait]
impl Backfill for BSide {
    async fn first_message(&self, _: &str, _: &str) -> Result<Option<String>> {
        Ok(self.all()?.first().map(|m| m.id.clone()))
    }

    async fn cancel_first_message(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }

    async fn set_background_download(&self, _: &str, _: bool) -> Result<()> {
        self.lacks("set_background_download")
    }
}

#[async_trait]
impl Jump for BSide {
    async fn messages_around(&self, _: &str, _: &str, _: &str) -> Result<Vec<Message>> {
        self.all()
    }

    async fn messages_after(&self, _: &str, _: &str, _: &str) -> Result<Vec<Message>> {
        self.lacks("messages_after")
    }
}

/// A run on a new world of the mock whose chat with B has `history` messages.
async fn on_mock(root: &Path, history: usize) -> Arc<Run> {
    let mock = MockNetwork::new(root.to_path_buf());
    let b = mock.peer_b();
    for n in 0..history {
        b.send(&Conversation::Direct, &format!("history {n}"))
            .await
            .expect("B writes");
    }
    let kind = DialogKind::Plain;
    let capabilities = NetworkRun {
        dialog_kinds: vec![kind],
        ..NetworkRun::of(&mock)
    }
    .capabilities(&mock);
    Arc::new(Run {
        network: "mock".into(),
        kind,
        capabilities,
        config: Config::default(),
        dir: root.to_path_buf(),
        samples: PathBuf::new(),
        // Only the login scenarios open another.
        open: |_| Box::pin(async { Err(anyhow::anyhow!("no login on the mock here")) }),
        a: Arc::new(mock),
        a_id: A.into(),
        a_direct: A_CHAT.into(),
        b: Other {
            network: Arc::new(BSide(b)),
            id: B.into(),
            direct: Some(B_CHAT.into()),
            name: "B".into(),
        },
        elsewhere: None,
        third: None,
        connect: Duration::from_secs(20),
        nonce: Nonce::run(),
        scenarios: AtomicUsize::new(0),
        groups: Arc::default(),
        servers: Arc::default(),
        hands: None,
        up: Arc::default(),
        push: std::sync::Mutex::new(None),
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_paged_back_in_ghost_mode_is_unread_on_the_network() {
    let root = std::env::temp_dir().join(format!("crm-chat-on-mock-{}", std::process::id()));
    // The newest page and three before it, of 30 messages each.
    let run = on_mock(&root, 125).await;
    let scenarios = scenarios_dir().canonicalize().expect("the scenarios");
    let only = "Paging back to the first message reads nothing";
    let outcome = run_one(run, &scenarios, Some(only), false).await;
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        (outcome.passed, outcome.failed, outcome.errors),
        (1, 0, 0),
        "skipped: {:?}",
        outcome.skipped
    );
}

/// With no test hooks B's story is the one it has up already, as on
/// Instagram.
#[tokio::test(flavor = "multi_thread")]
async fn a_story_b_has_up_already_is_reacted_to() {
    let root = std::env::temp_dir().join(format!("crm-chat-stories-{}", std::process::id()));
    let run = on_mock(&root, 0).await;
    let scenarios = scenarios_dir().canonicalize().expect("the scenarios");
    let only =
        "B's story is among A's stories|A's reaction to B's story is still shown after a restart";
    let outcome = run_one(run, &scenarios, Some(only), false).await;
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        (outcome.passed, outcome.failed, outcome.errors),
        (2, 0, 0),
        "skipped: {:?}",
        outcome.skipped
    );
}

/// The tests of this file run side by side, each with accounts of its own: a
/// scenario of one that opened on the other's would read its chats there.
#[tokio::test]
async fn runs_at_once_keep_to_their_own_accounts() {
    let root = std::env::temp_dir().join(format!("crm-chat-at-once-{}", std::process::id()));
    let (one, other) = (
        on_mock(&root.join("one"), 0).await,
        on_mock(&root.join("other"), 0).await,
    );
    let scenarios = scenarios_dir().canonicalize().expect("the scenarios");
    // Two each: the second opens once the other run has begun.
    let only = Some("A message from B shows live|Several messages arrive in the order");
    let (first, second) = tokio::join!(
        run_one(one.clone(), &scenarios, only, false),
        run_one(other.clone(), &scenarios, only, false),
    );
    let _ = std::fs::remove_dir_all(&root);
    let opened = |run: &Run| run.scenarios.load(Ordering::SeqCst);
    assert_eq!((opened(&one), opened(&other)), (2, 2));
    assert_eq!((first.passed, second.passed), (2, 2));
}
