//! Game language & voice pack manager for Honkai: Star Rail (`StarRail_Data`).
//!
//! Inspects installed voice packs (`AudioLangRedord.txt`, `AudioLaucherRecord.txt`,
//! `AudioPackage`) and persistent `DesignData` localization packs, switches the active
//! voice language safely, and installs local `.zip` / `.7z` / folder language or voice
//! patches with automatic backup and 1-click rollback.

use crate::core::patcher::{
    apply_extracted_patch_tree, commit_file_to_dest, extract_7z_to_dir, extract_zip_to_dir,
    game_backup_dir, list_backups_in_bases, path_to_slash, replace_file_atomically,
    resolve_safe_relative_path, ApplyPatchOptions, BackupSession, BackupSummary, PatchError,
    PatchProgressCallback, PatchProgressEvent, ProgressThrottle,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePackInfo {
    pub code: String,
    pub canonical_name: String,
    pub installed: bool,
    pub active: bool,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignDataLangInfo {
    pub code: String,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameLanguageStatus {
    pub game_dir: String,
    pub active_audio_lang: Option<String>,
    pub registered_audio_langs: Vec<String>,
    pub voice_packs: Vec<VoicePackInfo>,
    pub design_data_langs: Vec<DesignDataLangInfo>,
    pub backups: Vec<BackupSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyLanguagePatchOptions {
    /// Target language code (`jp`, `en`, `cn`, `kr`, etc.) when installing a raw DesignData/voice folder.
    #[serde(default)]
    pub target_language: Option<String>,
    /// `"auto"` | `"voice_pack"` | `"design_data"`
    #[serde(default = "default_auto_mode")]
    pub mode: String,
    #[serde(default = "default_true")]
    pub create_backup: bool,
    #[serde(default = "default_true")]
    pub activate_audio_language: bool,
}

impl Default for ApplyLanguagePatchOptions {
    fn default() -> Self {
        Self {
            target_language: None,
            mode: "auto".to_string(),
            create_backup: true,
            activate_audio_language: true,
        }
    }
}

fn default_auto_mode() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguagePatchResult {
    pub mode_applied: String,
    pub files_installed: usize,
    pub files_patched: usize,
    pub backup_id: Option<String>,
    pub active_audio_lang: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct AudioLangRecordFile {
    #[serde(rename = "AudioLang")]
    audio_lang: String,
}

const KNOWN_VOICE_PACKS: &[(&str, &str, &[&str])] = &[
    ("jp", "Japanese", &["Japanese", "japanese", "jp"]),
    (
        "en",
        "English",
        &["English(US)", "English", "english(us)", "english", "en"],
    ),
    ("cn", "Chinese", &["Chinese", "chinese", "cn"]),
    ("kr", "Korean", &["Korean", "korean", "kr"]),
];

const KNOWN_TEXT_LANG_CODES: &[&str] = &[
    "jp", "en", "cn", "kr", "cht", "de", "es", "fr", "id", "pt", "ru", "th", "vi",
];

pub fn normalize_audio_language(input: &str) -> Result<(&'static str, &'static str), PatchError> {
    let lower = input.trim().to_ascii_lowercase();
    for (code, canonical, aliases) in KNOWN_VOICE_PACKS {
        if lower == *code
            || lower == canonical.to_ascii_lowercase()
            || aliases.iter().any(|a| a.to_ascii_lowercase() == lower)
        {
            return Ok((code, canonical));
        }
    }
    Err(PatchError::UnsupportedFormat(format!(
        "unsupported voice language: {input}"
    )))
}

pub fn normalize_text_language(input: &str) -> Result<String, PatchError> {
    let lower = input.trim().to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "ja" | "jp" | "japanese" => "jp",
        "en" | "en-us" | "english" | "english(us)" => "en",
        "zh" | "zh-cn" | "cn" | "chs" | "chinese" => "cn",
        "zh-tw" | "cht" => "cht",
        "ko" | "kr" | "korean" => "kr",
        other if KNOWN_TEXT_LANG_CODES.contains(&other) => other,
        _ => {
            return Err(PatchError::UnsupportedFormat(format!(
                "unsupported text language code: {input}"
            )));
        }
    };
    Ok(mapped.to_string())
}

fn dir_stats(dir: &Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    fn walk(cur: &Path, files: &mut usize, bytes: &mut u64) {
        let Ok(rd) = fs::read_dir(cur) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, files, bytes);
            } else if let Ok(meta) = entry.metadata() {
                *files += 1;
                *bytes = bytes.saturating_add(meta.len());
            }
        }
    }
    if dir.is_dir() {
        walk(dir, &mut files, &mut bytes);
    }
    (files, bytes)
}

fn audio_lang_record_path(game_dir: &Path) -> PathBuf {
    game_dir
        .join("StarRail_Data")
        .join("Persistent")
        .join("Audio")
        .join("AudioPackage")
        .join("Windows")
        .join("AudioLangRedord.txt")
}

fn audio_launcher_record_path(game_dir: &Path) -> PathBuf {
    game_dir
        .join("StarRail_Data")
        .join("Persistent")
        .join("AudioLaucherRecord.txt")
}

fn read_active_audio_lang(game_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(audio_lang_record_path(game_dir)).ok()?;
    let parsed: AudioLangRecordFile = serde_json::from_str(raw.trim()).ok()?;
    let trimmed = parsed.audio_lang.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn read_registered_audio_langs(game_dir: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(audio_launcher_record_path(game_dir)) else {
        return Vec::new();
    };
    raw.lines()
        .map(|l| l.trim().trim_start_matches('\u{feff}'))
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect()
}

pub fn inspect_game_languages(game_dir: &Path, legacy_backup_base: &Path) -> GameLanguageStatus {
    let active_audio_lang = read_active_audio_lang(game_dir);
    let registered_audio_langs = read_registered_audio_langs(game_dir);

    let streaming_audio = game_dir
        .join("StarRail_Data")
        .join("StreamingAssets")
        .join("Audio")
        .join("AudioPackage")
        .join("Windows");
    let persistent_audio = game_dir
        .join("StarRail_Data")
        .join("Persistent")
        .join("Audio")
        .join("AudioPackage")
        .join("Windows");

    // Walk each AudioPackage/Windows base ONCE via `read_dir` instead of probing every alias
    // string — prevents double-scanning and double-counting on case-insensitive Windows NTFS
    // where `"Japanese"` and `"japanese"` refer to the exact same directory.
    let mut pack_counts = vec![(0usize, 0u64); KNOWN_VOICE_PACKS.len()];
    for base in [&streaming_audio, &persistent_audio] {
        let Ok(rd) = fs::read_dir(base) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let folder_name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            for (idx, (_code, canonical, aliases)) in KNOWN_VOICE_PACKS.iter().enumerate() {
                if folder_name == canonical.to_ascii_lowercase()
                    || aliases.iter().any(|a| a.to_ascii_lowercase() == folder_name)
                {
                    let (fc, tb) = dir_stats(&p);
                    pack_counts[idx].0 += fc;
                    pack_counts[idx].1 = pack_counts[idx].1.saturating_add(tb);
                    break;
                }
            }
        }
    }

    let mut voice_packs = Vec::with_capacity(KNOWN_VOICE_PACKS.len());
    for (idx, (code, canonical, aliases)) in KNOWN_VOICE_PACKS.iter().enumerate() {
        let (file_count, total_bytes) = pack_counts[idx];
        let listed_in_record = registered_audio_langs.iter().any(|r| {
            aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case(r) || r.eq_ignore_ascii_case(canonical))
        });
        let is_active = active_audio_lang
            .as_deref()
            .map(|a| {
                a.eq_ignore_ascii_case(canonical)
                    || aliases.iter().any(|al| al.eq_ignore_ascii_case(a))
            })
            .unwrap_or(false);

        voice_packs.push(VoicePackInfo {
            code: (*code).to_string(),
            canonical_name: (*canonical).to_string(),
            installed: file_count > 0 || listed_in_record || is_active,
            active: is_active,
            file_count,
            total_bytes,
        });
    }

    let design_dir = game_dir
        .join("StarRail_Data")
        .join("Persistent")
        .join("DesignData")
        .join("Windows");
    let mut design_data_langs = Vec::new();
    if let Ok(rd) = fs::read_dir(&design_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if KNOWN_TEXT_LANG_CODES.contains(&name.as_str()) {
                    let (file_count, total_bytes) = dir_stats(&p);
                    design_data_langs.push(DesignDataLangInfo {
                        code: name,
                        file_count,
                        total_bytes,
                    });
                }
            }
        }
    }
    design_data_langs.sort_by(|a, b| a.code.cmp(&b.code));

    let primary_backup = game_backup_dir(game_dir);
    let backups = list_backups_in_bases(&[primary_backup.as_path(), legacy_backup_base], Some("lang"));

    GameLanguageStatus {
        game_dir: game_dir.to_string_lossy().to_string(),
        active_audio_lang,
        registered_audio_langs,
        voice_packs,
        design_data_langs,
        backups,
    }
}

pub fn set_game_audio_language(
    game_dir: &Path,
    backup_base: &Path,
    language: &str,
) -> Result<GameLanguageStatus, PatchError> {
    let (_code, canonical) = normalize_audio_language(language)?;

    let record_path = audio_lang_record_path(game_dir);
    if let Some(parent) = record_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_string(&AudioLangRecordFile {
        audio_lang: canonical.to_string(),
    })
    .map_err(|e| PatchError::InvalidManifest(e.to_string()))?;
    let tmp_rec = record_path.with_extension(format!("tmp_{}", Uuid::new_v4()));
    fs::write(&tmp_rec, payload.as_bytes())?;
    replace_file_atomically(&tmp_rec, &record_path)?;

    ensure_audio_launcher_record(game_dir, canonical)?;

    Ok(inspect_game_languages(game_dir, backup_base))
}

fn ensure_audio_launcher_record(game_dir: &Path, canonical: &str) -> Result<(), PatchError> {
    let launcher_rec = audio_launcher_record_path(game_dir);
    if let Some(parent) = launcher_rec.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut existing = read_registered_audio_langs(game_dir);
    if !existing.iter().any(|l| l.eq_ignore_ascii_case(canonical)) {
        existing.push(canonical.to_string());
    }
    let text = existing.join("\r\n");
    let tmp = launcher_rec.with_extension(format!("tmp_{}", Uuid::new_v4()));
    fs::write(&tmp, text.as_bytes())?;
    replace_file_atomically(&tmp, &launcher_rec)?;
    Ok(())
}

fn walk_files(root: &Path) -> Result<Vec<PathBuf>, PatchError> {
    let mut out = Vec::new();
    fn visit(base: &Path, cur: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        for entry in fs::read_dir(cur)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() {
                visit(base, &p, out)?;
            } else if p.is_file() {
                if let Ok(rel) = p.strip_prefix(base) {
                    out.push(rel.to_path_buf());
                }
            }
        }
        Ok(())
    }
    visit(root, root, &mut out)?;
    Ok(out)
}

fn infer_voice_lang_from_paths(source_name: &str, rel_paths: &[PathBuf]) -> Option<&'static str> {
    let lower_src = source_name.to_ascii_lowercase();
    for (code, canonical, aliases) in KNOWN_VOICE_PACKS {
        if lower_src.contains(&canonical.to_ascii_lowercase())
            || lower_src.contains(&format!("_{code}"))
            || lower_src.contains(&format!("-{code}"))
        {
            return Some(canonical);
        }
        for p in rel_paths {
            let s = path_to_slash(p).to_ascii_lowercase();
            if aliases.iter().any(|a| {
                let al = a.to_ascii_lowercase();
                s.contains(&format!("/{al}/")) || s.starts_with(&format!("{al}/"))
            }) {
                return Some(canonical);
            }
        }
    }
    None
}

fn map_language_patch_destination(
    rel: &Path,
    mode: &str,
    target_text_lang: Option<&str>,
    target_voice_canonical: Option<&str>,
) -> Result<PathBuf, PatchError> {
    let clean = resolve_safe_relative_path(&path_to_slash(rel))?;
    let slash = path_to_slash(&clean);
    let lower = slash.to_ascii_lowercase();

    // Already rooted at StarRail_Data/
    if lower.starts_with("starrail_data/") {
        return Ok(clean);
    }
    // Rooted at Persistent/ or StreamingAssets/
    if lower.starts_with("persistent/") || lower.starts_with("streamingassets/") {
        return Ok(PathBuf::from("StarRail_Data").join(clean));
    }
    // Rooted at Audio/ or AudioPackage/
    if lower.starts_with("audio/") {
        return Ok(PathBuf::from("StarRail_Data/Persistent").join(clean));
    }
    if lower.starts_with("audiopackage/") {
        return Ok(PathBuf::from("StarRail_Data/Persistent/Audio").join(clean));
    }
    // Rooted at DesignData/
    if lower.starts_with("designdata/") {
        return Ok(PathBuf::from("StarRail_Data/Persistent").join(clean));
    }

    // Check if first segment is a voice pack folder (Japanese / English(US) / Chinese / Korean)
    if let Some(first) = clean.components().next() {
        let seg = first.as_os_str().to_string_lossy().to_ascii_lowercase();
        for (_code, _canonical, aliases) in KNOWN_VOICE_PACKS {
            if aliases.iter().any(|a| a.to_ascii_lowercase() == seg) {
                return Ok(
                    PathBuf::from("StarRail_Data/Persistent/Audio/AudioPackage/Windows")
                        .join(clean),
                );
            }
        }
        // Check if first segment is a DesignData text language code (`jp`, `en`, `cn`, `kr`, ...)
        if KNOWN_TEXT_LANG_CODES.contains(&seg.as_str()) {
            return Ok(PathBuf::from("StarRail_Data/Persistent/DesignData/Windows").join(clean));
        }
    }

    // Fallback based on explicit mode or file extension
    if mode == "voice_pack" || lower.ends_with(".pck") || lower.ends_with(".bnk") {
        let lang_dir = target_voice_canonical.unwrap_or("Japanese");
        return Ok(
            PathBuf::from("StarRail_Data/Persistent/Audio/AudioPackage/Windows")
                .join(lang_dir)
                .join(clean),
        );
    }

    let text_code = target_text_lang.unwrap_or("jp");
    Ok(PathBuf::from("StarRail_Data/Persistent/DesignData/Windows")
        .join(text_code)
        .join(clean))
}

pub fn apply_language_patch(
    game_dir: &Path,
    backup_base: &Path,
    patch_source: &Path,
    options: &ApplyLanguagePatchOptions,
    on_progress: Option<PatchProgressCallback>,
) -> Result<LanguagePatchResult, PatchError> {
    if !patch_source.exists() {
        return Err(PatchError::SourceNotFound(
            patch_source.to_string_lossy().to_string(),
        ));
    }

    let source_name = patch_source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("language-patch");

    let progress = ProgressThrottle::new(on_progress);
    let stage_root = game_dir.join(format!(".bassaps_lang_stage_{}", Uuid::new_v4()));
    fs::create_dir_all(&stage_root)?;

    let extracted_from_archive = !patch_source.is_dir();
    let extracted_root = if !extracted_from_archive {
        patch_source.to_path_buf()
    } else {
        let lower = source_name.to_ascii_lowercase();
        let ex_dir = stage_root.join("extracted");
        if lower.ends_with(".zip") {
            extract_zip_to_dir(patch_source, &ex_dir, &progress)?;
        } else if lower.ends_with(".7z") {
            extract_7z_to_dir(patch_source, &ex_dir, &progress)?;
        } else {
            let _ = fs::remove_dir_all(&stage_root);
            return Err(PatchError::UnsupportedFormat(
                "Language patch must be a .zip, .7z archive, or folder".into(),
            ));
        }
        ex_dir
    };

    let all_rel = walk_files(&extracted_root)?;

    // Check if the language pack is actually an HDiff/LDiff voice delta pack!
    let has_diff_files = all_rel.iter().any(|p| {
        let l = path_to_slash(p).to_ascii_lowercase();
        l == "hdifffiles.txt"
            || l == "ldifffiles.txt"
            || l.ends_with(".hdiff")
            || l.ends_with(".ldiff")
    });

    if has_diff_files {
        let patch_res = apply_extracted_patch_tree(
            game_dir,
            backup_base,
            &extracted_root,
            &stage_root,
            source_name,
            "hdiff_voice_pack",
            extracted_from_archive,
            &ApplyPatchOptions {
                create_backup: options.create_backup,
                verify_md5: true,
                cleanup_delete_files: true,
                ..ApplyPatchOptions::default()
            },
            &progress,
        );
        let _ = fs::remove_dir_all(&stage_root);
        let res = patch_res?;

        let inferred_voice = options
            .target_language
            .as_deref()
            .and_then(|t| normalize_audio_language(t).ok().map(|(_, c)| c))
            .or_else(|| infer_voice_lang_from_paths(source_name, &all_rel));

        if let Some(canonical) = inferred_voice {
            let _ = ensure_audio_launcher_record(game_dir, canonical);
            if options.activate_audio_language {
                let _ = set_game_audio_language(game_dir, backup_base, canonical);
            }
        }

        return Ok(LanguagePatchResult {
            mode_applied: "hdiff_voice_pack".to_string(),
            files_installed: res.files_added,
            files_patched: res.files_patched,
            backup_id: res.backup_id,
            active_audio_lang: read_active_audio_lang(game_dir),
            warnings: res.warnings,
        });
    }

    let target_text_lang = options
        .target_language
        .as_deref()
        .and_then(|t| normalize_text_language(t).ok());
    let target_voice_canonical = options
        .target_language
        .as_deref()
        .and_then(|t| normalize_audio_language(t).ok().map(|(_, c)| c))
        .or_else(|| infer_voice_lang_from_paths(source_name, &all_rel));

    let mut backup = if options.create_backup {
        Some(BackupSession::new(
            backup_base,
            "lang",
            source_name,
            game_dir,
        )?)
    } else {
        None
    };

    let total = all_rel.len().max(1);
    let mut installed = 0usize;
    let mut touched_audio = false;
    let mut touched_design = false;
    let mut seen_dests = BTreeSet::new();

    for (idx, rel) in all_rel.iter().enumerate() {
        let dest_rel = map_language_patch_destination(
            rel,
            &options.mode,
            target_text_lang.as_deref(),
            target_voice_canonical,
        )?;
        let dest_key = path_to_slash(&dest_rel);
        let dest_lower = dest_key.to_ascii_lowercase();
        if dest_lower.contains("/audio/") || dest_lower.contains("audiopackage") {
            touched_audio = true;
        }
        if dest_lower.contains("designdata") {
            touched_design = true;
        }
        seen_dests.insert(dest_key.clone());

        if let Some(b) = backup.as_mut() {
            b.record_before_write(game_dir, &dest_rel)?;
        }

        commit_file_to_dest(
            &extracted_root.join(rel),
            &game_dir.join(&dest_rel),
            &stage_root,
            extracted_from_archive,
        )?;
        installed += 1;

        let pct = 40 + ((idx + 1).saturating_mul(55) / total).min(55) as u8;
        progress.emit(PatchProgressEvent {
            stage: "installing_language".to_string(),
            current: idx + 1,
            total,
            percent: pct,
            current_file: Some(dest_key),
            message: format!("Installing language assets ({}/{})", idx + 1, total),
        });
    }

    let _ = fs::remove_dir_all(&stage_root);

    let backup_id = if let Some(b) = backup {
        b.finalize()?
    } else {
        None
    };

    if touched_audio {
        if let Some(canonical) = target_voice_canonical {
            let _ = ensure_audio_launcher_record(game_dir, canonical);
            if options.activate_audio_language {
                let _ = set_game_audio_language(game_dir, backup_base, canonical);
            }
        }
    }

    progress.emit_force(PatchProgressEvent {
        stage: "done".to_string(),
        current: installed,
        total: installed,
        percent: 100,
        current_file: None,
        message: format!("Installed {installed} language patch files"),
    });

    let mode_applied = if touched_audio && touched_design {
        "combined_language_pack"
    } else if touched_audio {
        "voice_pack"
    } else {
        "design_data_patch"
    };

    Ok(LanguagePatchResult {
        mode_applied: mode_applied.to_string(),
        files_installed: installed,
        files_patched: 0,
        backup_id,
        active_audio_lang: read_active_audio_lang(game_dir),
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::patcher::restore_backup;
    use std::fs::File;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn inspects_and_switches_game_audio_language() {
        let tmp = TempDir::new().unwrap();
        let game_dir = tmp.path().join("game");
        let backup_dir = tmp.path().join("backups");

        fs::create_dir_all(
            game_dir.join("StarRail_Data/Persistent/Audio/AudioPackage/Windows/Japanese"),
        )
        .unwrap();
        fs::write(
            game_dir.join("StarRail_Data/Persistent/Audio/AudioPackage/Windows/Japanese/v1.pck"),
            b"jp-voice",
        )
        .unwrap();
        fs::create_dir_all(game_dir.join("StarRail_Data/Persistent/DesignData/Windows/jp"))
            .unwrap();
        fs::write(
            game_dir.join("StarRail_Data/Persistent/DesignData/Windows/jp/text.bytes"),
            b"jp-text",
        )
        .unwrap();
        fs::write(
            game_dir
                .join("StarRail_Data/Persistent/Audio/AudioPackage/Windows/AudioLangRedord.txt"),
            r#"{"AudioLang":"Japanese"}"#,
        )
        .unwrap();
        fs::write(
            game_dir.join("StarRail_Data/Persistent/AudioLaucherRecord.txt"),
            "Japanese\r\n",
        )
        .unwrap();

        let status = inspect_game_languages(&game_dir, &backup_dir);
        assert_eq!(status.active_audio_lang.as_deref(), Some("Japanese"));
        let jp = status
            .voice_packs
            .iter()
            .find(|v| v.code == "jp")
            .expect("jp voice pack entry");
        assert!(jp.installed && jp.active);
        // Must count each physical folder once even on case-insensitive Windows NTFS
        assert_eq!(jp.file_count, 1);
        assert_eq!(jp.total_bytes, 8);
        assert!(status.design_data_langs.iter().any(|d| d.code == "jp"));

        let updated = set_game_audio_language(&game_dir, &backup_dir, "en").unwrap();
        assert_eq!(updated.active_audio_lang.as_deref(), Some("English"));
        assert!(updated.registered_audio_langs.contains(&"English".to_string()));
        assert!(updated
            .registered_audio_langs
            .contains(&"Japanese".to_string()));
    }

    #[test]
    fn installs_design_data_language_zip_and_rolls_back() {
        let tmp = TempDir::new().unwrap();
        let game_dir = tmp.path().join("game");
        let backup_dir = tmp.path().join("backups");

        let existing =
            game_dir.join("StarRail_Data/Persistent/DesignData/Windows/jp/textmap.bytes");
        fs::create_dir_all(existing.parent().unwrap()).unwrap();
        fs::write(&existing, b"ORIGINAL-JP").unwrap();

        let zip_path = tmp.path().join("jp_text_patch.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("textmap.bytes", opts).unwrap();
            zw.write_all(b"PATCHED-JP-v2").unwrap();
            zw.start_file("extra_jp.bytes", opts).unwrap();
            zw.write_all(b"NEW-JP-FILE").unwrap();
            zw.finish().unwrap();
        }

        let res = apply_language_patch(
            &game_dir,
            &backup_dir,
            &zip_path,
            &ApplyLanguagePatchOptions {
                target_language: Some("jp".to_string()),
                mode: "design_data".to_string(),
                create_backup: true,
                activate_audio_language: false,
            },
            None,
        )
        .unwrap();
        assert_eq!(res.files_installed, 2);
        assert_eq!(res.mode_applied, "design_data_patch");
        let bid = res.backup_id.expect("backup created");

        assert_eq!(fs::read(&existing).unwrap(), b"PATCHED-JP-v2");
        assert!(game_dir
            .join("StarRail_Data/Persistent/DesignData/Windows/jp/extra_jp.bytes")
            .is_file());

        // Rollback
        let rolled = restore_backup(&backup_dir, &bid, &game_dir).unwrap();
        assert_eq!(rolled.restored_files, 1);
        assert_eq!(rolled.removed_added_files, 1);
        assert_eq!(fs::read(&existing).unwrap(), b"ORIGINAL-JP");
        assert!(!game_dir
            .join("StarRail_Data/Persistent/DesignData/Windows/jp/extra_jp.bytes")
            .exists());
    }
}
