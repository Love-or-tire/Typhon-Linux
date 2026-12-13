//! Signature check of the release manifest (by `gpgv`, against one public key) and the check of
//! a download against what the signed manifest says.

use anyhow::{bail, ensure, Context, Result};
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const OS_NAME: &str = "Typhon Linux";

#[derive(Debug, Deserialize)]
pub struct Manifest {
    os: String,
    pub channel: String,
    pub latest_version: String,
    /// A manifest that does not say so is not a release.
    #[serde(default)]
    pub published: bool,
    pub iso: Option<Artifact>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub struct Artifact {
    pub file: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// A directory of our own for the files `gpgv` reads, removed afterwards.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "typhon-updated-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // create() fails if the name exists, so nothing planted there is ever used.
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .with_context(|| dir.display().to_string())?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `gpgv` wants a binary keyring; `gpg --armor --export` writes text.
fn binary_key(key: &[u8]) -> Result<Vec<u8>> {
    if !key.starts_with(b"-----BEGIN PGP PUBLIC KEY BLOCK-----") {
        return Ok(key.to_vec());
    }
    let text = std::str::from_utf8(key).context("armoured key is not text")?;
    let body: String = text
        .lines()
        .skip(1)
        // armor headers end at the first empty line
        .skip_while(|l| !l.trim().is_empty())
        .map(str::trim)
        .take_while(|l| !l.starts_with('=') && !l.starts_with("-----"))
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(body)
        .context("broken public key")
}

/// Which signatures count: the public keys, and the fingerprints among them that are believed.
#[derive(Debug)]
pub struct Trust {
    keys: Vec<PathBuf>,
    /// Empty only for a key the user named: then that key is the whole trust.
    pinned: Vec<String>,
}

impl Trust {
    pub fn key(key: PathBuf) -> Self {
        Self {
            keys: vec![key],
            pinned: Vec::new(),
        }
    }

    /// A directory of public keys (`*.gpg`) with a `fingerprints` file.
    pub fn directory(dir: &Path) -> Result<Self> {
        let list = dir.join("fingerprints");
        let pinned: Vec<String> = fs::read_to_string(&list)
            .with_context(|| list.display().to_string())?
            .lines()
            .map(|l| l.chars().filter(|c| !c.is_whitespace()).collect::<String>())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| l.to_ascii_uppercase())
            .collect();
        // An empty list must not turn into "any key in the directory".
        ensure!(!pinned.is_empty(), "no fingerprints in {}", list.display());
        let mut keys: Vec<PathBuf> = fs::read_dir(dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "gpg"))
            .collect();
        keys.sort();
        ensure!(!keys.is_empty(), "no public key in {}", dir.display());
        Ok(Self { keys, pinned })
    }

    /// `VALIDSIG <signing key> … <primary key>`: the pin names the primary key.
    fn believes(&self, status: &str) -> bool {
        self.pinned.is_empty()
            || status
                .lines()
                .filter_map(|l| l.strip_prefix("[GNUPG:] VALIDSIG "))
                .filter_map(|l| l.split_whitespace().last())
                .any(|fpr| self.pinned.iter().any(|p| p == fpr))
    }
}

/// Returns the manifest only if `signature` over exactly these bytes is good.
pub fn manifest(data: &[u8], signature: &Path, trust: &Trust) -> Result<Manifest> {
    let scratch = Scratch::new()?;
    let mut gpgv = Command::new("gpgv");
    gpgv.args(["--status-fd", "1"]);
    for (i, key) in trust.keys.iter().enumerate() {
        let keyring = scratch.0.join(format!("key{i}.gpg"));
        let bytes = fs::read(key).with_context(|| format!("no public key at {}", key.display()))?;
        fs::write(&keyring, binary_key(&bytes)?)?;
        gpgv.arg("--keyring").arg(keyring);
    }
    ensure!(signature.is_file(), "the manifest has no signature");

    let mut child = gpgv
        .arg("--")
        .arg(signature)
        .arg("-")
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot run gpgv")?;
    // gpgv may give up before reading everything; its verdict is what counts.
    let _ = child.stdin.take().context("no stdin")?.write_all(data);
    let out = child.wait_with_output()?;
    let status = String::from_utf8_lossy(&out.stdout);
    // GOODSIG, not merely VALIDSIG: an expired or revoked key gets another word.
    let good = status.lines().any(|l| l.starts_with("[GNUPG:] GOODSIG "));
    if !out.status.success() || !good || !trust.believes(&status) {
        bail!("bad signature: the manifest is not from the release key");
    }

    let manifest: Manifest = serde_json::from_slice(data).context("unreadable manifest")?;
    ensure!(
        manifest.os == OS_NAME,
        "this manifest is for {:?}",
        manifest.os
    );
    version(&manifest.latest_version)?;
    Ok(manifest)
}

/// Dotted numbers, so 1.10.0 is newer than 1.9.0.
pub fn version(text: &str) -> Result<[u64; 3]> {
    let mut parts = [0; 3];
    let mut pieces = text.split('.');
    for part in &mut parts {
        if let Some(piece) = pieces.next() {
            *part = piece
                .parse()
                .with_context(|| format!("not a version: {text:?}"))?;
        }
    }
    ensure!(pieces.next().is_none(), "not a version: {text:?}");
    Ok(parts)
}

/// Is `file` the artifact the manifest describes?
pub fn artifact(file: &Path, wanted: &Artifact) -> Result<()> {
    let mut input = fs::File::open(file).with_context(|| file.display().to_string())?;
    let size = input.metadata()?.len();
    ensure!(
        size == wanted.size_bytes,
        "wrong size: {size} bytes, expected {}",
        wanted.size_bytes
    );
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    ensure!(
        got.eq_ignore_ascii_case(&wanted.sha256),
        "wrong SHA256: the file is damaged or not the released one"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway signing key that exists only while the test runs.
    struct TestKey(Scratch);

    impl TestKey {
        fn new() -> Self {
            let home = Scratch::new().unwrap();
            let key = Self(home);
            key.gpg(&[
                "--passphrase",
                "",
                "--quick-generate-key",
                "test <test@invalid>",
                "ed25519",
                "sign",
                "1d",
            ]);
            key
        }

        fn gpg(&self, args: &[&str]) {
            let out = Command::new("gpg")
                .args(["--homedir"])
                .arg(&self.0 .0)
                .args(["--batch", "--quiet", "--pinentry-mode", "loopback"])
                .args(args)
                .output()
                .expect("gpg is needed for this test");
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        fn fingerprint(&self) -> String {
            let file = self.0 .0.join("own.gpg");
            self.export(&file);
            fingerprint_of(&file)
        }

        fn export(&self, to: &Path) {
            self.gpg(&["--armor", "--output", to.to_str().unwrap(), "--export"]);
        }

        fn sign(&self, data: &Path, to: &Path) {
            self.gpg(&[
                "--armor",
                "--output",
                to.to_str().unwrap(),
                "--detach-sign",
                data.to_str().unwrap(),
            ]);
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let _ = Command::new("gpgconf")
                .args(["--homedir"])
                .arg(&self.0 .0)
                .args(["--kill", "all"])
                .output();
        }
    }

    const GOOD: &str = r#"{"os":"Typhon Linux","channel":"stable","latest_version":"1.2.0","published":true,
        "iso":{"file":"a.iso","size_bytes":3,
        "sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}"#;

    #[test]
    fn believes_only_a_manifest_signed_by_the_key() {
        let dir = Scratch::new().unwrap();
        let path = |name: &str| dir.0.join(name);
        let (data, sig, public, other_public) = (
            path("manifest.json"),
            path("manifest.json.asc"),
            path("key.asc"),
            path("other.asc"),
        );
        fs::write(&data, GOOD).unwrap();
        let ours = TestKey::new();
        ours.export(&public);
        ours.sign(&data, &sig);
        let other = TestKey::new();
        other.export(&other_public);

        let found = manifest(GOOD.as_bytes(), &sig, &Trust::key(public.clone())).unwrap();
        assert!(found.published);
        assert_eq!(found.latest_version, "1.2.0");

        let tampered = GOOD.replace("1.2.0", "9.0.0");
        assert!(manifest(tampered.as_bytes(), &sig, &Trust::key(public.clone())).is_err());
        assert!(manifest(GOOD.as_bytes(), &sig, &Trust::key(other_public.clone())).is_err());
        assert!(manifest(
            GOOD.as_bytes(),
            &path("missing.asc"),
            &Trust::key(public.clone())
        )
        .is_err());
        assert!(manifest(GOOD.as_bytes(), &sig, &Trust::key(path("missing-key"))).is_err());

        // the artifact the signed manifest describes: the three bytes "abc"
        let wanted = found.iso.unwrap();
        fs::write(path("a.iso"), "abc").unwrap();
        artifact(&path("a.iso"), &wanted).unwrap();
        fs::write(path("a.iso"), "abd").unwrap();
        assert!(artifact(&path("a.iso"), &wanted).is_err());
        fs::write(path("a.iso"), "abcd").unwrap();
        assert!(artifact(&path("a.iso"), &wanted).is_err());
    }

    #[test]
    fn a_key_in_the_directory_counts_only_when_pinned() {
        let dir = Scratch::new().unwrap();
        let keys = dir.0.join("keys");
        fs::create_dir(&keys).unwrap();
        let (data, sig) = (dir.0.join("manifest.json"), dir.0.join("manifest.json.asc"));
        fs::write(&data, GOOD).unwrap();
        let ours = TestKey::new();
        ours.export(&keys.join("ours.gpg"));
        ours.sign(&data, &sig);
        let list = keys.join("fingerprints");

        fs::write(&list, "# nobody\n").unwrap();
        assert!(Trust::directory(&keys).is_err());
        fs::write(&list, "0C52D7B64867FBE05F9D58D7247F3EDDDA245F45\n").unwrap();
        let strangers = Trust::directory(&keys).unwrap();
        assert!(manifest(GOOD.as_bytes(), &sig, &strangers).is_err());
        fs::write(&list, format!("{}\n", ours.fingerprint())).unwrap();
        let pinned = Trust::directory(&keys).unwrap();
        manifest(GOOD.as_bytes(), &sig, &pinned).unwrap();
    }

    /// The keys the package installs are exactly the pinned ones.
    #[test]
    fn shipped_keys_match_the_pinned_fingerprints() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let trust = Trust::directory(&repo.join("core/config/release-keys")).unwrap();
        let mut found: Vec<String> = trust
            .keys
            .iter()
            .chain([&repo.join("typhon-release-key.gpg")])
            .map(|key| fingerprint_of(key))
            .collect();
        let mut pinned = trust.pinned.clone();
        found.sort();
        pinned.sort();
        assert_eq!(found, pinned);
    }

    fn fingerprint_of(key: &Path) -> String {
        let home = Scratch::new().unwrap();
        let out = Command::new("gpg")
            .arg("--homedir")
            .arg(&home.0)
            .args(["--batch", "--with-colons", "--show-keys"])
            .arg(key)
            .output()
            .expect("gpg is needed for this test");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .find(|l| l.starts_with("fpr:"))
            .and_then(|l| l.split(':').nth(9))
            .expect("no key in the file")
            .to_owned()
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(version("1.10.0").unwrap() > version("1.9.9").unwrap());
        assert_eq!(version("1.2").unwrap(), [1, 2, 0]);
        assert!(version("1.2.0-rc1").is_err());
        assert!(version("1.2.3.4").is_err());
    }
}
