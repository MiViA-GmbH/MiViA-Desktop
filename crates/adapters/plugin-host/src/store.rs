use std::collections::BTreeSet;
use std::fs::File;
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use mivia_os::{AuthenticodeError, SignerPin, verify_authenticode};
use mivia_plugin_sdk::{Capability, sha256};
use mivia_update_sig::{SIGNER_COMMON_NAME, SIGNER_INTERMEDIATE_KEY, SIGNER_ORGANIZATION};
use parking_lot::Mutex;

use crate::manifest::Manifest;
use crate::package::{MANIFEST, PackageError, SIGNATURE, packed_manifest, signed_manifest, unpack};

const SHARE_READ: u32 = 1;
const INCOMING: &str = ".incoming";
const OUTGOING: &str = ".outgoing-";
const DISCARDED: &str = ".discarded-";
const MAX_DISCARDED: u32 = 1000;
const REVOCATION_UNKNOWN: [i32; 2] = [0x8009_2013_u32.cast_signed(), 0x800B_010E_u32.cast_signed()];

#[derive(Clone, Debug)]
pub struct Trust {
    pub key: String,
    pub authenticode: bool,
}

#[derive(Debug)]
pub struct PluginStore {
    root: PathBuf,
    changing: Mutex<()>,
    trust: Trust,
    supported: &'static [Capability],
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
    pub const fn new(root: PathBuf, trust: Trust, supported: &'static [Capability]) -> Self {
        Self {
            root,
            changing: Mutex::new(()),
            trust,
            supported,
        }
    }

    pub fn inspect(&self, package: &Path) -> Result<Manifest, PackageError> {
        let manifest = packed_manifest(&self.trust.key, package)?;
        manifest.supported_by(self.supported)?;
        Ok(manifest)
    }

    pub fn read_file(&self, id: &str, path: &str) -> Result<Vec<u8>, PackageError> {
        let place = self.place(id)?;
        let manifest = belongs(self.manifest(&place)?, id)?;
        let wrong = || PackageError::File(path.to_owned());
        let expected = manifest.files.get(path).ok_or_else(wrong)?;
        let bytes = std::fs::read(place.join(path))?;
        if sha256(&mut bytes.as_slice())? == *expected {
            Ok(bytes)
        } else {
            Err(wrong())
        }
    }

    pub fn install(&self, package: &Path) -> Result<Manifest, PackageError> {
        let _changing = self.changing.lock();
        self.recover()?;
        let incoming = self.root.join(INCOMING);
        clear(&incoming)?;
        let outcome = self.take_in(package, &incoming);
        self.discard(&incoming);
        outcome
    }

    fn take_in(&self, package: &Path, incoming: &Path) -> Result<Manifest, PackageError> {
        let manifest = unpack(&self.trust.key, package, incoming)?;
        drop(self.verify(incoming)?);
        if self.trust.authenticode {
            check_signer(&incoming.join(&manifest.exe))?;
        }
        let place = self.root.join(&manifest.id);
        if let Ok(present) = self.manifest(&place)
            && present.version() > manifest.version()
        {
            return Err(PackageError::OlderVersion(present.version));
        }
        self.replace(incoming, &manifest.id)?;
        Ok(manifest)
    }

    fn replace(&self, incoming: &Path, id: &str) -> io::Result<()> {
        let place = self.root.join(id);
        let outgoing = self.root.join(format!("{OUTGOING}{id}"));
        if place.exists() {
            std::fs::rename(&place, &outgoing)?;
        }
        if let Err(error) = std::fs::rename(incoming, &place) {
            self.recover()?;
            return Err(error);
        }
        self.discard(&outgoing);
        Ok(())
    }

    fn recover(&self) -> io::Result<()> {
        for name in self.names()? {
            let leftover = self.root.join(&name);
            match name.strip_prefix(OUTGOING) {
                Some(id) if !self.root.join(id).exists() => {
                    std::fs::rename(&leftover, self.root.join(id))?;
                }
                Some(_) => self.discard(&leftover),
                None if name.starts_with(DISCARDED) => drop(clear(&leftover)),
                None => {}
            }
        }
        Ok(())
    }

    fn discard(&self, dir: &Path) {
        let free = (0..MAX_DISCARDED)
            .map(|number| self.root.join(format!("{DISCARDED}{number}")))
            .find(|path| !path.exists());
        let moved = free.filter(|free| std::fs::rename(dir, free).is_ok());
        if let Err(error) = clear(moved.as_deref().unwrap_or(dir)) {
            tracing::warn!(%error, "plugin.leftover");
        }
    }

    fn names(&self) -> io::Result<Vec<String>> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        entries
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect()
    }

    pub fn list(&self) -> io::Result<Vec<Installed>> {
        let _changing = self.changing.lock();
        self.recover()?;
        let mut names = self.names()?;
        names.retain(|name| !name.starts_with('.'));
        names.sort();
        let read = |id: String| Installed {
            state: self
                .manifest(&self.root.join(&id))
                .and_then(|manifest| belongs(manifest, &id)),
            id,
        };
        Ok(names.into_iter().map(read).collect())
    }

    pub fn open(&self, id: &str) -> Result<Verified, PackageError> {
        let verified = self.verify(&self.place(id)?)?;
        belongs(verified.manifest.clone(), id)?;
        Ok(verified)
    }

    pub fn remove(&self, id: &str) -> Result<(), PackageError> {
        let _changing = self.changing.lock();
        let place = self.place(id)?;
        let removed = self.root.join(INCOMING);
        clear(&removed)?;
        std::fs::rename(place, &removed)?;
        self.discard(&removed);
        Ok(())
    }

    fn place(&self, id: &str) -> Result<PathBuf, PackageError> {
        let installed = self.names()?.into_iter().find(|name| name == id);
        installed
            .filter(|name| !name.starts_with('.'))
            .map(|name| self.root.join(name))
            .ok_or(PackageError::NotInstalled)
    }

    fn manifest(&self, dir: &Path) -> Result<Manifest, PackageError> {
        let bytes = std::fs::read(dir.join(MANIFEST))?;
        let signature = std::fs::read_to_string(dir.join(SIGNATURE))?;
        let manifest = signed_manifest(&self.trust.key, &bytes, &signature)?;
        manifest.supported_by(self.supported)?;
        Ok(manifest)
    }

    fn verify(&self, dir: &Path) -> Result<Verified, PackageError> {
        let manifest = self.manifest(dir)?;
        let mut locks = Vec::new();
        for (path, expected) in &manifest.files {
            let changed = || PackageError::File(path.clone());
            let full = dir.join(path);
            let mut file = open_locked(&full).map_err(|_| changed())?;
            if sha256(&mut file)? != *expected {
                return Err(changed());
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

fn check_signer(exe: &Path) -> Result<(), PackageError> {
    match verify_authenticode(&open_locked(exe)?, exe, &PIN) {
        Ok(()) => Ok(()),
        Err(AuthenticodeError::Untrusted(code)) if REVOCATION_UNKNOWN.contains(&code) => {
            tracing::warn!("plugin.revocationUnknown");
            Ok(())
        }
        Err(_) => Err(PackageError::Signature),
    }
}

fn belongs(manifest: Manifest, id: &str) -> Result<Manifest, PackageError> {
    if manifest.id == id {
        Ok(manifest)
    } else {
        Err(PackageError::OtherPlugin(manifest.id))
    }
}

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
