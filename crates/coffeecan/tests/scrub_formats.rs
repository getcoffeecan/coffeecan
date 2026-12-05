//! The scrubbed copy of a file must read as the file did: the same row of
//! headings, the same number of rows and the same columns found. Every
//! layout of the import's test is put through it.

use coffeecan::import::{self, ImportKind};
use coffeecan::scrub;
use std::path::PathBuf;

#[test]
fn a_scrubbed_copy_reads_as_the_file_did() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/import");
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("the layouts")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    let mut differing = Vec::new();
    let mut files = 0;
    for folder in folders {
        let mut inside: Vec<PathBuf> = std::fs::read_dir(&folder)
            .expect("a layout")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "csv"))
            .collect();
        inside.sort();
        for path in inside {
            files += 1;
            let bytes = std::fs::read(&path).expect("a file");
            let copy = scrub::scrub(&bytes, 20261205, &[]);
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let said = name
                .starts_with("transactions")
                .then_some(ImportKind::Activity);
            let shape = |bytes: &[u8]| {
                let file = import::read_file(bytes);
                let tables: Vec<_> = file.positions.iter().chain(file.activity.iter()).collect();
                let whole = import::read(bytes);
                let mapping = import::suggest_as(&whole, said);
                (
                    whole.header,
                    whole.rows.len(),
                    whole.rows.iter().map(Vec::len).collect::<Vec<_>>(),
                    whole.day_first,
                    mapping.kind,
                    mapping.columns,
                    mapping.decimal_comma,
                    tables.len(),
                    tables.iter().map(|t| t.rows.len()).collect::<Vec<_>>(),
                )
            };
            let (was, now) = (shape(&bytes), shape(copy.as_bytes()));
            if was != now {
                differing.push(format!(
                    "{}/{name}\n  was {was:?}\n  now {now:?}",
                    folder.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    assert!(files > 60, "only {files} files found");
    assert!(
        differing.is_empty(),
        "{} of {files} read differently once scrubbed:\n{}",
        differing.len(),
        differing.join("\n")
    );
}
