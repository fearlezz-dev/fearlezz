//! Web Crypto, the runtime's own: RS256 to check OIDC tokens and sign the app's JWTs, HMAC for
//! the sign in cookie and the grants of the files origin, SHA-256 for what the host owes GitHub,
//! random ids, and browser push: ES256 for the VAPID header (RFC 8292) and ECDH, HKDF and
//! AES-128-GCM for the payload (RFC 8291). No crypto crate is compiled into the worker.

use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Crypto, CryptoKey, SubtleCrypto};
use worker::{Error, Result};

fn crypto() -> Result<Crypto> {
    Ok(Reflect::get(&js_sys::global(), &"crypto".into())?.unchecked_into())
}

fn subtle() -> Result<SubtleCrypto> {
    Ok(crypto()?.subtle())
}

/// A JS object from string fields, for algorithm parameters and JWKs.
fn object(fields: &[(&str, JsValue)]) -> Result<Object> {
    let object = Object::new();
    for (name, value) in fields {
        Reflect::set(&object, &(*name).into(), value)?;
    }
    Ok(object)
}

fn rs256() -> Result<Object> {
    object(&[
        ("name", "RSASSA-PKCS1-v1_5".into()),
        ("hash", "SHA-256".into()),
    ])
}

fn hmac() -> Result<Object> {
    object(&[("name", "HMAC".into()), ("hash", "SHA-256".into())])
}

fn usages(usage: &[&str]) -> JsValue {
    usage
        .iter()
        .map(|u| JsValue::from(*u))
        .collect::<Array>()
        .into()
}

async fn import(format: &str, data: &Object, algorithm: &Object, usage: &str) -> Result<CryptoKey> {
    import_as(format, data, algorithm, false, &[usage]).await
}

async fn import_as(
    format: &str,
    data: &Object,
    algorithm: &Object,
    extractable: bool,
    usage: &[&str],
) -> Result<CryptoKey> {
    let promise =
        subtle()?.import_key_with_object(format, data, algorithm, extractable, &usages(usage))?;
    Ok(JsFuture::from(promise).await?.unchecked_into())
}

async fn bytes(promise: js_sys::Promise) -> Result<Vec<u8>> {
    Ok(Uint8Array::new(&JsFuture::from(promise).await?).to_vec())
}

/// An RSA public key from the `n` and `e` of a JWK, both base64url as JWKs carry them.
pub async fn rsa_public_key(n: &str, e: &str) -> Result<CryptoKey> {
    let jwk = object(&[
        ("kty", "RSA".into()),
        ("alg", "RS256".into()),
        ("ext", true.into()),
        ("n", n.into()),
        ("e", e.into()),
    ])?;
    import("jwk", &jwk, &rs256()?, "verify").await
}

pub async fn rs256_verify(key: &CryptoKey, signature: &[u8], data: &[u8]) -> Result<bool> {
    let promise =
        subtle()?.verify_with_object_and_u8_array_and_u8_array(&rs256()?, key, signature, data)?;
    Ok(JsFuture::from(promise).await?.as_bool().unwrap_or(false))
}

/// An RSA private key from PEM: PKCS#8, or the PKCS#1 GitHub hands out for app keys, which Web
/// Crypto cannot import until it is wrapped as PKCS#8.
pub async fn rsa_private_key(pem: &str) -> Result<CryptoKey> {
    let pkcs1 = pem.contains("BEGIN RSA PRIVATE KEY");
    let body: String = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect::<Vec<_>>()
        .concat();
    let der = base64_decode(body.trim())?;
    let der = if pkcs1 { pkcs1_to_pkcs8(&der) } else { der };
    import(
        "pkcs8",
        &Uint8Array::from(der.as_slice()),
        &rs256()?,
        "sign",
    )
    .await
}

pub async fn rs256_sign(key: &CryptoKey, data: &[u8]) -> Result<Vec<u8>> {
    let promise = subtle()?.sign_with_object_and_u8_array(&rs256()?, key, data)?;
    Ok(Uint8Array::new(&JsFuture::from(promise).await?).to_vec())
}

async fn hmac_key(secret: &str) -> Result<CryptoKey> {
    let raw = Uint8Array::from(secret.as_bytes());
    import("raw", &raw, &hmac()?, "sign").await
}

pub async fn hmac_sign(secret: &str, data: &[u8]) -> Result<Vec<u8>> {
    let key = hmac_key(secret).await?;
    let promise = subtle()?.sign_with_object_and_u8_array(&hmac()?, &key, data)?;
    Ok(Uint8Array::new(&JsFuture::from(promise).await?).to_vec())
}

/// The SHA-256 of `data`, as lowercase hex.
pub(crate) async fn sha256_hex(data: &[u8]) -> Result<String> {
    let promise = subtle()?.digest_with_str_and_u8_array("SHA-256", data)?;
    Ok(hex::encode(
        Uint8Array::new(&JsFuture::from(promise).await?).to_vec(),
    ))
}

/// Whether `mac` is the HMAC of `data`, compared in constant time.
pub async fn hmac_verify(secret: &str, data: &[u8], mac: &[u8]) -> Result<bool> {
    let expected = hmac_sign(secret, data).await?;
    if expected.len() != mac.len() {
        return Ok(false);
    }
    Ok(expected
        .iter()
        .zip(mac)
        .fold(0, |diff, (a, b)| diff | (a ^ b))
        == 0)
}

/// A value sealed for one purpose: `base64url(json).base64url(hmac)`, where the HMAC covers
/// `<purpose>.<payload>` so a value sealed for one purpose never passes as another.
pub async fn seal<T: serde::Serialize>(secret: &str, purpose: &str, value: &T) -> Result<String> {
    use base64::Engine as _;
    let base64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let payload = base64.encode(serde_json::to_vec(value)?);
    let mac = hmac_sign(secret, format!("{purpose}.{payload}").as_bytes()).await?;
    Ok(format!("{payload}.{}", base64.encode(mac)))
}

/// A sealed value, if its seal holds for this purpose.
pub async fn unseal<T: serde::de::DeserializeOwned>(
    secret: &str,
    purpose: &str,
    sealed: &str,
) -> Result<Option<T>> {
    use base64::Engine as _;
    let base64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let Some((payload, mac)) = sealed.split_once('.') else {
        return Ok(None);
    };
    let Ok(mac) = base64.decode(mac) else {
        return Ok(None);
    };
    if !hmac_verify(secret, format!("{purpose}.{payload}").as_bytes(), &mac).await? {
        return Ok(None);
    }
    let Ok(json) = base64.decode(payload) else {
        return Ok(None);
    };
    Ok(serde_json::from_slice(&json).ok())
}

/// 128 random bits as hex: proof ids, sign in states and session ids.
pub fn random_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    crypto()?.get_random_values_with_u8_array(&mut bytes)?;
    Ok(hex::encode(bytes))
}

/// Base64url without padding, as JWTs, JWKs and push subscriptions carry bytes.
pub(crate) fn base64url(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Base64url bytes, padded or not, as browsers hand out a subscription's keys.
pub(crate) fn base64url_decode(text: &str) -> Result<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(text.trim_end_matches('='))
        .map_err(|e| Error::RustError(format!("bad base64url: {e}")))
}

/// The host's VAPID key (RFC 8292): a P-256 key that signs every push it sends, so a push
/// service takes pushes for a subscription only from the server the browser subscribed to.
pub(crate) struct Vapid {
    key: CryptoKey,
    /// The public key, uncompressed (`04 || x || y`, 65 bytes): what a browser subscribes with
    /// as `applicationServerKey` and the `k` of each push.
    pub(crate) public: Vec<u8>,
}

fn ecdsa() -> Result<Object> {
    object(&[("name", "ECDSA".into()), ("namedCurve", "P-256".into())])
}

fn ecdh() -> Result<Object> {
    object(&[("name", "ECDH".into()), ("namedCurve", "P-256".into())])
}

/// The uncompressed point of an EC JWK's `x` and `y`.
fn point(jwk: &JsValue) -> Result<Vec<u8>> {
    let mut point = vec![0x04];
    for coordinate in ["x", "y"] {
        let value = Reflect::get(jwk, &coordinate.into())?
            .as_string()
            .ok_or_else(|| Error::RustError(format!("the key has no {coordinate}")))?;
        point.extend(base64url_decode(&value)?);
    }
    if point.len() != 65 {
        return Err(Error::RustError("the key is no P-256 key".into()));
    }
    Ok(point)
}

/// The VAPID key from PKCS#8 PEM, as `openssl genpkey -algorithm EC -pkeyopt
/// ec_paramgen_curve:P-256` writes it.
pub(crate) async fn vapid(pem: &str) -> Result<Vapid> {
    let body: String = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect::<Vec<_>>()
        .concat();
    let der = base64_decode(body.trim())?;
    let key = import_as(
        "pkcs8",
        &Uint8Array::from(der.as_slice()),
        &ecdsa()?,
        true,
        &["sign"],
    )
    .await?;
    let jwk = JsFuture::from(subtle()?.export_key("jwk", &key)?).await?;
    Ok(Vapid {
        public: point(&jwk)?,
        key,
    })
}

/// How long a VAPID header holds: RFC 8292 allows at most a day.
const VAPID_LIFETIME: i64 = 12 * 3600;

/// The `Authorization` header of a push to `endpoint`: `vapid t=<JWT>, k=<public key>`, the JWT
/// for the endpoint's origin, signed ES256, naming `subject` (the host's origin) as who the
/// push service may reach.
pub(crate) async fn vapid_authorization(
    vapid: &Vapid,
    endpoint: &url::Url,
    subject: &str,
    now: i64,
) -> Result<String> {
    let header = base64url(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = serde_json::json!({
        "aud": endpoint.origin().ascii_serialization(),
        "exp": now + VAPID_LIFETIME,
        "sub": subject,
    });
    let claims = base64url(&serde_json::to_vec(&claims)?);
    let signed = format!("{header}.{claims}");
    let algorithm = object(&[("name", "ECDSA".into()), ("hash", "SHA-256".into())])?;
    // Web Crypto signs ECDSA as r || s, the form JWS takes.
    let signature = bytes(subtle()?.sign_with_object_and_u8_array(
        &algorithm,
        &vapid.key,
        signed.as_bytes(),
    )?)
    .await?;
    Ok(format!(
        "vapid t={signed}.{}, k={}",
        base64url(&signature),
        base64url(&vapid.public)
    ))
}

/// What a push service takes in one record of 4096 bytes: the record less its delimiter and
/// the AES-GCM tag.
pub(crate) const PUSH_PLAINTEXT_MAX: usize = RECORD_SIZE as usize - 1 - 16;
const RECORD_SIZE: u32 = 4096;

/// A push payload encrypted for one subscription (RFC 8291, `aes128gcm`), with a fresh sender
/// key and salt: `subscriber` is the subscription's `p256dh`, `auth` its `auth`.
pub(crate) async fn push_encrypt(
    subscriber: &[u8],
    auth: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>> {
    let pair = JsFuture::from(subtle()?.generate_key_with_object(
        &ecdh()?,
        true,
        &usages(&["deriveBits"]),
    )?)
    .await?;
    let private: CryptoKey = Reflect::get(&pair, &"privateKey".into())?.unchecked_into();
    let public: CryptoKey = Reflect::get(&pair, &"publicKey".into())?.unchecked_into();
    let public = bytes(subtle()?.export_key("raw", &public)?).await?;
    let mut salt = [0u8; 16];
    crypto()?.get_random_values_with_u8_array(&mut salt)?;
    aes128gcm(subscriber, auth, &private, &public, &salt, plaintext).await
}

/// Whether `point` is a P-256 public key Web Crypto takes, as a browser's `p256dh` must be:
/// 65 bytes that start with 4 may still be no point on the curve.
pub(crate) async fn is_push_key(point: &[u8]) -> bool {
    match ecdh() {
        Ok(algorithm) => import_as("raw", &Uint8Array::from(point), &algorithm, true, &[])
            .await
            .is_ok(),
        Err(_) => false,
    }
}

/// The sender's ECDH key from its private scalar and public point, for a payload whose every
/// input is fixed (RFC 8291's example).
#[cfg(feature = "test-hooks")]
pub(crate) async fn ecdh_private_key(private: &[u8], public: &[u8]) -> Result<CryptoKey> {
    let coordinate = |range: std::ops::Range<usize>| -> Result<JsValue> {
        Ok(base64url(
            public
                .get(range)
                .ok_or_else(|| Error::RustError("short key".into()))?,
        )
        .into())
    };
    let jwk = object(&[
        ("kty", "EC".into()),
        ("crv", "P-256".into()),
        ("d", base64url(private).into()),
        ("x", coordinate(1..33)?),
        ("y", coordinate(33..65)?),
        ("ext", true.into()),
    ])?;
    import_as("jwk", &jwk, &ecdh()?, false, &["deriveBits"]).await
}

/// RFC 8291 with every input given: the ECDH secret of the sender's key and the subscriber's,
/// mixed with the subscriber's auth secret into the key and nonce of one AES-128-GCM record,
/// after a header of the salt, the record size and the sender's public key.
pub(crate) async fn aes128gcm(
    subscriber: &[u8],
    auth: &[u8],
    sender: &CryptoKey,
    sender_public: &[u8],
    salt: &[u8; 16],
    plaintext: &[u8],
) -> Result<Vec<u8>> {
    if plaintext.len() > PUSH_PLAINTEXT_MAX {
        return Err(Error::RustError(format!(
            "a push payload of {} bytes is over the {PUSH_PLAINTEXT_MAX} one record holds",
            plaintext.len()
        )));
    }
    let subscriber_key =
        import_as("raw", &Uint8Array::from(subscriber), &ecdh()?, true, &[]).await?;
    let derive = object(&[("name", "ECDH".into()), ("public", subscriber_key.into())])?;
    let shared = bytes(subtle()?.derive_bits_with_object(&derive, sender, 256)?).await?;

    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(subscriber);
    key_info.extend_from_slice(sender_public);
    let ikm = hkdf(auth, &shared, &key_info, 32).await?;
    let cek = hkdf(salt, &ikm, b"Content-Encoding: aes128gcm\0", 16).await?;
    let nonce = hkdf(salt, &ikm, b"Content-Encoding: nonce\0", 12).await?;

    let aes = object(&[("name", "AES-GCM".into())])?;
    let cek = import_as(
        "raw",
        &Uint8Array::from(cek.as_slice()),
        &aes,
        false,
        &["encrypt"],
    )
    .await?;
    // The last record ends with its delimiter, 2, and no padding.
    let mut record = plaintext.to_vec();
    record.push(2);
    let gcm = object(&[
        ("name", "AES-GCM".into()),
        ("iv", Uint8Array::from(nonce.as_slice()).into()),
    ])?;
    let sealed = bytes(subtle()?.encrypt_with_object_and_u8_array(&gcm, &cek, &record)?).await?;

    let mut body = salt.to_vec();
    body.extend_from_slice(&RECORD_SIZE.to_be_bytes());
    body.push(
        u8::try_from(sender_public.len())
            .map_err(|e| Error::RustError(format!("the sender key is too long: {e}")))?,
    );
    body.extend_from_slice(sender_public);
    body.extend(sealed);
    Ok(body)
}

/// HKDF-SHA256 of `ikm` with `salt` and `info`, `length` bytes.
async fn hkdf(salt: &[u8], ikm: &[u8], info: &[u8], length: u32) -> Result<Vec<u8>> {
    let algorithm = object(&[("name", "HKDF".into())])?;
    let key = import_as(
        "raw",
        &Uint8Array::from(ikm),
        &algorithm,
        false,
        &["deriveBits"],
    )
    .await?;
    let params = object(&[
        ("name", "HKDF".into()),
        ("hash", "SHA-256".into()),
        ("salt", Uint8Array::from(salt).into()),
        ("info", Uint8Array::from(info).into()),
    ])?;
    bytes(subtle()?.derive_bits_with_object(&params, &key, length * 8)?).await
}

pub fn base64_decode(text: &str) -> Result<Vec<u8>> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|e| Error::RustError(format!("bad base64: {e}")))
}

/// Wraps a PKCS#1 RSAPrivateKey in a PKCS#8 PrivateKeyInfo: version 0, the rsaEncryption
/// algorithm, and the key as an octet string.
fn pkcs1_to_pkcs8(pkcs1: &[u8]) -> Vec<u8> {
    const VERSION_AND_ALGORITHM: [u8; 18] = [
        0x02, 0x01, 0x00, // INTEGER 0
        0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05,
        0x00, // SEQUENCE { OID 1.2.840.113549.1.1.1, NULL }
    ];
    let mut octets = vec![0x04];
    octets.extend(der_length(pkcs1.len()));
    octets.extend_from_slice(pkcs1);
    let mut info = vec![0x30];
    info.extend(der_length(VERSION_AND_ALGORITHM.len() + octets.len()));
    info.extend_from_slice(&VERSION_AND_ALGORITHM);
    info.extend(octets);
    info
}

fn der_length(length: usize) -> Vec<u8> {
    if length < 0x80 {
        return vec![length as u8];
    }
    let bytes: Vec<u8> = length
        .to_be_bytes()
        .into_iter()
        .skip_while(|b| *b == 0)
        .collect();
    let mut out = vec![0x80 | bytes.len() as u8];
    out.extend(bytes);
    out
}
