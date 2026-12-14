//! Browser push: what the host sends a push service. The payload is encrypted as RFC 8291
//! says (aes128gcm), and every send carries a VAPID header (RFC 8292) signed with the host's
//! own P-256 key, the `VAPID_KEY` secret.

use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::elliptic_curve::sec1::ToEncodedPoint as _;

use super::*;

/// RFC 8291, section 5 and Appendix A: the one encrypted message the RFC spells out, every
/// input fixed.
pub(crate) fn push_encryption_matches_the_rfc_8291_example() {
    let vector = json!({
        "plaintext": URL_SAFE_NO_PAD.encode("When I grow up, I want to be a watermelon"),
        "sender_private": "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw",
        "sender_public": "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8",
        "subscriber": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        "auth": "BTBZMqHH6r4Tts7J_aSIgg", // gitleaks:allow (RFC 8291's published example)
        "salt": "DGv6ra1nlYgDCS1FRnbzlw",
    });
    let answer = request(
        "POST",
        "/__test/push/encrypt",
        &[],
        Some(vector.to_string().into_bytes()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.text(),
        concat!(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml",
            "mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT",
            "pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
        ),
        "the header (salt, record size 4096, the sender's key) and the one record, as the RFC has them"
    );
}

/// A fresh encryption of the same message differs each time: a new sender key and salt.
pub(crate) fn each_push_is_encrypted_with_a_fresh_key_and_salt() {
    let body = json!({
        "plaintext": URL_SAFE_NO_PAD.encode("the same words"),
        "subscriber": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        "auth": "BTBZMqHH6r4Tts7J_aSIgg", // gitleaks:allow (RFC 8291's published example)
    })
    .to_string()
    .into_bytes();
    let first = request("POST", "/__test/push/encrypt", &[], Some(body.clone()));
    let second = request("POST", "/__test/push/encrypt", &[], Some(body));
    assert_eq!(first.status, 200, "{}", first.text());
    let (first, second) = (
        URL_SAFE_NO_PAD.decode(first.text()).unwrap(),
        URL_SAFE_NO_PAD.decode(second.text()).unwrap(),
    );
    assert_eq!(
        &first[16..21],
        &[0, 0, 16, 0, 65],
        "record size 4096, a 65 byte key id"
    );
    assert_ne!(first[..16], second[..16], "a fresh salt");
    assert_ne!(first[21..86], second[21..86], "a fresh sender key");
    assert_eq!(
        first.len(),
        86 + "the same words".len() + 1 + 16,
        "one record and its tag"
    );
}

/// The VAPID header names the push service's origin, expires within a day, names the host as
/// who to reach, and is signed with the host's key, which it gives as `k`.
pub(crate) fn a_push_is_signed_with_the_host_vapid_key() {
    let endpoint = "https://push.example.net/send/abc?x=1";
    let answer = request(
        "POST",
        "/__test/push/vapid",
        &[],
        Some(json!({ "endpoint": endpoint }).to_string().into_bytes()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let header = answer.text();
    let rest = header.strip_prefix("vapid t=").expect(&header);
    let (token, key) = rest.split_once(", k=").expect(&header);
    let public = world().vapid.public_key().to_encoded_point(false);
    assert_eq!(
        URL_SAFE_NO_PAD.decode(key).unwrap(),
        public.as_bytes(),
        "k is the host's public key, uncompressed"
    );

    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "{token}");
    let head: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
    assert_eq!(
        head,
        json!({"typ": "JWT", "alg": "ES256"}),
        "a JWT signed ES256"
    );
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(
        claims["aud"], "https://push.example.net",
        "the push service's origin"
    );
    assert_eq!(
        claims["sub"],
        json!(world().worker.url),
        "the host's own origin"
    );
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let exp = claims["exp"].as_u64().unwrap();
    assert!(
        exp > now && exp <= now + 24 * 3600,
        "expires within a day: {exp}"
    );

    let signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    let signature = Signature::from_slice(&signature).expect("r and s, 64 bytes, as JWS has them");
    VerifyingKey::from(world().vapid.public_key())
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
        .expect("signed by the host's VAPID key");
}
