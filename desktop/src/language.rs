//! The language the person chose for the app, for what is said without the
//! page: notifications, also those a push makes while the app is closed, and
//! the tray (docs/plans/languages.md). The page says which it is; it is kept
//! in `language` beside the app's data, which `Words.kt` reads too.
//!
//! The core speaks English. A text is translated only where the core says it
//! is its own (`Notice::label`), never what somebody wrote.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::Manager;

mod uk;

const FILE: &str = "language";

/// Ukrainian; English otherwise.
static UKRAINIAN: AtomicBool = AtomicBool::new(false);

/// Takes what was kept, before anything is said.
pub(crate) fn start(data: &Path) {
    let kept = std::fs::read_to_string(data.join(FILE)).unwrap_or_default();
    UKRAINIAN.store(kept.trim() == "uk", Ordering::SeqCst);
}

/// The page's word on it, at its start and with each change.
#[tauri::command]
pub(crate) async fn desktop_language(
    app: tauri::AppHandle,
    language: String,
) -> Result<(), String> {
    UKRAINIAN.store(language == "uk", Ordering::SeqCst);
    #[cfg(target_os = "linux")]
    crate::notifying::CHANGED.notify_one();
    let data = app
        .path()
        .app_data_dir()
        .map_err(|_| "could not resolve the app's data directory".to_owned())?;
    let path = data.join(FILE);
    let before = std::fs::read_to_string(&path).unwrap_or_default();
    // English is what none kept means.
    if before == language || before.is_empty() && language == "en" {
        return Ok(());
    }
    std::fs::write(path, language).map_err(|error| format!("Could not keep the setting: {error}"))
}

/// The app's own words in the language chosen; as they are where it has none.
pub(crate) fn say(english: &str) -> String {
    said(UKRAINIAN.load(Ordering::SeqCst), english)
}

fn said(ukrainian: bool, english: &str) -> String {
    if !ukrainian {
        return english.to_owned();
    }
    let known = uk::WORDS.iter().find(|(key, _)| *key == english);
    known
        .map(|(_, words)| (*words).to_owned())
        .or_else(|| line(english))
        .unwrap_or_else(|| english.to_owned())
}

/// "Ann joined": the words for what follows the name. `None` where it could be
/// read in two ways, as a name may have such words in it.
fn line(text: &str) -> Option<String> {
    let fits = uk::LINES.iter().filter_map(|(key, you, they)| {
        let (actor, value) = taken_apart(key, text)?;
        let words = match actor {
            "You" => format!("Ви {you}"),
            "Someone" => format!("Хтось {they}"),
            name => format!("{name} {they}"),
        };
        Some((*key, filled(&words, value)))
    });
    let fits: Vec<_> = fits.collect();
    // "added “{}” to the poll" says more than "added {}".
    let mut best = fits.iter().filter(|(key, _)| {
        !fits.iter().any(|(other, _)| {
            other != key && taken_apart(key, &format!("{NAME} {other}")).is_some()
        })
    });
    match (best.next(), best.next()) {
        (Some((_, words)), None) => Some(words.clone()),
        _ => None,
    }
}

/// Stands for somebody's name.
const NAME: &str = "\u{1}";

/// The name before `key`, and what stands in its hole ("" without one).
fn taken_apart<'a>(key: &str, text: &'a str) -> Option<(&'a str, &'a str)> {
    let (start, end) = match key.split_once('{') {
        Some((start, rest)) => (start, rest.split_once('}')?.1),
        None => (key, ""),
    };
    let start = format!(" {start}");
    let has_hole = key.contains('{');
    let body = text.strip_suffix(end)?;
    let at = if has_hole {
        // Twice: which of them is the name's own cannot be told.
        let at = body.find(&start)?;
        (body.rfind(&start)? == at).then_some(at)?
    } else {
        body.len()
            .checked_sub(start.len())
            .filter(|at| body.is_char_boundary(*at) && body[*at..] == start)?
    };
    let value = &body[at + start.len()..];
    (at > 0 && value.is_empty() != has_hole).then_some((&body[..at], value))
}

/// `words` with `value` in its hole, `{1}` or `{title|people}`.
fn filled(words: &str, value: &str) -> String {
    let Some((before, rest)) = words.split_once('{') else {
        return words.to_owned();
    };
    let Some((hole, after)) = rest.split_once('}') else {
        return words.to_owned();
    };
    let value = match (hole.split_once('|').map(|(_, mark)| mark), value) {
        (Some("people"), "you") => "вас",
        (Some("people"), "someone") => "когось",
        // Two people, or one who is called so.
        (Some("people"), value) if value.contains(" and ") => "кількох людей",
        (Some("names"), "you") => "ви",
        (Some("names"), "someone") => "хтось",
        (Some("names"), value) if value.contains(" and ") => "кілька людей",
        (_, value) => value,
    };
    format!("{before}{value}{after}")
}

/// Notifications in the language chosen: only the core's own words change.
#[cfg(target_os = "android")]
pub(crate) fn told(groups: &mut [crm_chat_core::NoticeGroup]) {
    for notice in groups.iter_mut().flat_map(|group| &mut group.notices) {
        if notice.label {
            notice.text = say(&notice.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{said, uk};

    #[test]
    fn the_apps_own_words_are_said_in_the_language_chosen() {
        assert_eq!(said(false, "Photo"), "Photo");
        assert_eq!(said(true, "Photo"), "Фото");
        assert_eq!(said(true, "New message"), "Нове повідомлення");
        // Without words it stays as it was.
        assert_eq!(said(true, "Hologram"), "Hologram");
    }

    #[test]
    fn a_line_keeps_the_names_in_it() {
        assert_eq!(said(true, "You joined"), "Ви приєдналися");
        assert_eq!(said(true, "Ann joined"), "Ann приєднується");
        assert_eq!(said(true, "Someone left"), "Хтось виходить");
        assert_eq!(said(true, "Ann added you"), "Ann додає вас");
        assert_eq!(said(true, "Ann added Bob"), "Ann додає Bob");
        assert_eq!(
            said(true, "Ann added Tom and Jerry"),
            "Ann додає кількох людей"
        );
        assert_eq!(said(true, "Ann created “Trip”"), "Ann створює «Trip»");
        assert_eq!(
            said(true, "Ann added “Red” to the poll"),
            "Ann додає «Red» до опитування"
        );
        // Who left, or was added, cannot be told.
        assert_eq!(said(true, "Ann added Bob left"), "Ann added Bob left");
        assert_eq!(
            said(true, "Ann added Bob added Cid"),
            "Ann added Bob added Cid"
        );
    }

    #[test]
    fn each_line_is_found_again() {
        for (key, ..) in uk::LINES {
            let text = format!("Ann {}", key.replace("{}", "X").replace("{title}", "X"));
            assert_ne!(said(true, &text), text);
        }
    }
}
