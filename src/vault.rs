//! Headless store. Keep the master key outside config exports. LZS_KEY_FILE
//! may point at a provisioned, separately mounted 32-byte key.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use serde::{Serialize, de::DeserializeOwned};
use std::{fs, io::Write, path::Path};

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    getrandom::getrandom(&mut b).map_err(|_| anyhow::anyhow!("Zufallsquelle fehlt"))?;
    Ok(b)
}
fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.create_new(true).write(true).open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
fn key(path: &Path, new: bool) -> Result<LessSafeKey> {
    let supplied = std::env::var_os("LZS_KEY_FILE");
    let k = supplied
        .clone()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| path.with_file_name(".lz-master-key"));
    if new && supplied.is_none() && !k.try_exists()? {
        create(&k, &random::<32>()?)?;
    }
    let meta = fs::symlink_metadata(&k).context("Schlüsseldatei fehlt")?;
    ensure!(
        meta.is_file() && meta.len() == 32,
        "Ungültige Schlüsseldatei"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            meta.mode() & 0o077 == 0,
            "Schlüsseldatei auf 0600 beschränken"
        );
    }
    Ok(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &fs::read(k)?)
            .map_err(|_| anyhow::anyhow!("Schlüssel ungültig"))?,
    ))
}
fn aad(path: &Path) -> Aad<Vec<u8>> {
    Aad::from(
        path.file_name()
            .unwrap_or_default()
            .as_encoded_bytes()
            .to_vec(),
    )
}
pub fn save(path: &Path, v: &impl Serialize) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let nonce = random::<12>()?;
    let mut body = serde_json::to_vec(v)?;
    key(
        path,
        !path.exists() || !fs::read(path)?.starts_with(b"LZS1."),
    )?
    .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), aad(path), &mut body)
    .map_err(|_| anyhow::anyhow!("Verschlüsselung fehlgeschlagen"))?;
    let tmp = path.with_extension(format!("{}.tmp", u64::from_le_bytes(random()?)));
    let blob = format!(
        "LZS1.{}",
        STANDARD.encode([nonce.as_slice(), &body].concat())
    );
    create(&tmp, blob.as_bytes())?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(tmp);
        return Err(e.into());
    }
    Ok(())
}
pub fn load<T: DeserializeOwned + Serialize + Default>(path: &Path) -> Result<T> {
    if !path.try_exists()? {
        return Ok(T::default());
    }
    let data = fs::read(path)?;
    let Some(payload) = data.strip_prefix(b"LZS1.") else {
        let v: T = serde_json::from_slice(&data)
            .map_err(|_| anyhow::anyhow!("Ungültige Konfiguration"))?;
        save(path, &v)?;
        return Ok(v);
    };
    let mut raw = STANDARD.decode(payload)?;
    ensure!(raw.len() >= 28, "Datei unvollständig");
    let (nonce, body) = raw.split_at_mut(12);
    let json = key(path, false)?
        .open_in_place(
            Nonce::assume_unique_for_key(nonce.try_into().unwrap()),
            aad(path),
            body,
        )
        .map_err(|_| anyhow::anyhow!("Konfiguration konnte nicht entschlüsselt werden"))?;
    Ok(serde_json::from_slice(json)?)
}
#[test]
fn migrate_and_reject_tampering() {
    let dir = std::env::temp_dir().join(format!("lzs-vault-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("config.json");
    fs::write(&p, br#"{"token":"demo-not-real"}"#).unwrap();
    let v = load::<serde_json::Value>(&p).unwrap();
    assert!(!fs::read_to_string(&p).unwrap().contains("demo-not-real"));
    assert_eq!(v, load::<serde_json::Value>(&p).unwrap());
    let mut b = fs::read(&p).unwrap();
    b[21] ^= 1;
    fs::write(&p, b).unwrap();
    assert!(load::<serde_json::Value>(&p).is_err());
    fs::remove_dir_all(dir).unwrap();
}
