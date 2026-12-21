//! Locations and contacts: what a message carries, and new ones from the
//! page.

use serde::{Deserialize, Serialize};

/// Degrees, a plain number in JSON. Compared by its bits, so that a message
/// that holds one can still be `Eq`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Degrees(pub f64);

impl PartialEq for Degrees {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Degrees {}

/// A point on the map, a venue (with a `title`), or a live location.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub latitude: Degrees,
    pub longitude: Degrees,
    /// How far off the point may be, in metres; 0 when not said.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub accuracy: i32,
    /// A venue's name; "" for a bare point.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    /// Set for a live location, also after it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<LiveLocation>,
}

/// The live part of a location: it moves until its time ends.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveLocation {
    /// When sharing ends (Unix seconds); 0 when the network does not say.
    pub until: i32,
    /// When the point last moved (Unix seconds); 0 when not said.
    pub updated: i32,
    /// Which way it moves, 1–360 degrees; 0 when not said.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub heading: i32,
    /// Stopped before its time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
}

/// A location the page sends: a point, or a venue when it has a title.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLocation {
    pub latitude: Degrees,
    pub longitude: Degrees,
    #[serde(default)]
    pub accuracy: i32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub address: String,
}

/// Where a live location is now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePoint {
    pub latitude: Degrees,
    pub longitude: Degrees,
    #[serde(default)]
    pub accuracy: i32,
    #[serde(default)]
    pub heading: i32,
}

/// A live location this account shares now, from this device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveShare {
    pub chat_id: String,
    pub message_id: String,
    /// When it ends (Unix seconds).
    pub until: i32,
}

/// A contact in a message, one of the network's own contacts, or one the
/// page sends.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phones: Vec<String>,
    /// Who it is on this network, when the network says: its own id, for
    /// its `contact_chat` alone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user: String,
}

fn is_zero(value: &i32) -> bool {
    *value == 0
}

impl NewLocation {
    /// Why this is no place on Earth, for the person.
    pub fn problem(&self) -> Option<&'static str> {
        problem(self.latitude, self.longitude)
    }

    /// The location as its message shows it.
    pub fn sent(&self) -> Location {
        Location {
            latitude: self.latitude,
            longitude: self.longitude,
            accuracy: self.accuracy.max(0),
            title: self.title.trim().to_owned(),
            address: self.address.trim().to_owned(),
            live: None,
        }
    }

    /// As text, for a network that has no locations of its own: the
    /// venue's name and address, and a link that opens in any map.
    pub fn as_text(&self) -> String {
        let link = map_link(self.latitude, self.longitude);
        [self.title.trim(), self.address.trim(), link.as_str()]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl LivePoint {
    pub fn problem(&self) -> Option<&'static str> {
        problem(self.latitude, self.longitude)
    }
}

fn problem(latitude: Degrees, longitude: Degrees) -> Option<&'static str> {
    let fits = (-90.0..=90.0).contains(&latitude.0) && (-180.0..=180.0).contains(&longitude.0);
    (!fits).then_some("That is not a place on the map")
}

/// A link to a point on OpenStreetMap.
pub fn map_link(latitude: Degrees, longitude: Degrees) -> String {
    let (lat, lon) = (latitude.0, longitude.0);
    format!("https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=16/{lat:.6}/{lon:.6}")
}

impl Location {
    /// The chat list's line for it.
    pub fn line(&self) -> String {
        match (&self.live, self.title.is_empty()) {
            (Some(_), _) => "📍 Live location".into(),
            (None, true) => "📍 Location".into(),
            (None, false) => format!("📍 {}", self.title),
        }
    }
}

impl Contact {
    /// The chat list's line for it.
    pub fn line(&self) -> String {
        format!("👤 {}", self.shown())
    }

    /// Its name, or its number when it has none.
    pub fn shown(&self) -> &str {
        match self.phones.first() {
            Some(phone) if self.name.trim().is_empty() => phone,
            _ => self.name.trim(),
        }
    }

    /// As text, for a network that has no contacts of its own.
    pub fn as_text(&self) -> String {
        std::iter::once(self.name.trim())
            .chain(self.phones.iter().map(String::as_str))
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// As a vCard 3.0. `whatsapp` also marks each number as a WhatsApp
    /// account's (`waid`), as WhatsApp's apps do.
    pub fn vcard(&self, whatsapp: bool) -> String {
        let name = vcard_escape(self.shown());
        let mut card = format!("BEGIN:VCARD\r\nVERSION:3.0\r\nN:;{name};;;\r\nFN:{name}\r\n");
        for phone in &self.phones {
            let shown = vcard_escape(phone);
            let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
            if whatsapp && !digits.is_empty() {
                card.push_str(&format!("TEL;type=CELL;waid={digits}:{shown}\r\n"));
            } else {
                card.push_str(&format!("TEL;type=CELL:{shown}\r\n"));
            }
        }
        card.push_str("END:VCARD");
        card
    }

    /// The contact in a vCard: its `FN` (else `N`) and `TEL` lines. `name`
    /// stands in when the card has none.
    pub fn from_vcard(name: &str, card: &str) -> Self {
        // A line that starts with a space or tab continues the one before.
        let unfolded = card
            .replace("\r\n", "\n")
            .replace("\n ", "")
            .replace("\n\t", "");
        let (mut full, mut parts, mut phones) = (String::new(), String::new(), Vec::new());
        for line in unfolded.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            // `item1.TEL;type=CELL`: a group, the property, its parameters.
            let property = key.split(';').next().unwrap_or(key);
            let property = property.rsplit('.').next().unwrap_or(property);
            if property.eq_ignore_ascii_case("FN") {
                full = vcard_unescape(value);
            } else if property.eq_ignore_ascii_case("N") {
                parts = name_parts(value);
            } else if property.eq_ignore_ascii_case("TEL") {
                let phone = vcard_unescape(value.strip_prefix("tel:").unwrap_or(value));
                if !phone.is_empty() && !phones.contains(&phone) {
                    phones.push(phone);
                }
            }
        }
        let name = [full, parts, name.trim().to_owned()]
            .into_iter()
            .find(|name| !name.is_empty())
            .unwrap_or_default();
        Self {
            name,
            phones,
            user: String::new(),
        }
    }
}

/// A vCard's `N` (family; given; middle; …) as a name is written.
fn name_parts(value: &str) -> String {
    let parts: Vec<String> = value.split(';').map(vcard_unescape).collect();
    [1, 2, 0]
        .into_iter()
        .filter_map(|place| parts.get(place))
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}

fn vcard_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(['\r', '\n'], " ")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn vcard_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push(' '),
                Some(other) => out.push(other),
                None => {}
            },
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ann() -> Contact {
        Contact {
            name: "Ann; the \\ baker, Ltd".into(),
            phones: vec!["+1 555 0100".into()],
            user: String::new(),
        }
    }

    #[test]
    fn a_contact_survives_its_vcard() {
        let card = ann().vcard(true);
        assert!(card.contains("TEL;type=CELL;waid=15550100:+1 555 0100\r\n"));
        assert_eq!(Contact::from_vcard("other", &card), ann());
        assert!(!ann().vcard(false).contains("waid"));
    }

    #[test]
    fn a_name_cannot_add_lines_to_the_vcard() {
        let contact = Contact {
            name: "Ann\r\nTEL:+666".into(),
            ..Contact::default()
        };
        let read = Contact::from_vcard("", &contact.vcard(false));
        assert!(read.phones.is_empty(), "{read:?}");
    }

    #[test]
    fn a_vcard_from_a_phone_reads() {
        let card =
            "BEGIN:VCARD\nVERSION:3.0\nN:Lee;Bo;;;\nitem1.TEL;waid=15550101:+1 555\n  0101\n\
                    item1.X-ABLabel:Mobile\nTEL;TYPE=HOME;VALUE=uri:tel:+15550102\nEND:VCARD";
        let read = Contact::from_vcard("shown", card);
        assert_eq!(read.name, "Bo Lee");
        assert_eq!(read.phones, ["+1 555 0101", "+15550102"]);
        assert_eq!(Contact::from_vcard("shown", "").name, "shown");
    }

    #[test]
    fn a_place_off_the_map_is_refused() {
        let at = |latitude, longitude| NewLocation {
            latitude: Degrees(latitude),
            longitude: Degrees(longitude),
            ..NewLocation::default()
        };
        assert_eq!(at(90.0, -180.0).problem(), None);
        assert!(at(90.5, 0.0).problem().is_some());
        assert!(at(f64::NAN, 0.0).problem().is_some());
    }

    #[test]
    fn a_location_as_text_has_its_link_last() {
        let place = NewLocation {
            latitude: Degrees(0.5),
            longitude: Degrees(-0.25),
            title: "Null Island Café".into(),
            ..NewLocation::default()
        };
        assert_eq!(
            place.as_text(),
            "Null Island Café\nhttps://www.openstreetmap.org/?mlat=0.500000&mlon=-0.250000#map=16/0.500000/-0.250000"
        );
    }
}
