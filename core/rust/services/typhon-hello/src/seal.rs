// SPDX-License-Identifier: GPL-3.0-or-later
//! The master key, sealed by this machine's TPM 2.0 (`master.cred`) instead of lying readable on the disk.
//!
//! systemd does the TPM work (`systemd-creds --user`): the blob opens only on this machine, for this user, and the
//! user needs no access to /dev/tpmrm0. It is bound to no PCR, so firmware and kernel updates keep the passkeys.

use crate::log;
use crate::store::atomic_write_0600;
use rand_core::{OsRng, RngCore};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

pub trait Sealer {
    fn seal(&self, key: &[u8]) -> Result<Vec<u8>, String>;
    fn open(&self, blob: &[u8]) -> Result<Vec<u8>, String>;
}

pub struct SystemdCreds;

impl SystemdCreds {
    fn run(args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
        let mut child = Command::new("/usr/bin/systemd-creds")
            .args(["--user", "--name=typhon-hello"])
            .args(args)
            .args(["-", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("systemd-creds: {e}"))?;
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(input)
            .map_err(|e| format!("systemd-creds stdin: {e}"))?;
        let out = child
            .wait_with_output()
            .map_err(|e| format!("systemd-creds: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "systemd-creds: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(out.stdout)
    }
}

impl Sealer for SystemdCreds {
    fn seal(&self, key: &[u8]) -> Result<Vec<u8>, String> {
        Self::run(&["--with-key=host+tpm2", "--tpm2-pcrs=", "encrypt"], key)
    }

    fn open(&self, blob: &[u8]) -> Result<Vec<u8>, String> {
        Self::run(&["decrypt"], blob)
    }
}

fn to_key(raw: Vec<u8>, from: &Path) -> Result<[u8; 32], String> {
    raw.try_into()
        .map_err(|_| format!("invalid master key length in {}", from.display()))
}

/// Opens `master.cred`; the first time, seals the existing `master.key` (or a new key) into it. The readable copy is
/// removed only once the sealed one was read back from the disk and matched. Without a TPM, `master.key` stays in use.
pub fn load_master(dir: &Path, sealer: &dyn Sealer) -> Result<[u8; 32], String> {
    let plain = dir.join("master.key");
    let sealed = dir.join("master.cred");

    if sealed.exists() {
        let blob = fs::read(&sealed).map_err(|e| format!("read {}: {e}", sealed.display()))?;
        // Never replaced by a new key on failure: that would lose every passkey over a passing error.
        let key = to_key(sealer.open(&blob)?, &sealed)?;
        if fs::read(&plain).is_ok_and(|old| old == key) {
            let _ = fs::remove_file(&plain);
        }
        return Ok(key);
    }

    let key = if plain.exists() {
        to_key(
            fs::read(&plain).map_err(|e| format!("read {}: {e}", plain.display()))?,
            &plain,
        )?
    } else {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        key
    };

    match seal_to(&sealed, &key, sealer) {
        Ok(()) => {
            if plain.exists() {
                fs::remove_file(&plain).map_err(|e| format!("remove {}: {e}", plain.display()))?;
            }
            log("master key sealed by the TPM");
        }
        Err(e) => {
            log(&format!("no TPM sealing, the key stays in a private file: {e}"));
            if !plain.exists() {
                atomic_write_0600(&plain, &key)?;
            }
        }
    }
    Ok(key)
}

fn seal_to(sealed: &Path, key: &[u8; 32], sealer: &dyn Sealer) -> Result<(), String> {
    let blob = sealer.seal(key)?;
    if sealer.open(&blob)? != key {
        return Err("the sealed key did not read back".into());
    }
    atomic_write_0600(sealed, &blob)?;
    if fs::read(sealed).ok().as_deref() != Some(&blob[..]) {
        let _ = fs::remove_file(sealed);
        return Err(format!("{} did not read back", sealed.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fake {
        works: bool,
    }
    impl Sealer for Fake {
        fn seal(&self, key: &[u8]) -> Result<Vec<u8>, String> {
            if !self.works {
                return Err("no tpm".into());
            }
            Ok(key.iter().map(|b| b ^ 0x5a).collect())
        }
        fn open(&self, blob: &[u8]) -> Result<Vec<u8>, String> {
            self.seal(blob)
        }
    }

    fn temp_dir() -> PathBuf {
        let mut rnd = [0u8; 8];
        OsRng.fill_bytes(&mut rnd);
        let dir = std::env::temp_dir().join(format!("typhon-hello-seal-{}", hex::encode(rnd)));
        fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn migrates_the_existing_key_and_keeps_it() {
        let dir = temp_dir();
        fs::write(dir.join("master.key"), [7u8; 32]).unwrap();
        let tpm = Fake { works: true };
        assert_eq!(load_master(&dir, &tpm).unwrap(), [7u8; 32]);
        assert!(!dir.join("master.key").exists());
        assert_ne!(fs::read(dir.join("master.cred")).unwrap(), [7u8; 32]);
        assert_eq!(load_master(&dir, &tpm).unwrap(), [7u8; 32]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failing_tpm_never_replaces_the_key() {
        let dir = temp_dir();
        let key = load_master(&dir, &Fake { works: false }).unwrap();
        assert_eq!(fs::read(dir.join("master.key")).unwrap(), key);
        assert_eq!(load_master(&dir, &Fake { works: true }).unwrap(), key);
        let blob = fs::read(dir.join("master.cred")).unwrap();
        assert!(load_master(&dir, &Fake { works: false }).is_err());
        assert_eq!(fs::read(dir.join("master.cred")).unwrap(), blob);
        assert!(!dir.join("master.key").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
