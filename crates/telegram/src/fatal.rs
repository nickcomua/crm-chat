//! TDLib's last words. When one of its own checks fails it aborts the whole
//! program, and with its log off (`silence_tdlib_logs`) without a word.

use std::ffi::{c_char, c_int, CStr};
use std::sync::OnceLock;

static TELL: OnceLock<fn(&str)> = OnceLock::new();

/// `tell` gets what failed, on the thread that failed, right before the
/// program ends. It must not call TDLib. The first caller stays.
pub fn on_fatal(tell: fn(&str)) {
    if TELL.set(tell).is_ok() {
        tdlib_rs::on_fatal(last_words);
    }
}

extern "C" fn last_words(_level: c_int, message: *const c_char) {
    if message.is_null() {
        return;
    }
    let message = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if let Some(tell) = TELL.get() {
        tell(&kept(&message));
    }
}

/// The place in TDLib's code and the check that failed. The rest of a message
/// may name chats, people or files, so it is left out.
fn kept(message: &str) -> String {
    let check = message
        .split_once("Check `")
        .and_then(|(_, rest)| rest.split_once("` failed"))
        .map_or("(its words are left out)".to_owned(), |(check, _)| {
            format!("check `{check}` failed")
        });
    // `[ 0][t 4][1798502958.5][RwMutex.h:57][#1][!Td]	…`
    let place = message
        .split(['[', ']'])
        .take(12)
        .find(|part| {
            part.split_once(':').is_some_and(|(file, line)| {
                [".cpp", ".h", ".hpp"].iter().any(|end| file.ends_with(end))
                    && !line.is_empty()
                    && line.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
        .unwrap_or("an unnamed place");
    format!("{check} at {place}")
}

#[cfg(test)]
mod tests {
    use super::kept;

    #[test]
    fn only_the_check_and_its_place_are_kept() {
        assert_eq!(
            kept("[ 0][t 4][1798502958.500000000][RwMutex.h:57][#1]\tCheck `!empty()` failed\n"),
            "check `!empty()` failed at RwMutex.h:57"
        );
        // After TDLib's exit guard: no place.
        assert_eq!(
            kept("Check `!empty()` failed\n"),
            "check `!empty()` failed at an unnamed place"
        );
        assert_eq!(
            kept("[ 0][t 1][1.5][Td.cpp:12]\tHave no chat 12345 of Anna\n"),
            "(its words are left out) at Td.cpp:12"
        );
    }
}
