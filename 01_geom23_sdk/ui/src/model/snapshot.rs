// USD 符合性待核：未过契约 §21 三闸
//! 是什么：带版本号的只读快照。
//! 参数和返回：Version(u64)；Snapshot 的 version/get/map。
//! 一般用法：渲染阶段只读快照，不持有可变借用。
//! 用在案例：暂无

use core::fmt;

/// 模型版本号。只在帧末推进，一帧最多 +1。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Version(u64);

impl Version {
    /// 初始版本。第一帧的 `FrameMemo` 与它比较，因此第一帧必然发生变化。
    pub const ZERO: Version = Version(0);

    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    /// 推进一版。**不要**按命令逐条调用，只在提交点调一次。
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

impl fmt::Debug for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

/// 只读视图 + 它所属的版本。
///
/// 生命周期 `'a` 不是装饰：它让「快照不能活得比模型久」由编译器保证，
/// 也让调用方没法把快照缓存到下一帧而不自觉。
#[derive(Clone, Copy)]
pub struct Snapshot<'a, T> {
    data: &'a T,
    version: Version,
}

impl<'a, T> Snapshot<'a, T> {
    pub const fn new(data: &'a T, version: Version) -> Self {
        Self { data, version }
    }

    pub const fn version(&self) -> Version {
        self.version
    }

    pub const fn get(&self) -> &'a T {
        self.data
    }

    /// 把快照收窄到子字段，版本保持不变。
    ///
    /// 用途：面板只需要文档的一小块（比如只看图层面板那部分），
    /// 拿子快照比传整个 `Snapshot<Document>` 更能表达「我只读这些」。
    pub fn map<U>(&self, f: impl FnOnce(&'a T) -> &'a U) -> Snapshot<'a, U> {
        Snapshot {
            data: f(self.data),
            version: self.version,
        }
    }
}

impl<T> fmt::Debug for Snapshot<'_, T>
where
    T: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Snapshot")
            .field("version", &self.version)
            .field("data", self.data)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Doc {
        name: String,
        count: u32,
    }

    #[test]
    fn version_advances_by_one_and_is_ordered() {
        let v = Version::ZERO;
        assert_eq!(v.next().get(), 1);
        assert!(v.next() > v);
        assert_eq!(Version::new(7).to_string(), "v7");
    }

    #[test]
    fn snapshot_never_copies_the_data() {
        let doc = Doc {
            name: "工程".into(),
            count: 3,
        };
        let snap = Snapshot::new(&doc, Version::new(9));
        assert_eq!(snap.version(), Version::new(9));
        // 同一个地址：快照是视图，不是副本。
        assert!(core::ptr::eq(snap.get(), &doc));
        assert_eq!(snap.get().count, 3);
    }

    #[test]
    fn map_narrows_scope_and_keeps_version() {
        let doc = Doc {
            name: "工程".into(),
            count: 3,
        };
        let snap = Snapshot::new(&doc, Version::new(4));
        let name = snap.map(|d| &d.name);
        assert_eq!(name.get(), "工程");
        assert_eq!(name.version(), snap.version());
    }
}
