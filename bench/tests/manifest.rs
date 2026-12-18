//! The manifest accounts for every document of the benchmark set: each
//! file is listed, and each of its lines is either a row of a listed
//! subset of the public dataset or a described synthetic document.

#![allow(clippy::unwrap_used, reason = "test helpers stop at the first error")]
#![allow(
    clippy::indexing_slicing,
    reason = "test helpers stop at the first error"
)]

use std::collections::BTreeSet;

use toml::{Table, Value};

fn text<'a>(table: &'a Table, field: &str) -> &'a str {
    let value = table.get(field).and_then(Value::as_str).unwrap_or_default();
    assert!(!value.is_empty(), "no {field} in {table:?}");
    value
}

#[test]
fn every_line_has_one_source() {
    let directory = junkfilter_bench::set_directory();
    let manifest: Table = std::fs::read_to_string(directory.join("manifest.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let subsets: BTreeSet<&str> = manifest["subset"]
        .as_array()
        .unwrap()
        .iter()
        .map(|subset| {
            let subset = subset.as_table().unwrap();
            for field in ["dataset", "split", "licence", "upstream"] {
                text(subset, field);
            }
            assert_eq!(text(subset, "revision").len(), 40);
            text(subset, "name")
        })
        .collect();

    let listed = manifest["file"].as_array().unwrap();
    let files = junkfilter_bench::benchmark_set().unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|file| text(file.as_table().unwrap(), "name"))
            .collect::<Vec<_>>(),
        files
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        "the manifest lists the files of the directory in name order"
    );
    let mut rows = BTreeSet::new();
    for (listed, file) in listed.iter().zip(&files) {
        let listed = listed.as_table().unwrap();
        let count = file.documents.len();
        assert_eq!(
            listed["documents"].as_integer().unwrap(),
            i64::try_from(count).unwrap(),
            "{}",
            file.name
        );
        let mut lines = BTreeSet::new();
        for (key, field) in [("real", "subset"), ("synthetic", "about")] {
            let Some(entries) = listed.get(key).and_then(Value::as_array) else {
                continue;
            };
            for entry in entries {
                let entry = entry.as_table().unwrap();
                let line = entry["line"].as_integer().unwrap();
                assert!(
                    lines.insert(line),
                    "{}: line {line} listed twice",
                    file.name
                );
                let value = text(entry, field);
                if key == "real" {
                    assert!(subsets.contains(value), "{}: line {line}", file.name);
                    let id = entry["id"].as_integer().unwrap();
                    assert!(rows.insert(id), "{}: row {id} used twice", file.name);
                    assert!(entry["url"].is_str(), "{}: line {line}", file.name);
                }
            }
        }
        let expected: BTreeSet<i64> = (1..=i64::try_from(count).unwrap()).collect();
        assert_eq!(lines, expected, "{}: every line has one source", file.name);
    }
}
