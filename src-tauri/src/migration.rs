//! 应用标识改名后的 `%APPDATA%` 数据目录单次幂等迁移（Issue #40 / Mutual Go）。
//!
//! - 旧目录：`%APPDATA%\com.mtgacoach.tracker`（历史标识）；
//! - 新目录：由 Tauri `app_data_dir()` 给出（新标识 `com.mtgatracker.app`）；
//! - 策略：目标非空 → 跳过；旧目录存在且目标为空 → 先 `rename`，失败（跨卷/占用/权限）
//!   回退递归 `copy`；**任何情况下都不删除旧目录**（保守，便于用户恢复）；
//! - 纯函数化决策 + 注入路径，单测不触碰真实 `%APPDATA%`；
//! - 日志在 `init_logging` 之后由 `log_migration_outcome` 输出（避免订阅器未就绪）。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tracing::{info, warn};

/// 历史应用标识（迁移来源）。
pub const LEGACY_APP_IDENTIFIER: &str = "com.mtgacoach.tracker";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MigrationOutcome {
    /// 没有旧目录（全新安装）。
    NoLegacy,
    /// 新目录已存在且非空（已迁移过），不覆盖。
    AlreadyMigrated,
    /// `rename` 成功（同卷）。
    Migrated,
    /// `rename` 失败，递归 copy 成功；旧目录保留。
    Copied { source: PathBuf, target: PathBuf },
    /// 迁移失败（rename + copy 均失败）；旧目录保留。
    Failed(String),
}

/// 旧数据目录（仅 Windows 有 `%APPDATA%`；其他平台返回 None）。
pub fn legacy_app_data_dir() -> Option<PathBuf> {
    let base = std::env::var("APPDATA").ok()?;
    if base.trim().is_empty() {
        return None;
    }
    Some(PathBuf::from(base).join(LEGACY_APP_IDENTIFIER))
}

/// 启动入口：计算旧目录并迁移到 `target`（调用方应在 DB/日志初始化前执行）。
pub fn migrate_legacy_app_data(target: &Path) -> MigrationOutcome {
    match legacy_app_data_dir() {
        Some(source) => migrate_dirs(&source, target),
        None => MigrationOutcome::NoLegacy,
    }
}

/// 可测试的迁移决策：source → target。
pub fn migrate_dirs(source: &Path, target: &Path) -> MigrationOutcome {
    if source == target {
        return MigrationOutcome::AlreadyMigrated;
    }
    if !source.exists() {
        return MigrationOutcome::NoLegacy;
    }
    if is_non_empty_dir(target) {
        return MigrationOutcome::AlreadyMigrated;
    }
    if fs::rename(source, target).is_ok() {
        return MigrationOutcome::Migrated;
    }
    match copy_dir_all(source, target) {
        Ok(()) => MigrationOutcome::Copied {
            source: source.to_path_buf(),
            target: target.to_path_buf(),
        },
        Err(err) => MigrationOutcome::Failed(format!(
            "rename and copy both failed (source={}, target={}): {err}",
            source.display(),
            target.display()
        )),
    }
}

/// 迁移结果日志（必须在 `init_logging` 之后调用）。
pub fn log_migration_outcome(outcome: &MigrationOutcome) {
    match outcome {
        MigrationOutcome::NoLegacy => info!("app data migration: no legacy dir"),
        MigrationOutcome::AlreadyMigrated => {
            info!("app data migration: target already present (skip)")
        }
        MigrationOutcome::Migrated => info!("app data migration: renamed legacy dir"),
        MigrationOutcome::Copied { source, target } => info!(
            source = %source.display(),
            target = %target.display(),
            "app data migration: copied legacy dir (rename fallback); legacy dir preserved"
        ),
        MigrationOutcome::Failed(error) => warn!(
            error = %error,
            "app data migration failed; legacy dir preserved"
        ),
    }
}

fn is_non_empty_dir(path: &Path) -> bool {
    fs::read_dir(path)
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false)
}

fn copy_dir_all(source: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &destination)?;
        } else {
            fs::copy(entry.path(), &destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试临时目录隔离到 `src-tauri/target/tmp/tests`（不依赖系统 %TEMP%）。
    fn migration_tempdir() -> tempfile::TempDir {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join("tests");
        fs::create_dir_all(&root).expect("create target/tmp/tests");
        tempfile::Builder::new()
            .tempdir_in(root)
            .expect("create tempdir in target/tmp")
    }

    fn write_file(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("mkdir");
        }
        fs::write(path, content).expect("write");
    }

    #[test]
    fn no_legacy_when_source_missing() {
        let tmp = migration_tempdir();
        let outcome = migrate_dirs(&tmp.path().join("missing"), &tmp.path().join("new"));
        assert_eq!(outcome, MigrationOutcome::NoLegacy);
    }

    #[test]
    fn skips_when_target_non_empty() {
        let tmp = migration_tempdir();
        let source = tmp.path().join("old");
        let target = tmp.path().join("new");
        write_file(&source.join("db.sqlite"), "old");
        write_file(&target.join("db.sqlite"), "newer");
        let outcome = migrate_dirs(&source, &target);
        assert_eq!(outcome, MigrationOutcome::AlreadyMigrated);
        assert_eq!(
            fs::read_to_string(target.join("db.sqlite")).expect("read"),
            "newer"
        );
        assert!(source.exists(), "legacy dir must be preserved");
    }

    #[test]
    fn migrates_or_copies_nested_tree() {
        let tmp = migration_tempdir();
        let source = tmp.path().join("old");
        let target = tmp.path().join("new");
        write_file(&source.join("mtga_tracker.sqlite"), "db");
        write_file(&source.join("cache").join("images").join("card.webp"), "img");

        let outcome = migrate_dirs(&source, &target);
        assert!(
            matches!(
                outcome,
                MigrationOutcome::Migrated | MigrationOutcome::Copied { .. }
            ),
            "unexpected outcome: {outcome:?}"
        );
        assert_eq!(
            fs::read_to_string(target.join("mtga_tracker.sqlite")).expect("db"),
            "db"
        );
        assert_eq!(
            fs::read_to_string(target.join("cache").join("images").join("card.webp"))
                .expect("img"),
            "img"
        );
        if matches!(outcome, MigrationOutcome::Migrated) {
            assert!(!source.exists(), "rename should remove source");
        } else {
            assert!(source.exists(), "copy fallback must preserve source");
        }
    }

    #[test]
    fn empty_target_is_not_treated_as_migrated() {
        let tmp = migration_tempdir();
        let source = tmp.path().join("old");
        let target = tmp.path().join("new");
        write_file(&source.join("db.sqlite"), "db");
        fs::create_dir_all(&target).expect("empty target");

        let outcome = migrate_dirs(&source, &target);
        assert!(
            matches!(
                outcome,
                MigrationOutcome::Migrated | MigrationOutcome::Copied { .. }
            ),
            "unexpected outcome: {outcome:?}"
        );
        assert!(target.join("db.sqlite").exists());
    }

    #[test]
    fn failed_when_rename_and_copy_both_fail() {
        let tmp = migration_tempdir();
        let source = tmp.path().join("old");
        write_file(&source.join("db.sqlite"), "db");
        // 以普通文件作为 target 的父目录，rename/copy 都会失败。
        let blocker = tmp.path().join("blocker");
        fs::write(&blocker, "not a dir").expect("blocker file");
        let target = blocker.join("new");

        let outcome = migrate_dirs(&source, &target);
        assert!(
            matches!(outcome, MigrationOutcome::Failed(_)),
            "unexpected outcome: {outcome:?}"
        );
        assert!(source.exists(), "legacy dir must be preserved on failure");
    }
}
