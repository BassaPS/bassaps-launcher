//! Clean-room HDiff / LDiff / Sophon game patch engine for BASSAPS Launcher.
//!
//! Powered by pure-Rust `hdiffpatch-rs` (MIT), `sevenz-rust2` (Apache-2.0), `zip` (MIT),
//! and a clean-room Proto3 wire decoder for Sophon `ldiff` patch manifests.
//! No external `hpatchz.exe` or `7za.exe` executables are required.

use chrono::Utc;
use hdiffpatch_rs::patchers::{DiffFormat, HDiff, PatchOptions};
use md5::{Digest as _, Md5};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use uuid::Uuid;

const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const MAX_MANIFEST_BYTES: usize = 64 * 1024 * 1024; // 64 MiB uncompressed manifest cap
const MAX_TEXT_LIST_BYTES: usize = 16 * 1024 * 1024; // 16 MiB cap for hdifffiles.txt / deletefiles.txt
const MAX_BACKUP_FILE_BYTES: u64 = 128 * 1024 * 1024; // 128 MiB per backed-up file to avoid filling C: drive
const MAX_MISSING_PREVIEW: usize = 30;

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("game executable is not configured; select StarRail.exe first")]
    GameNotConfigured,
    #[error("cannot patch while the game is running; close the game first")]
    GameRunning,
    #[error("patch source not found: {0}")]
    SourceNotFound(String),
    #[error("unsupported patch format: {0}")]
    UnsupportedFormat(String),
    #[error("unsafe relative path blocked: {0}")]
    UnsafePath(String),
    #[error("missing base file for diff patch: {0}")]
    MissingTarget(String),
    #[error("checksum mismatch for {file} (expected {expected}, got {actual})")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("HDiffPatch failed on {file}: {detail}")]
    DiffFailed { file: String, detail: String },
    #[error("invalid Sophon LDiff manifest: {0}")]
    InvalidManifest(String),
    #[error("archive error: {0}")]
    Archive(String),
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("backup not found: {0}")]
    BackupNotFound(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HDiffMeta {
    pub diff_format: String,
    pub is_directory: bool,
    pub compression: String,
    pub checksum: String,
    pub old_size: u64,
    pub new_size: u64,
    pub old_file_count: Option<u64>,
    pub new_file_count: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchInspection {
    pub format: String,
    pub source_path: String,
    pub game_dir: String,
    pub files_to_add: usize,
    pub files_to_patch: usize,
    pub files_to_delete: usize,
    pub missing_targets: Vec<String>,
    pub available_version_tags: Vec<String>,
    pub detected_version_tag: Option<String>,
    pub diff_meta: Option<HDiffMeta>,
    pub sample_targets: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyPatchOptions {
    #[serde(default)]
    pub target_relative_path: Option<String>,
    #[serde(default)]
    pub version_tag: Option<String>,
    #[serde(default = "default_true")]
    pub create_backup: bool,
    #[serde(default = "default_true")]
    pub verify_md5: bool,
    #[serde(default = "default_true")]
    pub cleanup_delete_files: bool,
}

impl Default for ApplyPatchOptions {
    fn default() -> Self {
        Self {
            target_relative_path: None,
            version_tag: None,
            create_backup: true,
            verify_md5: true,
            cleanup_delete_files: true,
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchProgressEvent {
    pub stage: String,
    pub current: usize,
    pub total: usize,
    pub percent: u8,
    pub current_file: Option<String>,
    pub message: String,
}

pub type PatchProgressCallback = Arc<dyn Fn(PatchProgressEvent) + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchApplyResult {
    pub format: String,
    pub files_added: usize,
    pub files_patched: usize,
    pub files_deleted: usize,
    pub backup_id: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub relative_path: String,
    pub existed_before: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub created_at: String,
    pub game_dir: String,
    pub entries: Vec<BackupEntry>,
    pub skipped_large_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupSummary {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub created_at: String,
    pub file_count: usize,
    pub skipped_large_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupResult {
    pub backup_id: String,
    pub restored_files: usize,
    pub removed_added_files: usize,
}

// ----------------------------------------------------------------------------
// Shared Safe Path, Hashing, Atomic File Swap, and Backup Utilities
// ----------------------------------------------------------------------------

pub(crate) fn resolve_safe_relative_path(raw: &str) -> Result<PathBuf, PatchError> {
    let normalized = raw.trim().replace('\\', "/");
    let trimmed = normalized.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(PatchError::UnsafePath(raw.to_string()));
    }
    if normalized.starts_with('/') || normalized.starts_with("//") {
        return Err(PatchError::UnsafePath(raw.to_string()));
    }

    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.is_empty() || s.contains(':') || s == "." || s == ".." {
                    return Err(PatchError::UnsafePath(raw.to_string()));
                }
                let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
                if matches!(
                    stem.as_str(),
                    "CON"
                        | "PRN"
                        | "AUX"
                        | "NUL"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                ) {
                    return Err(PatchError::UnsafePath(raw.to_string()));
                }
                clean.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PatchError::UnsafePath(raw.to_string()));
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(PatchError::UnsafePath(raw.to_string()));
    }
    Ok(clean)
}

pub(crate) fn path_to_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub(crate) fn file_md5_hex(path: &Path) -> io::Result<String> {
    let mut file = BufReader::new(File::open(path)?);
    let mut hasher = Md5::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

pub(crate) fn replace_file_atomically(temp_src: &Path, dest: &Path) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        if fs::rename(temp_src, dest).is_ok() {
            return Ok(());
        }
        let swap_bak = dest.with_extension(format!("bps_swap_{}", Uuid::new_v4()));
        fs::rename(dest, &swap_bak)?;
        match fs::rename(temp_src, dest) {
            Ok(()) => {
                let _ = fs::remove_file(&swap_bak);
                Ok(())
            }
            Err(err) => {
                let _ = fs::rename(&swap_bak, dest);
                Err(err)
            }
        }
    } else {
        fs::rename(temp_src, dest)
    }
}

pub(crate) struct BackupSession {
    root_dir: PathBuf,
    files_dir: PathBuf,
    manifest: BackupManifest,
    recorded: BTreeSet<String>,
}

impl BackupSession {
    pub fn new(backup_base: &Path, kind: &str, label: &str, game_dir: &Path) -> io::Result<Self> {
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let short_id = &Uuid::new_v4().to_string()[..8];
        let id = format!("{kind}-{stamp}-{short_id}");
        let root_dir = backup_base.join(&id);
        let files_dir = root_dir.join("files");
        fs::create_dir_all(&files_dir)?;
        Ok(Self {
            root_dir,
            files_dir,
            manifest: BackupManifest {
                id,
                kind: kind.to_string(),
                label: label.to_string(),
                created_at: Utc::now().to_rfc3339(),
                game_dir: game_dir.to_string_lossy().to_string(),
                entries: Vec::new(),
                skipped_large_files: Vec::new(),
            },
            recorded: BTreeSet::new(),
        })
    }

    pub fn record_before_write(&mut self, game_dir: &Path, rel: &Path) -> io::Result<()> {
        let key = path_to_slash(rel);
        if !self.recorded.insert(key.clone()) {
            return Ok(());
        }
        let target = game_dir.join(rel);
        if target.is_file() {
            let len = fs::metadata(&target)?.len();
            if len <= MAX_BACKUP_FILE_BYTES {
                let dst = self.files_dir.join(rel);
                if let Some(p) = dst.parent() {
                    fs::create_dir_all(p)?;
                }
                fs::copy(&target, &dst)?;
                self.manifest.entries.push(BackupEntry {
                    relative_path: key,
                    existed_before: true,
                });
            } else {
                self.manifest.skipped_large_files.push(key);
            }
        } else {
            self.manifest.entries.push(BackupEntry {
                relative_path: key,
                existed_before: false,
            });
        }
        Ok(())
    }

    pub fn finalize(self) -> io::Result<Option<String>> {
        if self.manifest.entries.is_empty() && self.manifest.skipped_large_files.is_empty() {
            let _ = fs::remove_dir_all(&self.root_dir);
            return Ok(None);
        }
        let manifest_path = self.root_dir.join("manifest.json");
        let bytes = serde_json::to_vec_pretty(&self.manifest)
            .map_err(|e| io::Error::other(e.to_string()))?;
        fs::write(manifest_path, bytes)?;
        Ok(Some(self.manifest.id))
    }
}

pub fn list_backups(backup_base: &Path, kind_filter: Option<&str>) -> Vec<BackupSummary> {
    let Ok(read_dir) = fs::read_dir(backup_base) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let manifest_path = path.join("manifest.json");
        let Ok(raw) = fs::read(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_slice::<BackupManifest>(&raw) else {
            continue;
        };
        if let Some(k) = kind_filter {
            if manifest.kind != k {
                continue;
            }
        }
        items.push(BackupSummary {
            id: manifest.id,
            kind: manifest.kind,
            label: manifest.label,
            created_at: manifest.created_at,
            file_count: manifest.entries.len(),
            skipped_large_count: manifest.skipped_large_files.len(),
        });
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    items
}

pub fn restore_backup(
    backup_base: &Path,
    backup_id: &str,
    expected_game_dir: &Path,
) -> Result<RestoreBackupResult, PatchError> {
    if backup_id.is_empty()
        || backup_id.contains('/')
        || backup_id.contains('\\')
        || backup_id.contains("..")
    {
        return Err(PatchError::BackupNotFound(backup_id.to_string()));
    }
    let root = backup_base.join(backup_id);
    let manifest_path = root.join("manifest.json");
    if !manifest_path.is_file() {
        return Err(PatchError::BackupNotFound(backup_id.to_string()));
    }
    let raw = fs::read(&manifest_path)?;
    let manifest: BackupManifest =
        serde_json::from_slice(&raw).map_err(|e| PatchError::InvalidManifest(e.to_string()))?;

    let files_dir = root.join("files");
    let mut restored_files = 0usize;
    let mut removed_added_files = 0usize;

    for entry in &manifest.entries {
        let rel = resolve_safe_relative_path(&entry.relative_path)?;
        let dst = expected_game_dir.join(&rel);
        if entry.existed_before {
            let src = files_dir.join(&rel);
            if src.is_file() {
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&src, &dst)?;
                restored_files += 1;
            }
        } else if dst.is_file() {
            let _ = fs::remove_file(&dst);
            removed_added_files += 1;
        }
    }

    Ok(RestoreBackupResult {
        backup_id: manifest.id,
        restored_files,
        removed_added_files,
    })
}

// ----------------------------------------------------------------------------
// Pure-Rust SophonPatchProto Wire Decoder (Proto3, optional Zstd wrapper)
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct SophonPatchProto {
    pub patch_assets: Vec<SophonPatchAssetProperty>,
    pub unused_assets: Vec<SophonUnusedAssetProperty>,
}

#[derive(Debug, Clone, Default)]
pub struct SophonPatchAssetProperty {
    pub asset_name: String,
    pub asset_size: i64,
    pub asset_hash_md5: String,
    pub asset_infos: Vec<SophonPatchAssetInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct SophonPatchAssetInfo {
    pub version_tag: String,
    pub chunk: Option<SophonPatchAssetChunk>,
}

#[derive(Debug, Clone, Default)]
pub struct SophonPatchAssetChunk {
    pub patch_name: String,
    pub version_tag: String,
    pub build_id: String,
    pub patch_size: i64,
    pub patch_md5: String,
    pub patch_offset: i64,
    pub patch_length: i64,
    pub original_file_name: String,
    pub original_file_length: i64,
    pub original_file_md5: String,
}

#[derive(Debug, Clone, Default)]
pub struct SophonUnusedAssetProperty {
    pub version_tag: String,
    pub asset_infos: Vec<SophonUnusedAssetInfo>,
}

#[derive(Debug, Clone, Default)]
pub struct SophonUnusedAssetInfo {
    pub assets: Vec<SophonUnusedAssetFile>,
}

#[derive(Debug, Clone, Default)]
pub struct SophonUnusedAssetFile {
    pub file_name: String,
    pub file_size: i64,
    pub file_md5: String,
}

struct ProtoCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ProtoCursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn read_varint(&mut self) -> Result<u64, PatchError> {
        let mut result: u64 = 0;
        let mut shift = 0u32;
        while shift < 64 {
            if self.pos >= self.data.len() {
                return Err(PatchError::InvalidManifest("unexpected EOF in varint".into()));
            }
            let b = self.data[self.pos];
            self.pos += 1;
            result |= u64::from(b & 0x7F) << shift;
            if (b & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(PatchError::InvalidManifest("varint overflow".into()))
    }

    fn read_tag(&mut self) -> Result<(u32, u8), PatchError> {
        let v = self.read_varint()?;
        Ok(((v >> 3) as u32, (v & 0x07) as u8))
    }

    fn read_bytes(&mut self) -> Result<&'a [u8], PatchError> {
        let len = self.read_varint()? as usize;
        if self.pos.saturating_add(len) > self.data.len() {
            return Err(PatchError::InvalidManifest(
                "length-delimited field exceeds buffer".into(),
            ));
        }
        let slice = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(slice)
    }

    fn read_string(&mut self) -> Result<String, PatchError> {
        let bytes = self.read_bytes()?;
        std::str::from_utf8(bytes)
            .map(|s| s.to_string())
            .map_err(|_| PatchError::InvalidManifest("invalid utf-8 string field".into()))
    }

    fn skip_field(&mut self, wire_type: u8) -> Result<(), PatchError> {
        match wire_type {
            0 => {
                let _ = self.read_varint()?;
                Ok(())
            }
            1 => {
                if self.pos.saturating_add(8) > self.data.len() {
                    return Err(PatchError::InvalidManifest("truncated fixed64".into()));
                }
                self.pos += 8;
                Ok(())
            }
            2 => {
                let _ = self.read_bytes()?;
                Ok(())
            }
            5 => {
                if self.pos.saturating_add(4) > self.data.len() {
                    return Err(PatchError::InvalidManifest("truncated fixed32".into()));
                }
                self.pos += 4;
                Ok(())
            }
            _ => Err(PatchError::InvalidManifest(format!(
                "unsupported protobuf wire type {wire_type}"
            ))),
        }
    }
}

fn decode_sophon_chunk(data: &[u8]) -> Result<SophonPatchAssetChunk, PatchError> {
    let mut c = ProtoCursor::new(data);
    let mut out = SophonPatchAssetChunk::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => out.patch_name = c.read_string()?,
            (2, 2) => out.version_tag = c.read_string()?,
            (3, 2) => out.build_id = c.read_string()?,
            (4, 0) => out.patch_size = c.read_varint()? as i64,
            (5, 2) => out.patch_md5 = c.read_string()?,
            (6, 0) => out.patch_offset = c.read_varint()? as i64,
            (7, 0) => out.patch_length = c.read_varint()? as i64,
            (8, 2) => out.original_file_name = c.read_string()?,
            (9, 0) => out.original_file_length = c.read_varint()? as i64,
            (10, 2) => out.original_file_md5 = c.read_string()?,
            _ => c.skip_field(wt)?,
        }
    }
    Ok(out)
}

fn decode_sophon_asset_info(data: &[u8]) -> Result<SophonPatchAssetInfo, PatchError> {
    let mut c = ProtoCursor::new(data);
    let mut out = SophonPatchAssetInfo::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => out.version_tag = c.read_string()?,
            (2, 2) => out.chunk = Some(decode_sophon_chunk(c.read_bytes()?)?),
            _ => c.skip_field(wt)?,
        }
    }
    Ok(out)
}

fn decode_sophon_asset_property(data: &[u8]) -> Result<SophonPatchAssetProperty, PatchError> {
    let mut c = ProtoCursor::new(data);
    let mut out = SophonPatchAssetProperty::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => out.asset_name = c.read_string()?,
            (2, 0) => out.asset_size = c.read_varint()? as i64,
            (3, 2) => out.asset_hash_md5 = c.read_string()?,
            (4, 2) => out.asset_infos.push(decode_sophon_asset_info(c.read_bytes()?)?),
            _ => c.skip_field(wt)?,
        }
    }
    Ok(out)
}

fn decode_sophon_unused_file(data: &[u8]) -> Result<SophonUnusedAssetFile, PatchError> {
    let mut c = ProtoCursor::new(data);
    let mut out = SophonUnusedAssetFile::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => out.file_name = c.read_string()?,
            (2, 0) => out.file_size = c.read_varint()? as i64,
            (3, 2) => out.file_md5 = c.read_string()?,
            _ => c.skip_field(wt)?,
        }
    }
    Ok(out)
}

fn decode_sophon_unused_info(data: &[u8]) -> Result<SophonUnusedAssetInfo, PatchError> {
    let mut c = ProtoCursor::new(data);
    let mut out = SophonUnusedAssetInfo::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => out.assets.push(decode_sophon_unused_file(c.read_bytes()?)?),
            _ => c.skip_field(wt)?,
        }
    }
    Ok(out)
}

fn decode_sophon_unused_property(data: &[u8]) -> Result<SophonUnusedAssetProperty, PatchError> {
    let mut c = ProtoCursor::new(data);
    let mut out = SophonUnusedAssetProperty::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => out.version_tag = c.read_string()?,
            (2, 2) => out
                .asset_infos
                .push(decode_sophon_unused_info(c.read_bytes()?)?),
            _ => c.skip_field(wt)?,
        }
    }
    Ok(out)
}

pub fn parse_sophon_patch_manifest(raw: &[u8]) -> Result<SophonPatchProto, PatchError> {
    let owned: Vec<u8>;
    let payload: &[u8] = if raw.starts_with(&ZSTD_MAGIC) {
        let mut decoder = zstd::stream::read::Decoder::new(io::Cursor::new(raw))
            .map_err(|e| PatchError::InvalidManifest(format!("zstd init failed: {e}")))?;
        let mut buf = Vec::new();
        let mut limited = (&mut decoder).take((MAX_MANIFEST_BYTES + 1) as u64);
        limited
            .read_to_end(&mut buf)
            .map_err(|e| PatchError::InvalidManifest(format!("zstd decode failed: {e}")))?;
        if buf.len() > MAX_MANIFEST_BYTES {
            return Err(PatchError::InvalidManifest(
                "manifest exceeds 64 MiB safety cap".into(),
            ));
        }
        owned = buf;
        &owned
    } else {
        if raw.len() > MAX_MANIFEST_BYTES {
            return Err(PatchError::InvalidManifest(
                "manifest exceeds 64 MiB safety cap".into(),
            ));
        }
        raw
    };

    let mut c = ProtoCursor::new(payload);
    let mut proto = SophonPatchProto::default();
    while !c.is_eof() {
        let (field, wt) = c.read_tag()?;
        match (field, wt) {
            (1, 2) => proto
                .patch_assets
                .push(decode_sophon_asset_property(c.read_bytes()?)?),
            (2, 2) => proto
                .unused_assets
                .push(decode_sophon_unused_property(c.read_bytes()?)?),
            _ => c.skip_field(wt)?,
        }
    }
    if proto.patch_assets.is_empty() && proto.unused_assets.is_empty() {
        return Err(PatchError::InvalidManifest(
            "manifest contains no patch or unused asset entries".into(),
        ));
    }
    Ok(proto)
}

// ----------------------------------------------------------------------------
// Text Manifest Parsers (hdifffiles.txt / ldifffiles.txt / deletefiles.txt)
// ----------------------------------------------------------------------------

pub fn parse_diff_file_list(text: &str) -> Result<Vec<PathBuf>, PatchError> {
    if text.len() > MAX_TEXT_LIST_BYTES {
        return Err(PatchError::InvalidManifest(
            "diff manifest text exceeded 16 MiB".into(),
        ));
    }
    let mut out = Vec::new();
    let trimmed_all = text.trim();
    if trimmed_all.starts_with('[') {
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(trimmed_all) {
            for val in arr {
                if let Some(p) = extract_json_path(&val) {
                    out.push(resolve_safe_relative_path(&p)?);
                }
            }
            return Ok(out);
        }
    }
    for raw_line in text.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('{') {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(p) = extract_json_path(&val) {
                    out.push(resolve_safe_relative_path(&p)?);
                    continue;
                }
            }
        }
        let cleaned = strip_diff_extension(line);
        out.push(resolve_safe_relative_path(cleaned)?);
    }
    Ok(out)
}

pub fn parse_delete_file_list(text: &str) -> Result<Vec<PathBuf>, PatchError> {
    if text.len() > MAX_TEXT_LIST_BYTES {
        return Err(PatchError::InvalidManifest(
            "deletefiles.txt exceeded 16 MiB".into(),
        ));
    }
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        out.push(resolve_safe_relative_path(line)?);
    }
    Ok(out)
}

fn extract_json_path(val: &serde_json::Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        return Some(strip_diff_extension(s).to_string());
    }
    let obj = val.as_object()?;
    for key in ["remoteName", "remote_name", "path", "file", "fileName"] {
        if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
            return Some(strip_diff_extension(s).to_string());
        }
    }
    None
}

fn strip_diff_extension(raw: &str) -> &str {
    for suffix in [".hdiff", ".HDIFF", ".ldiff", ".LDIFF"] {
        if let Some(stripped) = raw.strip_suffix(suffix) {
            return stripped;
        }
    }
    raw
}

fn is_diff_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".hdiff") || lower.ends_with(".ldiff")
}

fn is_manifest_control_file(rel: &Path) -> bool {
    let lower = path_to_slash(rel).to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "hdifffiles.txt"
            | "ldifffiles.txt"
            | "deletefiles.txt"
            | "hpatchz.exe"
            | "hdiff.exe"
            | "hdiff_conf.json"
    )
}

// ----------------------------------------------------------------------------
// HDiffPatch Core Wrapper (with transparent Zstd wrapper support)
// ----------------------------------------------------------------------------

fn format_diff_kind(fmt: &DiffFormat) -> String {
    match fmt {
        DiffFormat::HDiff13 => "HDIFF13".to_string(),
        DiffFormat::HDiffSf20 => "HDIFFSF20".to_string(),
        DiffFormat::HDiffW26 => "HDIFFW26".to_string(),
        DiffFormat::KrDiff => "KrDiff".to_string(),
    }
}

fn materialize_hdiff_input(diff_path: &Path, scratch_dir: &Path) -> Result<PathBuf, PatchError> {
    let mut f = File::open(diff_path)?;
    let mut magic = [0u8; 4];
    let n = f.read(&mut magic)?;
    if n == 4 && magic == ZSTD_MAGIC {
        f.seek(SeekFrom::Start(0))?;
        let out_path = scratch_dir.join(format!("unwrapped_{}.hdiff", Uuid::new_v4()));
        let mut decoder = zstd::stream::read::Decoder::new(BufReader::new(f))
            .map_err(|e| PatchError::DiffFailed {
                file: diff_path.to_string_lossy().to_string(),
                detail: format!("zstd unwrap failed: {e}"),
            })?;
        let mut out_file = BufWriter::new(File::create(&out_path)?);
        io::copy(&mut decoder, &mut out_file)?;
        out_file.flush()?;
        return Ok(out_path);
    }
    Ok(diff_path.to_path_buf())
}

pub fn inspect_hdiff_file(diff_path: &Path) -> Result<HDiffMeta, PatchError> {
    let tmp = std::env::temp_dir().join(format!("bassaps_hdiff_meta_{}", Uuid::new_v4()));
    fs::create_dir_all(&tmp)?;
    let result = (|| {
        let usable = materialize_hdiff_input(diff_path, &tmp)?;
        let patcher = HDiff::new(
            String::new(),
            usable.to_string_lossy().to_string(),
            String::new(),
        );
        let info = patcher.info().map_err(|e| PatchError::DiffFailed {
            file: diff_path.to_string_lossy().to_string(),
            detail: e.to_string(),
        })?;
        Ok(HDiffMeta {
            diff_format: format_diff_kind(&info.format),
            is_directory: info.is_directory,
            compression: info.compression,
            checksum: info.checksum,
            old_size: info.old_size,
            new_size: info.new_size,
            old_file_count: info.old_file_count,
            new_file_count: info.new_file_count,
        })
    })();
    let _ = fs::remove_dir_all(&tmp);
    result
}

pub fn apply_single_hdiff_file(
    old_file: &Path,
    diff_file: &Path,
    out_file: &Path,
    scratch_dir: &Path,
) -> Result<(), PatchError> {
    if !old_file.is_file() {
        return Err(PatchError::MissingTarget(
            old_file.to_string_lossy().to_string(),
        ));
    }
    let usable_diff = materialize_hdiff_input(diff_file, scratch_dir)?;
    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4);
    let mut patcher = HDiff::new(
        old_file.to_string_lossy().to_string(),
        usable_diff.to_string_lossy().to_string(),
        out_file.to_string_lossy().to_string(),
    )
    .with_options(
        PatchOptions::default()
            .with_threads(threads)
            .with_memory_budget(64 << 20),
    );
    let applied = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| patcher.apply()));
    if usable_diff != diff_file {
        let _ = fs::remove_file(&usable_diff);
    }
    let ok = match applied {
        Ok(flag) => flag,
        Err(_) => {
            let _ = fs::remove_file(out_file);
            return Err(PatchError::DiffFailed {
                file: old_file.to_string_lossy().to_string(),
                detail: "corrupt or unsupported HDiffPatch stream".into(),
            });
        }
    };
    if !ok || !out_file.is_file() {
        let _ = fs::remove_file(out_file);
        return Err(PatchError::DiffFailed {
            file: old_file.to_string_lossy().to_string(),
            detail: "HDiffPatch verification or reconstruction failed".into(),
        });
    }
    Ok(())
}

// ----------------------------------------------------------------------------
// Format Detection & Inspection
// ----------------------------------------------------------------------------

fn find_sophon_manifest_in_dir(dir: &Path) -> Option<(PathBuf, SophonPatchProto)> {
    let mut candidates = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name == "manifest"
                    || name.ends_with(".manifest")
                    || name.contains("manifest")
                    || name.ends_with(".proto")
                    || name.ends_with(".ldiff_manifest")
                {
                    candidates.push(p);
                }
            }
        }
    }
    let sub_ldiff = dir.join("ldiff");
    if sub_ldiff.is_dir() {
        if let Ok(rd) = fs::read_dir(&sub_ldiff) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name == "manifest" || name.ends_with(".manifest") || name.contains("manifest") {
                        candidates.push(p);
                    }
                }
            }
        }
    }
    for cand in candidates {
        if let Ok(bytes) = fs::read(&cand) {
            if let Ok(proto) = parse_sophon_patch_manifest(&bytes) {
                return Some((cand, proto));
            }
        }
    }
    None
}

fn collect_sophon_version_tags(proto: &SophonPatchProto) -> Vec<String> {
    let mut tags = BTreeSet::new();
    for asset in &proto.patch_assets {
        for info in &asset.asset_infos {
            if !info.version_tag.is_empty() {
                tags.insert(info.version_tag.clone());
            }
        }
    }
    for unused in &proto.unused_assets {
        if !unused.version_tag.is_empty() {
            tags.insert(unused.version_tag.clone());
        }
    }
    tags.into_iter().collect()
}

fn detect_sophon_version_tag(proto: &SophonPatchProto, game_dir: &Path) -> Option<String> {
    let mut scores: BTreeMap<String, usize> = BTreeMap::new();
    let mut checked = 0usize;
    for asset in &proto.patch_assets {
        if checked >= 12 {
            break;
        }
        for info in &asset.asset_infos {
            let Some(chunk) = &info.chunk else { continue };
            if chunk.original_file_name.is_empty() || chunk.original_file_md5.is_empty() {
                continue;
            }
            let Ok(rel) = resolve_safe_relative_path(&chunk.original_file_name) else {
                continue;
            };
            let full = game_dir.join(rel);
            if full.is_file() {
                if let Ok(meta) = fs::metadata(&full) {
                    if meta.len() <= 32 * 1024 * 1024 {
                        checked += 1;
                        if let Ok(md5) = file_md5_hex(&full) {
                            if md5.eq_ignore_ascii_case(&chunk.original_file_md5) {
                                *scores.entry(info.version_tag.clone()).or_insert(0) += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    scores
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(tag, _)| tag)
}

fn walk_files_relative(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    fn visit(base: &Path, cur: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
        for entry in fs::read_dir(cur)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                visit(base, &path, out)?;
            } else if path.is_file() {
                if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_path_buf());
                }
            }
        }
        Ok(())
    }
    visit(root, root, &mut out)?;
    Ok(out)
}

pub fn inspect_game_patch(game_dir: &Path, patch_source: &Path) -> Result<PatchInspection, PatchError> {
    if !patch_source.exists() {
        return Err(PatchError::SourceNotFound(
            patch_source.to_string_lossy().to_string(),
        ));
    }

    if patch_source.is_dir() {
        // Check Sophon LDiff manifest directory first
        if let Some((_manifest_path, proto)) = find_sophon_manifest_in_dir(patch_source) {
            return inspect_sophon_proto(game_dir, patch_source, &proto);
        }
        return inspect_patch_directory(game_dir, patch_source);
    }

    let lower = patch_source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if lower.ends_with(".zip") {
        return inspect_zip_patch(game_dir, patch_source);
    }
    if lower.ends_with(".7z") {
        return inspect_7z_patch(game_dir, patch_source);
    }
    if lower.ends_with(".hdiff") || lower.ends_with(".ldiff") {
        let meta = inspect_hdiff_file(patch_source)?;
        let format = if meta.is_directory {
            "hdiff_directory_diff".to_string()
        } else {
            "hdiff_file".to_string()
        };
        let mut warnings = Vec::new();
        let mut sample_targets = Vec::new();
        if !meta.is_directory {
            if let Some(stem) = infer_target_from_direct_diff(game_dir, patch_source) {
                sample_targets.push(path_to_slash(&stem));
            } else {
                warnings.push(
                    "単体パッチファイルのため、適用先の相対パスを指定してください。".to_string(),
                );
            }
        }
        return Ok(PatchInspection {
            format,
            source_path: patch_source.to_string_lossy().to_string(),
            game_dir: game_dir.to_string_lossy().to_string(),
            files_to_add: 0,
            files_to_patch: meta.new_file_count.unwrap_or(1) as usize,
            files_to_delete: 0,
            missing_targets: Vec::new(),
            available_version_tags: Vec::new(),
            detected_version_tag: None,
            diff_meta: Some(meta),
            sample_targets,
            warnings,
        });
    }

    // Try Sophon manifest file directly
    if let Ok(bytes) = fs::read(patch_source) {
        if let Ok(proto) = parse_sophon_patch_manifest(&bytes) {
            return inspect_sophon_proto(game_dir, patch_source, &proto);
        }
    }

    Err(PatchError::UnsupportedFormat(
        patch_source.to_string_lossy().to_string(),
    ))
}

fn infer_target_from_direct_diff(game_dir: &Path, diff_path: &Path) -> Option<PathBuf> {
    if let Ok(rel) = diff_path.strip_prefix(game_dir) {
        let s = path_to_slash(rel);
        let stripped = strip_diff_extension(&s);
        if let Ok(clean) = resolve_safe_relative_path(stripped) {
            return Some(clean);
        }
    }
    let file_name = diff_path.file_name()?.to_str()?;
    let base_name = strip_diff_extension(file_name);
    if game_dir.join(base_name).is_file() {
        return resolve_safe_relative_path(base_name).ok();
    }
    None
}

fn inspect_sophon_proto(
    game_dir: &Path,
    patch_source: &Path,
    proto: &SophonPatchProto,
) -> Result<PatchInspection, PatchError> {
    let tags = collect_sophon_version_tags(proto);
    let detected = detect_sophon_version_tag(proto, game_dir).or_else(|| tags.first().cloned());

    let mut files_to_add = 0usize;
    let mut files_to_patch = 0usize;
    let mut missing_targets = Vec::new();
    let mut sample_targets = Vec::new();

    for asset in &proto.patch_assets {
        let matched = detected.as_ref().and_then(|tag| {
            asset
                .asset_infos
                .iter()
                .find(|info| &info.version_tag == tag)
        });
        let Some(info) = matched.or_else(|| asset.asset_infos.first()) else {
            continue;
        };
        let Some(chunk) = &info.chunk else { continue };
        if sample_targets.len() < 12 {
            sample_targets.push(asset.asset_name.clone());
        }
        if chunk.original_file_name.is_empty() {
            files_to_add += 1;
        } else {
            files_to_patch += 1;
            if let Ok(rel) = resolve_safe_relative_path(&chunk.original_file_name) {
                if !game_dir.join(rel).is_file() && missing_targets.len() < MAX_MISSING_PREVIEW {
                    missing_targets.push(chunk.original_file_name.clone());
                }
            }
        }
    }

    let files_to_delete = detected
        .as_ref()
        .map(|tag| {
            proto
                .unused_assets
                .iter()
                .filter(|u| &u.version_tag == tag)
                .flat_map(|u| u.asset_infos.iter())
                .map(|i| i.assets.len())
                .sum()
        })
        .unwrap_or(0);

    let mut warnings = Vec::new();
    if !missing_targets.is_empty() {
        warnings.push(format!(
            "差分元ファイルが {} 件見つかりません（バージョン不一致の可能性があります）。",
            missing_targets.len()
        ));
    }

    Ok(PatchInspection {
        format: "sophon_ldiff".to_string(),
        source_path: patch_source.to_string_lossy().to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        files_to_add,
        files_to_patch,
        files_to_delete,
        missing_targets,
        available_version_tags: tags,
        detected_version_tag: detected,
        diff_meta: None,
        sample_targets,
        warnings,
    })
}

fn inspect_patch_directory(game_dir: &Path, patch_dir: &Path) -> Result<PatchInspection, PatchError> {
    let all_files = walk_files_relative(patch_dir)?;
    let mut diff_targets = BTreeSet::new();
    let mut regular_files = Vec::new();
    let mut delete_files = Vec::new();

    for name in ["hdifffiles.txt", "ldifffiles.txt"] {
        let p = patch_dir.join(name);
        if p.is_file() {
            let txt = fs::read_to_string(&p)?;
            for t in parse_diff_file_list(&txt)? {
                diff_targets.insert(path_to_slash(&t));
            }
        }
    }
    let del_path = patch_dir.join("deletefiles.txt");
    if del_path.is_file() {
        let txt = fs::read_to_string(&del_path)?;
        delete_files = parse_delete_file_list(&txt)?;
    }

    for rel in all_files {
        let clean = resolve_safe_relative_path(&path_to_slash(&rel))?;
        if is_manifest_control_file(&clean) {
            continue;
        }
        let s = path_to_slash(&clean);
        if is_diff_file_name(&s) {
            diff_targets.insert(strip_diff_extension(&s).to_string());
        } else {
            regular_files.push(s);
        }
    }

    let mut missing_targets = Vec::new();
    for target in &diff_targets {
        if let Ok(rel) = resolve_safe_relative_path(target) {
            if !game_dir.join(rel).is_file() && missing_targets.len() < MAX_MISSING_PREVIEW {
                missing_targets.push(target.clone());
            }
        }
    }

    let sample_targets: Vec<String> = diff_targets
        .iter()
        .chain(regular_files.iter())
        .take(12)
        .cloned()
        .collect();

    let mut warnings = Vec::new();
    if !missing_targets.is_empty() {
        warnings.push(format!(
            "差分元ファイルが {} 件見つかりません。",
            missing_targets.len()
        ));
    }

    Ok(PatchInspection {
        format: "hdiff_dir".to_string(),
        source_path: patch_dir.to_string_lossy().to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        files_to_add: regular_files.len(),
        files_to_patch: diff_targets.len(),
        files_to_delete: delete_files.len(),
        missing_targets,
        available_version_tags: Vec::new(),
        detected_version_tag: None,
        diff_meta: None,
        sample_targets,
        warnings,
    })
}

fn inspect_zip_patch(game_dir: &Path, zip_path: &Path) -> Result<PatchInspection, PatchError> {
    let file = File::open(zip_path)?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| PatchError::Archive(e.to_string()))?;

    let mut diff_targets = BTreeSet::new();
    let mut regular_files = Vec::new();
    let mut delete_files = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| PatchError::Archive(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let clean = resolve_safe_relative_path(entry.name())?;
        let slash = path_to_slash(&clean);
        let lower = slash.to_ascii_lowercase();
        if lower == "hdifffiles.txt" || lower == "ldifffiles.txt" {
            let mut s = String::new();
            (&mut entry)
                .take(MAX_TEXT_LIST_BYTES as u64)
                .read_to_string(&mut s)?;
            for t in parse_diff_file_list(&s)? {
                diff_targets.insert(path_to_slash(&t));
            }
        } else if lower == "deletefiles.txt" {
            let mut s = String::new();
            (&mut entry)
                .take(MAX_TEXT_LIST_BYTES as u64)
                .read_to_string(&mut s)?;
            delete_files = parse_delete_file_list(&s)?;
        } else if is_manifest_control_file(&clean) {
            continue;
        } else if is_diff_file_name(&slash) {
            diff_targets.insert(strip_diff_extension(&slash).to_string());
        } else {
            regular_files.push(slash);
        }
    }

    let mut missing_targets = Vec::new();
    for target in &diff_targets {
        if let Ok(rel) = resolve_safe_relative_path(target) {
            if !game_dir.join(rel).is_file() && missing_targets.len() < MAX_MISSING_PREVIEW {
                missing_targets.push(target.clone());
            }
        }
    }
    let sample_targets: Vec<String> = diff_targets
        .iter()
        .chain(regular_files.iter())
        .take(12)
        .cloned()
        .collect();
    let mut warnings = Vec::new();
    if !missing_targets.is_empty() {
        warnings.push(format!(
            "差分元ファイルが {} 件見つかりません。",
            missing_targets.len()
        ));
    }

    Ok(PatchInspection {
        format: "hdiff_zip".to_string(),
        source_path: zip_path.to_string_lossy().to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        files_to_add: regular_files.len(),
        files_to_patch: diff_targets.len(),
        files_to_delete: delete_files.len(),
        missing_targets,
        available_version_tags: Vec::new(),
        detected_version_tag: None,
        diff_meta: None,
        sample_targets,
        warnings,
    })
}

fn inspect_7z_patch(game_dir: &Path, archive_path: &Path) -> Result<PatchInspection, PatchError> {
    let reader = sevenz_rust2::ArchiveReader::open(archive_path, sevenz_rust2::Password::empty())
        .map_err(|e| PatchError::Archive(e.to_string()))?;

    let mut diff_targets = BTreeSet::new();
    let mut regular_files = Vec::new();
    let mut has_delete_list = false;

    for entry in &reader.archive().files {
        if entry.is_directory() {
            continue;
        }
        let clean = resolve_safe_relative_path(entry.name())?;
        let slash = path_to_slash(&clean);
        let lower = slash.to_ascii_lowercase();
        if lower == "deletefiles.txt" {
            has_delete_list = true;
            continue;
        }
        if is_manifest_control_file(&clean) {
            continue;
        }
        if is_diff_file_name(&slash) {
            diff_targets.insert(strip_diff_extension(&slash).to_string());
        } else {
            regular_files.push(slash);
        }
    }

    let mut missing_targets = Vec::new();
    for target in &diff_targets {
        if let Ok(rel) = resolve_safe_relative_path(target) {
            if !game_dir.join(rel).is_file() && missing_targets.len() < MAX_MISSING_PREVIEW {
                missing_targets.push(target.clone());
            }
        }
    }
    let sample_targets: Vec<String> = diff_targets
        .iter()
        .chain(regular_files.iter())
        .take(12)
        .cloned()
        .collect();
    let mut warnings = Vec::new();
    if has_delete_list {
        warnings.push(
            "7z 内の deletefiles.txt は展開後に解析・適用されます。".to_string(),
        );
    }
    if !missing_targets.is_empty() {
        warnings.push(format!(
            "差分元ファイルが {} 件見つかりません。",
            missing_targets.len()
        ));
    }

    Ok(PatchInspection {
        format: "hdiff_7z".to_string(),
        source_path: archive_path.to_string_lossy().to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        files_to_add: regular_files.len(),
        files_to_patch: diff_targets.len(),
        files_to_delete: 0,
        missing_targets,
        available_version_tags: Vec::new(),
        detected_version_tag: None,
        diff_meta: None,
        sample_targets,
        warnings,
    })
}

// ----------------------------------------------------------------------------
// Safe Archive Extraction Helpers (shared by Patcher & Language Patch)
// ----------------------------------------------------------------------------

pub(crate) fn extract_zip_to_dir(
    zip_path: &Path,
    dest_dir: &Path,
    on_progress: Option<&PatchProgressCallback>,
) -> Result<usize, PatchError> {
    fs::create_dir_all(dest_dir)?;
    let file = File::open(zip_path)?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| PatchError::Archive(e.to_string()))?;
    let total = archive.len();
    let mut count = 0usize;

    for i in 0..total {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| PatchError::Archive(e.to_string()))?;
        let rel = resolve_safe_relative_path(entry.name())?;
        let out_path = dest_dir.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out_file = BufWriter::new(File::create(&out_path)?);
        io::copy(&mut entry, &mut out_file)?;
        out_file.flush()?;
        count += 1;

        if let Some(cb) = on_progress {
            let pct = ((i + 1).saturating_mul(40) / total.max(1)).min(40) as u8;
            cb(PatchProgressEvent {
                stage: "extracting".to_string(),
                current: i + 1,
                total,
                percent: pct,
                current_file: Some(path_to_slash(&rel)),
                message: format!("Extracting archive ({}/{})", i + 1, total),
            });
        }
    }
    Ok(count)
}

pub(crate) fn extract_7z_to_dir(
    archive_path: &Path,
    dest_dir: &Path,
    on_progress: Option<&PatchProgressCallback>,
) -> Result<usize, PatchError> {
    fs::create_dir_all(dest_dir)?;
    let reader = sevenz_rust2::ArchiveReader::open(archive_path, sevenz_rust2::Password::empty())
        .map_err(|e| PatchError::Archive(e.to_string()))?;
    let total = reader.archive().files.len().max(1);
    drop(reader);

    let mut extracted = 0usize;
    let mut seen = 0usize;
    sevenz_rust2::decompress_file_with_extract_fn(
        archive_path,
        dest_dir,
        |entry, reader, _default_dest| {
            seen += 1;
            let rel = resolve_safe_relative_path(entry.name())
                .map_err(|e| sevenz_rust2::Error::Other(e.to_string().into()))?;
            let out_path = dest_dir.join(&rel);
            if entry.is_directory() {
                fs::create_dir_all(&out_path)
                    .map_err(|e| sevenz_rust2::Error::Other(e.to_string().into()))?;
                return Ok(true);
            }
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| sevenz_rust2::Error::Other(e.to_string().into()))?;
            }
            let mut out_file = BufWriter::new(
                File::create(&out_path)
                    .map_err(|e| sevenz_rust2::Error::Other(e.to_string().into()))?,
            );
            io::copy(reader, &mut out_file)
                .map_err(|e| sevenz_rust2::Error::Other(e.to_string().into()))?;
            out_file
                .flush()
                .map_err(|e| sevenz_rust2::Error::Other(e.to_string().into()))?;
            extracted += 1;

            if let Some(cb) = on_progress {
                let pct = (seen.saturating_mul(40) / total).min(40) as u8;
                cb(PatchProgressEvent {
                    stage: "extracting".to_string(),
                    current: seen,
                    total,
                    percent: pct,
                    current_file: Some(path_to_slash(&rel)),
                    message: format!("Extracting 7z archive ({seen}/{total})"),
                });
            }
            Ok(true)
        },
    )
    .map_err(|e| PatchError::Archive(e.to_string()))?;

    Ok(extracted)
}

// ----------------------------------------------------------------------------
// Patch Application Engine
// ----------------------------------------------------------------------------

fn emit(cb: &Option<PatchProgressCallback>, ev: PatchProgressEvent) {
    if let Some(f) = cb {
        f(ev);
    }
}

pub fn apply_game_patch(
    game_dir: &Path,
    backup_base: &Path,
    patch_source: &Path,
    options: &ApplyPatchOptions,
    on_progress: Option<PatchProgressCallback>,
) -> Result<PatchApplyResult, PatchError> {
    if !patch_source.exists() {
        return Err(PatchError::SourceNotFound(
            patch_source.to_string_lossy().to_string(),
        ));
    }

    let inspection = inspect_game_patch(game_dir, patch_source)?;
    let stage_root = game_dir.join(format!(".bassaps_patch_stage_{}", Uuid::new_v4()));
    fs::create_dir_all(&stage_root)?;

    let source_label = patch_source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("patch");
    let mut backup = if options.create_backup {
        Some(BackupSession::new(
            backup_base,
            "patch",
            source_label,
            game_dir,
        )?)
    } else {
        None
    };

    let outcome = match inspection.format.as_str() {
        "hdiff_zip" => {
            let extracted_dir = stage_root.join("extracted");
            extract_zip_to_dir(patch_source, &extracted_dir, on_progress.as_ref())?;
            if let Some((_m, proto)) = find_sophon_manifest_in_dir(&extracted_dir) {
                apply_sophon_ldiff_dir(
                    game_dir,
                    &extracted_dir,
                    &proto,
                    &stage_root,
                    options,
                    backup.as_mut(),
                    &on_progress,
                )
            } else {
                apply_hdiff_tree(
                    game_dir,
                    &extracted_dir,
                    &stage_root,
                    "hdiff_zip",
                    options,
                    backup.as_mut(),
                    &on_progress,
                )
            }
        }
        "hdiff_7z" => {
            let extracted_dir = stage_root.join("extracted");
            extract_7z_to_dir(patch_source, &extracted_dir, on_progress.as_ref())?;
            if let Some((_m, proto)) = find_sophon_manifest_in_dir(&extracted_dir) {
                apply_sophon_ldiff_dir(
                    game_dir,
                    &extracted_dir,
                    &proto,
                    &stage_root,
                    options,
                    backup.as_mut(),
                    &on_progress,
                )
            } else {
                apply_hdiff_tree(
                    game_dir,
                    &extracted_dir,
                    &stage_root,
                    "hdiff_7z",
                    options,
                    backup.as_mut(),
                    &on_progress,
                )
            }
        }
        "hdiff_dir" => apply_hdiff_tree(
            game_dir,
            patch_source,
            &stage_root,
            "hdiff_dir",
            options,
            backup.as_mut(),
            &on_progress,
        ),
        "sophon_ldiff" => {
            let (base_dir, proto) = if patch_source.is_dir() {
                let (_m, p) = find_sophon_manifest_in_dir(patch_source)
                    .ok_or_else(|| PatchError::InvalidManifest("manifest disappeared".into()))?;
                (patch_source.to_path_buf(), p)
            } else {
                let bytes = fs::read(patch_source)?;
                let p = parse_sophon_patch_manifest(&bytes)?;
                let parent = patch_source
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf();
                (parent, p)
            };
            apply_sophon_ldiff_dir(
                game_dir,
                &base_dir,
                &proto,
                &stage_root,
                options,
                backup.as_mut(),
                &on_progress,
            )
        }
        "hdiff_file" => apply_direct_single_diff(
            game_dir,
            patch_source,
            &stage_root,
            options,
            backup.as_mut(),
            &on_progress,
        ),
        "hdiff_directory_diff" => apply_direct_directory_diff(
            game_dir,
            patch_source,
            &stage_root,
            backup.as_mut(),
            &on_progress,
        ),
        other => Err(PatchError::UnsupportedFormat(other.to_string())),
    };

    let _ = fs::remove_dir_all(&stage_root);

    let mut result = outcome?;
    if let Some(session) = backup {
        result.backup_id = session.finalize()?;
    }

    emit(
        &on_progress,
        PatchProgressEvent {
            stage: "done".to_string(),
            current: result.files_added + result.files_patched + result.files_deleted,
            total: result.files_added + result.files_patched + result.files_deleted,
            percent: 100,
            current_file: None,
            message: format!(
                "Completed: +{} added, {} patched, {} deleted",
                result.files_added, result.files_patched, result.files_deleted
            ),
        },
    );

    Ok(result)
}

fn apply_hdiff_tree(
    game_dir: &Path,
    patch_root: &Path,
    stage_root: &Path,
    format_name: &str,
    options: &ApplyPatchOptions,
    mut backup: Option<&mut BackupSession>,
    on_progress: &Option<PatchProgressCallback>,
) -> Result<PatchApplyResult, PatchError> {
    let all_files = walk_files_relative(patch_root)?;
    let mut diff_map: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut regular_files: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut delete_list: Vec<PathBuf> = Vec::new();

    for manifest_name in ["hdifffiles.txt", "ldifffiles.txt"] {
        let m_path = patch_root.join(manifest_name);
        if m_path.is_file() {
            let txt = fs::read_to_string(&m_path)?;
            for rel in parse_diff_file_list(&txt)? {
                let key = path_to_slash(&rel);
                for ext in [".hdiff", ".ldiff"] {
                    let cand = patch_root.join(format!("{key}{ext}"));
                    if cand.is_file() {
                        diff_map.insert(key.clone(), cand);
                        break;
                    }
                }
            }
        }
    }

    if options.cleanup_delete_files {
        let del_path = patch_root.join("deletefiles.txt");
        if del_path.is_file() {
            let txt = fs::read_to_string(&del_path)?;
            delete_list = parse_delete_file_list(&txt)?;
        }
    }

    for rel in all_files {
        let clean = resolve_safe_relative_path(&path_to_slash(&rel))?;
        if is_manifest_control_file(&clean) {
            continue;
        }
        let slash = path_to_slash(&clean);
        let full = patch_root.join(&rel);
        if is_diff_file_name(&slash) {
            let target_key = strip_diff_extension(&slash).to_string();
            diff_map.entry(target_key).or_insert(full);
        } else {
            regular_files.push((clean, full));
        }
    }

    let total_steps = (regular_files.len() + diff_map.len() + delete_list.len()).max(1);
    let mut done_steps = 0usize;
    let mut files_added = 0usize;
    let mut files_patched = 0usize;
    let mut files_deleted = 0usize;
    let warnings = Vec::new();

    // 1. Copy regular replacement / new files
    for (rel, src) in regular_files {
        let dst = game_dir.join(&rel);
        if let Some(b) = backup.as_deref_mut() {
            b.record_before_write(game_dir, &rel)?;
        }
        let tmp = stage_root.join(format!("copy_{}.tmp", Uuid::new_v4()));
        fs::copy(&src, &tmp)?;
        replace_file_atomically(&tmp, &dst)?;
        files_added += 1;
        done_steps += 1;

        let pct = 40 + (done_steps.saturating_mul(55) / total_steps).min(55) as u8;
        emit(
            on_progress,
            PatchProgressEvent {
                stage: "copying".to_string(),
                current: done_steps,
                total: total_steps,
                percent: pct,
                current_file: Some(path_to_slash(&rel)),
                message: format!("Copying file ({done_steps}/{total_steps})"),
            },
        );
    }

    // 2. Apply HDiff / LDiff binary patches
    for (target_key, diff_path) in diff_map {
        let rel = resolve_safe_relative_path(&target_key)?;
        let old_file = game_dir.join(&rel);
        if !old_file.is_file() {
            return Err(PatchError::MissingTarget(target_key));
        }
        if let Some(b) = backup.as_deref_mut() {
            b.record_before_write(game_dir, &rel)?;
        }
        let temp_out = stage_root.join(format!("patched_{}.tmp", Uuid::new_v4()));
        apply_single_hdiff_file(&old_file, &diff_path, &temp_out, stage_root)?;
        replace_file_atomically(&temp_out, &old_file)?;
        files_patched += 1;
        done_steps += 1;

        let pct = 40 + (done_steps.saturating_mul(55) / total_steps).min(55) as u8;
        emit(
            on_progress,
            PatchProgressEvent {
                stage: "patching".to_string(),
                current: done_steps,
                total: total_steps,
                percent: pct,
                current_file: Some(target_key),
                message: format!("Applying HDiff patch ({done_steps}/{total_steps})"),
            },
        );
    }

    // 3. Apply deletefiles.txt
    for rel in delete_list {
        let target = game_dir.join(&rel);
        if target.is_file() {
            if let Some(b) = backup.as_deref_mut() {
                b.record_before_write(game_dir, &rel)?;
            }
            fs::remove_file(&target)?;
            files_deleted += 1;
        }
        done_steps += 1;
        let pct = 40 + (done_steps.saturating_mul(55) / total_steps).min(55) as u8;
        emit(
            on_progress,
            PatchProgressEvent {
                stage: "deleting".to_string(),
                current: done_steps,
                total: total_steps,
                percent: pct,
                current_file: Some(path_to_slash(&rel)),
                message: format!("Cleaning obsolete files ({done_steps}/{total_steps})"),
            },
        );
    }

    Ok(PatchApplyResult {
        format: format_name.to_string(),
        files_added,
        files_patched,
        files_deleted,
        backup_id: None,
        warnings,
    })
}

fn locate_sophon_chunk(patch_base: &Path, patch_name: &str) -> Result<PathBuf, PatchError> {
    let safe_name = resolve_safe_relative_path(patch_name)?;
    let candidates = [
        patch_base.join(&safe_name),
        patch_base.join("ldiff").join(&safe_name),
        patch_base.join("patches").join(&safe_name),
        patch_base.join(format!("{}.ldiff", path_to_slash(&safe_name))),
        patch_base
            .join("ldiff")
            .join(format!("{}.ldiff", path_to_slash(&safe_name))),
    ];
    for c in candidates {
        if c.is_file() {
            return Ok(c);
        }
    }
    Err(PatchError::SourceNotFound(format!(
        "Sophon LDiff chunk not found: {patch_name}"
    )))
}

fn apply_sophon_ldiff_dir(
    game_dir: &Path,
    patch_base: &Path,
    proto: &SophonPatchProto,
    stage_root: &Path,
    options: &ApplyPatchOptions,
    mut backup: Option<&mut BackupSession>,
    on_progress: &Option<PatchProgressCallback>,
) -> Result<PatchApplyResult, PatchError> {
    let tags = collect_sophon_version_tags(proto);
    let active_tag = options
        .version_tag
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| detect_sophon_version_tag(proto, game_dir))
        .or_else(|| tags.first().cloned())
        .ok_or_else(|| PatchError::InvalidManifest("no versionTag found in Sophon manifest".into()))?;

    let mut work_items: Vec<(&SophonPatchAssetProperty, &SophonPatchAssetChunk)> = Vec::new();
    for asset in &proto.patch_assets {
        if let Some(info) = asset
            .asset_infos
            .iter()
            .find(|i| i.version_tag == active_tag)
        {
            if let Some(chunk) = &info.chunk {
                work_items.push((asset, chunk));
            }
        }
    }

    let mut unused_files: Vec<PathBuf> = Vec::new();
    if options.cleanup_delete_files {
        for unused in &proto.unused_assets {
            if unused.version_tag == active_tag {
                for info in &unused.asset_infos {
                    for f in &info.assets {
                        unused_files.push(resolve_safe_relative_path(&f.file_name)?);
                    }
                }
            }
        }
    }

    let total = (work_items.len() + unused_files.len()).max(1);
    let mut done = 0usize;
    let mut files_added = 0usize;
    let mut files_patched = 0usize;
    let mut files_deleted = 0usize;
    let mut warnings = Vec::new();

    for (asset, chunk) in work_items {
        let dest_rel = resolve_safe_relative_path(&asset.asset_name)?;
        let dest_path = game_dir.join(&dest_rel);
        let chunk_file = locate_sophon_chunk(patch_base, &chunk.patch_name)?;

        let offset = u64::try_from(chunk.patch_offset)
            .map_err(|_| PatchError::InvalidManifest("negative patch_offset".into()))?;
        let length = u64::try_from(chunk.patch_length)
            .map_err(|_| PatchError::InvalidManifest("negative patch_length".into()))?;

        // Extract slice into temporary file
        let slice_path = stage_root.join(format!("sophon_slice_{}.ldiff", Uuid::new_v4()));
        {
            let mut src = File::open(&chunk_file)?;
            src.seek(SeekFrom::Start(offset))?;
            let mut out = BufWriter::new(File::create(&slice_path)?);
            let copied = io::copy(&mut src.take(length), &mut out)?;
            out.flush()?;
            if copied != length {
                return Err(PatchError::InvalidManifest(format!(
                    "chunk {} truncated (expected {} bytes, got {})",
                    chunk.patch_name, length, copied
                )));
            }
        }

        if options.verify_md5 && !chunk.patch_md5.is_empty() {
            let actual = file_md5_hex(&slice_path)?;
            if !actual.eq_ignore_ascii_case(&chunk.patch_md5) {
                // Some Sophon manifests store whole-file PatchMd5 rather than slice MD5; verify whole chunk too.
                let whole_md5 = file_md5_hex(&chunk_file)?;
                if !whole_md5.eq_ignore_ascii_case(&chunk.patch_md5) {
                    return Err(PatchError::ChecksumMismatch {
                        file: chunk.patch_name.clone(),
                        expected: chunk.patch_md5.clone(),
                        actual,
                    });
                }
            }
        }

        if let Some(b) = backup.as_deref_mut() {
            b.record_before_write(game_dir, &dest_rel)?;
        }

        let temp_out = stage_root.join(format!("sophon_out_{}.tmp", Uuid::new_v4()));
        if chunk.original_file_name.is_empty() {
            // Brand new file delivered directly inside chunk slice
            let unwrapped = materialize_hdiff_input(&slice_path, stage_root)?;
            fs::copy(&unwrapped, &temp_out)?;
            if unwrapped != slice_path {
                let _ = fs::remove_file(&unwrapped);
            }
            files_added += 1;
        } else {
            let orig_rel = resolve_safe_relative_path(&chunk.original_file_name)?;
            let orig_path = game_dir.join(&orig_rel);
            if !orig_path.is_file() {
                return Err(PatchError::MissingTarget(chunk.original_file_name.clone()));
            }
            if options.verify_md5 && !chunk.original_file_md5.is_empty() {
                let actual_orig = file_md5_hex(&orig_path)?;
                if !actual_orig.eq_ignore_ascii_case(&chunk.original_file_md5) {
                    warnings.push(format!(
                        "Original MD5 differed for {} (expected {}, got {})",
                        chunk.original_file_name, chunk.original_file_md5, actual_orig
                    ));
                }
            }
            apply_single_hdiff_file(&orig_path, &slice_path, &temp_out, stage_root)?;
            files_patched += 1;
        }
        let _ = fs::remove_file(&slice_path);

        if options.verify_md5 && !asset.asset_hash_md5.is_empty() {
            let actual_new = file_md5_hex(&temp_out)?;
            if !actual_new.eq_ignore_ascii_case(&asset.asset_hash_md5) {
                let _ = fs::remove_file(&temp_out);
                return Err(PatchError::ChecksumMismatch {
                    file: asset.asset_name.clone(),
                    expected: asset.asset_hash_md5.clone(),
                    actual: actual_new,
                });
            }
        }

        replace_file_atomically(&temp_out, &dest_path)?;
        done += 1;
        let pct = (done.saturating_mul(95) / total).min(95) as u8;
        emit(
            on_progress,
            PatchProgressEvent {
                stage: "patching".to_string(),
                current: done,
                total,
                percent: pct,
                current_file: Some(asset.asset_name.clone()),
                message: format!("Applying Sophon LDiff ({done}/{total})"),
            },
        );
    }

    for rel in unused_files {
        let p = game_dir.join(&rel);
        if p.is_file() {
            if let Some(b) = backup.as_deref_mut() {
                b.record_before_write(game_dir, &rel)?;
            }
            fs::remove_file(&p)?;
            files_deleted += 1;
        }
        done += 1;
        let pct = (done.saturating_mul(95) / total).min(95) as u8;
        emit(
            on_progress,
            PatchProgressEvent {
                stage: "deleting".to_string(),
                current: done,
                total,
                percent: pct,
                current_file: Some(path_to_slash(&rel)),
                message: format!("Removing unused Sophon assets ({done}/{total})"),
            },
        );
    }

    Ok(PatchApplyResult {
        format: "sophon_ldiff".to_string(),
        files_added,
        files_patched,
        files_deleted,
        backup_id: None,
        warnings,
    })
}

fn apply_direct_single_diff(
    game_dir: &Path,
    diff_path: &Path,
    stage_root: &Path,
    options: &ApplyPatchOptions,
    backup: Option<&mut BackupSession>,
    on_progress: &Option<PatchProgressCallback>,
) -> Result<PatchApplyResult, PatchError> {
    let target_rel = match options
        .target_relative_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => resolve_safe_relative_path(raw)?,
        None => infer_target_from_direct_diff(game_dir, diff_path).ok_or_else(|| {
            PatchError::MissingTarget(
                "specify target relative path inside the game folder for standalone .hdiff/.ldiff"
                    .into(),
            )
        })?,
    };
    let old_file = game_dir.join(&target_rel);
    if !old_file.is_file() {
        return Err(PatchError::MissingTarget(path_to_slash(&target_rel)));
    }
    if let Some(b) = backup {
        b.record_before_write(game_dir, &target_rel)?;
    }

    emit(
        on_progress,
        PatchProgressEvent {
            stage: "patching".to_string(),
            current: 0,
            total: 1,
            percent: 30,
            current_file: Some(path_to_slash(&target_rel)),
            message: format!("Applying diff to {}", path_to_slash(&target_rel)),
        },
    );

    let temp_out = stage_root.join(format!("single_{}.tmp", Uuid::new_v4()));
    apply_single_hdiff_file(&old_file, diff_path, &temp_out, stage_root)?;
    replace_file_atomically(&temp_out, &old_file)?;

    Ok(PatchApplyResult {
        format: "hdiff_file".to_string(),
        files_added: 0,
        files_patched: 1,
        files_deleted: 0,
        backup_id: None,
        warnings: Vec::new(),
    })
}

fn apply_direct_directory_diff(
    game_dir: &Path,
    diff_path: &Path,
    stage_root: &Path,
    mut backup: Option<&mut BackupSession>,
    on_progress: &Option<PatchProgressCallback>,
) -> Result<PatchApplyResult, PatchError> {
    let usable_diff = materialize_hdiff_input(diff_path, stage_root)?;
    let out_dir = stage_root.join("dir_out");
    fs::create_dir_all(&out_dir)?;

    emit(
        on_progress,
        PatchProgressEvent {
            stage: "patching".to_string(),
            current: 0,
            total: 1,
            percent: 25,
            current_file: None,
            message: "Applying HDIFF19 directory patch...".to_string(),
        },
    );

    let mut patcher = HDiff::new(
        game_dir.to_string_lossy().to_string(),
        usable_diff.to_string_lossy().to_string(),
        out_dir.to_string_lossy().to_string(),
    );
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| patcher.apply()))
        .unwrap_or(false);
    if !ok {
        return Err(PatchError::DiffFailed {
            file: diff_path.to_string_lossy().to_string(),
            detail: "HDIFF19 directory patch failed".into(),
        });
    }

    let produced = walk_files_relative(&out_dir)?;
    let total = produced.len().max(1);
    let mut applied = 0usize;
    for rel in produced {
        let clean = resolve_safe_relative_path(&path_to_slash(&rel))?;
        let dst = game_dir.join(&clean);
        if let Some(b) = backup.as_deref_mut() {
            b.record_before_write(game_dir, &clean)?;
        }
        replace_file_atomically(&out_dir.join(&rel), &dst)?;
        applied += 1;
        let pct = 50 + (applied.saturating_mul(45) / total).min(45) as u8;
        emit(
            on_progress,
            PatchProgressEvent {
                stage: "copying".to_string(),
                current: applied,
                total,
                percent: pct,
                current_file: Some(path_to_slash(&clean)),
                message: format!("Committing patched files ({applied}/{total})"),
            },
        );
    }

    Ok(PatchApplyResult {
        format: "hdiff_directory_diff".to_string(),
        files_added: 0,
        files_patched: applied,
        files_deleted: 0,
        backup_id: None,
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    /// Encodes a u64 using HDiffPatch's big-endian 7-bit packUInt format (top bit = continuation).
    fn pack_hdiff_uint(mut val: u64, out: &mut Vec<u8>) {
        let mut chunks = Vec::new();
        chunks.push((val & 0x7F) as u8);
        val >>= 7;
        while val > 0 {
            chunks.push(((val & 0x7F) as u8) | 0x80);
            val >>= 7;
        }
        chunks.reverse();
        out.extend_from_slice(&chunks);
    }

    /// Encodes a tagged HDiffPatch packUInt (`tag_bits` top bits + continuation bit + value bits).
    fn pack_hdiff_uint_tagged(tag_bits: u8, tag_val: u8, mut val: u64, out: &mut Vec<u8>) {
        let first_val_bits = 7 - tag_bits;
        let first_mask = (1u64 << first_val_bits) - 1;
        if val <= first_mask {
            out.push((tag_val << (8 - tag_bits)) | (val as u8));
            return;
        }
        let mut tail = Vec::new();
        tail.push((val & 0x7F) as u8);
        val >>= 7;
        while val > first_mask {
            tail.push(((val & 0x7F) as u8) | 0x80);
            val >>= 7;
        }
        let head = (tag_val << (8 - tag_bits)) | (1u8 << first_val_bits) | (val as u8);
        out.push(head);
        tail.reverse();
        out.extend_from_slice(&tail);
    }

    /// Generates a genuine, uncompressed `HDIFF13` binary patch transforming `old` -> `new`
    /// (with 0 covers, a valid `rle0` control run of `new.len()` zeros, and `new` in `newDataDiff`).
    fn build_valid_hdiff13(old: &[u8], new: &[u8]) -> Vec<u8> {
        let mut rle_ctrl = Vec::new();
        if !new.is_empty() {
            // rle_type = 0 (repeat 0x00) for length = new.len() (encoded as length - 1)
            pack_hdiff_uint_tagged(2, 0, (new.len() - 1) as u64, &mut rle_ctrl);
        }

        let mut buf = Vec::new();
        // Header magic: "HDIFF13&" + empty compressType + '\0'
        buf.extend_from_slice(b"HDIFF13&\0");
        pack_hdiff_uint(new.len() as u64, &mut buf); // newDataSize
        pack_hdiff_uint(old.len() as u64, &mut buf); // oldDataSize
        pack_hdiff_uint(0, &mut buf); // cover_count = 0
        pack_hdiff_uint(0, &mut buf); // cover_buf_size = 0
        pack_hdiff_uint(0, &mut buf); // compress_cover_buf_size = 0
        pack_hdiff_uint(rle_ctrl.len() as u64, &mut buf); // rle_ctrlBuf_size
        pack_hdiff_uint(0, &mut buf); // compress_rle_ctrlBuf_size = 0
        pack_hdiff_uint(0, &mut buf); // rle_codeBuf_size = 0
        pack_hdiff_uint(0, &mut buf); // compress_rle_codeBuf_size = 0
        pack_hdiff_uint(new.len() as u64, &mut buf); // newDataDiff_size
        pack_hdiff_uint(0, &mut buf); // compress_newDataDiff_size = 0 (uncompressed)
        buf.extend_from_slice(&rle_ctrl);
        buf.extend_from_slice(new);
        buf
    }

    fn write_proto_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn write_proto_bytes(field: u32, bytes: &[u8], out: &mut Vec<u8>) {
        write_proto_varint(((field as u64) << 3) | 2, out);
        write_proto_varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }

    fn write_proto_int64(field: u32, val: i64, out: &mut Vec<u8>) {
        write_proto_varint((field as u64) << 3, out);
        write_proto_varint(val as u64, out);
    }

    #[test]
    fn safe_relative_path_blocks_traversal_and_reserved_names() {
        assert_eq!(
            resolve_safe_relative_path("StarRail_Data\\StreamingAssets/file.pck").unwrap(),
            PathBuf::from("StarRail_Data/StreamingAssets/file.pck")
        );
        assert!(resolve_safe_relative_path("../escape.dll").is_err());
        assert!(resolve_safe_relative_path("C:\\Windows\\win.ini").is_err());
        assert!(resolve_safe_relative_path("/etc/passwd").is_err());
        assert!(resolve_safe_relative_path("StarRail_Data/CON.txt").is_err());
    }

    #[test]
    fn parses_hdifffiles_json_and_deletefiles_text() {
        let hdiff_txt = "{\"remoteName\":\"StarRail_Data/test.bin\"}\n# comment\nGameAssembly.dll.hdiff\n";
        let list = parse_diff_file_list(hdiff_txt).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(path_to_slash(&list[0]), "StarRail_Data/test.bin");
        assert_eq!(path_to_slash(&list[1]), "GameAssembly.dll");

        let del_txt = "obsolete/old.pck\n";
        let dels = parse_delete_file_list(del_txt).unwrap();
        assert_eq!(dels.len(), 1);
        assert_eq!(path_to_slash(&dels[0]), "obsolete/old.pck");
        assert!(parse_delete_file_list("../../evil.exe").is_err());
    }

    #[test]
    fn applies_hdiff_zip_archive_with_backup_and_full_rollback() {
        let tmp = TempDir::new().unwrap();
        let game_dir = tmp.path().join("game");
        let backup_dir = tmp.path().join("backups");
        fs::create_dir_all(game_dir.join("StarRail_Data")).unwrap();

        let old_bytes = b"OLD-CLIENT-PAYLOAD-v4.6";
        let new_bytes = b"NEW-CLIENT-PAYLOAD-v4.7-PATCHED!";
        fs::write(game_dir.join("StarRail_Data/data.bin"), old_bytes).unwrap();
        fs::write(game_dir.join("obsolete.tmp"), b"remove-me").unwrap();

        let hdiff_bytes = build_valid_hdiff13(old_bytes, new_bytes);

        let zip_path = tmp.path().join("update_4.6_to_4.7.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("hdifffiles.txt", opts).unwrap();
            zw.write_all(b"{\"remoteName\":\"StarRail_Data/data.bin\"}\n")
                .unwrap();
            zw.start_file("StarRail_Data/data.bin.hdiff", opts).unwrap();
            zw.write_all(&hdiff_bytes).unwrap();
            zw.start_file("StarRail_Data/added.txt", opts).unwrap();
            zw.write_all(b"hello-4.7").unwrap();
            zw.start_file("deletefiles.txt", opts).unwrap();
            zw.write_all(b"obsolete.tmp\n").unwrap();
            zw.finish().unwrap();
        }

        let inspection = inspect_game_patch(&game_dir, &zip_path).unwrap();
        assert_eq!(inspection.format, "hdiff_zip");
        assert_eq!(inspection.files_to_add, 1);
        assert_eq!(inspection.files_to_patch, 1);
        assert_eq!(inspection.files_to_delete, 1);
        assert!(inspection.missing_targets.is_empty());

        let applied = apply_game_patch(
            &game_dir,
            &backup_dir,
            &zip_path,
            &ApplyPatchOptions::default(),
            None,
        )
        .unwrap();
        assert_eq!(applied.files_added, 1);
        assert_eq!(applied.files_patched, 1);
        assert_eq!(applied.files_deleted, 1);
        let backup_id = applied.backup_id.expect("backup id should be created");

        assert_eq!(fs::read(game_dir.join("StarRail_Data/data.bin")).unwrap(), new_bytes);
        assert_eq!(fs::read(game_dir.join("StarRail_Data/added.txt")).unwrap(), b"hello-4.7");
        assert!(!game_dir.join("obsolete.tmp").exists());

        // Rollback restores original binary, resurrects deleted file, and removes newly added file
        let restored = restore_backup(&backup_dir, &backup_id, &game_dir).unwrap();
        assert_eq!(restored.restored_files, 2);
        assert_eq!(restored.removed_added_files, 1);
        assert_eq!(fs::read(game_dir.join("StarRail_Data/data.bin")).unwrap(), old_bytes);
        assert!(game_dir.join("obsolete.tmp").is_file());
        assert!(!game_dir.join("StarRail_Data/added.txt").exists());
    }

    #[test]
    fn decodes_and_applies_zstd_sophon_ldiff_manifest_and_chunks() {
        let tmp = TempDir::new().unwrap();
        let game_dir = tmp.path().join("game");
        let patch_dir = tmp.path().join("sophon_patch");
        let backup_dir = tmp.path().join("backups");
        fs::create_dir_all(game_dir.join("StarRail_Data")).unwrap();
        fs::create_dir_all(patch_dir.join("ldiff")).unwrap();

        let old_bytes = b"SOPHON-OLD-ASSET-CONTENT";
        let new_bytes = b"SOPHON-NEW-ASSET-CONTENT-UPDATED";
        fs::write(game_dir.join("StarRail_Data/bundle.pck"), old_bytes).unwrap();
        fs::write(game_dir.join("StarRail_Data/old_unused.pck"), b"dead").unwrap();

        let orig_md5 = file_md5_hex(&game_dir.join("StarRail_Data/bundle.pck")).unwrap();
        let new_md5: String = Md5::digest(new_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        // Build zstd-wrapped HDIFF13 diff slice embedded at offset 16 inside a chunk file
        let raw_hdiff = build_valid_hdiff13(old_bytes, new_bytes);
        let zstd_hdiff = zstd::stream::encode_all(io::Cursor::new(&raw_hdiff), 1).unwrap();
        let slice_md5: String = Md5::digest(&zstd_hdiff)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let mut chunk_blob = vec![0xAAu8; 16];
        chunk_blob.extend_from_slice(&zstd_hdiff);
        fs::write(patch_dir.join("ldiff/chunk_01"), &chunk_blob).unwrap();

        // Encode SophonPatchProto manually
        let mut chunk_msg = Vec::new();
        write_proto_bytes(1, b"chunk_01", &mut chunk_msg);
        write_proto_bytes(2, b"4.6.0", &mut chunk_msg);
        write_proto_int64(4, chunk_blob.len() as i64, &mut chunk_msg);
        write_proto_bytes(5, slice_md5.as_bytes(), &mut chunk_msg);
        write_proto_int64(6, 16, &mut chunk_msg);
        write_proto_int64(7, zstd_hdiff.len() as i64, &mut chunk_msg);
        write_proto_bytes(8, b"StarRail_Data/bundle.pck", &mut chunk_msg);
        write_proto_int64(9, old_bytes.len() as i64, &mut chunk_msg);
        write_proto_bytes(10, orig_md5.as_bytes(), &mut chunk_msg);

        let mut asset_info_msg = Vec::new();
        write_proto_bytes(1, b"4.6.0", &mut asset_info_msg);
        write_proto_bytes(2, &chunk_msg, &mut asset_info_msg);

        let mut asset_prop_msg = Vec::new();
        write_proto_bytes(1, b"StarRail_Data/bundle.pck", &mut asset_prop_msg);
        write_proto_int64(2, new_bytes.len() as i64, &mut asset_prop_msg);
        write_proto_bytes(3, new_md5.as_bytes(), &mut asset_prop_msg);
        write_proto_bytes(4, &asset_info_msg, &mut asset_prop_msg);

        let mut unused_file_msg = Vec::new();
        write_proto_bytes(1, b"StarRail_Data/old_unused.pck", &mut unused_file_msg);
        let mut unused_info_msg = Vec::new();
        write_proto_bytes(1, &unused_file_msg, &mut unused_info_msg);
        let mut unused_prop_msg = Vec::new();
        write_proto_bytes(1, b"4.6.0", &mut unused_prop_msg);
        write_proto_bytes(2, &unused_info_msg, &mut unused_prop_msg);

        let mut root_proto = Vec::new();
        write_proto_bytes(1, &asset_prop_msg, &mut root_proto);
        write_proto_bytes(2, &unused_prop_msg, &mut root_proto);

        let compressed_manifest = zstd::stream::encode_all(io::Cursor::new(&root_proto), 1).unwrap();
        fs::write(patch_dir.join("manifest"), compressed_manifest).unwrap();

        let insp = inspect_game_patch(&game_dir, &patch_dir).unwrap();
        assert_eq!(insp.format, "sophon_ldiff");
        assert_eq!(insp.detected_version_tag.as_deref(), Some("4.6.0"));
        assert_eq!(insp.files_to_patch, 1);
        assert_eq!(insp.files_to_delete, 1);

        let res = apply_game_patch(
            &game_dir,
            &backup_dir,
            &patch_dir,
            &ApplyPatchOptions::default(),
            None,
        )
        .unwrap();
        assert_eq!(res.files_patched, 1);
        assert_eq!(res.files_deleted, 1);
        assert_eq!(
            fs::read(game_dir.join("StarRail_Data/bundle.pck")).unwrap(),
            new_bytes
        );
        assert!(!game_dir.join("StarRail_Data/old_unused.pck").exists());
    }

    #[test]
    fn rejects_zip_slip_patch_archive() {
        let tmp = TempDir::new().unwrap();
        let game_dir = tmp.path().join("game");
        fs::create_dir_all(&game_dir).unwrap();
        let zip_path = tmp.path().join("evil.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"evil").unwrap();
            zw.finish().unwrap();
        }
        assert!(matches!(
            inspect_game_patch(&game_dir, &zip_path),
            Err(PatchError::UnsafePath(_))
        ));
    }
}
