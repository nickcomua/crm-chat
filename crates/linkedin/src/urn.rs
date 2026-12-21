//! LinkedIn's names for things. A chat is
//! `urn:li:msg_conversation:(urn:li:fsd_profile:<me>,<id>)`, a message the
//! same with `msg_message`; the account keeps the last `<id>` alone, and
//! people by the end of theirs.

/// The part that tells one thing from another.
pub fn id(urn: &str) -> &str {
    let end = urn.rsplit_once(',').map_or(urn, |(_, end)| end);
    let end = end.strip_suffix(')').unwrap_or(end);
    end.rsplit_once(':').map_or(end, |(_, end)| end)
}

pub fn profile(id: &str) -> String {
    format!("urn:li:fsd_profile:{id}")
}

/// Someone in a chat. Companies are kept as `company-<id>`.
pub fn participant(id: &str) -> String {
    match id.strip_prefix(COMPANY) {
        Some(id) => format!("urn:li:msg_messagingParticipant:urn:li:fsd_company:{id}"),
        None => format!("urn:li:msg_messagingParticipant:{}", profile(id)),
    }
}

const COMPANY: &str = "company-";

/// Who a participant's name stands for.
pub fn person(urn: &str) -> String {
    if urn.contains(":fsd_company:") {
        format!("{COMPANY}{}", id(urn))
    } else {
        id(urn).to_owned()
    }
}

pub fn conversation(me: &str, id: &str) -> String {
    format!("urn:li:msg_conversation:({},{id})", profile(me))
}

pub fn message(me: &str, id: &str) -> String {
    format!("urn:li:msg_message:({},{id})", profile(me))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_taken_apart_and_made_again() {
        let chat = "urn:li:msg_conversation:(urn:li:fsd_profile:ACoAA_me,2-YWJj==)";
        assert_eq!(id(chat), "2-YWJj==");
        assert_eq!(conversation("ACoAA_me", id(chat)), chat);
        let ann = "urn:li:msg_messagingParticipant:urn:li:fsd_profile:ACoAA_ann";
        assert_eq!(person(ann), "ACoAA_ann");
        assert_eq!(participant(&person(ann)), ann);
        let shop = "urn:li:msg_messagingParticipant:urn:li:fsd_company:17";
        assert_eq!(person(shop), "company-17");
        assert_eq!(participant(&person(shop)), shop);
        assert_eq!(id(""), "");
    }
}
