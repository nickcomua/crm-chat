//! Who may be the same person on two accounts: the same number first, then
//! the same address, then the same name with a username alike. The app only
//! suggests; the person joins them, or says they are not the same.

use std::collections::BTreeMap;

use super::{Member, Suggestion};

/// Why two accounts are thought to be one person, the surest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Phone,
    Email,
    Name,
}

/// A number's digits as compared: without the trunk's leading zeros. Too
/// short a number (a service's short code) is none.
pub fn phone_key(phone: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_start_matches('0');
    (digits.len() >= 6).then(|| digits.to_owned())
}

/// Whether two numbers are one: the same digits, or, written once with and
/// once without the country code, the same last nine or more.
pub fn same_phone(a: &str, b: &str) -> bool {
    match (phone_key(a), phone_key(b)) {
        (Some(a), Some(b)) => {
            let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
            short == long || (short.len() >= 9 && long.ends_with(&short))
        }
        _ => false,
    }
}

pub fn email_key(email: &str) -> Option<String> {
    let email = email.trim().to_lowercase();
    email.contains('@').then_some(email)
}

/// A name as compared: lower case, one space between words.
pub fn name_key(name: &str) -> Option<String> {
    let name = name
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    (!name.is_empty()).then_some(name)
}

fn username_key(username: &str) -> String {
    username
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether two usernames look like one person's: the same letters and
/// digits, one inside the other (four or more), or one letter apart.
pub fn similar_usernames(a: &str, b: &str) -> bool {
    let (a, b) = (username_key(a), username_key(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    a == b
        || (short.chars().count() >= 4 && long.contains(short.as_str()))
        || (short.chars().count() >= 5 && distance(&a, &b) <= 1)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let here = row[j + 1];
            row[j + 1] = (previous + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(here + 1);
            previous = here;
        }
    }
    row[b.len()]
}

/// Union-find over the candidates.
struct Groups(Vec<usize>);

impl Groups {
    fn root(&mut self, i: usize) -> usize {
        let parent = self.0[i];
        if parent == i {
            return i;
        }
        let root = self.root(parent);
        self.0[i] = root;
        root
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        if a != b {
            self.0[b] = a;
        }
    }
}

/// The suggestions over `candidates`: each a group of two or more on
/// different accounts that are not joined into one person already.
/// `person_of` says which joined person a candidate is in; a group already
/// all in one person, or one the person said is not one (`dismissed`), is
/// left out.
pub fn suggestions(
    candidates: &[Member],
    person_of: impl Fn(&Member) -> Option<String>,
    dismissed: &[String],
) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = Vec::new();
    let mut taken: Vec<bool> = vec![false; candidates.len()];
    for reason in [Reason::Phone, Reason::Email, Reason::Name] {
        let mut groups = Groups((0..candidates.len()).collect());
        for i in 0..candidates.len() {
            for j in i + 1..candidates.len() {
                if alike(reason, &candidates[i], &candidates[j]) {
                    groups.join(i, j);
                }
            }
        }
        let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..candidates.len() {
            by_root.entry(groups.root(i)).or_default().push(i);
        }
        for (_, group) in by_root {
            // What a surer rule already suggested is not suggested again.
            if group.len() < 2 || group.iter().all(|&i| taken[i]) {
                continue;
            }
            let members: Vec<Member> = group.iter().map(|&i| candidates[i].clone()).collect();
            let mut accounts: Vec<(&str, &str)> = members
                .iter()
                .map(|m| (m.network.as_str(), m.account.as_str()))
                .collect();
            accounts.sort_unstable();
            accounts.dedup();
            if accounts.len() < 2 {
                continue;
            }
            let people: Vec<Option<String>> = members.iter().map(&person_of).collect();
            if people[0].is_some() && people.iter().all(|p| *p == people[0]) {
                continue;
            }
            let key = suggestion_key(&members);
            if dismissed.contains(&key) {
                continue;
            }
            for &i in &group {
                taken[i] = true;
            }
            let name = members
                .iter()
                .map(|m| m.name.trim())
                .find(|name| !name.is_empty())
                .unwrap_or_default()
                .to_owned();
            out.push(Suggestion {
                key,
                reason,
                name,
                members,
            });
        }
    }
    out
}

fn alike(reason: Reason, a: &Member, b: &Member) -> bool {
    if a.network == b.network && a.account == b.account {
        return false;
    }
    match reason {
        Reason::Phone => a
            .phones
            .iter()
            .any(|x| b.phones.iter().any(|y| same_phone(x, y))),
        Reason::Email => a.emails.iter().any(|x| {
            let x = email_key(x);
            x.is_some() && b.emails.iter().any(|y| email_key(y) == x)
        }),
        Reason::Name => {
            name_key(&a.name).is_some()
                && name_key(&a.name) == name_key(&b.name)
                && similar_usernames(&a.username, &b.username)
        }
    }
}

/// The same group always has the same key, whatever the order.
pub fn suggestion_key(members: &[Member]) -> String {
    let mut keys: Vec<String> = members.iter().map(Member::key).collect();
    keys.sort();
    keys.dedup();
    keys.join("|")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(network: &str, user: &str, name: &str) -> Member {
        Member {
            network: network.to_owned(),
            account: format!("{network}-a"),
            user: user.to_owned(),
            name: name.to_owned(),
            ..Member::default()
        }
    }

    fn none(_: &Member) -> Option<String> {
        None
    }

    #[test]
    fn numbers_are_one_with_or_without_the_country_code() {
        assert!(same_phone("+1 555 0102", "1-555-0102"));
        assert!(same_phone("+44 7700 900123", "07700 900123"));
        assert!(same_phone("+380 44 123 4567", "044 123 4567"));
        assert!(!same_phone("+1 555 0102", "+1 555 0103"));
        assert!(!same_phone("12345", "12345"));
        // Eight digits alone are too few to drop a country code.
        assert!(!same_phone("+1 555 0102", "5550102"));
    }

    #[test]
    fn usernames_alike() {
        assert!(similar_usernames("jane_doe", "JaneDoe"));
        assert!(similar_usernames("janedoe", "janedoe1990"));
        assert!(similar_usernames("janedoe", "janedoo"));
        assert!(!similar_usernames("jane", "joan"));
        assert!(!similar_usernames("", "jane"));
        assert!(!similar_usernames("bob", "bobby_t"));
    }

    #[test]
    fn the_same_number_on_two_networks_is_suggested_first() {
        let mut a = member("telegram", "1", "Jane");
        a.phones = vec!["+1 555 0101".into()];
        let mut b = member("whatsapp", "2", "Jane D");
        b.phones = vec!["1 555 0101".into()];
        let mut c = member("discord", "3", "Jane");
        c.username = "jane".into();
        let found = suggestions(&[a, b, c], none, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].reason, Reason::Phone);
        assert_eq!(found[0].name, "Jane");
        assert_eq!(found[0].members.len(), 2);
    }

    #[test]
    fn an_address_then_a_name_with_a_username_alike() {
        let mut a = member("telegram", "1", "Bo");
        a.emails = vec!["Bo@Example.com".into()];
        let mut b = member("slack", "2", "Robert");
        b.emails = vec!["bo@example.com ".into()];
        let mut c = member("instagram", "3", "Ann Lee");
        c.username = "ann.lee".into();
        let mut d = member("x", "4", "ann  lee");
        d.username = "annlee_".into();
        let mut e = member("discord", "5", "Ann Lee");
        e.username = "someone".into();
        let found = suggestions(&[a, b, c, d, e], none, &[]);
        let reasons: Vec<Reason> = found.iter().map(|s| s.reason).collect();
        assert_eq!(reasons, [Reason::Email, Reason::Name]);
        assert_eq!(found[1].members.len(), 2, "the other username is unlike");
    }

    #[test]
    fn a_name_alone_or_one_account_is_no_suggestion() {
        let a = member("telegram", "1", "Sam");
        let b = member("whatsapp", "2", "Sam");
        assert!(suggestions(&[a, b], none, &[]).is_empty());
        let mut c = member("telegram", "1", "Sam");
        c.phones = vec!["+1 555 0120".into()];
        let mut d = member("telegram", "9", "Sam two");
        d.phones = vec!["+1 555 0120".into()];
        assert!(suggestions(&[c, d], none, &[]).is_empty());
    }

    #[test]
    fn joined_or_dismissed_groups_are_not_suggested_again() {
        let mut a = member("telegram", "1", "Jane");
        a.phones = vec!["+1 555 0101".into()];
        let mut b = member("whatsapp", "2", "Jane");
        b.phones = vec!["+1 555 0101".into()];
        let both = [a.clone(), b.clone()];
        let joined = |_: &Member| Some("p1".to_owned());
        assert!(suggestions(&both, joined, &[]).is_empty());
        let key = suggestion_key(&both);
        assert!(suggestions(&both, none, &[key]).is_empty());
        // One of them joined to someone else: still a suggestion.
        let one = |m: &Member| (m.user == "1").then(|| "p1".to_owned());
        assert_eq!(suggestions(&both, one, &[]).len(), 1);
        // The key does not depend on the order.
        assert_eq!(suggestion_key(&[b, a]), suggestion_key(&both));
    }
}
