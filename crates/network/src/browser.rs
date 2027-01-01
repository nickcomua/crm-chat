//! The browser a network's client presents itself as, when no real browser
//! told us what it is (`docs/plans/client-identity.md`).
//!
//! A window login hands over the browser that logged in
//! ([`BrowserIdentity`](crate::BrowserIdentity)), and the client repeats it.
//! Without one (a QR login, an old session) the client says it is the
//! current stable Chrome, and says it the way Chrome does: a User-Agent and
//! client hints that agree with each other. The hints follow Chromium's own
//! rules, so a given major version always gives the same `sec-ch-ua`
//! (`components/embedder_support/user_agent_utils.cc`,
//! `GenerateBrandVersionList`): the GREASE brand, its version and the order
//! of the brands are picked by the major version.

/// The stable Chrome a client without a captured browser presents: the
/// Chromium of the development machine at the time of writing (159).
pub const CHROME_MAJOR: u32 = 159;

/// Which Chromium-based browser the hints name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeBrand {
    /// Google Chrome: three brands (`"Google Chrome"`, `"Chromium"`, GREASE).
    GoogleChrome,
    /// Plain Chromium: two brands.
    Chromium,
}

/// The operating system a User-Agent names, as `sec-ch-ua-platform` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
    MacOs,
    Android,
    ChromeOs,
}

impl Platform {
    /// The platform a User-Agent names; `None` for one it does not.
    pub fn of(user_agent: &str) -> Option<Self> {
        if user_agent.contains("Android") {
            Some(Self::Android)
        } else if user_agent.contains("CrOS") {
            Some(Self::ChromeOs)
        } else if user_agent.contains("Windows") {
            Some(Self::Windows)
        } else if user_agent.contains("Macintosh") || user_agent.contains("Mac OS X") {
            Some(Self::MacOs)
        } else if user_agent.contains("Linux") || user_agent.contains("X11") {
            Some(Self::Linux)
        } else {
            None
        }
    }

    /// `sec-ch-ua-platform`, quoted.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Linux => "\"Linux\"",
            Self::Windows => "\"Windows\"",
            Self::MacOs => "\"macOS\"",
            Self::Android => "\"Android\"",
            Self::ChromeOs => "\"Chrome OS\"",
        }
    }

    /// The platform part of Chrome's reduced User-Agent.
    fn user_agent_part(self) -> &'static str {
        match self {
            Self::Linux => "X11; Linux x86_64",
            Self::Windows => "Windows NT 10.0; Win64; x64",
            Self::MacOs => "Macintosh; Intel Mac OS X 10_15_7",
            Self::Android => "Linux; Android 10; K",
            Self::ChromeOs => "X11; CrOS x86_64 14541.0.0",
        }
    }
}

/// The Chrome major version a User-Agent names (`Chrome/159.0.0.0`);
/// `None` for a browser that is not Chromium-based, or Edge and Opera,
/// whose hints name other brands.
pub fn chrome_major(user_agent: &str) -> Option<u32> {
    if user_agent.contains("Edg/") || user_agent.contains("OPR/") {
        return None;
    }
    let rest = user_agent.split("Chrome/").nth(1)?;
    rest.split('.').next()?.parse().ok()
}

/// Chrome's reduced User-Agent for a major version and platform
/// (`Mozilla/5.0 (X11; Linux x86_64) … Chrome/159.0.0.0 Safari/537.36`).
pub fn chrome_user_agent(major: u32, platform: Platform) -> String {
    let mobile = if platform == Platform::Android {
        " Mobile"
    } else {
        ""
    };
    format!(
        "Mozilla/5.0 ({}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{major}.0.0.0{mobile} Safari/537.36",
        platform.user_agent_part()
    )
}

/// `sec-ch-ua` as Chrome `major` sends it.
pub fn sec_ch_ua(major: u32, brand: ChromeBrand) -> String {
    const GREASEY_CHARS: [char; 11] = [' ', '(', ':', '-', '.', '/', ')', ';', '=', '?', '_'];
    const GREASED_VERSIONS: [&str; 3] = ["8", "99", "24"];
    let seed = major as usize;
    let grease = format!(
        "\"Not{}A{}Brand\";v=\"{}\"",
        GREASEY_CHARS[seed % GREASEY_CHARS.len()],
        GREASEY_CHARS[(seed + 1) % GREASEY_CHARS.len()],
        GREASED_VERSIONS[seed % GREASED_VERSIONS.len()]
    );
    let chromium = format!("\"Chromium\";v=\"{major}\"");
    // Each brand goes to the place the permutation for this seed gives it:
    // GREASE first in the input, then Chromium, then the browser's own.
    let placed: Vec<(usize, String)> = match brand {
        ChromeBrand::Chromium => {
            const ORDERS: [[usize; 2]; 2] = [[0, 1], [1, 0]];
            let order = ORDERS[seed % 2];
            vec![(order[0], grease), (order[1], chromium)]
        }
        ChromeBrand::GoogleChrome => {
            const ORDERS: [[usize; 3]; 6] = [
                [0, 1, 2],
                [0, 2, 1],
                [1, 0, 2],
                [1, 2, 0],
                [2, 0, 1],
                [2, 1, 0],
            ];
            let order = ORDERS[seed % 6];
            vec![
                (order[0], grease),
                (order[1], chromium),
                (order[2], format!("\"Google Chrome\";v=\"{major}\"")),
            ]
        }
    };
    let mut slots = vec![String::new(); placed.len()];
    for (at, value) in placed {
        slots[at] = value;
    }
    slots.join(", ")
}

/// The low-entropy client hints a Chromium browser with this User-Agent
/// sends on every request (`sec-ch-ua`, `sec-ch-ua-mobile`,
/// `sec-ch-ua-platform`); empty for a browser that sends none (Firefox,
/// Safari, WebKitGTK).
pub fn client_hints(user_agent: &str, brand: ChromeBrand) -> Vec<(String, String)> {
    let (Some(major), Some(platform)) = (chrome_major(user_agent), Platform::of(user_agent)) else {
        return Vec::new();
    };
    vec![
        ("sec-ch-ua".to_owned(), sec_ch_ua(major, brand)),
        (
            "sec-ch-ua-mobile".to_owned(),
            if platform == Platform::Android {
                "?1"
            } else {
                "?0"
            }
            .to_owned(),
        ),
        ("sec-ch-ua-platform".to_owned(), platform.hint().to_owned()),
    ]
}

/// The major version `sec-ch-ua` names for Chromium, if it names one.
pub fn hinted_major(sec_ch_ua: &str) -> Option<u32> {
    let rest = sec_ch_ua.split("\"Chromium\";v=\"").nth(1)?;
    rest.split('"').next()?.parse().ok()
}

/// Whether a User-Agent and its client hints describe the same browser: a
/// Chrome User-Agent with hints of the same major version and platform, or
/// a browser without hints and none sent. A mismatch is what a server sees
/// when cookies from one browser are replayed with another's headers.
pub fn hints_agree(user_agent: &str, hints: &[(String, String)]) -> bool {
    let find = |name: &str| {
        hints
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    match (chrome_major(user_agent), find("sec-ch-ua")) {
        (None, None) => true,
        (None, Some(_)) | (Some(_), None) => false,
        (Some(major), Some(brands)) => {
            hinted_major(brands) == Some(major)
                && Platform::of(user_agent)
                    .is_none_or(|p| find("sec-ch-ua-platform").is_none_or(|h| h == p.hint()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brands_match_what_chromium_sent() {
        // Captured from the development Chromium 159 (Messenger session a)
        // and 158 (the Chromium the crates were first written against).
        assert_eq!(
            sec_ch_ua(159, ChromeBrand::Chromium),
            r#""Chromium";v="159", "Not/A)Brand";v="8""#
        );
        assert_eq!(
            sec_ch_ua(158, ChromeBrand::Chromium),
            r#""Not.A/Brand";v="24", "Chromium";v="158""#
        );
    }

    #[test]
    fn brands_match_what_google_chrome_sent() {
        // Google Chrome 131 and 120, as their requests carried them.
        assert_eq!(
            sec_ch_ua(131, ChromeBrand::GoogleChrome),
            r#""Google Chrome";v="131", "Chromium";v="131", "Not_A Brand";v="24""#
        );
        assert_eq!(
            sec_ch_ua(120, ChromeBrand::GoogleChrome),
            r#""Not_A Brand";v="8", "Chromium";v="120", "Google Chrome";v="120""#
        );
    }

    #[test]
    fn hints_follow_the_user_agent() {
        let agent = chrome_user_agent(159, Platform::Linux);
        assert_eq!(
            agent,
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36"
        );
        let hints = client_hints(&agent, ChromeBrand::GoogleChrome);
        assert_eq!(hints[1], ("sec-ch-ua-mobile".into(), "?0".into()));
        assert_eq!(hints[2], ("sec-ch-ua-platform".into(), "\"Linux\"".into()));
        assert!(hints_agree(&agent, &hints));
        let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
        assert!(client_hints(firefox, ChromeBrand::GoogleChrome).is_empty());
        assert!(hints_agree(firefox, &[]));
    }

    #[test]
    fn a_replayed_session_with_another_browsers_hints_disagrees() {
        let agent = chrome_user_agent(159, Platform::Linux);
        let old = client_hints(
            &chrome_user_agent(158, Platform::Linux),
            ChromeBrand::Chromium,
        );
        assert!(!hints_agree(&agent, &old));
        assert!(!hints_agree(&agent, &[]));
        let windows = client_hints(
            &chrome_user_agent(159, Platform::Windows),
            ChromeBrand::Chromium,
        );
        assert!(!hints_agree(&agent, &windows));
    }
}
