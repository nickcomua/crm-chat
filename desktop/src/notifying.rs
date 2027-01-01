//! New messages as the desktop's notifications, and their count on the app's
//! icon. The page decides what is told (`web/src/notices.ts`): it knows which
//! chats are muted and which is open. Nothing is told once the app is
//! quitting: the page may still hear of messages then.
//!
//! The count is on the tray icon, and on the app's icon in a panel or dock
//! that shows one (`com.canonical.Unity.LauncherEntry`: KDE, Dash to Dock).

#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicU32, Ordering};

/// A new message's notification; a chat's next one takes its place.
#[tauri::command]
pub(crate) async fn desktop_notify(
    chat_id: String,
    title: String,
    line: String,
    // The chat's round picture, a PNG as a data address; "" for none.
    picture: Option<String>,
) {
    let picture = picture.filter(|_| crate::app_lock::names());
    if crate::background::is_leaving() {
        return;
    }
    #[cfg(feature = "mock-network")]
    {
        // What the desktop gets: no words while the app is locked.
        let (title, line) = crate::app_lock::words(&chat_id, &title, &line);
        crate::mock::notified(&chat_id, &title, &line, picture.as_deref());
    }
    #[cfg(target_os = "linux")]
    if let Err(error) = crate::bus::notify(&title, &line, &chat_id, picture.as_deref()).await {
        // The chat list shows it.
        eprintln!("messages: no notification: {error}");
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (chat_id, title, line, picture);
}

/// The bytes of a PNG in a data address of the page's.
#[cfg_attr(
    not(any(target_os = "linux", feature = "mock-network", test)),
    allow(dead_code)
)]
pub(crate) fn png(address: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let data = address.strip_prefix("data:image/png;base64,")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    bytes.starts_with(b"\x89PNG").then_some(bytes)
}

/// A chat was read: its notification comes down.
#[tauri::command]
pub(crate) async fn desktop_close_notice(chat_id: String) {
    #[cfg(feature = "mock-network")]
    crate::mock::notice_closed(&chat_id);
    #[cfg(target_os = "linux")]
    crate::bus::close(&chat_id).await;
    #[cfg(not(target_os = "linux"))]
    let _ = chat_id;
}

#[cfg(target_os = "linux")]
static WAITING: AtomicU32 = AtomicU32::new(0);

/// The tray draws its icon again.
#[cfg(target_os = "linux")]
pub(crate) static CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

#[cfg(target_os = "linux")]
pub(crate) fn waiting() -> u32 {
    WAITING.load(Ordering::SeqCst)
}

/// How many messages wait in the chats that notify.
#[tauri::command]
pub(crate) async fn desktop_waiting(count: u32) {
    #[cfg(feature = "mock-network")]
    crate::mock::waiting_is(count);
    #[cfg(target_os = "linux")]
    {
        WAITING.store(count, Ordering::SeqCst);
        CHANGED.notify_one();
        crate::bus::count(count).await;
    }
    #[cfg(not(target_os = "linux"))]
    let _ = count;
}

/// The digits, three dots wide and five high, a row in three bits.
#[cfg(any(target_os = "linux", test))]
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// An RGBA icon with a count in a red badge at its lower right; as it is for
/// none. Over 99 the badge says 99.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn badged(rgba: &[u8], width: u32, height: u32, count: u32) -> Vec<u8> {
    let mut icon = rgba.to_vec();
    if count == 0 || width < 16 || height < 16 {
        return icon;
    }
    let digits: Vec<usize> = count
        .min(99)
        .to_string()
        .bytes()
        .map(|digit| usize::from(digit - b'0'))
        .collect();
    // Dots of the digits' own grid: 4 a digit, with a frame around them.
    let wide = u32::try_from(digits.len()).unwrap_or(1) * 4 + 3;
    let high = 9;
    let dot = (height * 5 / 8 / high).max(1).min((width / wide).max(1));
    let (left, top) = (
        width.saturating_sub(wide * dot),
        height.saturating_sub(high * dot),
    );
    for y in 0..high * dot {
        for x in 0..wide * dot {
            let (across, down) = (x / dot, y / dot);
            // Its corners are cut.
            if (across == 0 || across == wide - 1) && (down == 0 || down == high - 1) {
                continue;
            }
            let lit =
                down.checked_sub(2)
                    .zip(across.checked_sub(2))
                    .is_some_and(|(row, column)| {
                        let (digit, column) = (column / 4, column % 4);
                        column < 3
                            && digits
                                .get(digit as usize)
                                .and_then(|digit| DIGITS[*digit].get(row as usize))
                                .is_some_and(|bits| bits >> (2 - column) & 1 == 1)
                    });
            let color = if lit {
                [255, 255, 255, 255]
            } else {
                [229, 57, 53, 255]
            };
            let at = ((top + y) * width + left + x) as usize * 4;
            if let Some(place) = icon.get_mut(at..at + 4) {
                place.copy_from_slice(&color);
            }
        }
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::badged;

    #[test]
    fn a_count_is_drawn_in_the_corner_of_the_icon() {
        let plain = vec![0_u8; 32 * 32 * 4];
        assert_eq!(badged(&plain, 32, 32, 0), plain);
        let one = badged(&plain, 32, 32, 1);
        assert_eq!(one.len(), plain.len());
        // Red and white at the lower right, the upper left left alone.
        let dots: Vec<&[u8]> = one.chunks(4).collect();
        assert!(dots.iter().any(|dot| *dot == [255, 255, 255, 255]));
        assert!(dots[..32 * 8].iter().all(|dot| dot[3] == 0));
        assert_ne!(one, badged(&plain, 32, 32, 2));
        // Two digits fit, and more say 99.
        assert_eq!(badged(&plain, 32, 32, 99), badged(&plain, 32, 32, 1_000));
        // Too small to read a digit on.
        assert_eq!(
            badged(&plain[..12 * 12 * 4], 12, 12, 3),
            plain[..12 * 12 * 4]
        );
    }
}
