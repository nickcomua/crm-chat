//! What a business says of itself in its profile: its address, its hours,
//! and where else it is found.
//!
//! Its catalogue is a link to WhatsApp's own page of it (`wa.me/c/…`). To
//! read a catalogue here, WhatsApp wants a token of its own apps, which
//! this app has none of (`Business::with_catalog_visitor_token` in
//! whatsapp-rust 0.8).

use crm_chat_core::Shop;
use whatsapp_rust::prelude::{Client, Jid};
use whatsapp_rust::wacore::iq::business::{
    BusinessHourMode, BusinessHours, BusinessProfile, DayOfWeek,
};

use crate::{ids, wa_error, WhatsApp};

fn day(day: &DayOfWeek) -> &str {
    match day {
        DayOfWeek::Sunday => "Sunday",
        DayOfWeek::Monday => "Monday",
        DayOfWeek::Tuesday => "Tuesday",
        DayOfWeek::Wednesday => "Wednesday",
        DayOfWeek::Thursday => "Thursday",
        DayOfWeek::Friday => "Friday",
        DayOfWeek::Saturday => "Saturday",
        DayOfWeek::Other(name) => name,
    }
}

/// A line for each day with hours, or for each part of a day.
fn hours(hours: &BusinessHours) -> Vec<String> {
    let clock = |minutes: u32| format!("{:02}:{:02}", minutes / 60, minutes % 60);
    let mut lines: Vec<String> = hours
        .business_config
        .iter()
        .flatten()
        .filter_map(|part| {
            let open = match (&part.mode, part.open_time, part.close_time) {
                (BusinessHourMode::Open24H, ..) => "all day".to_owned(),
                (BusinessHourMode::AppointmentOnly, ..) => "by appointment".to_owned(),
                (_, Some(from), Some(to)) => format!("{}–{}", clock(from), clock(to)),
                _ => return None,
            };
            Some(format!("{}: {open}", day(&part.day_of_week)))
        })
        .collect();
    if let (false, Some(zone)) = (lines.is_empty(), &hours.timezone) {
        lines.push(format!("Time in {}", zone.replace('_', " ")));
    }
    lines
}

/// The shop as the page shows it. `phone` is empty where it is not known.
fn shown(found: BusinessProfile, phone: &str) -> Shop {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    Shop {
        about: found.description.trim().to_owned(),
        address: found.address.unwrap_or_default().trim().to_owned(),
        hours: hours(&found.business_hours),
        email: found.email.unwrap_or_default().trim().to_owned(),
        websites: found.website,
        catalogue: if digits.is_empty() {
            String::new()
        } else {
            format!("https://wa.me/c/{digits}")
        },
    }
}

impl WhatsApp {
    /// The person's shop; `None` for one who has none, or when WhatsApp did
    /// not answer: the rest of the profile shows without it.
    pub(crate) async fn shop(&self, client: &Client, jid: &Jid, phone: &str) -> Option<Shop> {
        let key = ids::bare(jid).to_string();
        if let Some(shop) = self.inner.asked_for.shops.get(&key) {
            return shop;
        }
        match client.get_business_profile(jid).await.map_err(wa_error) {
            Ok(found) => {
                let shop = found.map(|found| shown(found, phone));
                self.inner.asked_for.shops.keep(&key, shop.clone());
                shop
            }
            Err(error) => {
                log::warn!("whatsapp: a business's profile: {error}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatsapp_rust::wacore::iq::business::BusinessHoursConfig;

    #[test]
    fn a_shop_says_where_and_when() {
        let mut found = BusinessProfile::default();
        found.description = " Bread ".into();
        found.address = Some("1 Mill Lane".into());
        found.business_hours.timezone = Some("America/New_York".into());
        found.business_hours.business_config = Some(vec![
            BusinessHoursConfig::with_hours(
                DayOfWeek::Monday,
                BusinessHourMode::SpecificHours,
                9 * 60,
                17 * 60 + 30,
            ),
            BusinessHoursConfig::new(DayOfWeek::Tuesday, BusinessHourMode::Open24H),
            BusinessHoursConfig::new(DayOfWeek::Friday, BusinessHourMode::AppointmentOnly),
        ]);
        let shop = shown(found, "+1 555 222 3333");
        assert_eq!(shop.about, "Bread");
        assert_eq!(shop.catalogue, "https://wa.me/c/15552223333");
        assert_eq!(
            shop.hours,
            [
                "Monday: 09:00–17:30",
                "Tuesday: all day",
                "Friday: by appointment",
                "Time in America/New York",
            ]
        );
        assert_eq!(shown(BusinessProfile::default(), ""), Shop::default());
    }
}
