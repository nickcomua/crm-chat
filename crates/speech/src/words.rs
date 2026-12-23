//! Recognised words, and the text made of them.

use crm_chat_core::{SpokenWord, Transcript};

/// A word as a recogniser gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    /// Seconds from the start of the sound it was given.
    pub from: f32,
    pub to: f32,
    /// Written without a space before it.
    pub joined: bool,
}

/// Words in the order they are said.
pub type Words = Vec<Word>;

fn milliseconds(seconds: f64) -> u32 {
    (seconds.max(0.0) * 1000.0).round() as u32
}

/// Adds `words`, said `after` seconds into the recording. A word that starts
/// with line breaks keeps them, and has no space before it.
pub(crate) fn add(transcript: &mut Transcript, words: &[Word], after: f64) {
    let mut length = transcript.text.encode_utf16().count() as u32;
    for word in words {
        let text = if transcript.text.is_empty() {
            word.text.trim_start()
        } else {
            &word.text
        };
        if text.trim().is_empty() {
            continue;
        }
        let apart = !transcript.text.is_empty()
            && !word.joined
            && !text.starts_with(char::is_whitespace)
            && !transcript.text.ends_with(char::is_whitespace);
        if apart {
            transcript.text.push(' ');
            length += 1;
        }
        let blank = text.len() - text.trim_start().len();
        let start = length + text[..blank].encode_utf16().count() as u32;
        length += text.encode_utf16().count() as u32;
        transcript.text.push_str(text);
        transcript.words.push(SpokenWord {
            start,
            end: length,
            from: milliseconds(after + f64::from(word.from)),
            to: milliseconds(after + f64::from(word.to)),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, from: f32, joined: bool) -> Word {
        Word {
            text: text.into(),
            from,
            to: from + 0.5,
            joined,
        }
    }

    #[test]
    fn words_have_their_place_in_the_text() {
        let mut heard = Transcript::default();
        add(
            &mut heard,
            &[word("Hi", 0.0, false), word("😀,", 1.0, false)],
            0.0,
        );
        add(
            &mut heard,
            &[word("\n\nyou", 0.25, false), word("!", 1.0, true)],
            300.0,
        );
        assert_eq!(heard.text, "Hi 😀,\n\nyou!");
        let places: Vec<_> = heard.words.iter().map(|w| (w.start, w.end)).collect();
        // UTF-16: the emoji is two.
        assert_eq!(places, [(0, 2), (3, 6), (8, 11), (11, 12)]);
        assert_eq!(heard.words[2].from, 300_250);
        assert_eq!(heard.words[2].to, 300_750);
    }

    #[test]
    fn nothing_said_is_nothing_written() {
        let mut heard = Transcript::default();
        add(&mut heard, &[word("  ", 0.0, false)], 0.0);
        assert_eq!(heard, Transcript::default());
    }
}
