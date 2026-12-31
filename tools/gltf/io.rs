//! Symlink-safe path I/O helpers for the `cgsv-gltf` tool binary.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Read as _;
use std::io::Write as _;
use std::path::{Component, Path};

use cgs::{Refusal, Result};
use rustix::fd::OwnedFd;
use rustix::fs::{CWD, Mode, OFlags, mkdirat, openat};
use rustix::io::Errno;

fn dir_open_flags() -> OFlags {
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC
}

fn step_dir(parent: &OwnedFd, seg: &OsStr, full: &Path, create_missing: bool) -> Result<OwnedFd> {
    match openat(parent, seg, dir_open_flags(), Mode::empty()) {
        Ok(fd) => Ok(fd),
        Err(Errno::LOOP | Errno::NOTDIR) => Err(Refusal::invalid(format!(
            "path {} traverses a symbolic link or non-directory",
            full.display()
        ))),
        Err(Errno::NOENT) if create_missing => {
            match mkdirat(parent, seg, Mode::from_raw_mode(0o755)) {
                Ok(()) | Err(Errno::EXIST) => {}
                Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", full.display()))),
            }
            openat(parent, seg, dir_open_flags(), Mode::empty()).map_err(|e| {
                if e == Errno::LOOP || e == Errno::NOTDIR {
                    Refusal::invalid(format!(
                        "path {} traverses a symbolic link or non-directory",
                        full.display()
                    ))
                } else {
                    Refusal::unavailable(format!("{}: {e}", full.display()))
                }
            })
        }
        Err(Errno::NOENT) => Err(Refusal::not_found(format!(
            "cannot open directory {}: NOENT",
            full.display()
        ))),
        Err(e) => Err(Refusal::unavailable(format!("{}: {e}", full.display()))),
    }
}

/// Opens every directory component of `dir` step-by-step with `O_NOFOLLOW`, refusing any
/// `..` traversal or intermediate symbolic links.
fn open_dir_nofollow(dir: &Path, create_missing: bool) -> Result<OwnedFd> {
    if dir.as_os_str().is_empty() || dir == Path::new(".") {
        return openat(CWD, ".", dir_open_flags(), Mode::empty())
            .map_err(|e| Refusal::unavailable(format!(".: {e}")));
    }
    let mut comps = dir.components();
    let mut fd = match comps.next() {
        Some(Component::RootDir) => openat(CWD, "/", dir_open_flags(), Mode::empty())
            .map_err(|e| Refusal::unavailable(format!("/: {e}")))?,
        Some(Component::CurDir) => openat(CWD, ".", dir_open_flags(), Mode::empty())
            .map_err(|e| Refusal::unavailable(format!(".: {e}")))?,
        Some(Component::Normal(seg)) => {
            let cwd_fd = openat(CWD, ".", dir_open_flags(), Mode::empty())
                .map_err(|e| Refusal::unavailable(format!(".: {e}")))?;
            step_dir(&cwd_fd, seg, dir, create_missing)?
        }
        Some(_) => {
            return Err(Refusal::invalid(format!(
                "path {} must not traverse parent directories or prefixes",
                dir.display()
            )));
        }
        None => unreachable!(),
    };
    for comp in comps {
        match comp {
            Component::CurDir => {}
            Component::Normal(seg) => {
                fd = step_dir(&fd, seg, dir, create_missing)?;
            }
            _ => {
                return Err(Refusal::invalid(format!(
                    "path {} must not traverse parent directories",
                    dir.display()
                )));
            }
        }
    }
    Ok(fd)
}

/// Reads a non-empty staged plan asset relative to `base` via `cgs::models::read_below`.
pub fn read_rel_asset(base: &Path, rel: &str) -> Result<Vec<u8>> {
    let buf = cgs::models::read_below(base, rel)?
        .ok_or_else(|| Refusal::not_found(format!("missing referenced asset {rel:?}")))?;
    if buf.is_empty() {
        return Err(Refusal::invalid(format!("asset {rel:?} is empty")));
    }
    Ok(buf)
}

/// Reads a regular file at `path` (e.g. `--plan`) without following any symlink along the path.
pub fn read_nofollow_file(path: &Path) -> Result<Vec<u8>> {
    let leaf = path.file_name().ok_or_else(|| {
        Refusal::invalid(format!("path {} must name a regular file", path.display()))
    })?;
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let dir_fd = open_dir_nofollow(parent, false)?;
    let leaf_flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let leaf_fd = openat(&dir_fd, leaf, leaf_flags, Mode::empty()).map_err(|e| {
        if e == Errno::LOOP {
            Refusal::invalid(format!("{} must not be a symbolic link", path.display()))
        } else if e == Errno::NOENT {
            Refusal::not_found(format!("cannot read {}: {e}", path.display()))
        } else {
            Refusal::invalid(format!("cannot read {}: {e}", path.display()))
        }
    })?;
    read_regular_fd(leaf_fd, &path.display().to_string())
}

/// Writes `bytes` to `dir/leaf`, refusing symlinks on every component of `dir` and `leaf`.
pub fn write_nofollow_file(dir: &Path, leaf: &str, bytes: &[u8]) -> Result<()> {
    let mut leaf_comps = Path::new(leaf).components();
    if !matches!(
        (leaf_comps.next(), leaf_comps.next()),
        (Some(Component::Normal(_)), None)
    ) {
        return Err(Refusal::invalid(format!(
            "output file name {leaf:?} must be a single plain filename"
        )));
    }
    let dir_fd = open_dir_nofollow(dir, true)?;
    let leaf_flags =
        OFlags::WRONLY | OFlags::CREATE | OFlags::TRUNC | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let mode = Mode::from_raw_mode(0o644);
    let fd = openat(&dir_fd, leaf, leaf_flags, mode).map_err(|e| {
        if e == Errno::LOOP {
            Refusal::invalid(format!(
                "output path {dir:?}/{leaf:?} follows a symbolic link"
            ))
        } else {
            Refusal::unavailable(format!("cannot write {dir:?}/{leaf:?}: {e}"))
        }
    })?;
    let mut file = File::from(fd);
    file.write_all(bytes)
        .map_err(|e| Refusal::unavailable(format!("cannot write {dir:?}/{leaf:?}: {e}")))?;
    Ok(())
}

fn read_regular_fd(fd: OwnedFd, label: &str) -> Result<Vec<u8>> {
    let mut file = File::from(fd);
    let meta = file
        .metadata()
        .map_err(|e| Refusal::unavailable(format!("{label}: {e}")))?;
    if !meta.file_type().is_file() {
        return Err(Refusal::invalid(format!("{label} is not an ordinary file")));
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| Refusal::unavailable(format!("{label}: {e}")))?;
    Ok(buf)
}
