//! Explicit, atomic source formatting. No guest execution or recursive walks.
use super::{RunResult, failure, project, usage};
use natk_analysis::{FormatOptions, format_source};
use std::{
    ffi::OsString,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

fn inspect(path: &Path) -> RunResult<fs::Metadata> {
    let meta =
        fs::symlink_metadata(path).map_err(|e| failure(format!("Cannot inspect {path:?}: {e}")))?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(failure(format!(
            "Refusing to format a symlink or non-regular file: {path:?}"
        )));
    }
    Ok(meta)
}

fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.dev() != b.dev() || a.ino() != b.ino() || a.mode() != b.mode() {
            return false;
        }
    }
    a.len() == b.len()
        && a.modified().ok() == b.modified().ok()
        && a.permissions().readonly() == b.permissions().readonly()
}

pub fn run(args: impl Iterator<Item = OsString>) -> RunResult<i32> {
    let mut path = None;
    let mut check = false;
    for arg in args {
        match arg.to_str() {
            Some("--check") if !check => check = true,
            Some(option) if option.starts_with('-') => {
                return Err(usage(format!("unknown or duplicate option {option}")));
            }
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return Err(usage("fmt accepts one explicit source file")),
        }
    }
    let path = match path {
        Some(path) => path,
        None => {
            // Reuse the existing project manifest validator; use the literal
            // source path afterwards so the final component cannot be a symlink.
            project::discover()?.ok_or_else(|| {
                usage("fmt requires a .nk file or natk.toml in the current directory")
            })?;
            PathBuf::from("src/main.nk")
        }
    };
    if path.extension().and_then(|e| e.to_str()) != Some("nk") {
        return Err(usage("fmt requires a .nk source file"));
    }

    let meta = inspect(&path)?;
    let mut file =
        fs::File::open(&path).map_err(|e| failure(format!("Cannot read {path:?}: {e}")))?;
    let file_meta = file
        .metadata()
        .map_err(|e| failure(format!("Cannot inspect opened {path:?}: {e}")))?;
    if !same_file(&meta, &file_meta) {
        return Err(failure(format!("Source changed while opening {path:?}")));
    }
    let mut original = String::new();
    file.read_to_string(&mut original)
        .map_err(|e| failure(format!("Cannot read UTF-8 source {path:?}: {e}")))?;
    drop(file);
    let formatted = format_source(&original, FormatOptions::default())
        .map_err(|e| failure(format!("{path:?}: {e}")))?;
    if formatted == original {
        return Ok(0);
    }
    if check {
        eprintln!("Formatting required: {path:?}");
        return Ok(1);
    }

    // Do not replace files that are intentionally read-only or share an inode
    // with another path. A same-directory temporary file gives atomic rename.
    if meta.permissions().readonly() {
        return Err(failure(format!(
            "Refusing to overwrite a read-only file: {path:?}"
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(failure(format!(
                "Refusing to replace a multiply linked file: {path:?}"
            )));
        }
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| failure(format!("Cannot create temporary file beside {path:?}: {e}")))?;
    temp.write_all(formatted.as_bytes())
        .and_then(|_| temp.as_file().set_permissions(meta.permissions()))
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| failure(format!("Cannot prepare formatted {path:?}: {e}")))?;

    // A concurrent edit invalidates the formatting attempt. Check again just
    // before the atomic replacement; leave the original untouched on error.
    let current = inspect(&path)?;
    if !same_file(&meta, &current)
        || fs::read(&path).map_err(|e| failure(format!("Cannot re-read {path:?}: {e}")))?
            != original.as_bytes()
    {
        return Err(failure(format!("Source changed while formatting {path:?}")));
    }
    temp.persist(&path)
        .map_err(|e| failure(format!("Cannot atomically replace {path:?}: {}", e.error)))?;
    Ok(0)
}
