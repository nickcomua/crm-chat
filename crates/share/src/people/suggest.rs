//! Who may be the same person: the same number, the same address, the same
//! name, a username alike. The same number or address connects by itself
//! ([`super::persons::connect_alike`]) unless it is shared; the rest the app
//! only suggests, and the person connects them, or says they are not the same.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::persons::{by_value, Everyone, Node};
use super::{Member, Suggestion};

/// Why two accounts are thought to be one person, the surest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Phone,
    Email,
    Name,
    Username,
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

/// Letters as they sound, so that a name is the same in Cyrillic and Latin
/// letters: "Олена Коваль" and "Olena Koval". It only has to put alike names
/// together, so letters that are often written for each other are one.
fn folded(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        out.push_str(match c {
            'а' => "a",
            'б' => "b",
            'в' | 'w' => "v",
            'г' | 'ґ' | 'g' | 'х' => "h",
            'д' => "d",
            'е' | 'э' => "e",
            'є' => "ie",
            'ё' => "io",
            'ж' => "zh",
            'з' => "z",
            'и' | 'і' | 'ї' | 'й' | 'ы' | 'y' | 'j' => "i",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'ц' => "ts",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "shch",
            'ю' => "iu",
            'я' => "ia",
            'ь' | 'ъ' | '\'' | '’' | 'ʼ' => "",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ä' => "a",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ç' => "c",
            'ñ' => "n",
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => " ",
        });
    }
    out.replace("kh", "h").replace("ii", "i")
}

/// A name of two words or more, in any order: one word is no name to go by.
fn full_name_key(name: &str) -> Option<String> {
    let name = folded(name);
    let mut words: Vec<&str> = name.split_whitespace().collect();
    words.sort_unstable();
    words.dedup();
    (words.len() > 1).then(|| words.join(" "))
}

/// What a username and a name run together are compared by: letters alone,
/// as numbers at the end tell little ("janedoe1990"). Too short a one is none.
fn handle_keys(node: &Node) -> Vec<String> {
    let letters = |text: &str| -> String {
        folded(text)
            .split_whitespace()
            .collect::<String>()
            .trim_end_matches(|c: char| c.is_ascii_digit())
            .to_owned()
    };
    let mut keys = vec![letters(&node.username)];
    if full_name_key(&node.name).is_some() {
        keys.push(letters(&node.name));
    }
    keys.retain(|key| key.chars().count() >= 5);
    keys.dedup();
    keys
}

/// Those who have a key alike, in the order the keys are met.
fn by_key(nodes: &[Node], keys: impl Fn(&Node) -> Vec<String>) -> Vec<Vec<usize>> {
    let mut found: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, node) in nodes.iter().enumerate() {
        for key in keys(node) {
            let at = *found.entry(key).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            if groups[at].last() != Some(&i) {
                groups[at].push(i);
            }
        }
    }
    groups.retain(|group| group.len() > 1);
    groups
}

/// Who may be one person and is not yet, the surest first. Two whom one
/// address book or account has apart are never suggested for each other, but
/// each of them for somebody elsewhere.
pub(super) fn suggestions(everyone: &mut Everyone) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let mut told: HashSet<(usize, usize)> = HashSet::new();
    for reason in [Reason::Phone, Reason::Email, Reason::Name, Reason::Username] {
        let alike = match reason {
            Reason::Phone | Reason::Email => by_value(&everyone.nodes, reason),
            Reason::Name => by_key(&everyone.nodes, |node| {
                full_name_key(&node.name).into_iter().collect()
            }),
            Reason::Username => by_key(&everyone.nodes, handle_keys),
        };
        for some in alike {
            for group in together(everyone, &some) {
                let new = group.iter().enumerate().any(|(at, &a)| {
                    group[at + 1..].iter().any(|&b| {
                        let (a, b) = (everyone.root(a), everyone.root(b));
                        !told.contains(&(a.min(b), a.max(b)))
                    })
                });
                if !new {
                    continue;
                }
                for (at, &a) in group.iter().enumerate() {
                    for &b in &group[at + 1..] {
                        let (a, b) = (everyone.root(a), everyone.root(b));
                        told.insert((a.min(b), a.max(b)));
                    }
                }
                out.push(suggestion(everyone, reason, &group));
            }
        }
    }
    out
}

/// Who of those alike can be suggested together: one of each person, nobody
/// said to be another, and one of each address book and account. Where one
/// has several, each is suggested with the first one from elsewhere.
fn together(everyone: &mut Everyone, some: &[usize]) -> Vec<Vec<usize>> {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut people: Vec<usize> = Vec::new();
    for &i in some {
        if seen.insert(everyone.root(i)) {
            people.push(i);
        }
    }
    let mut places: HashMap<&str, usize> = HashMap::new();
    for &i in &people {
        *places.entry(&everyone.nodes[i].place).or_default() += 1;
    }
    let alone = |i: usize| places[everyone.nodes[i].place.as_str()] == 1;
    let (single, several): (Vec<usize>, Vec<usize>) = people.iter().partition(|&&i| alone(i));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    if several.is_empty() {
        let mut group: Vec<usize> = Vec::new();
        let mut left: Vec<usize> = Vec::new();
        for i in single {
            if group.iter().any(|&j| everyone.is_apart(i, j)) {
                left.push(i);
            } else {
                group.push(i);
            }
        }
        groups.push(group);
        groups.push(left);
    } else if let Some(&first) = single.first() {
        for i in several {
            if !everyone.is_apart(first, i) {
                groups.push(vec![first, i]);
            }
        }
    }
    groups.retain(|group| group.len() > 1);
    groups
}

fn suggestion(everyone: &mut Everyone, reason: Reason, group: &[usize]) -> Suggestion {
    let people: Vec<String> = group
        .iter()
        .filter_map(|&i| everyone.person_of(i))
        .collect();
    let nodes: Vec<&Node> = group.iter().map(|&i| &everyone.nodes[i]).collect();
    let members: Vec<Member> = nodes
        .iter()
        .filter_map(|node| node.member.clone())
        .collect();
    let cards: Vec<String> = nodes
        .iter()
        .filter(|node| !node.end.card.is_empty())
        .map(|node| node.end.card.clone())
        .collect();
    let mut keys: Vec<String> = members
        .iter()
        .map(Member::key)
        .chain(cards.iter().cloned())
        .chain(people.iter().cloned())
        .collect();
    keys.sort();
    let name = nodes
        .iter()
        .map(|node| node.name.trim())
        .find(|name| !name.is_empty())
        .unwrap_or_default()
        .to_owned();
    Suggestion {
        key: keys.join("|"),
        reason,
        name,
        members,
        cards,
        people,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_full_name_is_the_same_in_any_order_and_in_either_letters() {
        assert_eq!(full_name_key("Jane  Doe"), full_name_key("doe jane"));
        assert_eq!(full_name_key("Олена Коваль"), full_name_key("Olena Koval"));
        assert_eq!(
            full_name_key("Михайло Гринь"),
            full_name_key("Mykhailo Hryn")
        );
        assert_ne!(full_name_key("Jane Doe"), full_name_key("Jane Roe"));
        assert_eq!(full_name_key("Jane"), None);
    }
}
