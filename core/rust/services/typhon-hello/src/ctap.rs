// SPDX-License-Identifier: GPL-3.0-or-later
//! CTAP2 Authenticator implementation (makeCredential, getAssertion, getInfo, getNextAssertion, selection).

use crate::cbor::{self, Cbor};
use crate::hmac_secret::{KeyAgreement, Salts};
use crate::log;
use crate::store::{Store, StoredCred, CRED_ID_LEN};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use rand_core::OsRng;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ERR_INVALID_COMMAND: u8 = 0x01;
pub const ERR_INVALID_CBOR: u8 = 0x12;
pub const ERR_MISSING_PARAMETER: u8 = 0x14;
pub const ERR_CREDENTIAL_EXCLUDED: u8 = 0x19;
pub const ERR_UNSUPPORTED_ALGORITHM: u8 = 0x26;
pub const ERR_OPERATION_DENIED: u8 = 0x27;
pub const ERR_KEEPALIVE_CANCEL: u8 = 0x2D;
pub const ERR_NO_CREDENTIALS: u8 = 0x2E;
#[allow(dead_code)]
pub const ERR_USER_ACTION_TIMEOUT: u8 = 0x2F;
pub const ERR_NOT_ALLOWED: u8 = 0x30;
pub const ERR_PIN_AUTH_INVALID: u8 = 0x33;
pub const ERR_PIN_NOT_SET: u8 = 0x35;

const FLAG_UP: u8 = 0x01;
const FLAG_UV: u8 = 0x04;
const FLAG_AT: u8 = 0x40;
const FLAG_ED: u8 = 0x80;

pub type VerifyFn = dyn Fn(&AtomicBool, &dyn Fn()) -> bool + Send + Sync;

#[derive(Debug, Clone)]
struct ResolvedCred {
    id: Vec<u8>,
    key: [u8; 32],
    user: Option<Vec<u8>>,
    name: String,
    display: String,
}

#[derive(Default)]
struct PendingState {
    creds: VecDeque<ResolvedCred>,
    rp_hash: [u8; 32],
    client_hash: Vec<u8>,
    flags: u8,
    salts: Option<Arc<Salts>>,
}

pub fn aaguid() -> [u8; 16] {
    let digest = Sha256::digest(b"typhon-hello");
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest[..16]);
    out
}

pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

pub struct Authenticator {
    store: Arc<Store>,
    verify_user: Arc<VerifyFn>,
    pending: Mutex<PendingState>,
    agreement: KeyAgreement,
}

impl Authenticator {
    pub fn new(store: Arc<Store>, verify_user: Arc<VerifyFn>) -> Self {
        Self {
            store,
            verify_user,
            pending: Mutex::new(PendingState::default()),
            agreement: KeyAgreement::new(),
        }
    }

    pub fn handle(&self, request: &[u8], cancel: &AtomicBool, keepalive: &dyn Fn()) -> Vec<u8> {
        match self.handle_inner(request, cancel, keepalive) {
            Ok(Some(cbor_val)) => {
                let mut out = vec![0x00];
                out.extend_from_slice(&cbor::encode(&cbor_val));
                out
            }
            Ok(None) => vec![0x00],
            Err(code) => vec![code],
        }
    }

    fn handle_inner(
        &self,
        request: &[u8],
        cancel: &AtomicBool,
        keepalive: &dyn Fn(),
    ) -> Result<Option<Cbor>, u8> {
        if request.is_empty() {
            return Err(ERR_INVALID_CBOR);
        }
        let cmd = request[0];
        let body = if request.len() > 1 {
            cbor::decode(&request[1..]).map_err(|_| ERR_INVALID_CBOR)?
        } else {
            Cbor::Map(Vec::new())
        };

        if cmd != 0x04 {
            let cmd_name = match cmd {
                0x01 => "makeCredential",
                0x02 => "getAssertion",
                0x06 => "clientPIN",
                0x08 => "getNext",
                0x0B => "selection",
                _ => "unknown",
            };
            let rp_display = if cmd == 0x01 {
                body.get_int(2)
                    .and_then(|rp| rp.get_str("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("None")
            } else {
                body.get_int(1).and_then(|v| v.as_str()).unwrap_or("None")
            };
            let probe = is_empty_pin_probe(&body, 8) || is_empty_pin_probe(&body, 6);
            if cmd_name == "unknown" {
                log(&format!("0x{cmd:02x} rp={rp_display} probe={probe}"));
            } else {
                log(&format!("{cmd_name} rp={rp_display} probe={probe}"));
            }
        }

        match cmd {
            0x04 => Ok(Some(self.get_info())),
            0x01 => self.make_credential(&body, cancel, keepalive).map(Some),
            0x02 => self.get_assertion(&body, cancel, keepalive).map(Some),
            0x06 => self.client_pin(&body).map(Some),
            0x08 => self.get_next_assertion().map(Some),
            0x0B => {
                self.require_user(cancel, keepalive)?;
                Ok(None)
            }
            _ => Err(ERR_INVALID_COMMAND),
        }
    }

    pub fn get_info(&self) -> Cbor {
        Cbor::Map(vec![
            (
                Cbor::Int(1),
                Cbor::Array(vec![Cbor::Text("FIDO_2_0".into())]),
            ),
            (
                Cbor::Int(2),
                Cbor::Array(vec![Cbor::Text("hmac-secret".into())]),
            ),
            (Cbor::Int(3), Cbor::Bytes(aaguid().to_vec())),
            (
                Cbor::Int(4),
                Cbor::Map(vec![
                    (Cbor::Text("rk".into()), Cbor::Bool(true)),
                    (Cbor::Text("up".into()), Cbor::Bool(true)),
                    (Cbor::Text("uv".into()), Cbor::Bool(true)),
                    (Cbor::Text("plat".into()), Cbor::Bool(false)),
                ]),
            ),
            (Cbor::Int(5), Cbor::Int(2048)),
            (
                Cbor::Int(6),
                Cbor::Array(vec![Cbor::Int(2), Cbor::Int(1)]),
            ),
            (Cbor::Int(7), Cbor::Int(16)), // credentials per request
            (Cbor::Int(8), Cbor::Int(CRED_ID_LEN as i64)),
            (
                Cbor::Int(10),
                Cbor::Array(vec![Cbor::Map(vec![
                    (Cbor::Text("alg".into()), Cbor::Int(-7)),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ])]),
            ),
        ])
    }

    /// There is no PIN: only the key agreement that hmac-secret needs.
    fn client_pin(&self, req: &Cbor) -> Result<Cbor, u8> {
        match req.get_int(2).and_then(|v| v.as_int()) {
            Some(0x02) => Ok(Cbor::Map(vec![(
                Cbor::Int(1),
                self.agreement.public_cose(),
            )])),
            Some(_) => Err(ERR_INVALID_COMMAND),
            None => Err(ERR_MISSING_PARAMETER),
        }
    }

    fn require_user(&self, cancel: &AtomicBool, keepalive: &dyn Fn()) -> Result<(), u8> {
        if !(self.verify_user)(cancel, keepalive) {
            if cancel.load(Ordering::Relaxed) {
                return Err(ERR_KEEPALIVE_CANCEL);
            }
            return Err(ERR_OPERATION_DENIED);
        }
        Ok(())
    }

    fn cose_public_key(signing_key: &SigningKey) -> Cbor {
        let point = signing_key.verifying_key().to_encoded_point(false);
        let x = point.x().expect("uncompressed P-256 point has X");
        let y = point.y().expect("uncompressed P-256 point has Y");
        Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Int(2)),
            (Cbor::Int(3), Cbor::Int(-7)),
            (Cbor::Int(-1), Cbor::Int(1)),
            (Cbor::Int(-2), Cbor::Bytes(x[..].to_vec())),
            (Cbor::Int(-3), Cbor::Bytes(y[..].to_vec())),
        ])
    }

    fn make_credential(
        &self,
        req: &Cbor,
        cancel: &AtomicBool,
        keepalive: &dyn Fn(),
    ) -> Result<Cbor, u8> {
        if req.as_map().is_none() {
            return Err(ERR_INVALID_CBOR);
        }
        let _client_hash = req
            .get_int(1)
            .ok_or(ERR_MISSING_PARAMETER)?
            .as_bytes()
            .ok_or(ERR_INVALID_CBOR)?;
        let rp = req.get_int(2).ok_or(ERR_MISSING_PARAMETER)?;
        let user = req.get_int(3).ok_or(ERR_MISSING_PARAMETER)?;
        let pub_key_params = req
            .get_int(4)
            .ok_or(ERR_MISSING_PARAMETER)?
            .as_array()
            .ok_or(ERR_INVALID_CBOR)?;

        let supports_es256 = pub_key_params.iter().any(|p| {
            p.get_str("alg").and_then(|v| v.as_int()) == Some(-7)
                && p.get_str("type").and_then(|v| v.as_str()) == Some("public-key")
        });
        if !supports_es256 {
            return Err(ERR_UNSUPPORTED_ALGORITHM);
        }

        let rp_id = rp
            .get_str("id")
            .ok_or(ERR_MISSING_PARAMETER)?
            .as_str()
            .ok_or(ERR_INVALID_CBOR)?;
        let user_id = user
            .get_str("id")
            .ok_or(ERR_MISSING_PARAMETER)?
            .as_bytes()
            .ok_or(ERR_INVALID_CBOR)?;
        let user_name = user
            .get_str("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let user_display = user
            .get_str("displayName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let rp_hash = sha256_bytes(rp_id.as_bytes());
        let rk = req
            .get_int(7)
            .and_then(|opts| opts.get_str("rk"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        // CTAP2 authenticator selection probe via empty pinUvAuthParam (field 8)
        if is_empty_pin_probe(req, 8) {
            self.require_user(cancel, keepalive)?;
            return Err(ERR_PIN_NOT_SET);
        }

        if let Some(exclude_cbor) = req.get_int(5) {
            let exclude_list = exclude_cbor.as_array().ok_or(ERR_INVALID_CBOR)?;
            for desc in exclude_list {
                let id = desc
                    .get_str("id")
                    .and_then(|v| v.as_bytes())
                    .unwrap_or(&[]);
                if self.store.unwrap(id, &rp_hash).is_some() {
                    self.require_user(cancel, keepalive)?;
                    return Err(ERR_CREDENTIAL_EXCLUDED);
                }
            }
        }

        self.require_user(cancel, keepalive)?;

        let signing_key = SigningKey::random(&mut OsRng);
        let raw_bytes: [u8; 32] = signing_key.to_bytes().into();
        let cred_id = self.store.wrap(&raw_bytes, &rp_hash);

        if rk {
            let created = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            self.store.remember(StoredCred {
                id: hex::encode(&cred_id),
                rp: rp_id.to_string(),
                user: hex::encode(user_id),
                name: user_name,
                display: user_display,
                created,
            });
        }

        let cose_bytes = cbor::encode(&Self::cose_public_key(&signing_key));
        let cred_len = u16::try_from(cred_id.len()).map_err(|_| ERR_INVALID_CBOR)?;
        let counter = self.store.next_counter();

        let mut auth_data =
            Vec::with_capacity(32 + 1 + 4 + 16 + 2 + cred_id.len() + cose_bytes.len());
        auth_data.extend_from_slice(&rp_hash);
        let hmac_secret = req
            .get_int(6)
            .and_then(|ext| ext.get_str("hmac-secret"))
            .and_then(|v| v.as_bool())
            == Some(true);
        let ext_flag = if hmac_secret { FLAG_ED } else { 0 };
        auth_data.push(FLAG_UP | FLAG_UV | FLAG_AT | ext_flag);
        auth_data.extend_from_slice(&counter.to_be_bytes());
        auth_data.extend_from_slice(&aaguid());
        auth_data.extend_from_slice(&cred_len.to_be_bytes());
        auth_data.extend_from_slice(&cred_id);
        auth_data.extend_from_slice(&cose_bytes);
        if hmac_secret {
            auth_data.extend_from_slice(&cbor::encode(&Cbor::Map(vec![(
                Cbor::Text("hmac-secret".into()),
                Cbor::Bool(true),
            )])));
        }

        Ok(Cbor::Map(vec![
            (Cbor::Int(1), Cbor::Text("none".into())),
            (Cbor::Int(2), Cbor::Bytes(auth_data)),
            (Cbor::Int(3), Cbor::Map(Vec::new())),
        ]))
    }

    fn build_assertion(
        &self,
        cred: &ResolvedCred,
        client_hash: &[u8],
        rp_hash: &[u8; 32],
        with_user: bool,
        flags: u8,
        salts: Option<&Salts>,
        count: Option<usize>,
    ) -> Result<Cbor, u8> {
        let signing_key =
            SigningKey::from_bytes((&cred.key).into()).map_err(|_| ERR_INVALID_CBOR)?;
        let counter = self.store.next_counter();

        let mut auth_data = Vec::with_capacity(37);
        auth_data.extend_from_slice(rp_hash);
        auth_data.push(flags | if salts.is_some() { FLAG_ED } else { 0 });
        auth_data.extend_from_slice(&counter.to_be_bytes());
        if let Some(salts) = salts {
            let secret = self.store.cred_random(&cred.id);
            auth_data.extend_from_slice(&cbor::encode(&salts.answer(&secret)));
        }

        let mut signed_payload = Vec::with_capacity(auth_data.len() + client_hash.len());
        signed_payload.extend_from_slice(&auth_data);
        signed_payload.extend_from_slice(client_hash);

        let sig: Signature = signing_key.sign(&signed_payload);
        let der_sig = sig.to_der();

        let mut out = vec![
            (
                Cbor::Int(1),
                Cbor::Map(vec![
                    (Cbor::Text("id".into()), Cbor::Bytes(cred.id.clone())),
                    (Cbor::Text("type".into()), Cbor::Text("public-key".into())),
                ]),
            ),
            (Cbor::Int(2), Cbor::Bytes(auth_data)),
            (Cbor::Int(3), Cbor::Bytes(der_sig.as_bytes().to_vec())),
        ];

        if with_user {
            if let Some(ref user_bytes) = cred.user {
                out.push((
                    Cbor::Int(4),
                    Cbor::Map(vec![
                        (Cbor::Text("id".into()), Cbor::Bytes(user_bytes.clone())),
                        (Cbor::Text("name".into()), Cbor::Text(cred.name.clone())),
                        (
                            Cbor::Text("displayName".into()),
                            Cbor::Text(cred.display.clone()),
                        ),
                    ]),
                ));
            }
        }

        if let Some(c) = count {
            out.push((Cbor::Int(5), Cbor::Int(c as i64)));
        }

        Ok(Cbor::Map(out))
    }

    fn get_assertion(
        &self,
        req: &Cbor,
        cancel: &AtomicBool,
        keepalive: &dyn Fn(),
    ) -> Result<Cbor, u8> {
        if req.as_map().is_none() {
            return Err(ERR_INVALID_CBOR);
        }
        let rp_id = req
            .get_int(1)
            .ok_or(ERR_MISSING_PARAMETER)?
            .as_str()
            .ok_or(ERR_INVALID_CBOR)?;
        let client_hash = req
            .get_int(2)
            .ok_or(ERR_MISSING_PARAMETER)?
            .as_bytes()
            .ok_or(ERR_INVALID_CBOR)?;
        let rp_hash = sha256_bytes(rp_id.as_bytes());

        // CTAP2 authenticator selection probe via empty pinUvAuthParam (field 6)
        if is_empty_pin_probe(req, 6) {
            self.require_user(cancel, keepalive)?;
            return Err(ERR_PIN_NOT_SET);
        }

        let mut found = Vec::new();
        let has_allow_list = match req.get_int(3) {
            Some(Cbor::Array(arr)) if !arr.is_empty() => {
                for desc in arr {
                    if let Some(id) = desc.get_str("id").and_then(|v| v.as_bytes()) {
                        if let Some(raw) = self.store.unwrap(id, &rp_hash) {
                            found.push(ResolvedCred {
                                id: id.to_vec(),
                                key: raw,
                                user: None,
                                name: String::new(),
                                display: String::new(),
                            });
                        }
                    }
                }
                true
            }
            Some(Cbor::Array(_)) | None | Some(Cbor::Null) => {
                for c in self.store.for_rp(rp_id) {
                    if let (Ok(cid), Ok(uid)) = (hex::decode(&c.id), hex::decode(&c.user)) {
                        if let Some(raw) = self.store.unwrap(&cid, &rp_hash) {
                            found.push(ResolvedCred {
                                id: cid,
                                key: raw,
                                user: Some(uid),
                                name: c.name,
                                display: c.display,
                            });
                        }
                    }
                }
                false
            }
            _ => return Err(ERR_INVALID_CBOR),
        };

        if found.is_empty() {
            return Err(ERR_NO_CREDENTIALS);
        }

        // up: false is the browser asking silently whether this key knows the site: no finger, and the flags say so.
        // A request that also wants user verification still gets the full check.
        let silent = is_silent(req);
        let flags = if silent {
            0
        } else {
            self.require_user(cancel, keepalive)?;
            FLAG_UP | FLAG_UV
        };

        // The secret is only for a verified user; a silent probe gets the plain answer.
        let salts = match req.get_int(4).and_then(|ext| ext.get_str("hmac-secret")) {
            Some(input) if !silent => Some(Arc::new(self.agreement.open(input)?)),
            _ => None,
        };

        let total = found.len();
        let mut iter = found.into_iter();
        let first = iter.next().expect("found is non-empty");
        let rest: VecDeque<ResolvedCred> = iter.collect();

        {
            let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            pending.creds = rest;
            pending.rp_hash = rp_hash;
            pending.client_hash = client_hash.to_vec();
            pending.flags = flags;
            pending.salts = salts.clone();
        }

        let count = if total > 1 { Some(total) } else { None };
        self.build_assertion(&first, client_hash, &rp_hash, !has_allow_list && !silent, flags, salts.as_deref(), count)
    }

    fn get_next_assertion(&self) -> Result<Cbor, u8> {
        let (cred, rp_hash, client_hash, flags, salts) = {
            let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            let cred = pending.creds.pop_front().ok_or(ERR_NOT_ALLOWED)?;
            (cred, pending.rp_hash, pending.client_hash.clone(), pending.flags, pending.salts.clone())
        };
        self.build_assertion(&cred, &client_hash, &rp_hash, flags != 0, flags, salts.as_deref(), None)
    }
}

/// getAssertion with up: false and no user verification.
fn is_silent(req: &Cbor) -> bool {
    let option = |name: &str| req.get_int(5).and_then(|opts| opts.get_str(name)).and_then(|v| v.as_bool());
    option("up") == Some(false) && option("uv") != Some(true)
}

/// True for the answer "no passkey here" to a request that was meant for the user, see `Hid`.
pub fn missed(request: &[u8], reply: &[u8]) -> bool {
    reply == [ERR_NO_CREDENTIALS] && !cbor::decode(&request[1..]).is_ok_and(|req| is_silent(&req))
}

fn is_empty_pin_probe(req: &Cbor, key: i64) -> bool {
    match req.get_int(key) {
        Some(Cbor::Bytes(b)) => b.is_empty(),
        _ => false,
    }
}
