use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;

use mivia_update_sig::verify_with;
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::manifest::{Manifest, ManifestError};

pub(crate) const MANIFEST: &str = "plugin.json";
pub(crate) const SIGNATURE: &str = "plugin.json.minisig";
const MAX_MANIFEST: u64 = 1024 * 1024;
const MAX_CONTENT: u64 = 1024 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error("the file is not a plugin package")]
    NoPackage,
    #[error("the signature is not valid")]
    Signature,
    #[error("the file {0} is missing, changed or not part of the plugin")]
    File(String),
    #[error("version {0} is already installed")]
    OlderVersion(String),
    #[error("the folder belongs to another plugin: {0}")]
    OtherPlugin(String),
    #[error("the plugin is not installed")]
    NotInstalled,
}

impl From<zip::result::ZipError> for PackageError {
    fn from(error: zip::result::ZipError) -> Self {
        if let zip::result::ZipError::Io(error) = error {
            Self::Io(error)
        } else {
            Self::NoPackage
        }
    }
}

pub(crate) fn signed_manifest(
    key: &str,
    bytes: &[u8],
    signature: &str,
) -> Result<Manifest, PackageError> {
    #[derive(serde::Deserialize)]
    struct Head {
        version: String,
    }
    let head: Head = serde_json::from_slice(bytes).map_err(|_| ManifestError::Unreadable)?;
    verify_with(key, bytes, signature, &head.version).map_err(|_| PackageError::Signature)?;
    Ok(Manifest::read(bytes)?)
}

pub(crate) fn packed_manifest(key: &str, package: &Path) -> Result<Manifest, PackageError> {
    let mut archive = ZipArchive::new(File::open(package)?)?;
    let bytes = read_small(&mut archive, MANIFEST)?;
    let signature = read_small(&mut archive, SIGNATURE)?;
    signed_manifest(key, &bytes, &String::from_utf8_lossy(&signature))
}

pub(crate) fn unpack(key: &str, package: &Path, into: &Path) -> Result<Manifest, PackageError> {
    let mut archive = ZipArchive::new(File::open(package)?)?;
    let bytes = read_small(&mut archive, MANIFEST)?;
    let signature = read_small(&mut archive, SIGNATURE)?;
    let text = String::from_utf8_lossy(&signature);
    let manifest = signed_manifest(key, &bytes, &text)?;
    std::fs::create_dir_all(into)?;
    std::fs::write(into.join(MANIFEST), &bytes)?;
    std::fs::write(into.join(SIGNATURE), &signature)?;
    let mut left = MAX_CONTENT;
    for path in manifest.files.keys() {
        let entry = archive
            .by_name(path)
            .map_err(|_| PackageError::File(path.clone()))?;
        let target = into.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let written = io::copy(&mut entry.take(left + 1), &mut File::create(target)?)?;
        left = left
            .checked_sub(written)
            .ok_or_else(|| PackageError::File(path.clone()))?;
    }
    Ok(manifest)
}

fn read_small(archive: &mut ZipArchive<File>, name: &str) -> Result<Vec<u8>, PackageError> {
    let entry = archive.by_name(name).map_err(|_| PackageError::NoPackage)?;
    let mut bytes = Vec::new();
    entry.take(MAX_MANIFEST).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(crate) fn hash(file: &mut impl Read) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
    }
    let digest = hasher.finalize();
    Ok(digest.iter().fold(String::new(), |mut text, byte| {
        write!(text, "{byte:02x}").ok();
        text
    }))
}

pub fn pack(
    mut manifest: Manifest,
    source: &Path,
    package: &Path,
    sign: impl FnOnce(&[u8], &str) -> io::Result<String>,
) -> Result<(), PackageError> {
    for (path, digest) in &mut manifest.files {
        *digest = hash(&mut File::open(source.join(path))?)?;
    }
    let bytes = serde_json::to_vec_pretty(&manifest).map_err(io::Error::from)?;
    Manifest::read(&bytes)?;
    let signature = sign(&bytes, &manifest.version)?;
    let mut archive = ZipWriter::new(File::create(package)?);
    let options = SimpleFileOptions::default().large_file(true);
    archive.start_file(MANIFEST, options)?;
    archive.write_all(&bytes)?;
    archive.start_file(SIGNATURE, options)?;
    archive.write_all(signature.as_bytes())?;
    for path in manifest.files.keys() {
        archive.start_file(path.as_str(), options)?;
        io::copy(&mut File::open(source.join(path))?, &mut archive)?;
    }
    archive.finish()?;
    Ok(())
}
