// SPDX-License-Identifier: GPL-3.0-or-later
//! CTAP2 `hmac-secret` (WebAuthn PRF): a stable secret per passkey, which sites use to encrypt data with it.
//!
//! The browser's salts and our answer travel encrypted under an ECDH key (PIN/UV auth protocols one and two).

use crate::cbor::Cbor;
use crate::ctap::{sha256_bytes, ERR_INVALID_CBOR, ERR_MISSING_PARAMETER, ERR_PIN_AUTH_INVALID};
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::Aes256;
use hmac::{Hmac, Mac};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{EncodedPoint, PublicKey, SecretKey};
use rand_core::{OsRng, RngCore};
use sha2::Sha256;

pub fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes any key length");
    parts.iter().for_each(|p| mac.update(p));
    mac.finalize().into_bytes().into()
}

/// AES-256-CBC without padding; `data` is a whole number of blocks.
fn cbc(key: &[u8; 32], iv: [u8; 16], data: &[u8], encrypt: bool) -> Vec<u8> {
    let cipher = Aes256::new(key.into());
    let mut prev = iv;
    let mut out = Vec::with_capacity(data.len());
    for chunk in data.chunks_exact(16) {
        let mut block: [u8; 16] = chunk.try_into().expect("16-byte chunk");
        if encrypt {
            block.iter_mut().zip(prev).for_each(|(b, p)| *b ^= p);
            cipher.encrypt_block((&mut block).into());
            prev = block;
        } else {
            cipher.decrypt_block((&mut block).into());
            block.iter_mut().zip(prev).for_each(|(b, p)| *b ^= p);
            prev = chunk.try_into().expect("16-byte chunk");
        }
        out.extend_from_slice(&block);
    }
    out
}

struct Shared {
    protocol: i64,
    hmac_key: [u8; 32],
    aes_key: [u8; 32],
}

impl Shared {
    fn new(protocol: i64, z: &[u8]) -> Self {
        if protocol == 1 {
            let key = sha256_bytes(z);
            return Self { protocol, hmac_key: key, aes_key: key };
        }
        // HKDF-SHA-256 with a zero salt; one block each.
        let prk = hmac(&[0u8; 32], &[z]);
        Self {
            protocol,
            hmac_key: hmac(&prk, &[b"CTAP2 HMAC key", &[1]]),
            aes_key: hmac(&prk, &[b"CTAP2 AES key", &[1]]),
        }
    }

    fn verify(&self, data: &[u8], tag: &[u8]) -> bool {
        let full = hmac(&self.hmac_key, &[data]);
        let want = if self.protocol == 1 { &full[..16] } else { &full[..] };
        want.len() == tag.len() && want.iter().zip(tag).fold(0, |acc, (a, b)| acc | (a ^ b)) == 0
    }

    fn decrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        let (iv, body) = if self.protocol == 1 {
            ([0u8; 16], data)
        } else {
            (data.get(..16)?.try_into().ok()?, &data[16..])
        };
        (body.len() % 16 == 0).then(|| cbc(&self.aes_key, iv, body, false))
    }

    fn encrypt(&self, data: &[u8]) -> Vec<u8> {
        if self.protocol == 1 {
            return cbc(&self.aes_key, [0u8; 16], data, true);
        }
        let mut iv = [0u8; 16];
        OsRng.fill_bytes(&mut iv);
        [&iv[..], &cbc(&self.aes_key, iv, data, true)].concat()
    }
}

fn point_to_cose(point: &EncodedPoint) -> Cbor {
    let part = |v: Option<&p256::FieldBytes>| Cbor::Bytes(v.expect("uncompressed point").to_vec());
    Cbor::Map(vec![
        (Cbor::Int(1), Cbor::Int(2)),
        (Cbor::Int(3), Cbor::Int(-25)), // ECDH-ES + HKDF-256
        (Cbor::Int(-1), Cbor::Int(1)),
        (Cbor::Int(-2), part(point.x())),
        (Cbor::Int(-3), part(point.y())),
    ])
}

fn shared_x(secret: &SecretKey, peer: &PublicKey) -> Vec<u8> {
    let point = (peer.to_projective() * *secret.to_nonzero_scalar()).to_affine();
    point.to_encoded_point(false).x().expect("not the identity: both are valid").to_vec()
}

fn cose_to_key(cose: &Cbor) -> Option<PublicKey> {
    let coord = |k| -> Option<[u8; 32]> { cose.get_int(k)?.as_bytes()?.try_into().ok() };
    let (x, y) = (coord(-2)?, coord(-3)?);
    let point = EncodedPoint::from_affine_coordinates((&x).into(), (&y).into(), false);
    PublicKey::from_sec1_bytes(point.as_bytes()).ok() // rejects points off the curve
}

/// The key agreement half of authenticatorClientPIN; made anew at every start.
pub struct KeyAgreement(SecretKey);

/// The salts of one request, decrypted, with what is needed to encrypt the answers.
pub struct Salts {
    shared: Shared,
    salts: Vec<u8>,
}

impl KeyAgreement {
    pub fn new() -> Self {
        Self(SecretKey::random(&mut OsRng))
    }

    pub fn public_cose(&self) -> Cbor {
        point_to_cose(&self.0.public_key().to_encoded_point(false))
    }

    pub fn open(&self, input: &Cbor) -> Result<Salts, u8> {
        let get = |k| input.get_int(k).ok_or(ERR_MISSING_PARAMETER);
        let peer = cose_to_key(get(1)?).ok_or(ERR_INVALID_CBOR)?;
        let salt_enc = get(2)?.as_bytes().ok_or(ERR_INVALID_CBOR)?;
        let salt_auth = get(3)?.as_bytes().ok_or(ERR_INVALID_CBOR)?;
        let protocol = input.get_int(4).and_then(|v| v.as_int()).unwrap_or(1);
        if !(1..=2).contains(&protocol) {
            return Err(ERR_INVALID_CBOR);
        }
        let shared = Shared::new(protocol, &shared_x(&self.0, &peer));
        if !shared.verify(salt_enc, salt_auth) {
            return Err(ERR_PIN_AUTH_INVALID);
        }
        let salts = shared.decrypt(salt_enc).ok_or(ERR_INVALID_CBOR)?;
        if salts.len() != 32 && salts.len() != 64 {
            return Err(ERR_INVALID_CBOR);
        }
        Ok(Salts { shared, salts })
    }
}

impl Salts {
    /// The extension's output for the passkey whose secret is `cred_random`.
    pub fn answer(&self, cred_random: &[u8; 32]) -> Cbor {
        let secrets: Vec<u8> = self.salts.chunks(32).flat_map(|s| hmac(cred_random, &[s])).collect();
        Cbor::Map(vec![(
            Cbor::Text("hmac-secret".into()),
            Cbor::Bytes(self.shared.encrypt(&secrets)),
        )])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_protocols_agree_with_a_browser() {
        let ours = KeyAgreement::new();
        let browser = SecretKey::random(&mut OsRng);
        let our_key = cose_to_key(&ours.public_cose()).unwrap();
        for protocol in [1, 2] {
            let shared = Shared::new(protocol, &shared_x(&browser, &our_key));
            let salts = [[1u8; 32], [2u8; 32]].concat();
            let enc = shared.encrypt(&salts);
            let tag = hmac(&shared.hmac_key, &[&enc]);
            let tag = if protocol == 1 { tag[..16].to_vec() } else { tag.to_vec() };
            let request = |tag: Vec<u8>| {
                Cbor::Map(vec![
                    (Cbor::Int(1), point_to_cose(&browser.public_key().to_encoded_point(false))),
                    (Cbor::Int(2), Cbor::Bytes(enc.clone())),
                    (Cbor::Int(3), Cbor::Bytes(tag)),
                    (Cbor::Int(4), Cbor::Int(protocol)),
                ])
            };
            let answer = ours.open(&request(tag.clone())).unwrap().answer(&[9u8; 32]);
            let sealed = answer.get_str("hmac-secret").unwrap().as_bytes().unwrap().to_vec();
            let want = [hmac(&[9u8; 32], &[&[1u8; 32]]), hmac(&[9u8; 32], &[&[2u8; 32]])].concat();
            assert_eq!(shared.decrypt(&sealed).unwrap(), want);
            let mut bad = tag;
            bad[0] ^= 1;
            assert_eq!(ours.open(&request(bad)).err(), Some(ERR_PIN_AUTH_INVALID));
        }
    }

    #[test]
    fn cbc_matches_nist_sp800_38a() {
        let key: [u8; 32] =
            hex::decode("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4").unwrap().try_into().unwrap();
        let iv: [u8; 16] = hex::decode("000102030405060708090a0b0c0d0e0f").unwrap().try_into().unwrap();
        let plain = hex::decode("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51").unwrap();
        let sealed = cbc(&key, iv, &plain, true);
        assert_eq!(hex::encode(&sealed), "f58c4c04d6e5f1ba779eabfb5f7bfbd69cfc4e967edb808d679f777bc6702c7d");
        assert_eq!(cbc(&key, iv, &sealed, false), plain);
    }
}
