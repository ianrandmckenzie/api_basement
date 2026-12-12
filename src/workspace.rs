use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("snapshot path {path} is invalid")]
    InvalidSnapshotPath { path: PathBuf },
}

#[derive(Debug, Serialize)]
struct SnapshotManifest {
    created_at_unix_ms: u128,
    exported_paths: Vec<String>,
}

const REQUIRED_FILES: &[&str] = &["cloud.config.json", "styles/custom.css"];
const REQUIRED_DIRECTORIES: &[&str] = &["schemas"];
const OPTIONAL_FILES: &[&str] = &[
    ".cloud-shell/state.db",
    ".cloud-shell/desktop.sqlite",
    ".cloud-shell/auth.secret",
];
const OPTIONAL_DIRECTORIES: &[&str] = &[".cloud-shell/storage", ".cloud-shell/schema-history"];

pub fn export_workspace_snapshot(project_root: &Path) -> Result<PathBuf, WorkspaceError> {
    let snapshot_root = project_root.join(".cloud-shell").join("backups").join(snapshot_stamp()?);
    fs::create_dir_all(&snapshot_root).map_err(|source| WorkspaceError::Io {
        path: snapshot_root.clone(),
        source,
    })?;

    let mut exported_paths = Vec::new();

    for relative_path in REQUIRED_FILES.iter().chain(OPTIONAL_FILES.iter()) {
        let source_path = project_root.join(relative_path);
        if source_path.exists() {
            let destination_path = snapshot_root.join(relative_path);
            copy_file(&source_path, &destination_path)?;
            exported_paths.push((*relative_path).to_string());
        } else if REQUIRED_FILES.contains(relative_path) {
            return Err(WorkspaceError::InvalidSnapshotPath {
                path: source_path,
            });
        }
    }

    for relative_path in REQUIRED_DIRECTORIES.iter().chain(OPTIONAL_DIRECTORIES.iter()) {
        let source_path = project_root.join(relative_path);
        if source_path.exists() {
            let destination_path = snapshot_root.join(relative_path);
            copy_tree(&source_path, &destination_path)?;
            exported_paths.push((*relative_path).to_string());
        } else if REQUIRED_DIRECTORIES.contains(relative_path) {
            return Err(WorkspaceError::InvalidSnapshotPath {
                path: source_path,
            });
        }
    }

    let manifest = SnapshotManifest {
        created_at_unix_ms: snapshot_stamp_value()?,
        exported_paths,
    };
    let manifest_path = snapshot_root.join("manifest.json");
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).map_err(|source| WorkspaceError::Io {
            path: manifest_path.clone(),
            source: std::io::Error::new(std::io::ErrorKind::Other, source.to_string()),
        })?,
    )
    .map_err(|source| WorkspaceError::Io {
        path: manifest_path.clone(),
        source,
    })?;

    Ok(snapshot_root)
}

pub fn restore_workspace_snapshot(
    project_root: &Path,
    snapshot_path: &Path,
) -> Result<(), WorkspaceError> {
    if !snapshot_path.exists() || !snapshot_path.is_dir() {
        return Err(WorkspaceError::InvalidSnapshotPath {
            path: snapshot_path.to_path_buf(),
        });
    }

    for relative_path in REQUIRED_FILES.iter().chain(OPTIONAL_FILES.iter()) {
        let source_path = snapshot_path.join(relative_path);
        let destination_path = project_root.join(relative_path);

        if source_path.exists() {
            if let Some(parent) = destination_path.parent() {
                fs::create_dir_all(parent).map_err(|source| WorkspaceError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }

            copy_file(&source_path, &destination_path)?;
        } else if destination_path.exists() {
            remove_path(&destination_path)?;
        }
    }

    for relative_path in REQUIRED_DIRECTORIES.iter().chain(OPTIONAL_DIRECTORIES.iter()) {
        let source_path = snapshot_path.join(relative_path);
        let destination_path = project_root.join(relative_path);

        if source_path.exists() {
            if destination_path.exists() {
                remove_path(&destination_path)?;
            }

            copy_tree(&source_path, &destination_path)?;
        } else if destination_path.exists() {
            remove_path(&destination_path)?;
        }
    }

    Ok(())
}

fn snapshot_stamp() -> Result<String, WorkspaceError> {
    Ok(snapshot_stamp_value()?.to_string())
}

fn snapshot_stamp_value() -> Result<u128, WorkspaceError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|source| WorkspaceError::Io {
            path: PathBuf::from("<system time>"),
            source: std::io::Error::new(std::io::ErrorKind::Other, source.to_string()),
        })?
        .as_millis())
}

fn copy_file(source_path: &Path, destination_path: &Path) -> Result<(), WorkspaceError> {
    if let Some(parent) = destination_path.parent() {
        fs::create_dir_all(parent).map_err(|source| WorkspaceError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    fs::copy(source_path, destination_path).map_err(|source| WorkspaceError::Io {
        path: source_path.to_path_buf(),
        source,
    })?;

    Ok(())
}

fn copy_tree(source_path: &Path, destination_path: &Path) -> Result<(), WorkspaceError> {
    if source_path.is_file() {
        return copy_file(source_path, destination_path);
    }

    fs::create_dir_all(destination_path).map_err(|source| WorkspaceError::Io {
        path: destination_path.to_path_buf(),
        source,
    })?;

    for entry in fs::read_dir(source_path).map_err(|source| WorkspaceError::Io {
        path: source_path.to_path_buf(),
        source,
    })? {
        let entry = entry.map_err(|source| WorkspaceError::Io {
            path: source_path.to_path_buf(),
            source,
        })?;
        let next_source = entry.path();
        let next_destination = destination_path.join(entry.file_name());

        if next_source.is_dir() {
            copy_tree(&next_source, &next_destination)?;
        } else {
            copy_file(&next_source, &next_destination)?;
        }
    }

    Ok(())
}

fn remove_path(path: &Path) -> Result<(), WorkspaceError> {
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|source| WorkspaceError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    } else {
        fs::remove_file(path).map_err(|source| WorkspaceError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_and_restore_round_trips_workspace_files() {
        let tempdir = tempfile::tempdir().expect("tempdir should be created");
        let root = tempdir.path();

        fs::create_dir_all(root.join("styles")).unwrap();
        fs::create_dir_all(root.join("schemas")).unwrap();
        fs::create_dir_all(root.join(".cloud-shell/storage")).unwrap();

        fs::write(root.join("cloud.config.json"), "{\"branding\":{\"name\":\"api_basement\"}}").unwrap();
        fs::write(root.join("styles/custom.css"), "body { color: red; }").unwrap();
        fs::write(root.join("schemas/users.schema.json"), "{\"title\":\"Users\"}").unwrap();
        fs::write(root.join(".cloud-shell/state.db"), b"state-v1").unwrap();
        fs::write(root.join(".cloud-shell/desktop.sqlite"), b"desktop-v1").unwrap();
        fs::write(root.join(".cloud-shell/storage/example.txt"), "original").unwrap();

        let snapshot_root = export_workspace_snapshot(root).expect("snapshot should export");

        fs::write(root.join("cloud.config.json"), "changed").unwrap();
        fs::write(root.join("styles/custom.css"), "changed").unwrap();
        fs::write(root.join("schemas/users.schema.json"), "changed").unwrap();
        fs::write(root.join(".cloud-shell/state.db"), b"changed").unwrap();
        fs::write(root.join(".cloud-shell/desktop.sqlite"), b"changed").unwrap();
        fs::write(root.join(".cloud-shell/storage/example.txt"), "changed").unwrap();

        restore_workspace_snapshot(root, &snapshot_root).expect("snapshot should restore");

        assert_eq!(fs::read_to_string(root.join("cloud.config.json")).unwrap(), "{\"branding\":{\"name\":\"api_basement\"}}");
        assert_eq!(fs::read_to_string(root.join("styles/custom.css")).unwrap(), "body { color: red; }");
        assert_eq!(fs::read_to_string(root.join("schemas/users.schema.json")).unwrap(), "{\"title\":\"Users\"}");
        assert_eq!(fs::read(root.join(".cloud-shell/state.db")).unwrap(), b"state-v1");
        assert_eq!(fs::read(root.join(".cloud-shell/desktop.sqlite")).unwrap(), b"desktop-v1");
        assert_eq!(fs::read_to_string(root.join(".cloud-shell/storage/example.txt")).unwrap(), "original");
    }
}
