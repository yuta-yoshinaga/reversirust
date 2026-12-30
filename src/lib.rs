//! Reversi domain library.

pub mod adapter;
pub mod domain;
pub mod infrastructure;
pub mod usecase;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    fn rust_sources(directory: &Path, output: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rust_sources(&path, output);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                output.push((
                    path.to_string_lossy().into_owned(),
                    fs::read_to_string(path).unwrap(),
                ));
            }
        }
    }

    #[test]
    fn source_dependencies_point_inward() {
        let mut sources = Vec::new();
        rust_sources(
            Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")),
            &mut sources,
        );
        for (path, source) in sources {
            let layer = path.split("/src/").nth(1).unwrap();
            let forbidden = if layer.starts_with("domain/") {
                &["usecase", "adapter", "infrastructure"][..]
            } else if layer.starts_with("usecase/") {
                &["adapter", "infrastructure"][..]
            } else if layer.starts_with("adapter/") {
                &["infrastructure"][..]
            } else {
                &[]
            };
            for name in forbidden {
                assert!(!source.contains(name), "{path} refers to {name}");
            }
        }
    }
}
