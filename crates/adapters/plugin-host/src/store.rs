use std::collections::BTreeSet;
use std::fs::File;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use mivia_os::{SignerPin, verify_authenticode};
use mivia_update_sig::{SIGNER_COMMON_NAME, SIGNER_INTERMEDIATE_KEY, SIGNER_ORGANIZATION};

use crate::manifest::Manifest;
use crate::package::{MANIFEST, PackageError, SIGNATURE, hash, signed_manifest, unpack};

const SHARE_READ: u32 = 1;
const INCOMING: &str = ".incoming";
const OUTGOING: &str = ".outgoing";

#[derive(Clone, Debug)]
pub struct Trust {
    pub key: String,
    pub authenticode: bool,
}

#[derive(Clone, Debug)]
pub struct PluginStore {
    root: PathBuf,
    trust: Trust,
}

#[derive(Debug)]
pub struct Verified {
    pub manifest: Manifest,
    pub dir: PathBuf,
    _locks: Vec<File>,
}

#[derive(Debug)]
pub struct Installed {
    pub id: String,
    pub state: Result<Manifest, PackageError>,
}

impl PluginStore {
    pub const fn new(root: PathBuf, trust: Trust) -> Self {
        Self { root, trust }
    }

    pub fn install(&self, package: &Path) -> Result<Manifest, PackageError> {
        let incoming = self.root.join(INCOMING);
        clear(&incoming)?;
        let outcome = self.take_in(package, &incoming);
        clear(&incoming)?;
        outcome
    }

    fn take_in(&self, package: &Path, incoming: &Path) -> Result<Manifest, PackageError> {
        let manifest = unpack(&self.trust.key, package, incoming)?;
        drop(self.verify(incoming)?);
        let place = self.root.join(&manifest.id);
        if let Ok(present) = self.manifest(&place)
            && present.version() > manifest.version()
        {
            return Err(PackageError::OlderVersion(present.version));
        }
        self.replace(incoming, &place)?;
        Ok(manifest)
    }

    fn replace(&self, incoming: &Path, place: &Path) -> io::Result<()> {
        let outgoing = self.root.join(OUTGOING);
        clear(&outgoing)?;
        let present = place.exists();
        if present {
            std::fs::rename(place, &outgoing)?;
        }
        if let Err(error) = std::fs::rename(incoming, place) {
            if present {
                std::fs::rename(&outgoing, place)?;
            }
            return Err(error);
        }
        clear(&outgoing)
    }

    pub fn list(&self) -> io::Result<Vec<Installed>> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut found = Vec::new();
        for entry in entries {
            let id = entry?.file_name().to_string_lossy().into_owned();
            if !id.starts_with('.') {
                let state = self.manifest(&self.root.join(&id));
                found.push(Installed { id, state });
            }
        }
        found.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(found)
    }

    pub fn open(&self, id: &str) -> Result<Verified, PackageError> {
        self.verify(&self.place(id)?)
    }

    pub fn remove(&self, id: &str) -> Result<(), PackageError> {
        let outgoing = self.root.join(OUTGOING);
        clear(&outgoing)?;
        std::fs::rename(self.place(id)?, &outgoing)?;
        Ok(clear(&outgoing)?)
    }

    fn place(&self, id: &str) -> Result<PathBuf, PackageError> {
        let installed = self.list()?.into_iter().find(|plugin| plugin.id == id);
        installed
            .map(|plugin| self.root.join(plugin.id))
            .ok_or(PackageError::NotInstalled)
    }

    fn manifest(&self, dir: &Path) -> Result<Manifest, PackageError> {
        let bytes = std::fs::read(dir.join(MANIFEST))?;
        let signature = std::fs::read_to_string(dir.join(SIGNATURE))?;
        signed_manifest(&self.trust.key, &bytes, &signature)
    }

    fn verify(&self, dir: &Path) -> Result<Verified, PackageError> {
        let manifest = self.manifest(dir)?;
        let mut locks = Vec::new();
        for (path, expected) in &manifest.files {
            let changed = || PackageError::File(path.clone());
            let full = dir.join(path);
            let mut file = open_locked(&full).map_err(|_| changed())?;
            if hash(&mut file)? != *expected {
                return Err(changed());
            }
            if self.trust.authenticode && *path == manifest.exe {
                verify_authenticode(&file, &full, &PIN).map_err(|_| PackageError::Signature)?;
            }
            locks.push(file);
        }
        no_strangers(dir, &manifest)?;
        Ok(Verified {
            manifest,
            dir: dir.to_owned(),
            _locks: locks,
        })
    }
}

const PIN: SignerPin<'static> = SignerPin {
    organization: SIGNER_ORGANIZATION,
    common_name: SIGNER_COMMON_NAME,
    intermediate_key: SIGNER_INTERMEDIATE_KEY,
};

fn open_locked(path: &Path) -> io::Result<File> {
    File::options().read(true).share_mode(SHARE_READ).open(path)
}

fn no_strangers(dir: &Path, manifest: &Manifest) -> Result<(), PackageError> {
    let mut present = BTreeSet::new();
    let mut open = vec![(dir.to_owned(), String::new())];
    while let Some((folder, prefix)) = open.pop() {
        for entry in std::fs::read_dir(folder)? {
            let entry = entry?;
            let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                open.push((entry.path(), format!("{path}/")));
            } else {
                present.insert(path);
            }
        }
    }
    let known =
        |path: &&String| manifest.files.contains_key(*path) || is_signed_head(path.as_str());
    match present.iter().find(|path| !known(path)) {
        Some(stranger) => Err(PackageError::File(stranger.clone())),
        None => Ok(()),
    }
}

fn is_signed_head(path: &str) -> bool {
    path == MANIFEST || path == SIGNATURE
}

fn clear(dir: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}
