use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::v1::StagedFile;

pub fn staged_file(staging_dir: &Path, name: &str) -> io::Result<StagedFile> {
    let mut file = File::open(staging_dir.join(name))?;
    Ok(StagedFile {
        staged_name: name.to_owned(),
        size: file.metadata()?.len(),
        sha256: sha256(&mut file)?,
    })
}

pub fn sha256(file: &mut impl Read) -> io::Result<String> {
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
