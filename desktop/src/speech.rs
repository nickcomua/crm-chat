//! Voice and round video messages as text, on this device
//! (`crates/speech`, docs/plans/voice-to-text.md): the page's commands, for
//! every network. What happens to a recording and to a download is told by
//! `speech_news`, a long poll the page keeps only while something goes on.
//!
//! A recording leaves the device by none of these. The network's own
//! recogniser is a command of the network's (`transcribe`), asked by the page
//! only where the person chose it; `speech_keep` keeps its text here too.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use crm_chat_core::Transcript;
use crm_chat_speech::{folder, Heard, Place, Reports, Source, Speech, State, Status};
use serde::{Deserialize, Serialize};
use tauri::Manager;
use tokio::sync::Notify;

use crate::{file_on_disk, files, on_heap};

/// How long `speech_news` waits for some.
const WAIT: Duration = Duration::from_secs(25);

/// What happened, each with its number, the newest of each kind alone.
#[derive(Default)]
struct News {
    inner: Mutex<Told>,
    more: Notify,
}

#[derive(Default)]
struct Told {
    number: u64,
    state: u64,
    heard: HashMap<Place, (u64, Status)>,
}

impl News {
    fn told(&self) -> std::sync::MutexGuard<'_, Told> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn state(&self) {
        let mut told = self.told();
        told.number += 1;
        told.state = told.number;
        drop(told);
        self.more.notify_waiters();
    }

    fn heard(&self, heard: Heard) {
        let mut told = self.told();
        told.number += 1;
        let number = told.number;
        // Those that ended long ago were told long ago.
        told.heard.retain(|_, (at, status)| {
            matches!(status, Status::Waiting | Status::Working { .. }) || number - *at < 200
        });
        told.heard.insert(heard.place, (number, heard.status));
        drop(told);
        self.more.notify_waiters();
    }

    /// The number reached, whether the state changed after `after`, and the
    /// messages that did.
    fn since(&self, after: u64) -> (u64, bool, Vec<Heard>) {
        let told = self.told();
        let mut heard: Vec<(u64, Heard)> = told
            .heard
            .iter()
            .filter(|(_, (at, _))| *at > after)
            .map(|(place, (at, status))| {
                let heard = Heard {
                    place: place.clone(),
                    status: status.clone(),
                };
                (*at, heard)
            })
            .collect();
        heard.sort_by_key(|(at, _)| *at);
        let heard = heard.into_iter().map(|(_, heard)| heard).collect();
        (told.number, told.state > after, heard)
    }
}

struct Ours {
    speech: Arc<Speech>,
    news: Arc<News>,
}

/// What recognises: in a test build one that pretends, so that a scenario
/// downloads nothing from anyone.
fn recogniser() -> Option<Box<dyn crm_chat_speech::Recogniser>> {
    #[cfg(feature = "mock-network")]
    return crm_chat_speech::posed::Posed::new(Duration::from_millis(300))
        .inspect_err(|error| eprintln!("mock-network: no pretended recogniser: {error}"))
        .ok()
        .map(|posed| Box::new(posed) as Box<dyn crm_chat_speech::Recogniser>);
    #[cfg(not(feature = "mock-network"))]
    crm_chat_speech::built_in()
}

/// The app's one, opened on first use.
fn ours(app: &tauri::AppHandle) -> Result<&'static Ours, String> {
    static OURS: OnceLock<Ours> = OnceLock::new();
    if let Some(ours) = OURS.get() {
        return Ok(ours);
    }
    let data = app
        .path()
        .app_data_dir()
        .map_err(|_| "The app's folder was not found.".to_owned())?;
    Ok(OURS.get_or_init(|| {
        let news = Arc::new(News::default());
        let (state, heard) = (Arc::clone(&news), Arc::clone(&news));
        let reports = Reports {
            state: Box::new(move |_| state.state()),
            heard: Box::new(move |each| heard.heard(each)),
        };
        Ours {
            speech: Speech::open(folder(&data), recogniser(), reports),
            news,
        }
    }))
}

/// The settings page: the languages, what is here, what is chosen.
#[tauri::command]
pub(crate) async fn speech_state(app: tauri::AppHandle) -> Result<State, String> {
    Ok(ours(&app)?.speech.state())
}

#[derive(Debug, Serialize)]
pub(crate) struct Latest {
    /// To ask with the next time.
    number: u64,
    /// The settings page anew, when it changed.
    state: Option<State>,
    heard: Vec<Heard>,
}

/// What changed after `after`; waits a while for it.
#[tauri::command]
pub(crate) async fn speech_news(app: tauri::AppHandle, after: u64) -> Result<Latest, String> {
    let ours = ours(&app)?;
    let wait = async {
        loop {
            let more = ours.news.more.notified();
            let mut more = std::pin::pin!(more);
            // Heard from here on, so nothing is missed between the two.
            more.as_mut().enable();
            if ours.news.since(after).0 > after {
                return;
            }
            more.await;
        }
    };
    let _ = tokio::time::timeout(WAIT, wait).await;
    let (number, state, heard) = ours.news.since(after);
    Ok(Latest {
        number,
        state: state.then(|| ours.speech.state()),
        heard,
    })
}

/// A choice on the settings page.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Choice {
    Source { source: Source },
    Detect,
    Pick { language: String },
    Variant { language: String, code: String },
}

#[tauri::command]
pub(crate) async fn speech_choose(app: tauri::AppHandle, choice: Choice) -> Result<State, String> {
    let speech = &ours(&app)?.speech;
    match choice {
        Choice::Source { source } => speech.set_source(source),
        Choice::Detect => speech.detect(),
        Choice::Pick { language } => speech.pick(&language),
        Choice::Variant { language, code } => speech.set_variant(&language, &code),
    }
}

/// Downloads a language's model: the person pressed Download.
#[tauri::command]
pub(crate) async fn speech_download(
    app: tauri::AppHandle,
    language: String,
) -> Result<State, String> {
    on_heap(async move { ours(&app)?.speech.download(&language).await }).await
}

#[tauri::command]
pub(crate) async fn speech_stop_download(
    app: tauri::AppHandle,
    language: String,
) -> Result<(), String> {
    ours(&app)?.speech.cancel_download(&language);
    Ok(())
}

/// Deletes every model.
#[tauri::command]
pub(crate) async fn speech_delete(app: tauri::AppHandle) -> Result<State, String> {
    ours(&app)?.speech.delete_models()
}

/// Turns a message's recording into text: its file is downloaded from the
/// network if it is not here yet, as playing it would.
#[tauri::command]
pub(crate) async fn speech_transcribe(
    app: tauri::AppHandle,
    place: Place,
    file_id: i32,
    // What the person says it is in: read again, whatever is kept.
    language: Option<String>,
) -> Result<Status, String> {
    on_heap(async move {
        let speech = &ours(&app)?.speech;
        let again = language.is_some();
        if !again {
            if let Some((_, transcript)) = speech.kept(std::slice::from_ref(&place)).pop() {
                return Ok(Status::Done { transcript });
            }
        }
        let wanted = files::Wanted {
            account: place.account.clone(),
            file_id,
            mime: String::new(),
        };
        let file = PathBuf::from(file_on_disk(&app, &wanted).await?);
        speech.transcribe(place, file, again, language)
    })
    .await
}

#[tauri::command]
pub(crate) async fn speech_cancel(app: tauri::AppHandle, place: Place) -> Result<(), String> {
    ours(&app)?.speech.cancel(&place);
    Ok(())
}

#[derive(Debug, Serialize)]
pub(crate) struct Kept {
    #[serde(flatten)]
    place: Place,
    transcript: Transcript,
}

/// The texts kept of these messages.
#[tauri::command]
pub(crate) async fn speech_kept(
    app: tauri::AppHandle,
    places: Vec<Place>,
) -> Result<Vec<Kept>, String> {
    let kept = ours(&app)?.speech.kept(&places);
    let kept = kept.into_iter();
    Ok(kept
        .map(|(place, transcript)| Kept { place, transcript })
        .collect())
}

/// Keeps the text the network's own recogniser gave.
#[tauri::command]
pub(crate) async fn speech_keep(
    app: tauri::AppHandle,
    place: Place,
    transcript: Transcript,
) -> Result<(), String> {
    ours(&app)?.speech.keep(place, transcript)
}

/// Forgets the texts of an account, of some of a chat's messages, or all.
#[tauri::command]
pub(crate) async fn speech_forget(
    app: tauri::AppHandle,
    account: Option<String>,
    chat_id: Option<String>,
    message_ids: Option<Vec<String>>,
) -> Result<State, String> {
    let speech = &ours(&app)?.speech;
    speech.forget(|place| {
        account
            .as_ref()
            .is_none_or(|account| *account == place.account)
            && chat_id.as_ref().is_none_or(|chat| *chat == place.chat_id)
            && message_ids
                .as_ref()
                .is_none_or(|ids| ids.contains(&place.message_id))
    })?;
    Ok(speech.state())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(message: &str, status: Status) -> Heard {
        Heard {
            place: Place {
                account: "a".into(),
                chat_id: "1".into(),
                message_id: message.into(),
            },
            status,
        }
    }

    #[test]
    fn news_is_the_newest_of_each_message_in_order() {
        let news = News::default();
        assert_eq!(news.since(0), (0, false, Vec::new()));
        news.heard(heard("1", Status::Waiting));
        news.heard(heard("2", Status::Waiting));
        news.heard(heard("1", Status::NoWords));
        news.state();
        let (number, state, all) = news.since(0);
        assert_eq!((number, state), (4, true));
        assert_eq!(
            all,
            [heard("2", Status::Waiting), heard("1", Status::NoWords)]
        );
        assert_eq!(news.since(3), (4, true, Vec::new()));
        assert_eq!(news.since(4), (4, false, Vec::new()));
    }

    #[test]
    fn a_choice_is_read_as_the_page_writes_it() {
        let choice = r#"{"kind":"source","source":"network"}"#;
        assert!(matches!(
            serde_json::from_str(choice),
            Ok(Choice::Source {
                source: Source::Network
            })
        ));
    }
}
