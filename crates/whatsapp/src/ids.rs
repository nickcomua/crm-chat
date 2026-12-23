//! Chat and person ids. WhatsApp names everything by JID: `user@server`,
//! optionally with a device (`user:3@server`). A person has two: their
//! phone-number JID (`@s.whatsapp.net`) and their LID (`@lid`), which
//! WhatsApp uses more and more since 2025. This client keys a dialog by the
//! phone-number JID when it knows it, and by the LID otherwise.

use whatsapp_rust::{Jid, Server};

use crate::model::ChatKind;

/// What a chat JID is to the page, or `None` for what is not a chat here:
/// status updates (`status@broadcast`), broadcast lists, calls, bots.
pub fn chat_kind(jid: &Jid, own: &[&Jid]) -> Option<ChatKind> {
    match jid.server {
        Server::Pn | Server::Lid | Server::Hosted | Server::HostedLid => {
            if own
                .iter()
                .any(|own| own.user == jid.user && same_family(own, jid))
            {
                Some(ChatKind::Saved)
            } else {
                Some(ChatKind::Dialog)
            }
        }
        Server::Group => Some(ChatKind::Group),
        Server::Newsletter => Some(ChatKind::Channel),
        _ => None,
    }
}

fn same_family(a: &Jid, b: &Jid) -> bool {
    (a.server.is_pn_family() && b.server.is_pn_family())
        || (a.server.is_lid_family() && b.server.is_lid_family())
}

pub(crate) fn is_group(jid: &Jid) -> bool {
    jid.to_string().ends_with("@g.us")
}

/// The JID without its device: the form chats and people are keyed by.
pub fn bare(jid: &Jid) -> Jid {
    jid.to_non_ad()
}

/// A phone-number JID as a person reads it: `+15551234567`. Anything else
/// (a LID, a group) has no readable form; its user part is returned.
pub fn phone(jid: &Jid) -> String {
    if jid.server.is_pn_family() {
        format!("+{}", jid.user)
    } else {
        jid.user.to_string()
    }
}

pub fn parse(id: &str) -> Option<Jid> {
    id.parse::<Jid>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        let me = Jid::pn("15550001111");
        let me_lid = Jid::lid("99887766");
        let own = [&me, &me_lid];
        assert_eq!(
            chat_kind(&Jid::pn("15552223333"), &own),
            Some(ChatKind::Dialog)
        );
        assert_eq!(
            chat_kind(&Jid::pn("15550001111"), &own),
            Some(ChatKind::Saved)
        );
        assert_eq!(
            chat_kind(&Jid::lid("99887766"), &own),
            Some(ChatKind::Saved)
        );
        assert_eq!(chat_kind(&Jid::lid("12345"), &own), Some(ChatKind::Dialog));
        assert_eq!(
            chat_kind(&Jid::group("120363000000000001"), &own),
            Some(ChatKind::Group)
        );
        assert_eq!(
            chat_kind(&Jid::newsletter("120363000000000002"), &own),
            Some(ChatKind::Channel)
        );
        assert_eq!(chat_kind(&Jid::status_broadcast(), &own), None);
    }

    #[test]
    fn devices_and_phones() {
        let device = Jid::pn_device("15552223333", 4);
        assert_eq!(bare(&device).to_string(), "15552223333@s.whatsapp.net");
        assert_eq!(phone(&device), "+15552223333");
        assert_eq!(phone(&Jid::lid("12345")), "12345");
        assert_eq!(
            parse("15552223333@s.whatsapp.net"),
            Some(Jid::pn("15552223333"))
        );
        assert_eq!(parse("1234@lid"), Some(Jid::lid("1234")));
    }
}
