//! Which emoji the phone and this app compare. Both take four bytes of the
//! handshake's proof and look the number up in the same table, so the
//! tables are part of the protocol, order and all: read off Google's public
//! web client (`docs/plans/new-networks.md`).

/// Revision 0. One emoji is in it twice, and counts twice.
const FIRST: &str = "\
     😁 😅 🤣 🫠 🥰 😇 🤩 😘 😜 🤗 🤔 🤐 😴 🥶 🤯 🤠 🥳 🥸 😎 🤓 🧐 🥹 😭 😱 😖 🥱 😮‍💨 🤡 💩 👻 👽 🤖 😻 💌 💘 💕 ❤ 💢 💥 💫 💬 🗯 💤 👋 🙌 🙏 ✍ 🦶 👂 🧠 \
     🦴 👀 🧑 🧚 🧍 👣 🐵 🐶 🐺 🦊 🦁 🐯 🦓 🦄 🐑 🐮 🐷 🐿 🐰 🦇 🐻 🐨 🐼 🦥 🐾 🐔 🐥 🐦 🕊 🦆 🦉 🪶 🦩 🐸 🐢 🦎 🐍 🐳 🐬 🦭 🐠 🐡 🦈 🪸 🐌 🦋 🐛 🐝 🐞 🪱 \
     💐 🌸 🌹 🌻 🌱 🌲 🌴 🌵 🌾 ☘ 🍁 🍂 🍄 🪺 🍇 🍈 🍉 🍋 🍌 🍍 🍎 🍐 🍒 🍓 🥝 🥥 🥑 🥕 🌽 🌶 🫑 🥦 🥜 🍞 🥐 🥨 🧀 🍗 🍔 🍟 🍕 🌭 🌮 🥗 🥣 🍿 🦀 🦑 🍦 🍩 \
     🍪 🍫 🍰 🍬 🍭 ☕ 🫖 🍹 🥤 🧊 🥢 🍽 🥄 🧭 🏔 🌋 🏕 🏖 🪵 🏗 🏡 🏰 🛝 🚂 🛵 🛴 🛼 🚥 ⚓ 🛟 ⛵ ✈ 🚀 🛸 🧳 ⏰ 🌙 🌡 🌞 🪐 🌠 🌧 🌀 🌈 ☂ ⚡ ❄ ⛄ 🔥 🎇 🧨 ✨ 🎈 \
     🎉 🎁 🏆 🏅 ⚽ ⚾ 🏀 🏐 🏈 🎾 🎳 🏓 🥊 ⛳ ⛸ 🎯 🪁 🔮 🎮 🧩 🧸 🪩 🖼 🎨 🧵 🧶 🦺 🧣 🧤 🧦 🎒 🩴 👟 👑 👒 🎩 🧢 💎 🔔 🎤 📻 🎷 🪗 🎸 🎺 🎻 🥁 📺 🔋 💻 \
     💿 ☎ 🕯 💡 📖 📚 📬 ✏ ✒ 🖌 🖍 📝 💼 📋 📌 📎 🔑 🔧 🧲 🪜 🧬 🔭 🩹 🩺 🪞 🛋 🪑 🛁 🧹 🧺 🔱 🏁 🐪 🐘 🦃 🍞 🍜 🍠 🚘 🤿 🃏 👕 📸 🏷 ✂ 🧪 🚪 🧴 🧻 🪣 🧽 🚸
";

/// Revision 1 is revision 0 with each emoji once, these at its end,
const ADDED_1: &str = "\
     🍋‍🟩 🐦‍🔥 🐲 🪅 🦜 🏺 🗿 🫐 ⛽ 🍱 🥡 🧋 🍼 📐
";
/// and without these.
const REMOVED_1: &str = "\
     💻 🤗 💬 👋 😁 😎 😇 🥰 🤓 🤩
";

/// Revision 2 is revision 1 without these,
const REMOVED_2: &str = "\
     😘 😅 🥹 😜 🥳 😻 🤣 🫠 🥸 🤔 🥱 😮‍💨 🧐 🤯 😴 🤐 😭 😱 😖 💌 💕 🙏 🧑 🧍 📬 📝 📋 🎯 ☎ 🏡 📺 🏐 💿 🐻 🦁 🐨 🍪 🥤 🍹 🪵 🐬 🦈 🧪 🌙
";
/// and with these at its end.
const ADDED_2: &str = "\
     🪉 🪎 🫈 🫯 🛙 🪼 🪭 🪇 🦨 ⌛ 🧮 ♟ 🪆 🌊 🛒 🔬 ⚖ ⛩ 🗽 🎰 🎭 🪂 🪃 🏹 📡 🎠 🩰 📢 🕹 🩻 🚿 🧷 ⛲ 🥻 💄 🏮 📜 🪚 ⚙ 🪝 🧰 ⚗ 🧼
";

/// The revision this app asks for. Google's client asks for 2, whose
/// newest emoji this app has no pictures of yet.
pub const REVISION: i32 = 1;

fn table(revision: i32) -> Option<Vec<&'static str>> {
    let mut table: Vec<&str> = FIRST.split_whitespace().collect();
    if revision == 0 {
        return Some(table);
    }
    let mut seen = std::collections::HashSet::new();
    table.retain(|emoji| seen.insert(*emoji));
    let mut change = |removed: &'static str, added: &'static str| {
        table.retain(|emoji| !removed.split_whitespace().any(|gone| gone == *emoji));
        for emoji in added.split_whitespace() {
            if !table.contains(&emoji) {
                table.push(emoji);
            }
        }
    };
    change(REMOVED_1, ADDED_1);
    match revision {
        1 => {}
        2 => change(REMOVED_2, ADDED_2),
        _ => return None,
    }
    Some(table)
}

/// The emoji of a handshake's proof; `None` for a revision this app does
/// not know.
pub fn of(proof: &[u8; 32], revision: i32) -> Option<String> {
    let table = table(revision)?;
    let number = u32::from_be_bytes([proof[0], proof[1], proof[2], proof[3]]);
    let index = usize::try_from(number).ok()? % table.len();
    Some(table[index].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proof(number: u32) -> [u8; 32] {
        let mut proof = [9; 32];
        proof[..4].copy_from_slice(&number.to_be_bytes());
        proof
    }

    #[test]
    fn each_revision_has_its_table() {
        let sizes = [0, 1, 2].map(|revision| table(revision).unwrap().len());
        // 305 with one twice; 304 + 14 - 10; 308 - 44 + 43.
        assert_eq!(sizes, [305, 308, 307]);
        assert!(table(3).is_none());
        let first = table(1).unwrap();
        assert!(first.contains(&"🍋‍🟩") && !first.contains(&"😁"));
        assert_eq!(*first.last().unwrap(), "📐");
        assert_eq!(*table(2).unwrap().last().unwrap(), "🧼");
    }

    #[test]
    fn the_proof_picks_the_emoji() {
        assert_eq!(of(&proof(0), 0).unwrap(), "😁");
        assert_eq!(of(&proof(306), 0).unwrap(), "😅");
        // Of several signs already.
        assert_eq!(of(&proof(26), 0).unwrap(), "😮‍💨");
        // Unsigned: the top bit is part of the number.
        assert_eq!(of(&proof(u32::MAX), 0), of(&proof(u32::MAX % 305), 0));
        assert!(of(&proof(0), 9).is_none());
    }
}
