//! The decryption against fixed vectors made apart from it: `vectors.json`,
//! written by `vectors.mjs` with Node's crypto from RFC 8291's example keys
//! (see that script for how to make them again). Both encodings, several
//! records, padding, the default record size, and tampering.

use crm_chat_webpush::{
    decrypt, decrypt_aes128gcm, decrypt_aesgcm, encrypt_aes128gcm, encrypt_aesgcm, frame_aesgcm,
    from_base64, is_framed, Keys,
};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors.json")).expect("vectors.json is JSON")
}

fn receiver(vectors: &Value) -> Keys {
    let receiver = &vectors["receiver"];
    let keys = Keys::from_base64(
        receiver["private"].as_str().expect("private"),
        receiver["auth"].as_str().expect("auth"),
    )
    .expect("the receiver's keys");
    assert_eq!(keys.p256dh(), receiver["public"].as_str().expect("public"));
    keys
}

fn text(vector: &Value, name: &str) -> String {
    vector[name].as_str().expect(name).to_owned()
}

fn framed(vector: &Value) -> Vec<u8> {
    frame_aesgcm(
        &text(vector, "encryption"),
        &text(vector, "cryptoKey"),
        &from_base64(&text(vector, "body")).expect("body"),
    )
}

#[test]
fn aes128gcm_vectors_decrypt() {
    let vectors = vectors();
    let keys = receiver(&vectors);
    for vector in vectors["aes128gcm"].as_array().expect("list") {
        let sealed = from_base64(&text(vector, "sealed")).expect("sealed");
        assert!(!is_framed(&sealed));
        let plain = decrypt(&sealed, &keys).expect("decrypts");
        assert_eq!(
            String::from_utf8(plain).expect("text"),
            text(vector, "plaintext")
        );
    }
}

#[test]
fn aesgcm_vectors_decrypt() {
    let vectors = vectors();
    let keys = receiver(&vectors);
    let list = vectors["aesgcm"].as_array().expect("list");
    assert!(list.len() >= 4);
    for vector in list {
        let sealed = framed(vector);
        assert!(is_framed(&sealed));
        let plain = decrypt(&sealed, &keys).expect("decrypts");
        assert_eq!(
            String::from_utf8(plain).expect("text"),
            text(vector, "plaintext")
        );
    }
}

#[test]
fn header_names_are_case_blind_and_unknown_parameters_ignored() {
    let vectors = vectors();
    let keys = receiver(&vectors);
    let vector = &vectors["aesgcm"][0];
    let body = from_base64(&text(vector, "body")).expect("body");
    let mut sealed = b"aesgcm\ncrypto-key: ".to_vec();
    sealed.extend_from_slice(format!("{};p256ecdsa=abc\n", text(vector, "cryptoKey")).as_bytes());
    sealed.extend_from_slice(format!("ENCRYPTION: {}\n", text(vector, "encryption")).as_bytes());
    sealed.extend_from_slice(&body);
    let plain = decrypt_aesgcm(&sealed, &keys).expect("decrypts");
    assert_eq!(
        String::from_utf8(plain).expect("text"),
        text(vector, "plaintext")
    );
}

/// Flips one bit at `at` (counted from the end when negative).
fn flipped(sealed: &[u8], at: isize) -> Vec<u8> {
    let mut out = sealed.to_vec();
    let index = if at < 0 {
        out.len() - at.unsigned_abs()
    } else {
        at as usize
    };
    out[index] ^= 0x01;
    out
}

#[test]
fn a_tampered_aes128gcm_push_is_refused() {
    let vectors = vectors();
    let keys = receiver(&vectors);
    let sealed = from_base64(&text(&vectors["aes128gcm"][1], "sealed")).expect("sealed");
    // The salt, the record size, the sender key, a body byte, the last tag.
    for at in [3, 18, 40, 21 + 65 + 3, -1] {
        assert!(
            decrypt_aes128gcm(&flipped(&sealed, at), &keys).is_err(),
            "a flip at {at} went through"
        );
    }
    // A record cut off, a record dropped.
    assert!(decrypt_aes128gcm(&sealed[..sealed.len() - 5], &keys).is_err());
    assert!(decrypt_aes128gcm(&sealed[..21 + 65 + 40], &keys).is_err());
    // Other keys.
    let other = Keys::generate().expect("keys");
    assert!(decrypt_aes128gcm(&sealed, &other).is_err());
    let wrong_auth = Keys::from_parts(&keys.private_bytes(), &[0u8; 16]).expect("keys");
    assert!(decrypt_aes128gcm(&sealed, &wrong_auth).is_err());
    assert!(decrypt_aes128gcm(&sealed[..15], &keys).is_err());
}

#[test]
fn a_tampered_aesgcm_push_is_refused() {
    let vectors = vectors();
    let keys = receiver(&vectors);
    let vector = &vectors["aesgcm"][2];
    let sealed = framed(vector);
    assert!(decrypt_aesgcm(&flipped(&sealed, -1), &keys).is_err());
    assert!(decrypt_aesgcm(&flipped(&sealed, -30), &keys).is_err());
    let body = from_base64(&text(vector, "body")).expect("body");
    // Another salt, another sender key, another record size.
    let salt = frame_aesgcm(
        "salt=AAAAAAAAAAAAAAAAAAAAAA;rs=25",
        &text(vector, "cryptoKey"),
        &body,
    );
    assert!(decrypt_aesgcm(&salt, &keys).is_err());
    let other = Keys::generate().expect("keys");
    let dh = frame_aesgcm(
        &text(vector, "encryption"),
        &format!("dh={}", other.p256dh()),
        &body,
    );
    assert!(decrypt_aesgcm(&dh, &keys).is_err());
    let rs = frame_aesgcm(
        &text(vector, "encryption").replace("rs=25", "rs=26"),
        &text(vector, "cryptoKey"),
        &body,
    );
    assert!(decrypt_aesgcm(&rs, &keys).is_err());
    // Missing headers.
    assert!(decrypt_aesgcm(b"aesgcm\nEncryption: salt=x\n", &keys).is_err());
    assert!(decrypt_aesgcm(
        &frame_aesgcm("rs=25", &text(vector, "cryptoKey"), &body),
        &keys
    )
    .is_err());
    assert!(decrypt_aesgcm(&sealed, &other).is_err());
}

#[test]
fn what_the_rust_side_seals_decrypts() {
    let keys = Keys::generate().expect("keys");
    let sender = Keys::generate().expect("keys");
    let salt = [9u8; 16];
    for plain in [&b""[..], b"x", &[7u8; 1000][..]] {
        for record in [18, 64, 4096] {
            let sealed = encrypt_aes128gcm(
                plain,
                keys.public_bytes(),
                keys.auth_bytes(),
                &sender.private_bytes(),
                &salt,
                record,
            )
            .expect("seals");
            assert_eq!(decrypt(&sealed, &keys).expect("decrypts"), plain);
        }
        for record in [3, 25, 4096] {
            let (headers, body) = encrypt_aesgcm(
                plain,
                keys.public_bytes(),
                keys.auth_bytes(),
                &sender.private_bytes(),
                &salt,
                record,
            )
            .expect("seals");
            let sealed = frame_aesgcm(&headers.encryption, &headers.crypto_key, &body);
            assert_eq!(decrypt(&sealed, &keys).expect("decrypts"), plain);
        }
    }
}

#[test]
fn the_rust_side_seals_the_rfc_example_as_the_rfc_does() {
    let vectors = vectors();
    let keys = receiver(&vectors);
    let sealed = encrypt_aes128gcm(
        b"When I grow up, I want to be a watermelon",
        keys.public_bytes(),
        keys.auth_bytes(),
        &from_base64("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").expect("key"),
        &from_base64("DGv6ra1nlYgDCS1FRnbzlw").expect("salt"),
        4096,
    )
    .expect("seals");
    assert_eq!(
        crm_chat_webpush::base64url(&sealed),
        text(&vectors["aes128gcm"][0], "sealed")
    );
}
