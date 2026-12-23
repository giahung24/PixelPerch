//! Small files in the data folder, written whole or not at all.

use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::clipboard::secret::protect;
use crate::log;

/// In front of a file that only this Windows account can read.
const SEALED: &[u8] = b"sealed:";

/// Writes `file` whole or not at all, sealed for this Windows account in
/// every copy (this fork; the original only in the Store's): the data folder
/// may lie in one that is synchronised, such as a company's OneDrive.
pub fn write(file: &Path, bytes: Vec<u8>) -> io::Result<()> {
    write_sealed(file, &bytes)
}

/// The text files in the data folder that hold what people write, copy or do.
const TEXTS: [&str; 8] =
    ["clipboard/history.json", "notes.json", "todos.json", "reminders.json", "screentime.json", "calendars.json", "shelf.json", "search.json"];

/// Seals the files an earlier version left readable, once, before any tab
/// reads them (also those of tabs that are switched off).
pub fn seal_old(data: &Path) {
    for file in TEXTS.iter().map(|f| data.join(f)) {
        let Ok(bytes) = std::fs::read(&file) else { continue };
        if !bytes.starts_with(SEALED)
            && let Err(e) = write_sealed(&file, &bytes)
        {
            log::debug(&format!("{} stays readable: {e}", file.display()));
        }
    }
}

pub fn write_sealed(file: &Path, bytes: &[u8]) -> io::Result<()> {
    put(file, &sealed(bytes).ok_or_else(|| io::Error::other("not encrypted"))?)
}

/// For what tells nothing about anybody (a website's icon): not sealed.
pub fn put(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut new = file.as_os_str().to_owned();
    new.push(".tmp");
    std::fs::write(&new, bytes)?;
    std::fs::rename(&new, file)
}

/// What `write` wrote, sealed or not.
pub fn read(file: &Path) -> io::Result<Vec<u8>> {
    let bytes = std::fs::read(file)?;
    match bytes.strip_prefix(SEALED) {
        Some(s) => protect(s, false).ok_or_else(|| io::Error::other("another account's")),
        None => Ok(bytes),
    }
}

fn sealed(bytes: &[u8]) -> Option<Vec<u8>> {
    Some([SEALED, &protect(bytes, true)?].concat())
}

/// What is in `file`; the default when there is none. One that can't be
/// understood is put aside as ".bad", not written over.
pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    let bytes = match read(file) {
        Ok(b) => b,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                log::debug(&format!("reading {} failed: {e}", file.display()));
                let _ = std::fs::copy(file, file.with_extension("bad"));
            }
            return T::default();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        log::debug(&format!("{} is damaged: {e}", file.display()));
        let _ = std::fs::rename(file, file.with_extension("bad"));
        T::default()
    })
}

pub fn save<T: Serialize>(file: &Path, v: &T) -> io::Result<()> {
    write(file, serde_json::to_vec(v)?)
}

#[cfg(test)]
pub fn test_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("pixelperch-{name}-{}.json", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_file_reads_as_it_was() {
        let file = test_file("sealed");
        std::fs::write(&file, sealed(br#"["secret"]"#).unwrap()).unwrap();
        assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains("secret"));
        assert_eq!(load::<Vec<String>>(&file), ["secret"]);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn files_from_an_earlier_version_are_sealed_and_read_as_before() {
        let data = std::env::temp_dir().join(format!("pixelperch-seal-old-{}", std::process::id()));
        std::fs::create_dir_all(data.join("clipboard")).unwrap();
        for f in ["notes.json", "clipboard/history.json"] {
            std::fs::write(data.join(f), r#"["secret"]"#).unwrap();
        }
        for _ in 0..2 {
            seal_old(&data);
            for f in ["notes.json", "clipboard/history.json"] {
                assert!(std::fs::read(data.join(f)).unwrap().starts_with(SEALED));
                assert_eq!(load::<Vec<String>>(&data.join(f)), ["secret"]);
            }
        }
        assert!(!data.join("todos.json").exists(), "none is made");
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn what_is_saved_comes_back_and_a_damaged_file_is_kept() {
        let file = test_file("kept");
        assert_eq!(load::<Vec<String>>(&file), Vec::<String>::new());
        save(&file, &["চা", "b"]).unwrap();
        assert_eq!(load::<Vec<String>>(&file), ["চা", "b"]);
        std::fs::write(&file, "[\"cut o").unwrap();
        assert_eq!(load::<Vec<String>>(&file), Vec::<String>::new());
        let bad = file.with_extension("bad");
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[\"cut o");
        std::fs::remove_file(&bad).unwrap();
    }
}
