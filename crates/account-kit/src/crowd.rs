//! Reactions where the network gives a count and names only some of those
//! who reacted, and where a person may give several.

use crate::model::Reaction;

/// Beyond this a count says no more.
const MOST: usize = 1000;

/// Everyone who gave `emoji`: those `named`, and a stand-in for each other
/// one `count` tells of.
pub fn counted(emoji: &str, named: &[&str], count: usize, me: &str) -> Vec<Reaction> {
    let unnamed = count.min(MOST).saturating_sub(named.len());
    let named = named.iter().map(|who| (*who).to_owned());
    named
        .chain((0..unnamed).map(|number| format!("?{number}")))
        .map(|who| Reaction {
            mine: who == me,
            who,
            emoji: emoji.to_owned(),
        })
        .collect()
}

/// One person's reaction given or taken back. Taken back by one not named
/// here, it was one of the stand-ins'.
pub fn react(list: &mut Vec<Reaction>, who: &str, me: &str, emoji: &str, add: bool) {
    let at = |list: &[Reaction], whose: &dyn Fn(&str) -> bool| {
        let mut rows = list.iter();
        rows.position(|row| row.emoji == emoji && whose(&row.who))
    };
    let own = at(list, &|other| other == who);
    if add {
        if own.is_none() {
            list.push(Reaction {
                who: who.to_owned(),
                emoji: emoji.to_owned(),
                mine: who == me,
            });
        }
    } else if let Some(at) = own.or_else(|| at(list, &|other| other.starts_with('?'))) {
        list.remove(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_not_named_are_counted() {
        let mut list = counted("👍", &["ann", "me"], 4, "me");
        assert_eq!(list.len(), 4);
        assert_eq!(list.iter().filter(|row| row.mine).count(), 1);
        react(&mut list, "zoe", "me", "👍", false);
        assert_eq!(list.len(), 3, "one of those not named");
        react(&mut list, "ann", "me", "👍", true);
        assert_eq!(list.len(), 3, "she had already");
        react(&mut list, "ann", "me", "🎉", true);
        react(&mut list, "ann", "me", "👍", false);
        assert_eq!(list.len(), 3);
        react(&mut list, "ann", "me", "👀", false);
        assert_eq!(list.len(), 3, "nobody gave that");
        assert!(counted("👍", &["ann"], 0, "me").len() == 1);
    }
}
