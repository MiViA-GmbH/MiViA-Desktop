use mivia_domain::ids::{SourceFileId, Timestamp};
use mivia_domain::path::WinPath;
use mivia_ports::fs::WalkEntry;
use mivia_ports::store::NewBatch;
use mivia_ports::store::intake::FolderChange;
use mivia_store::StoreConfig;

use crate::common::{account, fixture, new_batch, new_file, seed};
use crate::history::{SCOPE, folder};

fn path(text: &str) -> WinPath {
    WinPath::parse(text).unwrap()
}

#[tokio::test]
async fn moving_a_folder_with_an_umlaut_moves_every_path_in_it() {
    let fx = fixture(StoreConfig::for_tests()).await;
    let (image, known) = seed(&fx.store, |tx| {
        account(tx, "a");
        let origin = folder(tx, SCOPE, r"D:\Prüfung");
        let mivia_ports::store::Origin::Folder(id) = origin else {
            panic!("a watched folder expected");
        };
        let batch = tx
            .batches(SCOPE)
            .open(&NewBatch {
                origin,
                ..new_batch("Run")
            })
            .unwrap();
        let mut file = new_file(batch, "a.tif");
        file.path = path(r"D:\Prüfung\a.tif");
        tx.source_files(SCOPE).add(&file).unwrap();
        let entry = WalkEntry {
            path: path(r"D:\Prüfung\b.tif"),
            size: 1,
            mtime: Timestamp(1),
        };
        let intake = tx.intake(SCOPE);
        intake.record_baseline(id, &[entry], Timestamp(1)).unwrap();
        let to = FolderChange::Relocated(path(r"E:\Neu"));
        tx.folders(SCOPE).update(id, &to).unwrap();
        let image = tx.pipeline(SCOPE).preview_source(SourceFileId(1)).unwrap();
        let known = tx.intake(SCOPE).known_paths(id).unwrap();
        (image.unwrap(), known)
    })
    .await;
    assert_eq!(image, path(r"E:\Neu\a.tif"));
    assert_eq!(known[0].path, path(r"E:\Neu\b.tif"));
}
