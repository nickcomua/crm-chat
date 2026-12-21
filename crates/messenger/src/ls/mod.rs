//! Lightspeed: Messenger's mailbox protocol over the gateway socket.
//!
//! Every request goes on its own gateway stream as JSON:
//! `{"app_id", "payload", "request_id", "type"}`, where `payload` is itself
//! JSON text. Type 1 starts syncing a database, type 2 resumes it from a
//! cursor, type 3 runs tasks (fetch a thread's messages, send a message…).
//! A sync stream stays open: the server pushes the database's changes on
//! it, as server programs (`program.rs`).

pub mod program;
pub mod sp;

use serde::{Deserialize, Serialize};

/// The mailbox: threads, messages, contacts.
pub const DB_MAILBOX: i64 = 1;
/// Contacts and other per-account data the web client syncs at start.
pub const DB_CONTACTS: i64 = 2;
/// The encrypted chats' metadata.
pub const DB_E2EE_METADATA: i64 = 95;

#[derive(Serialize)]
struct Envelope<'a> {
    app_id: &'a str,
    payload: String,
    request_id: u64,
    #[serde(rename = "type")]
    kind: u8,
}

/// Starts or resumes syncing one database.
#[derive(Serialize)]
struct SyncPayload<'a> {
    database: i64,
    epoch_id: i64,
    failure_count: Option<i64>,
    last_applied_cursor: Option<&'a str>,
    sync_params: Option<String>,
    version: i64,
}

#[derive(Serialize)]
struct TaskPayload<'a> {
    epoch_id: i64,
    tasks: &'a [Task],
    version_id: String,
}

/// One task for the server's task queues.
#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub failure_count: Option<i64>,
    pub label: String,
    /// The task's own JSON, as text.
    pub payload: String,
    pub queue_name: String,
    pub task_id: i64,
}

/// A server message on a Lightspeed stream.
#[derive(Debug, Deserialize)]
pub struct Response {
    pub request_id: Option<u64>,
    /// A server program (JSON text), or base64 for other payloads.
    #[serde(default)]
    pub payload: String,
    #[serde(default)]
    pub sp: Vec<String>,
}

/// The sync parameters the web client sends for the mailbox.
#[derive(Serialize)]
struct MailboxSyncParams<'a> {
    full_height: i64,
    locale: &'a str,
    preview_height: i64,
    preview_height_large: i64,
    preview_width: i64,
    preview_width_large: i64,
    scale: i64,
    snapshot_num_threads_per_page: i64,
}

#[derive(Serialize)]
struct LocaleSyncParams<'a> {
    locale: &'a str,
}

/// A new epoch id: the time in milliseconds shifted left by 22 bits, with
/// random low bits, as the web client makes them.
pub fn epoch_id() -> i64 {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    (ms << 22) | (rand::random::<u32>() as i64 & 0x3f_ffff)
}

/// Builds the requests of one account's Lightspeed session.
pub struct Requests {
    pub app_id: String,
    pub version: i64,
    pub locale: String,
    next_request_id: u64,
    next_task_id: i64,
}

impl Requests {
    pub fn new(app_id: String, version: i64, locale: String) -> Self {
        Self {
            app_id,
            version,
            locale,
            next_request_id: 1,
            next_task_id: 1,
        }
    }

    fn envelope(&mut self, kind: u8, payload: String) -> (u64, Vec<u8>) {
        let request_id = self.next_request_id;
        self.next_request_id += 1;
        let bytes = serde_json::to_vec(&Envelope {
            app_id: &self.app_id,
            payload,
            request_id,
            kind,
        })
        .expect("a request serializes");
        (request_id, bytes)
    }

    /// Syncs `database`, from `cursor` when there is one.
    pub fn sync(&mut self, database: i64, cursor: Option<&str>) -> (u64, Vec<u8>) {
        let sync_params = match database {
            DB_MAILBOX => serde_json::to_string(&MailboxSyncParams {
                full_height: 200,
                locale: &self.locale,
                preview_height: 360,
                preview_height_large: 360,
                preview_width: 480,
                preview_width_large: 480,
                scale: 1,
                snapshot_num_threads_per_page: 15,
            }),
            _ => serde_json::to_string(&LocaleSyncParams {
                locale: &self.locale,
            }),
        }
        .expect("sync params serialize");
        let payload = serde_json::to_string(&SyncPayload {
            database,
            epoch_id: epoch_id(),
            failure_count: None,
            last_applied_cursor: cursor,
            sync_params: cursor.is_none().then_some(sync_params),
            version: self.version,
        })
        .expect("a sync request serializes");
        self.envelope(if cursor.is_some() { 2 } else { 1 }, payload)
    }

    /// A task with this session's next task id.
    pub fn task(&mut self, label: &str, queue_name: &str, payload: &impl Serialize) -> Task {
        let task_id = self.next_task_id;
        self.next_task_id += 1;
        Task {
            failure_count: None,
            label: label.to_owned(),
            payload: serde_json::to_string(payload).expect("a task payload serializes"),
            queue_name: queue_name.to_owned(),
            task_id,
        }
    }

    /// Runs tasks.
    pub fn tasks(&mut self, tasks: &[Task]) -> (u64, Vec<u8>) {
        let payload = serde_json::to_string(&TaskPayload {
            epoch_id: epoch_id(),
            tasks,
            version_id: self.version.to_string(),
        })
        .expect("a task request serializes");
        self.envelope(3, payload)
    }

    /// A task the server only takes, answering nothing (typing): each goes
    /// alone, as `{"label", "payload", "version"}` (request type 4).
    pub fn fire_and_forget(&mut self, label: &str, payload: &impl Serialize) -> (u64, Vec<u8>) {
        #[derive(Serialize)]
        struct FireAndForget<'a> {
            label: &'a str,
            payload: String,
            version: String,
        }
        let payload = serde_json::to_string(&FireAndForget {
            label,
            payload: serde_json::to_string(payload).expect("a task payload serializes"),
            version: self.version.to_string(),
        })
        .expect("a task request serializes");
        self.envelope(4, payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_requests_like_the_web_client() {
        let mut requests =
            Requests::new("2220391788200892".into(), 29441062292203199, "en_US".into());
        let (id, bytes) = requests.sync(DB_MAILBOX, Some("HCwR"));
        assert_eq!(id, 1);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.starts_with(
            r#"{"app_id":"2220391788200892","payload":"{\"database\":1,\"epoch_id\":"#
        ));
        assert!(text.ends_with(r#"\"failure_count\":null,\"last_applied_cursor\":\"HCwR\",\"sync_params\":null,\"version\":29441062292203199}","request_id":1,"type":2}"#));
        let (_, bytes) = requests.sync(95, None);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains(r#"\"sync_params\":\"{\\\"locale\\\":\\\"en_US\\\"}\""#));
        assert!(text.ends_with(r#""request_id":2,"type":1}"#));

        #[derive(Serialize)]
        struct Contact {
            contact_id: i64,
        }
        let task = requests.task("207", "cpq_v2", &Contact { contact_id: 5 });
        let (_, bytes) = requests.tasks(&[task]);
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains(r#"\"tasks\":[{\"failure_count\":null,\"label\":\"207\",\"payload\":\"{\\\"contact_id\\\":5}\",\"queue_name\":\"cpq_v2\",\"task_id\":1}],\"version_id\":\"29441062292203199\"}"#));
        assert!(text.ends_with(r#""request_id":3,"type":3}"#));
    }

    #[test]
    fn a_fire_and_forget_task_goes_alone() {
        let mut requests =
            Requests::new("2220391788200892".into(), 29441062292203199, "en_US".into());
        #[derive(Serialize)]
        struct Typing {
            thread_key: i64,
        }
        let (_, bytes) = requests.fire_and_forget("3", &Typing { thread_key: 5 });
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(
            text,
            r#"{"app_id":"2220391788200892","payload":"{\"label\":\"3\",\"payload\":\"{\\\"thread_key\\\":5}\",\"version\":\"29441062292203199\"}","request_id":1,"type":4}"#
        );
    }

    #[test]
    fn epoch_ids_carry_the_time() {
        let id = epoch_id();
        let ms = id >> 22;
        assert!(ms > 1_700_000_000_000);
    }
}
