// USD 符合性待核：未过契约 §21 三闸
//! 是什么：鸿蒙同构取数的双列口径表（条目 #37）——同一场景、同一批指标，Windows 一列、鸿蒙一列。
//! 参数和返回：`BenchMetric`（指标键 / 名 / 单位 / 两列数值 / 备注）；`BenchTable`；`to_markdown()`。
//! 一般用法：Windows 列由本机探针填真数；鸿蒙列在没有设备 / NDK 时留 `None`（标 ◐），取数命令见
//!   [`OHOS_FETCH_CMD`]。两列口径必须一致：同场景、同分辨率、同样本数、同预算，不许一列估一列测。
//! 用在案例：demo_ohos 与 Windows 侧 `fps_probe` 同口径的性能对照
//! 公式：无（本模块只做数据组织与排版，不计时；数字一律来自探针，不在代码里编）。
//! 符号：windows = 本机参考机 A 列；ohos = 鸿蒙设备列；None = 缺数（◐），不是 0。
//! 核心思想：先把「要对哪些指标、两列怎么并排」定成可编译的数据结构；鸿蒙真数等设备 / NDK 齐备后
//!   按同一入口回填，占位期绝不填估算值冒充实测。

/// 鸿蒙真机目标三元组（aarch64）。
pub const OHOS_TARGET_AARCH64: &str = "aarch64-unknown-linux-ohos";
/// 鸿蒙模拟器 / 预览器目标三元组（x86_64）。
pub const OHOS_TARGET_X86_64: &str = "x86_64-unknown-linux-ohos";

/// 鸿蒙侧取数命令（DevEco / NDK 环境齐备后，在仓库根执行）。
///
/// 1. `tools/build-ohos.ps1 -Arch aarch64 -Profile release` 编出 `libgeom23_demo_ohos.so`；
/// 2. 推到设备后用 `hdc shell` 跑同一场景探针，按 TSV 回灌 `BenchMetric::ohos`。
///    （`hdc` 包名 / 探针入口随 ArkTS 壳工程确定，回填时把 `<bundle>` 换成实际bundle名。）
pub const OHOS_FETCH_CMD: &str =
    "tools/build-ohos.ps1 -Arch aarch64 -Profile release && hdc shell <bundle> --bench <scene> --format tsv";

/// 一条指标的两列测量值。两列独立为 `Option<f32>`：取不到就是 `None`，展示写 ◐，不许退化成 0。
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BenchMetric {
    /// 指标机器键（回灌用，不改）。
    pub key: &'static str,
    /// 指标显示名。
    pub label: &'static str,
    /// 单位（如 `ms`、`fps`、`samples`）。
    pub unit: &'static str,
    /// Windows 列真数（`None` = 本机也没测到）。
    pub windows: Option<f32>,
    /// 鸿蒙列真数（`None` = 缺设备 / NDK，标 ◐）。
    pub ohos: Option<f32>,
    /// 备注（口径 / 阻塞原因）。
    pub note: &'static str,
}

impl BenchMetric {
    /// 新建一条两列都空的指标。
    pub const fn new(key: &'static str, label: &'static str, unit: &'static str, note: &'static str) -> Self {
        Self {
            key,
            label,
            unit,
            windows: None,
            ohos: None,
            note,
        }
    }
}

/// 一张同构对照表。
#[derive(Clone, PartialEq, Debug)]
pub struct BenchTable {
    /// 场景名（两列必须是同一个场景）。
    pub scene: &'static str,
    /// Windows 列主机说明（机型 / 后端）。
    pub windows_host: &'static str,
    /// 鸿蒙列主机说明（机型 / 系统；占位期写缺什么）。
    pub ohos_host: &'static str,
    rows: Vec<BenchMetric>,
}

impl BenchTable {
    /// 建一张空表。
    pub fn new(scene: &'static str, windows_host: &'static str, ohos_host: &'static str) -> Self {
        Self {
            scene,
            windows_host,
            ohos_host,
            rows: Vec::new(),
        }
    }

    /// 追加一条指标。
    pub fn add(&mut self, metric: BenchMetric) -> &mut Self {
        self.rows.push(metric);
        self
    }

    /// 按键回填 Windows 真数。
    pub fn set_windows(&mut self, key: &str, value: f32) {
        if let Some(m) = self.rows.iter_mut().find(|m| m.key == key) {
            m.windows = Some(value);
        }
    }

    /// 按键回填鸿蒙真数（设备 / NDK 齐备后调）。
    pub fn set_ohos(&mut self, key: &str, value: f32) {
        if let Some(m) = self.rows.iter_mut().find(|m| m.key == key) {
            m.ohos = Some(value);
        }
    }

    /// 全部指标行（只读）。
    pub fn rows(&self) -> &[BenchMetric] {
        &self.rows
    }

    /// 鸿蒙列是否全空（全空 = 整张表鸿蒙侧标 ◐）。
    pub fn ohos_all_blank(&self) -> bool {
        self.rows.iter().all(|m| m.ohos.is_none())
    }

    /// 排成 Markdown 两列：Windows 真数 / 鸿蒙 ◐。缺数写 `◐`（不是 0、不是 —）。
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# 同构对照：{}\n\n", self.scene));
        out.push_str(&format!("- Windows：{}\n", self.windows_host));
        out.push_str(&format!("- 鸿蒙：{}\n", self.ohos_host));
        out.push_str(&format!("- 鸿蒙取数命令：`{}`\n\n", OHOS_FETCH_CMD));
        out.push_str("| 指标 | 单位 | Windows | 鸿蒙 | 备注 |\n");
        out.push_str("| --- | --- | --- | --- | --- |\n");
        for m in &self.rows {
            let w = match m.windows {
                Some(v) => format!("{v:.3}"),
                None => "◐".to_string(),
            };
            let o = match m.ohos {
                Some(v) => format!("{v:.3}"),
                None => "◐".to_string(),
            };
            out.push_str(&format!("| {} | {} | {} | {} | {} |\n", m.label, m.unit, w, o, m.note));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_table() -> BenchTable {
        let mut t = BenchTable::new(
            "hello_window 同构场景",
            "参考机 A：Ryzen 7 255 / Radeon 780M / Win11",
            "缺鸿蒙设备与 NDK（◐）",
        );
        t.add(BenchMetric::new(
            "frame_ms",
            "单帧耗时",
            "ms",
            "同分辨率同预算",
        ));
        t.add(BenchMetric::new(
            "fps",
            "帧率",
            "fps",
            "同 present 模式",
        ));
        t
    }

    #[test]
    fn windows_fills_and_ohos_stays_blank() {
        let mut t = sample_table();
        t.set_windows("frame_ms", 12.5);
        assert_eq!(t.rows()[0].windows, Some(12.5));
        assert!(t.ohos_all_blank());
        assert_eq!(t.rows()[0].ohos, None);
    }

    #[test]
    fn markdown_has_both_columns_and_blank_marker() {
        let t = sample_table();
        let md = t.to_markdown();
        assert!(md.contains("| 指标 | 单位 | Windows | 鸿蒙 |"));
        assert!(md.contains("◐"));
        assert!(md.contains("hello_window 同构场景"));
        assert!(md.contains(OHOS_FETCH_CMD));
    }

    #[test]
    fn ohos_backfill_works() {
        let mut t = sample_table();
        t.set_ohos("fps", 55.0);
        assert!(!t.ohos_all_blank());
        assert_eq!(t.rows()[1].ohos, Some(55.0));
    }
}
