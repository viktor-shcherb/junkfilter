//! The benchmark set: files of documents, each of one source family.
//! The driver and the manifest test share this code.

use std::fs;
use std::path::{Path, PathBuf};

/// One benchmark file: its name, the source family of its documents and
/// the documents, one per line of the file.
pub struct DocumentFile {
    /// The path of the file within the benchmark set, such as
    /// `web/typical.jsonl`.
    pub name: String,
    /// The source family, the directory the file lies in, such as `web`.
    /// A filter decides the file's documents with this family's threshold.
    pub family: String,
    /// The `text` field of each line.
    pub documents: Vec<String>,
}

impl DocumentFile {
    /// The size of all documents in bytes.
    pub fn bytes(&self) -> usize {
        self.documents.iter().map(String::len).sum()
    }
}

/// The directory of the benchmark set in this repository.
pub fn set_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("documents")
}

/// Reads the benchmark set of this repository: see [`load`].
///
/// # Errors
///
/// Fails when a file cannot be read or a line is not a JSON object with
/// a string field `text`.
pub fn benchmark_set() -> Result<Vec<DocumentFile>, String> {
    load(&set_directory())
}

/// Reads the benchmark set of a directory: every `.jsonl` file of each of
/// its subdirectories, which are named after a source family, in name
/// order.
///
/// # Errors
///
/// Fails when a file cannot be read or a line is not a JSON object with
/// a string field `text`.
pub fn load(directory: &Path) -> Result<Vec<DocumentFile>, String> {
    let mut files = Vec::new();
    for family in entries(directory, Path::is_dir)? {
        let folder = directory.join(&family);
        let names = entries(&folder, |path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })?;
        for name in names {
            let name = format!("{family}/{name}");
            let documents = read(&directory.join(&name), &name)?;
            files.push(DocumentFile {
                name,
                family: family.clone(),
                documents,
            });
        }
    }
    Ok(files)
}

/// The names of the entries of a directory that `keep` accepts, in name
/// order.
fn entries(directory: &Path, keep: impl Fn(&Path) -> bool) -> Result<Vec<String>, String> {
    let describe = |error: std::io::Error| format!("{}: {error}", directory.display());
    let mut names = Vec::new();
    for entry in fs::read_dir(directory).map_err(describe)? {
        let path = entry.map_err(describe)?.path();
        if keep(&path)
            && let Some(name) = path.file_name()
        {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The `text` field of every line of a JSONL file.
fn read(path: &Path, name: &str) -> Result<Vec<String>, String> {
    let content = fs::read_to_string(path).map_err(|error| format!("{name}: {error}"))?;
    content
        .lines()
        .enumerate()
        .map(|(number, line)| {
            let value: serde_json::Value = serde_json::from_str(line)
                .map_err(|error| format!("{name}:{}: {error}", number + 1))?;
            value
                .get("text")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("{name}:{}: no string field `text`", number + 1))
        })
        .collect()
}
