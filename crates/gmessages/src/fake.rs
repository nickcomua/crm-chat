//! A relay and a phone for the tests, on this machine only: it speaks the
//! same HTTP, keeps conversations, and checks what a real one would (the
//! token, the keys of the pairing, the renewal's signature).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use prost::Message;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::crypto::Keys;
use crate::pblite::{self, at, message};
use crate::relay::Hosts;
use crate::ukey2::{self, Agreed};
use crate::wire::{self, Action};

#[derive(Default)]
struct World {
    token: Vec<u8>,
    /// The one a renewal replaced: a request under way may still have it.
    before: Vec<u8>,
    tokens: u8,
    /// How long a token is given for, in microseconds.
    life: i64,
    /// The relay does not know this token any more, though it would renew it.
    lost: Option<Vec<u8>>,
    /// Every request to the phone is refused with this code.
    refuses: Option<i64>,
    /// The next request reaches the phone, but the relay answers with an
    /// error of its own, and refuses the one after.
    unclear: Option<bool>,
    /// So many long polls find no network.
    unreachable: usize,
    /// Requests to the phone the relay refused, by their ids.
    refused: Vec<String>,
    /// Renewals give short tokens too, so every request asks for one.
    brief: bool,
    renewal: Option<VerifyingKey>,
    keys: Option<Keys>,
    paired: bool,
    /// The open long poll.
    poll: Option<mpsc::UnboundedSender<Option<String>>>,
    /// Sent and not acknowledged.
    held: Vec<(String, String)>,
    count: usize,
    /// The id updates go under.
    updates: String,
    conversations: Vec<wire::Conversation>,
    texts: Vec<wire::Text>,
    files: HashMap<String, Vec<u8>>,
    asked: Vec<(i32, Vec<u8>)>,
    asleep: bool,
    refuse: bool,
    /// Answers a sent message only after its copy went out.
    copy_first: bool,
    /// Sends no copy on its own: it is in the history only.
    no_copy: bool,
    contacts: Vec<wire::Contact>,
    /// Pictures, by the id of a person or a contact.
    faces: HashMap<String, Vec<u8>>,
    /// New groups are RCS ones, once asked for as such.
    rcs_groups: bool,
    account: Account,
    /// Where pushes go: the kind, the endpoint and the two keys.
    pushes: Option<Vec<String>>,
    /// The relay takes no push address, and answers this to one.
    no_pushes: Option<(u16, &'static str)>,
    /// How often it was given one.
    pushes_given: usize,
    /// RCS does not work, though conversations are of that kind.
    no_rcs: bool,
    /// The phone's cards, once it tells of them.
    sims: Vec<wire::SimCard>,
    /// Whether RCS is on, once it says so.
    rcs: Option<bool>,
    /// What went through the carrier, and cost money.
    carried: Vec<String>,
    /// Numbers without RCS, and those with it but without encryption.
    plain: Vec<String>,
    unencrypted: Vec<String>,
    /// Numbers blocked with no conversation left.
    blocked: Vec<wire::Contact>,
}

/// The Google account, its phone's part of a pairing, and what is to go
/// wrong with it.
#[derive(Default)]
struct Account {
    /// The accounts the browser is logged in to.
    names: Vec<String>,
    /// The computer that introduced itself, until it is given a login.
    device: String,
    phones: Vec<(String, i64, wire::PairingState)>,
    /// The numbers the devices have for pairing, in a list of their own.
    numbers: Vec<(String, u64)>,
    seen: i64,
    /// How Google refuses the account: an error's code and Tachyon's.
    refuses: Option<(i64, i64)>,
    /// Google wants its check's result: whether it takes the one it gets.
    wants_proof: Option<bool>,
    /// The results that came with a registration or a renewal.
    proofs: Vec<Value>,
    /// How the phone does, by code: at the first message, or the last.
    turns_down: Option<(bool, i32)>,
    /// Which emoji and keys the phone settles for.
    revisions: (i32, i32),
    first: Vec<u8>,
    second: Vec<u8>,
    key: Option<p256::SecretKey>,
    agreed: Option<Agreed>,
    /// The request the person's choice answers, and its attempt.
    asks: Option<(String, String)>,
    /// How the app says it is listed: whether as a tablet, and the kind.
    listed: Option<(bool, i32)>,
    attempt: String,
    cancelled: Vec<String>,
    logged_out: usize,
    /// The new cookies Google handed out, by the window's HSID.
    turns: HashMap<String, usize>,
    /// The tokens of logins that a later one took the place of.
    replaced: Vec<Vec<u8>>,
}

pub const PHONE: &str = "0b5d7a52-9a4e-4d0c-8f5e-2f1f7f1d9c11";
pub const OLD_PHONE: &str = "7c1d2b1e-3f60-4a55-9d0a-6a0a5a1f0002";

#[derive(Clone)]
pub struct Fake {
    world: Arc<Mutex<World>>,
    /// Whether answers to renewals wait, and how many did.
    late: Arc<tokio::sync::watch::Sender<(bool, usize)>>,
    pub address: String,
}

fn phone(id: &str, on: bool, since: u64) -> (String, i64, wire::PairingState) {
    (id.to_owned(), 1, wire::PairingState { on, since })
}

pub fn text(id: &str, conversation: &str, sender: &str, at: i64, words: &str) -> wire::Text {
    wire::Text {
        id: id.to_owned(),
        conversation: conversation.to_owned(),
        sender: sender.to_owned(),
        at: at * 1000,
        kind: 4,
        status: Some(wire::Status {
            status: if sender == "1" { 1 } else { 100 },
            ..Default::default()
        }),
        parts: vec![wire::Part {
            words: Some(wire::Words {
                text: words.to_owned(),
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

pub fn person(id: &str, name: &str, number: &str, is_me: bool) -> wire::Person {
    wire::Person {
        id: Some(wire::PersonId {
            kind: 1,
            number: number.to_owned(),
            id: id.to_owned(),
        }),
        full_name: name.to_owned(),
        visible: true,
        is_me,
        sim: is_me.then_some(wire::Sim { kind: 2, number: 1 }),
        ..Default::default()
    }
}

/// A card this account is `person` with.
pub fn sim(
    person: &str,
    slot: i32,
    carrier: &str,
    number: &str,
    rcs: Option<bool>,
) -> wire::SimCard {
    wire::SimCard {
        rcs: rcs.map(|enabled| wire::SimRcs { enabled }),
        data: Some(wire::SimData {
            sim: Some(wire::Sim {
                kind: 2,
                number: slot,
            }),
            carrier: carrier.to_owned(),
            subscription: slot.into(),
            shown_number: number.to_owned(),
            ..Default::default()
        }),
        person: Some(wire::OtherId {
            id: person.to_owned(),
        }),
    }
}

pub fn contact(id: &str, person: &str, name: &str, number: &str) -> wire::Contact {
    wire::Contact {
        id: id.to_owned(),
        person: person.to_owned(),
        name: name.to_owned(),
        number: Some(wire::Number {
            kind: 2,
            number: number.to_owned(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A number the phone begins no conversation with.
pub const NO_NUMBER: &str = "+15550199";

/// A conversation of this account (person 1) with Ann (person 2).
pub fn with_ann(id: &str) -> wire::Conversation {
    wire::Conversation {
        id: id.to_owned(),
        name: "Ann".to_owned(),
        me: "1".to_owned(),
        folder: 1,
        kind: 2,
        people: vec![
            person("1", "Me", "+15550100", true),
            person("2", "Ann", "+15550101", false),
        ],
        ..Default::default()
    }
}

struct Ask {
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn read(stream: &mut TcpStream) -> Option<Ask> {
    let mut held = Vec::new();
    let end = loop {
        if let Some(end) = held.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if stream.read_buf(&mut held).await.ok()? == 0 {
            return None;
        }
    };
    let head = String::from_utf8(held[..end].to_vec()).ok()?;
    let mut body = held.split_off(end + 4);
    let mut lines = head.lines();
    let path = lines.next()?.split(' ').nth(1)?.to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(name, value)| (name.to_lowercase(), value.to_owned()))
        .collect();
    let length = headers
        .get("content-length")
        .and_then(|length| length.parse().ok())
        .unwrap_or(0);
    while body.len() < length {
        if stream.read_buf(&mut body).await.ok()? == 0 {
            return None;
        }
    }
    Some(Ask {
        path,
        headers,
        body,
    })
}

async fn answer(stream: &mut TcpStream, status: u16, headers: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status} X\r\nconnection: close\r\ncontent-length: {}\r\n{headers}\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.shutdown().await;
}

impl Fake {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            late: Arc::new(tokio::sync::watch::Sender::new((false, 0))),
            world: Arc::new(Mutex::new(World {
                life: 86_400_000_000,
                account: Account {
                    names: vec!["ann@example.org".to_owned()],
                    phones: vec![
                        phone(OLD_PHONE, true, 1_000),
                        phone(PHONE, true, 2_000),
                        ("computer".to_owned(), 3, wire::PairingState::default()),
                    ],
                    revisions: (1, 1),
                    ..Account::default()
                },
                ..World::default()
            })),
        };
        let server = fake.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let server = server.clone();
                tokio::spawn(async move {
                    if let Some(ask) = read(&mut stream).await {
                        server.serve(&mut stream, ask).await;
                    }
                });
            }
        });
        fake
    }

    pub fn hosts(&self) -> Hosts {
        Hosts {
            pairing: self.address.clone(),
            messaging: self.address.clone(),
            site: self.address.clone(),
            accounts: self.address.clone(),
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap()
    }

    // The test's hand on the phone.

    /// The phone has this conversation now, in place of an older state of it.
    pub fn have(&self, conversation: wire::Conversation) {
        let mut world = self.world();
        world.conversations.retain(|one| one.id != conversation.id);
        world.conversations.push(conversation);
    }

    pub fn had(&self, text: wire::Text) {
        self.world().texts.push(text);
    }

    pub fn has_file(&self, id: &str, sealed: Vec<u8>) {
        self.world().files.insert(id.to_owned(), sealed);
    }

    pub fn file(&self, id: &str) -> Vec<u8> {
        self.world().files[id].clone()
    }

    pub fn short_tokens(&self) {
        self.world().life = 1_000_000;
    }

    /// Every token is due for a renewal at once, a renewed one too.
    pub fn brief_tokens(&self) {
        self.short_tokens();
        self.world().brief = true;
    }

    /// Whether the answers to renewals wait.
    pub fn hold_renewals(&self, hold: bool) {
        self.late.send_modify(|late| late.0 = hold);
    }

    /// How many renewals were held back so far.
    pub fn renewals_held(&self) -> usize {
        self.late.borrow().1
    }

    /// Where the relay sends the login's pushes.
    pub fn pushes(&self) -> Option<Vec<String>> {
        self.world().pushes.clone()
    }

    pub fn forgets_pushes(&self) {
        self.world().pushes = None;
    }

    /// The login kept in `dir` is due for a renewal.
    pub fn expire_tokens(&self, dir: &std::path::Path) {
        let mut session = crate::session::Session::load(dir).unwrap();
        session.token_until = crate::session::now() + 1000;
        session.save(dir).unwrap();
    }

    pub fn takes_no_pushes(&self, status: u16, body: &'static str) {
        self.world().no_pushes = Some((status, body));
    }

    pub fn pushes_given(&self) -> usize {
        self.world().pushes_given
    }

    /// The relay forgets the token it gave last; the login it still renews.
    pub fn loses_token(&self) {
        let mut world = self.world();
        world.lost = Some(world.token.clone());
    }

    /// The relay forgets the whole login, and says so only when asked.
    pub fn forgets_login(&self) {
        self.world().paired = false;
    }

    pub fn refuses_requests(&self, code: Option<i64>) {
        self.world().refuses = code;
    }

    pub fn answers_unclearly(&self) {
        self.world().unclear = Some(false);
    }

    /// The ids of the requests the relay refused.
    pub fn refused(&self) -> Vec<String> {
        self.world().refused.clone()
    }

    pub fn tokens_given(&self) -> u8 {
        self.world().tokens
    }

    pub fn sleep(&self, asleep: bool) {
        self.world().asleep = asleep;
    }

    pub fn refuse(&self, refuse: bool) {
        self.world().refuse = refuse;
    }

    pub fn knows(&self, contacts: Vec<wire::Contact>) {
        self.world().contacts = contacts;
    }

    pub fn has_face(&self, id: &str, image: &[u8]) {
        self.world().faces.insert(id.to_owned(), image.to_vec());
    }

    pub fn rcs_groups(&self) {
        self.world().rcs_groups = true;
    }

    /// The conversation is as this from now on, and the phone says so or not.
    pub fn becomes(&self, conversation: wire::Conversation, says: bool) {
        let mut world = self.world();
        world.conversations.retain(|one| one.id != conversation.id);
        world.conversations.push(conversation.clone());
        if says {
            world.update(&wire::Update {
                conversations: Some(wire::ChangedConversations {
                    conversations: vec![conversation],
                }),
                ..Default::default()
            });
        }
    }

    /// The phone has these cards, and says so now and at each connection.
    pub fn sims(&self, sims: Vec<wire::SimCard>) {
        let mut world = self.world();
        world.sims = sims;
        if world.keys.is_some() && !world.updates.is_empty() {
            world.tell_settings();
        }
    }

    /// RCS is turned on or off on the phone, which says so.
    pub fn turn_rcs(&self, on: bool) {
        let mut world = self.world();
        world.rcs = Some(on);
        world.no_rcs = !on;
        if world.keys.is_some() && !world.updates.is_empty() {
            world.tell_settings();
        }
    }

    pub fn has_no_rcs(&self, number: &str) {
        self.world().plain.push(number.to_owned());
    }

    pub fn does_not_encrypt(&self, number: &str) {
        self.world().unencrypted.push(number.to_owned());
    }

    pub fn has_blocked(&self, contact: wire::Contact) {
        self.world().blocked.push(contact);
    }

    pub fn no_rcs(&self) {
        self.world().no_rcs = true;
    }

    /// What went as SMS or MMS.
    pub fn carried(&self) -> Vec<String> {
        self.world().carried.clone()
    }

    pub fn no_copy(&self) {
        self.world().no_copy = true;
    }

    pub fn copy_first(&self) {
        self.world().copy_first = true;
    }

    // The Google account's side.

    pub fn accounts(&self, names: &[&str]) {
        self.world().account.names = names.iter().map(|name| (*name).to_owned()).collect();
    }

    /// The account has these phones: id, whether pairing is on, since when.
    pub fn phones(&self, phones: &[(&str, bool, u64)]) {
        self.world().account.phones = phones
            .iter()
            .map(|(id, on, since)| phone(id, *on, *since))
            .collect();
    }

    /// The account's devices are listed once more, with these numbers.
    pub fn numbers(&self, numbers: &[(&str, u64)]) {
        self.world().account.numbers = numbers
            .iter()
            .map(|(id, number)| ((*id).to_owned(), *number))
            .collect();
    }

    /// When Google last heard from the phones, in Unix microseconds.
    pub fn seen(&self, at: i64) {
        self.world().account.seen = at;
    }

    pub fn google_refuses(&self, code: i64, detail: i64) {
        self.world().account.refuses = Some((code, detail));
    }

    /// From now on Google wants its check's result, and takes it or not.
    pub fn wants_proof(&self, takes: bool) {
        self.world().account.wants_proof = Some(takes);
    }

    /// What came for a result with each registration and renewal, in turn.
    pub fn proofs(&self) -> Vec<Value> {
        self.world().account.proofs.clone()
    }

    /// The phone turns pairings down with `why`, at once or in place of
    /// asking the person.
    pub fn phone_turns_down(&self, at_once: bool, why: i32) {
        self.world().account.turns_down = Some((at_once, why));
    }

    pub fn settles_for(&self, emoji: i32, keys: i32) {
        self.world().account.revisions = (emoji, keys);
    }

    /// The emoji the person should tap; `None` while the phone asks for none.
    pub fn listed(&self) -> Option<(bool, i32)> {
        self.world().account.listed
    }

    pub fn emoji(&self) -> Option<String> {
        let world = self.world();
        world.account.asks.as_ref()?;
        let proof = world.account.agreed.as_ref()?.proof;
        crate::emoji::of(&proof, world.account.revisions.0)
    }

    /// The person taps `emoji` on the phone.
    pub fn tap(&self, emoji: &str) {
        let right = self.emoji().as_deref() == Some(emoji);
        let mut world = self.world();
        if right {
            world.agree();
        } else {
            world.turn_down(5);
        }
    }

    /// The person closes the question on the phone, or lets it be.
    pub fn no_tap(&self, why: i32) {
        self.world().turn_down(why);
    }

    pub fn cancelled(&self) -> Vec<String> {
        self.world().account.cancelled.clone()
    }

    pub fn logged_out(&self) -> usize {
        self.world().account.logged_out
    }

    /// The person removes this computer on the phone, which says so itself.
    pub fn unpair(&self) {
        let mut world = self.world();
        let notice = wire::Notice {
            unpaired: Some(wire::Empty {}),
        };
        let id = world.updates.clone();
        world.say(&id, Action::Updates as i32, notice.encode_to_vec());
    }

    pub fn paired(&self) -> bool {
        self.world().paired
    }

    pub fn update(&self, update: wire::Update) {
        self.world().update(&update);
    }

    /// A message arrives at, or changes on, the phone.
    pub fn text(&self, text: wire::Text) {
        let mut world = self.world();
        world.texts.retain(|known| known.id != text.id);
        world.texts.push(text.clone());
        world.update(&wire::Update {
            messages: Some(wire::Messages {
                messages: vec![text],
            }),
            ..Default::default()
        });
    }

    pub fn texts(&self) -> Vec<wire::Text> {
        self.world().texts.clone()
    }

    /// The bodies the phone was asked `action` with.
    pub fn asked<M: Message + Default>(&self, action: Action) -> Vec<M> {
        let world = self.world();
        let asked = world.asked.iter().filter(|(a, _)| *a == action as i32);
        asked
            .map(|(_, body)| M::decode(&body[..]).unwrap())
            .collect()
    }

    /// The device loses its network: the long poll ends, and the next `times`
    /// do not come through.
    pub fn cut_off(&self, times: usize) {
        let mut world = self.world();
        world.poll = None;
        world.unreachable = times;
    }

    pub fn still_cut_off(&self) -> bool {
        self.world().unreachable > 0
    }

    pub fn drop_poll(&self) {
        self.world().poll = None;
    }

    /// The long poll ends, and the next one begins with `text` as it once was.
    pub fn replay(&self, text: wire::Text) {
        let mut world = self.world();
        world.poll = None;
        world.update(&wire::Update {
            messages: Some(wire::Messages {
                messages: vec![text],
            }),
            ..Default::default()
        });
    }

    pub fn held(&self) -> usize {
        self.world().held.len()
    }

    // The relay.

    async fn serve(&self, stream: &mut TcpStream, ask: Ask) {
        let method = ask.path.rsplit('/').next().unwrap_or_default();
        if ask.path == "/web/config" {
            let names = self.world().account.names.clone();
            let known = ask.headers.contains_key("cookie");
            let mut config = vec![json!("messages.web.frontend-20270103.08_p0")];
            if known {
                config.extend([Value::Null, Value::Null, Value::Null]);
                config.push(json!([null, names[0], null, "a-device"]));
                config.push(json!(names.iter().map(|name| [name]).collect::<Vec<_>>()));
            }
            return answer(stream, 200, "", json!(config).to_string().as_bytes()).await;
        }
        if ask.path == "/Logout" {
            assert!(ask.headers["cookie"].contains("SID=sid"));
            self.world().account.logged_out += 1;
            return answer(stream, 302, "location: /\r\n", b"").await;
        }
        if ask.path.starts_with("/upload") {
            return self.files(stream, &ask).await;
        }
        assert_eq!(ask.headers["origin"], "https://messages.google.com");
        let refused = self.google(&ask).or_else(|| self.proof(method, &ask.body));
        if let Some((code, detail)) = refused {
            let kind = "type.googleapis.com/x.TachyonError";
            let said = json!([code, "no", [[kind, [detail]]]]).to_string();
            return answer(stream, 403, "", said.as_bytes()).await;
        }
        if method == "ReceiveMessages" {
            return self.poll(stream, &ask).await;
        }
        let (status, body) = match method {
            "SignInGaia" => (200, self.sign_in(&ask.body)),
            _ => self.json(method, &ask.body),
        };
        if method == "RegisterRefresh" && self.late.borrow().0 {
            self.late.send_modify(|late| late.1 += 1);
            let _ = self.late.subscribe().wait_for(|late| !late.0).await;
        }
        // Google turns its cookies over now and then.
        let cookie = if ask.headers.contains_key("cookie") {
            let mut world = self.world();
            let turns = world.account.turns.entry(window_of(&ask)).or_default();
            *turns += 1;
            format!("set-cookie: SIDCC={turns}; Path=/\r\n")
        } else {
            String::new()
        };
        answer(stream, status, &cookie, &body).await;
    }

    /// Checks that a call of the login carries its cookies and their
    /// proof. Answers how it is refused.
    fn google(&self, ask: &Ask) -> Option<(i64, i64)> {
        let world = self.world();
        assert!(ask.headers["user-agent"].contains("the login window"));
        let cookies = &ask.headers["cookie"];
        assert!(cookies.contains("SID=sid") && cookies.contains("SAPISID=sapisid"));
        if world.account.turns.contains_key(&window_of(ask))
            && !ask.path.ends_with("ReceiveMessages")
        {
            assert!(cookies.contains("SIDCC="), "the renewed cookie");
        }
        let proof = &ask.headers["authorization"];
        let at = proof["SAPISIDHASH ".len()..].split('_').next().unwrap();
        let expected = crate::crypto::cookie_proof(
            "sapisid",
            at.parse().unwrap(),
            "https://messages.google.com",
        );
        assert_eq!(*proof, expected);
        world.account.refuses
    }

    /// Looks at the check's result where Google does.
    fn proof(&self, method: &str, body: &[u8]) -> Option<(i64, i64)> {
        let at_proof: &[usize] = match method {
            "SignInGaia" => &[2, 39],
            "RegisterRefresh" => &[13, 39],
            _ => return None,
        };
        let ask: Value = serde_json::from_slice(body).unwrap();
        let proof = at(&ask, at_proof).clone();
        if method == "SignInGaia" && at(&ask, &[2, 36]).is_null() {
            assert!(proof.is_null(), "nothing is registered yet");
            return None;
        }
        let mut world = self.world();
        if method == "RegisterRefresh" && !proof.is_null() {
            assert_eq!(at(&ask, &[13, 1, 2]), &json!(world.account.device));
        }
        world.account.proofs.push(proof.clone());
        let takes = world.account.wants_proof?;
        (proof.is_null() || !takes).then_some((7, 49))
    }

    fn sign_in(&self, body: &[u8]) -> Vec<u8> {
        let ask: Value = serde_json::from_slice(body).unwrap();
        let device = pblite::read_text(at(&ask, &[2, 1, 2]));
        assert!(device.starts_with("messages-web-") && device.len() == 45);
        assert_eq!(at(&ask, &[1, 3]), "GDitto");
        assert_eq!(at(&ask, &[4]), "GDitto");
        let mut world = self.world();
        let phones: Vec<Value> = world
            .account
            .phones
            .iter()
            .map(|(id, kind, state)| {
                message([
                    (1, pblite::bytes(id.as_bytes())),
                    (3, json!(kind)),
                    (7, json!(world.account.seen.to_string())),
                    (8, pblite::bytes(&state.encode_to_vec())),
                ])
            })
            .collect();
        let numbers = world.account.numbers.iter().map(|(id, number)| {
            message([
                (1, pblite::bytes(id.as_bytes())),
                (4, json!(1)),
                (7, json!(number.to_string())),
            ])
        });
        let numbers: Vec<Value> = numbers.collect();
        let owner = json!(["1", "Ann@example.org", "GDitto"]);
        let mut token = Value::Null;
        let key = pblite::read_bytes(at(&ask, &[2, 36]));
        if key.is_empty() {
            assert_eq!(at(&ask, &[3]), 1);
        } else {
            let key = wire::RenewalKey::decode(&key[..]).unwrap().key;
            world.renewal = Some(VerifyingKey::from_public_key_der(&key).unwrap());
            // A new device: what waited for the one before is not for it.
            let before = std::mem::take(&mut world.token);
            world.account.replaced.push(before);
            world.held.clear();
            world.tokens += 1;
            world.token = vec![world.tokens; 8];
            world.account.device = device;
            world.paired = true;
            token = json!([pblite::bytes(&world.token), world.life.to_string()]);
        }
        let answer = message([(3, json!([[owner], numbers, phones])), (4, token)]);
        answer.to_string().into_bytes()
    }

    fn json(&self, method: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let ask: Value = serde_json::from_slice(body).unwrap();
        let mut world = self.world();
        let auth = if method == "SendMessage" { 3 } else { 1 };
        let token = pblite::read_bytes(at(&ask, &[auth, 6]));
        if !world.paired || world.account.replaced.contains(&token) {
            return (401, Vec::new());
        }
        assert!(
            token == world.token || token == world.before,
            "{method} with the current token"
        );
        if method != "SendMessage" {
            assert_eq!(at(&ask, &[1, 3]), "GDitto");
        }
        if method != "RegisterRefresh" {
            let lost = world.lost.as_ref() == Some(&token);
            let refuses = world.refuses.filter(|_| method == "SendMessage");
            if let Some(code) = lost.then_some(16).or(refuses) {
                world.refused.push(pblite::read_text(at(&ask, &[auth, 1])));
                let status = if code == 5 { 404 } else { 401 };
                return (status, json!([code, "no"]).to_string().into_bytes());
            }
        }
        match method {
            "RegisterRefresh" => {
                let id = pblite::read_text(at(&ask, &[1, 1]));
                let time = pblite::read_text(at(&ask, &[3]));
                let signature = pblite::read_bytes(at(&ask, &[4]));
                let signature = Signature::from_der(&signature).unwrap();
                let key = world.renewal.unwrap();
                key.verify(format!("{id}:{time}").as_bytes(), &signature)
                    .unwrap();
                let said = at(&ask, &[13, 23]);
                assert_eq!(said.is_null(), at(&ask, &[13, 9]).is_array());
                if !said.is_null() {
                    assert_eq!(at(said, &[1]), 3);
                    let address = at(said, &[102]).as_array().unwrap();
                    world.pushes_given += 1;
                    if let Some((status, body)) = world.no_pushes {
                        return (status, body.as_bytes().to_vec());
                    }
                    let address: Vec<String> = address.iter().map(pblite::read_text).collect();
                    world.pushes = (!address.is_empty()).then_some(address);
                }
                world.tokens += 1;
                let next = vec![world.tokens; 8];
                world.before = std::mem::replace(&mut world.token, next);
                if !world.brief {
                    world.life = 86_400_000_000;
                }
                let token = json!([pblite::bytes(&world.token), world.life.to_string()]);
                let answer = message([(2, token)]);
                (200, answer.to_string().into_bytes())
            }
            "AckMessages" => {
                for taken in at(&ask, &[4]).as_array().unwrap() {
                    let id = pblite::read_text(at(taken, &[1]));
                    world.held.retain(|(held, _)| *held != id);
                }
                (200, b"[]".to_vec())
            }
            "SendMessage" => {
                let data = pblite::read_bytes(at(&ask, &[2, 12]));
                let request = wire::Request::decode(&data[..]).unwrap();
                assert_eq!(at(&ask, &[1, 2]), "ann@example.org");
                let to = pblite::read_bytes(at(&ask, &[9, 1]));
                assert_eq!(to, PHONE.as_bytes(), "the phone chosen");
                let kind = pblite::read_int(at(&ask, &[2, 23, 2]));
                let pairing = matches!(request.action, 44 | 47);
                assert_eq!(kind == 20, pairing);
                match world
                    .unclear
                    .filter(|_| request.action == Action::SendMessage as i32)
                {
                    Some(true) => {
                        world.unclear = None;
                        return (401, b"[16]".to_vec());
                    }
                    Some(false) => {
                        world.unclear = Some(true);
                        world.asked(&request);
                        return (503, Vec::new());
                    }
                    None => {}
                }
                world.asked(&request);
                (200, b"[]".to_vec())
            }
            _ => (404, Vec::new()),
        }
    }

    async fn poll(&self, stream: &mut TcpStream, ask: &Ask) {
        let body: Value = serde_json::from_slice(&ask.body).unwrap();
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let first = {
            let mut world = self.world();
            if world.unreachable > 0 {
                world.unreachable -= 1;
                return;
            }
            let token = pblite::read_bytes(at(&body, &[1, 6]));
            assert_eq!(at(&body, &[1, 3]), "GDitto");
            let known = token == world.token
                && !world.account.replaced.contains(&token)
                && world.lost.as_ref() != Some(&token);
            if !known || !world.paired {
                None
            } else {
                world.poll = Some(sender);
                let items: Vec<String> =
                    [json!([null, null, null, [world.held.len()]]).to_string()]
                        .into_iter()
                        .chain(world.held.iter().map(|(_, item)| item.clone()))
                        .collect();
                Some(items.join(","))
            }
        };
        let Some(first) = first else {
            return answer(stream, 401, "", b"").await;
        };
        let head = "HTTP/1.1 200 OK\r\nconnection: close\r\n\r\n[[";
        let _ = stream.write_all(format!("{head}{first}").as_bytes()).await;
        while let Some(Some(item)) = receiver.recv().await {
            let _ = stream.write_all(format!(",{item}").as_bytes()).await;
        }
        let _ = stream.write_all(b"]]").await;
        let _ = stream.shutdown().await;
    }

    async fn files(&self, stream: &mut TcpStream, ask: &Ask) {
        if let Some(wanted) = ask.headers.get("x-goog-download-metadata") {
            let wanted = wire::Download::decode(&BASE64.decode(wanted).unwrap()[..]).unwrap();
            let file = self.world().files.get(&wanted.file.unwrap().id).cloned();
            return match file {
                Some(file) => answer(stream, 200, "", &file).await,
                None => answer(stream, 404, "", b"").await,
            };
        }
        if ask.path == "/upload" {
            let start = wire::StartUpload::decode(&BASE64.decode(&ask.body).unwrap()[..]).unwrap();
            assert_eq!(start.auth.unwrap().network, "GDitto");
            assert_eq!(start.phone.unwrap().source, "ann@example.org");
            let url = format!("x-goog-upload-url: {}/upload/1\r\n", self.address);
            return answer(stream, 200, &url, b"").await;
        }
        assert_eq!(ask.headers["x-goog-upload-command"], "upload, finalize");
        let id = {
            let mut world = self.world();
            let id = format!("uploaded-{}", world.files.len());
            world.files.insert(id.clone(), ask.body.clone());
            id
        };
        let done = wire::Uploaded {
            file: Some(wire::UploadedFile { id }),
        };
        let body = BASE64.encode(done.encode_to_vec());
        answer(stream, 200, "", body.as_bytes()).await;
    }
}

/// Which login window a request's cookies are from.
fn window_of(ask: &Ask) -> String {
    let cookies = &ask.headers["cookie"];
    let hsid = cookies
        .split("; ")
        .find_map(|one| one.strip_prefix("HSID="));
    hsid.expect("the window's HSID").to_owned()
}

impl World {
    fn push(&mut self, route: i64, data: Vec<u8>) {
        self.count += 1;
        let id = format!("item-{}", self.count);
        let incoming = message([
            (1, json!(id)),
            (2, json!(route)),
            (12, pblite::bytes(&data)),
        ]);
        let item = message([(2, incoming)]).to_string();
        self.held.push((id, item.clone()));
        if let Some(poll) = &self.poll {
            let _ = poll.send(Some(item));
        }
    }

    fn respond(&mut self, id: &str, action: i32, body: &[u8]) {
        let sealed = self.keys.as_ref().unwrap().seal(body);
        let response = wire::Response {
            request: id.to_owned(),
            action,
            sealed,
            ..Default::default()
        };
        self.push(19, response.encode_to_vec());
    }

    fn update(&mut self, update: &wire::Update) {
        let id = self.updates.clone();
        self.respond(&id, Action::Updates as i32, &update.encode_to_vec());
    }

    fn tell_settings(&mut self) {
        let sims = self.sims.clone();
        self.update(&wire::Update {
            settings: Some(wire::Settings {
                sims,
                rcs: self.rcs.map(|enabled| wire::SimRcs { enabled }),
            }),
            ..Default::default()
        });
    }

    /// The card a message or a reaction goes by. A real phone takes only its
    /// own.
    fn goes_by(&self, sim: Option<&wire::Sim>) -> Option<&wire::SimCard> {
        let of =
            |card: &&wire::SimCard| card.data.as_ref().and_then(|data| data.sim.as_ref()) == sim;
        let card = self.sims.iter().find(of);
        assert!(self.sims.is_empty() || card.is_some(), "no card {sim:?}");
        card
    }

    /// The phone says something unsealed.
    fn say(&mut self, id: &str, action: i32, plain: Vec<u8>) {
        let response = wire::Response {
            request: id.to_owned(),
            action,
            plain,
            ..Default::default()
        };
        self.push(19, response.encode_to_vec());
    }

    /// The person's choice: the keys hold from now on.
    fn agree(&mut self) {
        let (request, attempt) = self.account.asks.take().expect("the phone asks");
        let agreed = self.account.agreed.clone().unwrap();
        let keys = agreed.keys(self.account.revisions.1).unwrap();
        let cipher = <aes_gcm::Aes256Gcm as aes_gcm::aead::KeyInit>::new(&keys.aes.into());
        let done = wire::PairDone {
            phone: "Phone-1".to_owned(),
        };
        let text =
            aes_gcm::aead::Aead::encrypt(&cipher, &[3; 12].into(), &done.encode_to_vec()[..]);
        let answer = wire::PairAnswer {
            attempt: attempt.clone(),
            sealed: [vec![3; 12], text.unwrap()].concat(),
            ..Default::default()
        };
        self.keys = Some(keys);
        self.account.attempt = attempt;
        self.say(&request, 45, answer.encode_to_vec());
    }

    fn turn_down(&mut self, why: i32) {
        let (request, attempt) = self.account.asks.take().expect("the phone asks");
        self.refuse_pairing(&request, 45, attempt, why);
    }

    fn refuse_pairing(&mut self, request: &str, action: i32, attempt: String, why: i32) {
        let answer = wire::PairAnswer {
            failed: 1,
            why,
            attempt,
            ..Default::default()
        };
        self.say(request, action, answer.encode_to_vec());
    }

    /// The phone's part of a pairing through the Google account.
    fn pairing(&mut self, request: &wire::Request) {
        assert!(request.sealed.is_empty(), "there are no keys yet");
        if request.action == Action::CancelPairing as i32 {
            let gone = wire::Attempt::decode(&request.plain[..]).unwrap();
            self.account.asks = None;
            return self.account.cancelled.push(gone.attempt);
        }
        let ask = wire::PairAsk::decode(&request.plain[..]).unwrap();
        let browser = ask.browser.unwrap();
        assert!(browser.user_agent.contains("the login window"));
        self.account.listed = Some((browser.tablet, browser.device));
        let first = request.action == Action::PairFirst as i32;
        if let Some((at_once, why)) = self.account.turns_down {
            if at_once == first {
                return self.refuse_pairing(&request.id, request.action, ask.attempt, why);
            }
        }
        if first {
            assert_eq!((ask.emoji_revision, ask.keys_revision), (1, 1));
            assert!(ask.statement.is_empty(), "it comes with the last message");
            let key = ukey2::secret_key();
            let second = ukey2::envelope(
                ukey2::SERVER_INIT,
                &ukey2::ServerInit {
                    version: ukey2::VERSION,
                    random: vec![7; 32],
                    cipher: ukey2::CIPHER,
                    key: ukey2::write_key(&key.public_key()),
                },
            );
            let answer = wire::PairAnswer {
                attempt: ask.attempt,
                handshake: second.clone(),
                emoji_revision: self.account.revisions.0,
                keys_revision: self.account.revisions.1,
                ..Default::default()
            };
            self.account.first = ask.handshake;
            self.account.second = second;
            self.account.key = Some(key);
            return self.say(&request.id, request.action, answer.encode_to_vec());
        }
        // As a real phone does, before it shows its question.
        if ask.statement != crate::google::STATEMENT {
            let why = if ask.statement.is_empty() { 32 } else { 33 };
            return self.refuse_pairing(&request.id, request.action, ask.attempt, why);
        }
        // The key promised in the first message is the one that comes.
        let first = ukey2::Envelope::decode(&self.account.first[..]).unwrap();
        let first = ukey2::ClientInit::decode(&first.data[..]).unwrap();
        let hash = <sha2::Sha512 as sha2::Digest>::digest(&ask.handshake);
        assert_eq!(first.promises[0].hash, hash.to_vec());
        let last = ukey2::Envelope::decode(&ask.handshake[..]).unwrap();
        let last = ukey2::ClientFinish::decode(&last.data[..]).unwrap();
        self.account.agreed = Some(Agreed::new(
            self.account.key.as_ref().unwrap(),
            &ukey2::read_key(&last.key).unwrap(),
            &self.account.first,
            &self.account.second,
        ));
        self.account.asks = Some((request.id.clone(), ask.attempt));
    }

    /// A message is another now, and the phone says so.
    fn changed(&mut self, text: wire::Text) {
        self.texts.retain(|known| known.id != text.id);
        self.texts.push(text.clone());
        self.update(&wire::Update {
            messages: Some(wire::Messages {
                messages: vec![text],
            }),
            ..Default::default()
        });
    }

    fn converse(&mut self, ask: &wire::Converse) -> wire::Conversed {
        let numbers: Vec<&str> = ask.numbers.iter().map(|one| one.number.as_str()).collect();
        assert!(ask
            .numbers
            .iter()
            .all(|n| n.kind == 2 && n.again == n.number));
        if numbers.contains(&NO_NUMBER) {
            return wire::Conversed::default();
        }
        let group = numbers.len() > 1;
        if group && self.rcs_groups && ask.rcs_group != Some(true) {
            return wire::Conversed {
                conversation: None,
                status: 3,
            };
        }
        let held = self.conversations.iter().find(|held| {
            let with = |p: &wire::Person| p.id.as_ref().is_some_and(|id| id.number == numbers[0]);
            !group && !held.group && held.people.iter().any(with)
        });
        let conversation = held.cloned().unwrap_or_else(|| {
            let mut people = vec![person("1", "Me", "+15550100", true)];
            people.extend(numbers.iter().map(|number| {
                let known = self.contacts.iter().find(|one| {
                    let has = one.number.as_ref();
                    has.is_some_and(|has| has.number == *number)
                });
                let known = known.cloned().unwrap_or_default();
                let id = if known.person.is_empty() {
                    format!("p{number}")
                } else {
                    known.person
                };
                wire::Person {
                    contact: known.id,
                    ..person(&id, &known.name, number, false)
                }
            }));
            wire::Conversation {
                id: format!("new-{}", self.conversations.len()),
                name: ask.name.clone().unwrap_or_default(),
                me: "1".to_owned(),
                folder: 1,
                kind: if self.no_rcs || (group && !self.rcs_groups) {
                    1
                } else {
                    2
                },
                group,
                // As a new group is for a moment.
                read_only: group,
                people,
                ..Default::default()
            }
        });
        if held.is_none() {
            self.conversations.push(conversation.clone());
        }
        wire::Conversed {
            conversation: Some(conversation),
            status: 1,
        }
    }

    fn group(&mut self, id: &str) -> &mut wire::Conversation {
        let group = self.conversations.iter_mut().find(|one| one.id == id);
        let group = group.expect("a conversation of the phone's");
        assert!(group.group && group.kind == 2, "only an RCS group changes");
        group
    }

    fn tell_conversation(&mut self, id: &str) {
        let now = self.conversations.iter().filter(|one| one.id == id);
        let conversations = now.cloned().collect();
        self.update(&wire::Update {
            conversations: Some(wire::ChangedConversations { conversations }),
            ..Default::default()
        });
    }

    /// What the phone does with a request.
    fn asked(&mut self, request: &wire::Request) {
        if self.asleep {
            return;
        }
        if matches!(request.action, 44 | 45 | 47) {
            return self.pairing(request);
        }
        let body = if request.sealed.is_empty() {
            Vec::new()
        } else {
            let keys = self.keys.as_ref().unwrap();
            keys.open(&request.sealed).expect("sealed with our keys")
        };
        self.asked.push((request.action, body.clone()));
        if request.action != 16 {
            // A sign of life before the answer, which is no answer.
            self.say(&request.id, request.action, vec![8, 1]);
        }
        let ok1 = wire::Success1 { success: true }.encode_to_vec();
        let answer = match request.action {
            16 => {
                assert_eq!(request.id, request.session);
                self.updates.clone_from(&request.id);
                self.tell_settings();
                return;
            }
            46 => {
                let gone = wire::Attempt::decode(&body[..]).unwrap();
                assert_eq!(gone.attempt, self.account.attempt);
                self.paired = false;
                return;
            }
            // Typing and reads have no answer that matters.
            10 | 12 => return,
            1 => {
                let ask = wire::ListConversations::decode(&body[..]).unwrap();
                let apart = |folder: i32| matches!(folder, 2 | 5 | 6);
                let wanted =
                    |folder: i32| folder == ask.folder || !(apart(ask.folder) || apart(folder));
                let listed = self.conversations.iter().cloned();
                wire::Conversations {
                    conversations: listed.filter(|c| wanted(c.folder)).collect(),
                    cursor: None,
                }
                .encode_to_vec()
            }
            2 => {
                let ask = wire::ListMessages::decode(&body[..]).unwrap();
                let before = ask.cursor.map_or(i64::MAX, |cursor| cursor.at);
                let mut messages: Vec<wire::Text> = self
                    .texts
                    .iter()
                    .filter(|t| t.conversation == ask.conversation && t.at / 1000 < before)
                    .cloned()
                    .collect();
                messages.sort_by_key(|text| std::cmp::Reverse(text.at));
                messages.truncate(usize::try_from(ask.count).unwrap());
                wire::Messages { messages }.encode_to_vec()
            }
            3 => {
                let ask = wire::SendMessage::decode(&body[..]).unwrap();
                if self.refuse {
                    wire::SendAnswer { status: 4 }.encode_to_vec()
                } else {
                    let payload = ask.payload.unwrap();
                    let card = self.goes_by(ask.sim.as_ref());
                    let own = card.and_then(|card| card.person.as_ref());
                    assert_eq!(payload.sender, own.map_or("1", |own| &own.id));
                    let without =
                        card.is_some_and(|card| card.rcs.as_ref().is_some_and(|rcs| !rcs.enabled));
                    let to = self
                        .conversations
                        .iter()
                        .find(|one| one.id == ask.conversation);
                    let to = to.expect("a conversation of the phone's");
                    if to.read_only && !to.group {
                        let answer = wire::SendAnswer { status: 2 };
                        return self.respond(&request.id, request.action, &answer.encode_to_vec());
                    }
                    // What a real phone does without RCS: SMS, unless told
                    // not to.
                    let rcs = to.kind == 2 && to.send_mode == 0 && !self.no_rcs && !without;
                    let failed = !rcs && ask.force_rcs;
                    if !rcs && !failed {
                        let words = payload.parts.iter().find_map(|part| part.words.clone());
                        self.carried.push(words.unwrap_or_default().text);
                    }
                    let mut copy = text(
                        &format!("sent-{}", self.texts.len()),
                        &ask.conversation,
                        "1",
                        crate::session::now(),
                        "",
                    );
                    if !rcs {
                        copy.kind = if payload.parts.iter().any(|part| part.file.is_some()) {
                            3
                        } else {
                            1
                        };
                    }
                    if failed {
                        copy.kind = 4;
                        copy.status.as_mut().unwrap().status = 8;
                    }
                    copy.parts = payload.parts;
                    copy.sender = payload.sender;
                    copy.temporary = ask.temporary;
                    copy.reply = ask.reply;
                    self.texts.push(copy.clone());
                    let update = wire::Update {
                        messages: Some(wire::Messages {
                            messages: vec![copy],
                        }),
                        ..Default::default()
                    };
                    let answer = wire::SendAnswer { status: 1 }.encode_to_vec();
                    if self.no_copy {
                        self.respond(&request.id, request.action, &answer);
                    } else if self.copy_first {
                        self.update(&update);
                        self.respond(&request.id, request.action, &answer);
                    } else {
                        self.respond(&request.id, request.action, &answer);
                        self.update(&update);
                    }
                    return;
                }
            }
            6 => {
                let ask = wire::ListContacts::decode(&body[..]).unwrap();
                assert_eq!((ask.one, ask.most, ask.count), (1, 350, 50));
                // Two at a time.
                let from: usize = ask.page.parse().unwrap_or(0);
                let page = self.contacts.iter().skip(from).take(2);
                wire::Contacts {
                    contacts: page.cloned().collect(),
                    next: if from + 2 < self.contacts.len() {
                        (from + 2).to_string()
                    } else {
                        String::new()
                    },
                }
                .encode_to_vec()
            }
            9 => self
                .converse(&wire::Converse::decode(&body[..]).unwrap())
                .encode_to_vec(),
            29 | 37 => {
                let ask = wire::WantedFaces::decode(&body[..]).unwrap();
                let faces = ask.ids.into_iter().filter_map(|id| {
                    let image = self.faces.get(&id)?.clone();
                    let size = Some(wire::Size {
                        width: 96,
                        height: 96,
                    });
                    let data = Some(wire::FaceData { image, size });
                    Some(wire::Face { id, data })
                });
                wire::Faces {
                    faces: faces.collect(),
                }
                .encode_to_vec()
            }
            22 => Vec::new(),
            19 | 23 => wire::Success2 { success: true }.encode_to_vec(),
            38 => {
                let ask = wire::React::decode(&body[..]).unwrap();
                let about = self.texts.iter().find(|text| text.id == ask.message);
                let about = about.expect("a message of the phone's");
                let to = self
                    .conversations
                    .iter()
                    .find(|one| one.id == about.conversation);
                let rcs = to.is_some_and(|to| to.kind == 2 && to.send_mode == 0);
                if !rcs || about.kind != 4 || self.no_rcs {
                    // The others get it as a text.
                    let emoji = ask.emoji.unwrap_or_default().emoji;
                    self.carried.push(format!("Reacted {emoji}"));
                }
                ok1
            }
            43 => {
                let ask = wire::GetConversation::decode(&body[..]).unwrap();
                let found = self
                    .conversations
                    .iter()
                    .find(|one| one.id == ask.conversation);
                wire::GotConversation {
                    conversation: found.cloned(),
                }
                .encode_to_vec()
            }
            25 => {
                let ask = wire::Resend::decode(&body[..]).unwrap();
                let at = self.texts.iter().position(|text| text.id == ask.message);
                let mut again = self.texts[at.expect("a message of the phone's")].clone();
                if again.kind != 4 && !ask.as_rcs {
                    self.carried.push("again".to_owned());
                }
                again.status = Some(wire::Status {
                    status: if self.no_rcs && ask.as_rcs { 8 } else { 1 },
                    ..Default::default()
                });
                return self.changed(again);
            }
            27 => {
                let ask = wire::FetchMessage::decode(&body[..]).unwrap();
                let at = self.texts.iter().position(|text| text.id == ask.message);
                let mut whole = self.texts[at.expect("a message of the phone's")].clone();
                whole.status.as_mut().unwrap().status = 100;
                whole.parts = text("", "", "", 0, "It was downloaded").parts;
                return self.changed(whole);
            }
            15 => {
                let ask = wire::UpdateConversation::decode(&body[..]).unwrap();
                if ask.action == 17 {
                    let name = ask.name.expect("a name").name;
                    self.group(&ask.conversation).name = name;
                    self.respond(&request.id, request.action, &ok1);
                    return self.tell_conversation(&ask.conversation);
                }
                let folder = match ask.action {
                    2 => 1,
                    7 => 6,
                    8 | 9 => 5,
                    _ => 0,
                };
                if folder > 0 {
                    let about = |one: &&mut wire::Conversation| one.id == ask.conversation;
                    let one = self.conversations.iter_mut().find(about).expect("it");
                    assert!(ask.action == 9 || ask.action == 2 || !one.group);
                    one.folder = folder;
                    self.respond(&request.id, request.action, &ok1);
                    return self.tell_conversation(&ask.conversation);
                }
                ok1
            }
            53 => {
                let blocked = self.conversations.iter().filter(|one| one.folder == 6);
                let people = blocked.flat_map(|one| one.people.iter().filter(|who| !who.is_me));
                let contacts = people.map(|who| {
                    let id = who.id.clone().unwrap_or_default();
                    contact(&who.contact, &id.id, &who.full_name, &id.number)
                });
                wire::Blocked {
                    contacts: contacts.chain(self.blocked.iter().cloned()).collect(),
                }
                .encode_to_vec()
            }
            20 => {
                let ask = wire::AddPerson::decode(&body[..]).unwrap();
                let number = ask.number.expect("a number").number;
                let known = self.contacts.iter().find(|one| {
                    let has = one.number.as_ref();
                    has.is_some_and(|has| has.number == number)
                });
                let known = known.cloned().unwrap_or_default();
                let new = person(&known.person, &known.name, &number, false);
                let done = !self.plain.contains(&number);
                if done {
                    self.group(&ask.conversation).people.push(new);
                }
                wire::Added {
                    status: if done { 1 } else { 2 },
                }
                .encode_to_vec()
            }
            26 => {
                let ask = wire::AskRcs::decode(&body[..]).unwrap();
                let number = ask.number.expect("a number").number;
                let rcs = !self.plain.contains(&number);
                wire::HasRcs {
                    rcs,
                    encrypts: rcs && !self.unencrypted.contains(&number),
                }
                .encode_to_vec()
            }
            28 => {
                let ask = wire::ListTopContacts::decode(&body[..]).unwrap();
                let count = usize::try_from(ask.count).unwrap();
                wire::TopContacts {
                    contacts: self.contacts.iter().rev().take(count).cloned().collect(),
                }
                .encode_to_vec()
            }
            49 => {
                let ask = wire::FindConversations::decode(&body[..]).unwrap();
                let query = ask.query.to_lowercase();
                let has = |name: &str| name.to_lowercase().contains(&query);
                let found = self.conversations.iter().filter(|one| {
                    has(&one.name) || one.people.iter().any(|person| has(&person.full_name))
                });
                wire::FoundConversations {
                    conversations: found.cloned().collect(),
                }
                .encode_to_vec()
            }
            54 => {
                let ask = wire::RemovePerson::decode(&body[..]).unwrap();
                let who = ask.person.expect("a person").id;
                let id = ask.about.expect("a conversation").conversation;
                let people = &mut self.group(&id).people;
                let before = people.len();
                people.retain(|one| one.id.as_ref().is_none_or(|one| one.id != who));
                let done = people.len() < before;
                wire::Removed {
                    status: if done { 1 } else { 2 },
                }
                .encode_to_vec()
            }
            other => panic!("the phone was asked {other}"),
        };
        self.respond(&request.id, request.action, &answer);
    }
}
