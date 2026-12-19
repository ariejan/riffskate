use anyhow::{Context, Result, ensure};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

pub(crate) const MIB: u64 = 1024 * 1024;
pub(crate) enum Source {
    Dir(PathBuf),
    Zip(ZipArchive<File>),
}

pub(crate) fn safe(path: &str) -> Result<()> {
    ensure!(
        !path.contains([':', '\\', '\0']) && path.split('/').all(|p| !matches!(p, "" | "." | "..")),
        "unsafe package path {path:?}"
    );
    Ok(())
}

// Cap the directory before zip builds its in-memory index. Only classic ZIP is needed.
fn index_limit(file: &mut File) -> Result<()> {
    let len = file.metadata()?.len();
    ensure!(len <= 512 * MIB, "archive exceeds 512 MiB");
    let tail = len.min(65557);
    file.seek(SeekFrom::End(-(tail as i64)))?;
    let mut buf = vec![0; tail as usize];
    file.read_exact(&mut buf)?;
    let i = buf
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .context("missing ZIP directory")?;
    let end = buf.get(i..i + 22).context("truncated ZIP directory")?;
    ensure!(
        i < 20 || &buf[i - 20..i - 16] != b"PK\x06\x07",
        "ZIP64 is unsupported"
    );
    ensure!(
        u16::from_le_bytes([end[10], end[11]]) <= 4096
            && u32::from_le_bytes(end[12..16].try_into()?) <= MIB as u32,
        "ZIP index too large"
    );
    file.rewind()?;
    Ok(())
}
impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_dir() {
            return Ok(Self::Dir(path.canonicalize()?));
        }
        ensure!(path.metadata()?.is_file(), "expected file or directory");
        let mut file = File::open(path)?;
        index_limit(&mut file)?;
        let mut z = ZipArchive::new(file)?;
        ensure!(
            z.len() <= 4096 && !z.has_duplicate_names() && !z.has_overlapping_entries()?,
            "duplicate, overlapping or excessive ZIP entries"
        );
        for name in z.file_names() {
            let name = name?;
            safe(name.strip_suffix('/').unwrap_or(&name))?;
        }
        Ok(Self::Zip(z))
    }
    fn local(root: &Path, path: &str) -> Result<PathBuf> {
        let p = root.join(path).canonicalize()?;
        ensure!(
            p.starts_with(root) && p.is_file(),
            "file outside package or irregular file"
        );
        Ok(p)
    }
    pub fn check(&self, path: &str) -> Result<()> {
        safe(path)?;
        match self {
            Self::Dir(root) => {
                Self::local(root, path)?;
            }
            Self::Zip(z) => ensure!(
                z.index_for_name(path).is_some(),
                "missing archive entry {path}"
            ),
        }
        Ok(())
    }
    pub fn read(&mut self, path: &str, max: u64) -> Result<Vec<u8>> {
        safe(path)?;
        let mut buf = Vec::new();
        match self {
            Self::Dir(root) => File::open(Self::local(root, path)?)?
                .take(max + 1)
                .read_to_end(&mut buf)?,
            Self::Zip(z) => {
                let item = z.by_name(path)?;
                ensure!(item.size() <= max, "{path} exceeds size limit");
                item.take(max + 1).read_to_end(&mut buf)?
            }
        };
        ensure!(buf.len() as u64 <= max, "{path} exceeds size limit");
        Ok(buf)
    }
}
