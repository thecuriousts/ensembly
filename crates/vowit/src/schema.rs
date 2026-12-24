use crate::codec::{decode_b64, is_lower_hex};
use crate::error::Error;
use crate::json::{canonicalize, exact_keys, obj_get, parse_stored, require_obj, Json};

pub const META_SCHEMA: &str = "vowit-meta-v1";
pub const ENV_SCHEMA: &str = "vowit-t2-env-v1";
pub const SIGN_SCHEMA: &str = "vowit-sign-input-v1";
pub const NOTE_SCHEMA: &str = "vowit-note-v1";
pub const SIG_VERSION: &str = "vowit-pow-v1";
pub const SIGN_ALG: &str = "ed25519+ml-dsa-65";
pub const ENC_SCHEME: &str = "ml-kem-768+aes-256-gcm";

const META_KEYS: &[&str] = &[
    "agent_class",
    "biomarker_ext",
    "coarse_region",
    "exec_env",
    "harness",
    "harness_bin_sha256",
    "harness_version",
    "host_alias",
    "iana_tz",
    "input_ref_sha256",
    "receipt_id",
    "schema_version",
    "session_id",
    "timestamp_utc",
];

const ENV_KEYS: &[&str] = &[
    "bytes",
    "ciphertext_b64",
    "ciphertext_sha256",
    "encapsulated_key_b64",
    "encryption_scheme",
    "kem_key_id",
    "nonce_b64",
    "schema_version",
];

const SIGN_KEYS: &[&str] = &[
    "alg_id",
    "ciphertext_sha256",
    "commit_tree_sha",
    "message_sha256",
    "parent_shas",
    "receipt_id",
    "schema_version",
    "sig_version",
    "sign_key_id",
];

const NOTE_KEYS: &[&str] = &[
    "alg_id",
    "ciphertext_sha256",
    "ed25519_sig_b64",
    "mldsa65_sig_b64",
    "receipt_id",
    "schema_version",
    "sig_version",
    "sign_key_id",
];

const PUB_KEYS: &[&str] = &["alg_id", "ed25519_pk_b64", "mldsa65_pk_b64"];
const PRIV_KEYS: &[&str] = &["alg_id", "ed25519_sk_b64", "mldsa65_sk_b64"];

const HOSTS: &[&str] = &["laptop-1", "laptop-2", "mac-mini", "cloud-runner"];
const ENVS: &[&str] = &["local", "cloud", "remote"];
const CLASSES: &[&str] = &["human", "plan", "build", "review", "ops"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub receipt_id: String,
    pub canonical: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    pub kem_key_id: String,
    pub encapsulated_key_b64: String,
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
    pub ciphertext_sha256: String,
    pub bytes: usize,
    pub canonical: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub receipt_id: String,
    pub sign_key_id: String,
    pub ciphertext_sha256: String,
    pub ed25519_sig: Vec<u8>,
    pub mldsa65_sig: Vec<u8>,
    pub canonical: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignPub {
    pub ed25519_pk: Vec<u8>,
    pub mldsa65_pk: Vec<u8>,
    pub canonical: Vec<u8>,
    pub sign_key_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub struct SignPriv {
    pub ed25519_sk: Vec<u8>,
    pub mldsa65_sk: Vec<u8>,
}

pub fn parse_meta(bytes: &[u8]) -> Result<Meta, Error> {
    let v = parse_stored(bytes)?;
    meta_from_json(&v)
}

pub fn meta_from_json(v: &Json) -> Result<Meta, Error> {
    let fields = require_obj(v)?;
    if obj_get(v, "biomarker_ext").is_none() {
        return Err(Error::schema("biomarker_ext must be null in v1"));
    }
    match obj_get(v, "biomarker_ext") {
        Some(Json::Null) => {}
        _ => return Err(Error::schema("biomarker_ext must be null in v1")),
    }
    exact_keys(fields, META_KEYS)?;
    let schema = str_field(v, "schema_version")?;
    if schema != META_SCHEMA {
        return Err(Error::schema("schema_version"));
    }
    let receipt_id = str_field(v, "receipt_id")?.to_string();
    if !is_lower_hex(&receipt_id, 32) {
        return Err(Error::schema("receipt_id"));
    }
    let host = str_field(v, "host_alias")?;
    if !HOSTS.contains(&host) {
        return Err(Error::schema("host_alias"));
    }
    let exec_env = str_field(v, "exec_env")?;
    if !ENVS.contains(&exec_env) {
        return Err(Error::schema("exec_env"));
    }
    nonempty_str(v, "harness")?;
    nonempty_str(v, "harness_version")?;
    match obj_get(v, "harness_bin_sha256") {
        Some(Json::Null) => {}
        Some(Json::Str(s)) if is_lower_hex(s, 64) => {}
        _ => return Err(Error::schema("harness_bin_sha256")),
    }
    nonempty_str(v, "session_id")?;
    let ts = str_field(v, "timestamp_utc")?;
    if !ts.ends_with('Z') || ts.len() < 20 {
        return Err(Error::schema("timestamp_utc"));
    }
    nonempty_str(v, "iana_tz")?;
    match obj_get(v, "coarse_region") {
        Some(Json::Null) => {}
        Some(Json::Str(_)) => {}
        _ => return Err(Error::schema("coarse_region")),
    }
    let class = str_field(v, "agent_class")?;
    if !CLASSES.contains(&class) {
        return Err(Error::schema("agent_class"));
    }
    let input_ref = str_field(v, "input_ref_sha256")?;
    if !is_lower_hex(input_ref, 64) {
        return Err(Error::schema("input_ref_sha256"));
    }
    Ok(Meta {
        receipt_id,
        canonical: canonicalize(v),
    })
}

pub fn parse_env(bytes: &[u8]) -> Result<Envelope, Error> {
    let v = parse_stored(bytes)?;
    let fields = require_obj(&v)?;
    exact_keys(fields, ENV_KEYS)?;
    if str_field(&v, "schema_version")? != ENV_SCHEMA {
        return Err(Error::schema("schema_version"));
    }
    if str_field(&v, "encryption_scheme")? != ENC_SCHEME {
        return Err(Error::schema("encryption_scheme"));
    }
    let kem_key_id = str_field(&v, "kem_key_id")?.to_string();
    if !is_lower_hex(&kem_key_id, 16) {
        return Err(Error::schema("kem_key_id"));
    }
    let encapsulated_key_b64 = str_field(&v, "encapsulated_key_b64")?.to_string();
    decode_b64(&encapsulated_key_b64)?;
    let nonce = decode_b64(str_field(&v, "nonce_b64")?)?;
    if nonce.len() != 12 {
        return Err(Error::schema("nonce_b64"));
    }
    let ciphertext = decode_b64(str_field(&v, "ciphertext_b64")?)?;
    let ciphertext_sha256 = str_field(&v, "ciphertext_sha256")?.to_string();
    if !is_lower_hex(&ciphertext_sha256, 64) {
        return Err(Error::schema("ciphertext_sha256"));
    }
    let bytes_n = match obj_get(&v, "bytes") {
        Some(Json::Int(n)) if *n >= 0 => usize::try_from(*n).map_err(|_| Error::schema("bytes"))?,
        _ => return Err(Error::schema("bytes")),
    };
    if bytes_n != ciphertext.len() {
        return Err(Error::schema("bytes"));
    }
    if crate::codec::sha256_hex(&ciphertext) != ciphertext_sha256 {
        return Err(Error::schema("ciphertext_sha256"));
    }
    Ok(Envelope {
        kem_key_id,
        encapsulated_key_b64,
        nonce,
        ciphertext,
        ciphertext_sha256,
        bytes: bytes_n,
        canonical: canonicalize(&v),
    })
}

pub fn parse_note(bytes: &[u8]) -> Result<Note, Error> {
    let v = parse_stored(bytes)?;
    let fields = require_obj(&v)?;
    exact_keys(fields, NOTE_KEYS)?;
    if str_field(&v, "schema_version")? != NOTE_SCHEMA {
        return Err(Error::schema("schema_version"));
    }
    if str_field(&v, "sig_version")? != SIG_VERSION {
        return Err(Error::schema("sig_version"));
    }
    if str_field(&v, "alg_id")? != SIGN_ALG {
        return Err(Error::schema("alg_id"));
    }
    let receipt_id = str_field(&v, "receipt_id")?.to_string();
    if !is_lower_hex(&receipt_id, 32) {
        return Err(Error::schema("receipt_id"));
    }
    let sign_key_id = str_field(&v, "sign_key_id")?.to_string();
    if !is_lower_hex(&sign_key_id, 16) {
        return Err(Error::schema("sign_key_id"));
    }
    let ciphertext_sha256 = str_field(&v, "ciphertext_sha256")?.to_string();
    if !is_lower_hex(&ciphertext_sha256, 64) {
        return Err(Error::schema("ciphertext_sha256"));
    }
    let ed25519_sig = decode_b64(str_field(&v, "ed25519_sig_b64")?)?;
    if ed25519_sig.len() != 64 {
        return Err(Error::schema("ed25519_sig_b64"));
    }
    let mldsa65_sig = decode_b64(str_field(&v, "mldsa65_sig_b64")?)?;
    if mldsa65_sig.len() != 3309 {
        return Err(Error::schema("mldsa65_sig_b64"));
    }
    Ok(Note {
        receipt_id,
        sign_key_id,
        ciphertext_sha256,
        ed25519_sig,
        mldsa65_sig,
        canonical: canonicalize(&v),
    })
}

pub fn parse_sign_pub(bytes: &[u8]) -> Result<SignPub, Error> {
    let v = parse_stored(bytes)?;
    sign_pub_from_json(&v)
}

pub fn sign_pub_from_json(v: &Json) -> Result<SignPub, Error> {
    let fields = require_obj(v)?;
    exact_keys(fields, PUB_KEYS)?;
    if str_field(v, "alg_id")? != SIGN_ALG {
        return Err(Error::schema("alg_id"));
    }
    let ed25519_pk = decode_b64(str_field(v, "ed25519_pk_b64")?)?;
    if ed25519_pk.len() != 32 {
        return Err(Error::schema("ed25519_pk_b64"));
    }
    let mldsa65_pk = decode_b64(str_field(v, "mldsa65_pk_b64")?)?;
    if mldsa65_pk.len() != 1952 {
        return Err(Error::schema("mldsa65_pk_b64"));
    }
    let canonical = canonicalize(v);
    let sign_key_id = crate::codec::hex16(&canonical);
    Ok(SignPub {
        ed25519_pk,
        mldsa65_pk,
        canonical,
        sign_key_id,
    })
}

pub fn parse_sign_priv(bytes: &[u8]) -> Result<SignPriv, Error> {
    let v = parse_stored(bytes)?;
    let fields = require_obj(&v)?;
    exact_keys(fields, PRIV_KEYS)?;
    if str_field(&v, "alg_id")? != SIGN_ALG {
        return Err(Error::schema("alg_id"));
    }
    let ed25519_sk = decode_b64(str_field(&v, "ed25519_sk_b64")?)?;
    if ed25519_sk.len() != 32 {
        return Err(Error::schema("ed25519_sk_b64"));
    }
    let mldsa65_sk = decode_b64(str_field(&v, "mldsa65_sk_b64")?)?;
    if mldsa65_sk.len() != 32 {
        return Err(Error::schema("mldsa65_sk_b64"));
    }
    Ok(SignPriv {
        ed25519_sk,
        mldsa65_sk,
    })
}

pub fn parse_keyring(bytes: &[u8]) -> Result<Vec<SignPub>, Error> {
    let v = parse_stored(bytes)?;
    match v {
        Json::Arr(items) => items.iter().map(sign_pub_from_json).collect(),
        _ => Err(Error::schema("keyring must be an array")),
    }
}

pub fn encode_env(env: &Envelope) -> Vec<u8> {
    let json = Json::Obj(vec![
        (
            "bytes".into(),
            Json::Int(i64::try_from(env.bytes).unwrap_or(0)),
        ),
        (
            "ciphertext_b64".into(),
            Json::Str(crate::codec::encode_b64(&env.ciphertext)),
        ),
        (
            "ciphertext_sha256".into(),
            Json::Str(env.ciphertext_sha256.clone()),
        ),
        (
            "encapsulated_key_b64".into(),
            Json::Str(env.encapsulated_key_b64.clone()),
        ),
        ("encryption_scheme".into(), Json::Str(ENC_SCHEME.into())),
        ("kem_key_id".into(), Json::Str(env.kem_key_id.clone())),
        (
            "nonce_b64".into(),
            Json::Str(crate::codec::encode_b64(&env.nonce)),
        ),
        ("schema_version".into(), Json::Str(ENV_SCHEMA.into())),
    ]);
    canonicalize(&json)
}

pub fn encode_note(note: &Note) -> Vec<u8> {
    let json = Json::Obj(vec![
        ("alg_id".into(), Json::Str(SIGN_ALG.into())),
        (
            "ciphertext_sha256".into(),
            Json::Str(note.ciphertext_sha256.clone()),
        ),
        (
            "ed25519_sig_b64".into(),
            Json::Str(crate::codec::encode_b64(&note.ed25519_sig)),
        ),
        (
            "mldsa65_sig_b64".into(),
            Json::Str(crate::codec::encode_b64(&note.mldsa65_sig)),
        ),
        ("receipt_id".into(), Json::Str(note.receipt_id.clone())),
        ("schema_version".into(), Json::Str(NOTE_SCHEMA.into())),
        ("sig_version".into(), Json::Str(SIG_VERSION.into())),
        ("sign_key_id".into(), Json::Str(note.sign_key_id.clone())),
    ]);
    canonicalize(&json)
}

pub fn encode_sign_input(
    ciphertext_sha256: &str,
    commit_tree_sha: &str,
    message_sha256: &str,
    parent_shas: &[String],
    receipt_id: &str,
    sign_key_id: &str,
) -> Vec<u8> {
    let parents = parent_shas
        .iter()
        .map(|s| Json::Str(s.clone()))
        .collect::<Vec<_>>();
    let json = Json::Obj(vec![
        ("alg_id".into(), Json::Str(SIGN_ALG.into())),
        (
            "ciphertext_sha256".into(),
            Json::Str(ciphertext_sha256.into()),
        ),
        ("commit_tree_sha".into(), Json::Str(commit_tree_sha.into())),
        ("message_sha256".into(), Json::Str(message_sha256.into())),
        ("parent_shas".into(), Json::Arr(parents)),
        ("receipt_id".into(), Json::Str(receipt_id.into())),
        ("schema_version".into(), Json::Str(SIGN_SCHEMA.into())),
        ("sig_version".into(), Json::Str(SIG_VERSION.into())),
        ("sign_key_id".into(), Json::Str(sign_key_id.into())),
    ]);
    let _ = SIGN_KEYS;
    canonicalize(&json)
}

pub fn encode_sign_pub(ed25519_pk: &[u8], mldsa65_pk: &[u8]) -> Vec<u8> {
    let json = Json::Obj(vec![
        ("alg_id".into(), Json::Str(SIGN_ALG.into())),
        (
            "ed25519_pk_b64".into(),
            Json::Str(crate::codec::encode_b64(ed25519_pk)),
        ),
        (
            "mldsa65_pk_b64".into(),
            Json::Str(crate::codec::encode_b64(mldsa65_pk)),
        ),
    ]);
    canonicalize(&json)
}

pub fn encode_sign_priv(ed25519_sk: &[u8], mldsa65_sk: &[u8]) -> Vec<u8> {
    let json = Json::Obj(vec![
        ("alg_id".into(), Json::Str(SIGN_ALG.into())),
        (
            "ed25519_sk_b64".into(),
            Json::Str(crate::codec::encode_b64(ed25519_sk)),
        ),
        (
            "mldsa65_sk_b64".into(),
            Json::Str(crate::codec::encode_b64(mldsa65_sk)),
        ),
    ]);
    canonicalize(&json)
}

fn str_field<'a>(v: &'a Json, key: &'static str) -> Result<&'a str, Error> {
    match obj_get(v, key) {
        Some(Json::Str(s)) => Ok(s),
        _ => Err(Error::Schema(key)),
    }
}

fn nonempty_str<'a>(v: &'a Json, key: &'static str) -> Result<&'a str, Error> {
    let s = str_field(v, key)?;
    if s.is_empty() {
        Err(Error::Schema(key))
    } else {
        Ok(s)
    }
}
