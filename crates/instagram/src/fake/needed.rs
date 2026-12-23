//! What Instagram's own page sends with a call, so that a call of ours that
//! lacks a part of it is refused here, as Instagram refuses it, and not
//! found out on a real account.
//!
//! Read from the page's code (2026-12-23). The page always sends every outer
//! variable a call declares, as `null` when it has none; inside `input`,
//! `data` and `send_data` it sends what is named here.

use serde_json::{json, Value};

/// Whether a value is of the kind the page sends.
type Kind = fn(&Value) -> bool;

struct Call {
    name: &'static str,
    doc_id: &'static str,
    /// The variables that are always there; dots lead into the inner ones.
    needs: &'static [&'static str],
    /// Which of them have one value or kind only, and which.
    are: &'static [(&'static str, Kind)],
}

const CALLS: &[Call] = &[
    Call {
        name: "IGDComposerRichContentGifsV2Query",
        doc_id: "26614196041607789",
        needs: &["search_query"],
        are: &[("search_query", Value::is_string)],
    },
    Call {
        name: "IGDirectAnimatedMediaSendMutation",
        doc_id: "28875993872054115",
        needs: &[
            "data.is_random",
            "data.is_sticker",
            "data.reply_to_message_id",
            "data.sticker_id",
            "send_data.forwarded_from_thread_id",
            "send_data.is_forwarded_from_own_message",
            "send_data.offline_threading_id",
            "send_data.recipient_users",
            "send_data.reply_to_message_id",
            "send_data.send_attribution",
            "send_data.thread_id",
        ],
        are: &[
            ("data.is_random", Value::is_boolean),
            ("data.is_sticker", Value::is_boolean),
        ],
    },
    Call {
        name: "IGDComposerRichContentStickersV2Query",
        doc_id: "27793508156903587",
        needs: &["search_query"],
        are: &[("search_query", Value::is_string)],
    },
    Call {
        name: "IGDirectStoreStickerSendMutation",
        doc_id: "29499963042934119",
        needs: &[
            "data.ig_thread_igid",
            "data.offline_threading_id",
            "data.sticker_id",
            "send_data.offline_threading_id",
            "send_data.reply_to_message_id",
            "send_data.thread_id",
        ],
        are: &[],
    },
    Call {
        name: "IGDMediaForwardPublisherMutation",
        doc_id: "29536362899300769",
        needs: &[
            "attachment_fbid",
            "forwarded_from_thread_id",
            "forwarded_from_thread_item_id",
            "is_forwarded_from_own_message",
            "offline_threading_id",
            "recipient_users",
            "thread_id",
        ],
        are: &[
            ("attachment_fbid", Value::is_string),
            ("forwarded_from_thread_id", Value::is_string),
            ("forwarded_from_thread_item_id", Value::is_string),
        ],
    },
    Call {
        name: "IGDInboxInfoThemesDialogQuery",
        doc_id: "28642704502069764",
        needs: &["threadId"],
        are: &[],
    },
    Call {
        name: "useIGDUpdateChatThemeOffMsysMutation",
        doc_id: "40992701023654377",
        needs: &["ig_thread_igid", "theme_id"],
        are: &[],
    },
    Call {
        name: "IGDInboxTrayQuery",
        doc_id: "29891721373758621",
        needs: &[],
        are: &[],
    },
    Call {
        name: "usePolarisCreateInboxTrayItemSubmitMutation",
        doc_id: "29178303421838503",
        needs: &[
            "input.additional_params.note_create_params.note_create_info",
            "input.additional_params.note_create_params.note_style",
            "input.additional_params.note_create_params.text",
            "input.audience",
            "input.inbox_tray_item_type",
        ],
        are: &[
            ("input.audience", Value::is_number),
            (
                "input.additional_params.note_create_params.note_style",
                Value::is_number,
            ),
        ],
    },
    Call {
        name: "usePolarisDeleteInboxTrayItemSubmitMutation",
        doc_id: "28419182984337833",
        needs: &["inbox_tray_item_id"],
        are: &[],
    },
    Call {
        name: "IGDBlockUserDialogOffMsysMutation",
        doc_id: "29727246870229861",
        needs: &["is_auto_block_enabled", "surface", "target_user_id"],
        are: &[
            ("is_auto_block_enabled", Value::is_boolean),
            ("surface", Value::is_null),
        ],
    },
    Call {
        name: "IGDBlockUserDialogOffMsysUnblockMutation",
        doc_id: "41177910628474128",
        needs: &["target_user_id"],
        are: &[],
    },
    Call {
        name: "IGDMessageTranslationStoreQuery",
        doc_id: "27167970989506587",
        needs: &["content", "message_id", "target_dialect_code"],
        // `en_US`, not `en`.
        are: &[("target_dialect_code", |code| {
            code.as_str().is_some_and(|code| code.contains('_'))
        })],
    },
    Call {
        name: "IGPresenceUnifiedSetupQuery",
        doc_id: "28134060952867396",
        needs: &[],
        are: &[],
    },
    Call {
        name: "PolarisActivityStatusSectionPresenceDisabledMutation",
        doc_id: "28103154812720938",
        needs: &["disabled"],
        are: &[("disabled", Value::is_number)],
    },
];

fn at<'a>(variables: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(variables, |inner, key| inner.get(key))
}

/// Instagram's answer to a call it does not take; none when all is there,
/// or when what the page sends is not known.
pub(super) fn refusal(name: &str, doc_id: &str, variables: &Value) -> Option<Value> {
    let call = CALLS.iter().find(|call| call.name == name)?;
    let missing = call
        .needs
        .iter()
        .filter(|path| at(variables, path).is_none())
        .map(|path| format!("no {path}"));
    let other = call
        .are
        .iter()
        .filter(|(path, is)| at(variables, path).is_some_and(|value| !is(value)))
        .map(|(path, _)| format!("another kind of {path}"));
    let number = (call.doc_id != doc_id).then(|| format!("another doc_id than {}", call.doc_id));
    let wrong: Vec<String> = missing.chain(other).chain(number).collect();
    if wrong.is_empty() {
        return None;
    }
    Some(json!({"data": null, "errors": [{
        "message": format!("A server error field_exception occured: {}", wrong.join(", ")),
        "severity": "CRITICAL"}]}))
}

#[test]
fn a_call_without_all_that_the_page_sends_is_refused() {
    let block = |doc_id: &str, variables: Value| {
        refusal("IGDBlockUserDialogOffMsysMutation", doc_id, &variables)
            .map(|answer| answer["errors"][0]["message"].to_string())
    };
    let whole = json!({"is_auto_block_enabled": false, "surface": null, "target_user_id": "1"});
    assert_eq!(block("29727246870229861", whole.clone()), None);
    assert!(block("1", whole).unwrap().contains("doc_id"));
    let named = json!({"surface": "chat", "target_user_id": "1"});
    let why = block("29727246870229861", named).unwrap();
    assert!(why.contains("no is_auto_block_enabled"), "{why}");
    assert!(why.contains("another kind of surface"), "{why}");
    assert_eq!(refusal("SomethingElse", "1", &json!({})), None);
}
