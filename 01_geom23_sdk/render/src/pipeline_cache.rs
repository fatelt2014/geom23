// USD 符合性待核：未过契约 §21 三闸
//! 是什么：PSO 管线缓存的落盘读写（台账 #11）。
//! 参数和返回：[`PipelineCacheFile`] 负责缓存二进制的目录定位、读回与写回。
//! 一般用法：视口装配时 `load()` 把历史 PSO 产物带进 Vulkan 缓存；释放 / 退出前 `save()`。
//! 用在案例：3D 案例 的 GPU(Vulkan) 档二次启动冷启动复用。

use std::fs;
use std::path::{Path, PathBuf};

/// 缓存文件名（PSO 缓存二进制，不跨驱动 / 不跨 API 版本保证有效）。
const CACHE_FILE: &str = "pso_cache.bin";

/// 一份落盘的 PSO 缓存：目录 + 文件路径。
///
/// 目录解析顺序：环境变量 `GEOM23_CACHE_DIR` > 工作目录下 `geom23_cache/`。
/// 选环境变量优先是为了让探针 / 案例把缓存指到可写目录（受控环境下 cwd 可能只读）。
pub struct PipelineCacheFile {
    dir: PathBuf,
}

impl PipelineCacheFile {
    /// 是什么：定位缓存目录（不存在就建）。
    /// 参数：无。
    /// 返回：`Self`；目录建不出来时回落到 cwd 下的默认目录（不阻塞出图）。
    /// 用在哪：视口装配点。
    pub fn open() -> Self {
        let dir = std::env::var_os("GEOM23_CACHE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("geom23_cache"));
        let _ = fs::create_dir_all(&dir);
        Self { dir }
    }

    /// 是什么：用指定目录构造（测试与受控装配用）。
    /// 参数：`dir` 缓存目录路径。
    /// 返回：`Self`。
    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// 缓存文件完整路径。
    pub fn path(&self) -> PathBuf {
        self.dir.join(CACHE_FILE)
    }

    /// 是什么：读回上次落盘的缓存字节。
    /// 参数：无。
    /// 返回：文件内容；文件缺失 / 读取失败 / 为空都给空 `Vec`（首启 = 全新攒）。
    /// 用在哪：装配 `VkPipelineCache` 时作为 `initial_data` 并进。
    pub fn load(&self) -> Vec<u8> {
        let Ok(bytes) = fs::read(self.path()) else {
            return Vec::new();
        };
        if bytes.is_empty() {
            return Vec::new();
        }
        bytes
    }

    /// 是什么：把当前缓存二进制写回文件。
    /// 参数：`bytes` 由 `Presenter::cache_dump()` 导出的字节；空表直接跳过（不写空文件）。
    /// 返回：`Ok` 已写回；失败不抛——落盘是优化，写不回去不影响本帧出图。
    /// 用在哪：链路释放 / 进程退出前。
    pub fn save(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Some(parent) = self.path().parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(self.path(), bytes);
    }

    /// 是什么：缓存文件是否存在且非空。
    /// 参数：无。
    /// 返回：`true` = 二次启动能命中历史 PSO。
    pub fn has_cache(&self) -> bool {
        Path::new(&self.path()).is_file() && self.path().metadata().map(|m| m.len() > 0).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 空目录：读回为空；写回再读回字节一致；重复保存不报错。
    #[test]
    fn round_trip_through_temp_dir() {
        let tmp = std::env::temp_dir().join(format!("geom23_pso_{}", std::process::id()));
        let file = PipelineCacheFile::with_dir(&tmp);
        assert!(file.load().is_empty());

        let blob = [1u8, 2, 3, 4, 42, 255];
        file.save(&blob);
        assert!(file.has_cache());
        assert_eq!(file.load(), blob);

        // 覆盖写回：新字节替换旧字节。
        file.save(&[9, 9]);
        assert_eq!(file.load(), [9, 9]);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// 空字节不写文件：`has_cache` 保持 false。
    #[test]
    fn empty_save_does_not_create_file() {
        let tmp = std::env::temp_dir().join(format!("geom23_pso_empty_{}", std::process::id()));
        let file = PipelineCacheFile::with_dir(&tmp);
        file.save(&[]);
        assert!(!file.has_cache());
        let _ = fs::remove_dir_all(&tmp);
    }
}
