// USD 符合性待核：未过契约 §21 三闸
//! 是什么：USD 规范 §25.5 解析上限（`Limits`）——所有上限的唯一出处（J25）。
//! 参数和返回：`Limits` 结构与 `Default`（规范值）。
//! 一般用法：解析器与加载器的硬上限一律取这里，模块内出现字面量即缺陷（J25）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§25.5（Limits 字段）与 J25。

/// 解析器与加载器的硬上限。数值按「正常人不会这么写、攻击者一定会这么写」取（§25.5）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// 单个文件字节数：512 MB。超过直接拒绝，不流式试读。
    pub file_bytes: u64,
    /// 组合弧深度：64（A→B→C…），超限 Fatal，防爆栈。
    pub composition_depth: u32,
    /// prim 层级深度：1024。
    pub prim_depth: u32,
    /// prim 总数：2e6。
    pub prims: usize,
    /// 单 prim 属性数：4096。
    pub props_per_prim: usize,
    /// 单数组元素数：16_777_216。
    pub array_len: usize,
    /// 单字符串字节数：1 MB（`documentation` 也可能被塞爆）。
    pub string_bytes: usize,
    /// 单属性时间采样数：1e6。
    pub time_samples: usize,
    /// 材质图深度：32。
    pub graph_depth: u32,
    /// 材质图节点数：4096。
    pub graph_nodes: usize,
    /// usdz 条目数：65_536。
    pub zip_entries: usize,
    /// usdz 压缩比上限：100:1（防 zip bomb）。
    pub zip_ratio: u32,
    /// 路径字节数：1024，且不许含 `..`、盘符、UNC、URL scheme。
    pub path_bytes: usize,
    /// 单张贴图像素数：268_435_456（16k × 16k）。
    pub texture_pixels: u64,
    /// 诊断条数：1e5，超出折叠成一条汇总。
    pub diagnostics: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 512 * 1024 * 1024,
            composition_depth: 64,
            prim_depth: 1024,
            prims: 2_000_000,
            props_per_prim: 4096,
            array_len: 16_777_216,
            string_bytes: 1024 * 1024,
            time_samples: 1_000_000,
            graph_depth: 32,
            graph_nodes: 4096,
            zip_entries: 65_536,
            zip_ratio: 100,
            path_bytes: 1024,
            texture_pixels: 268_435_456,
            diagnostics: 100_000,
        }
    }
}

impl Limits {
    /// 规范默认值常量，便于 `const` 上下文引用。
    pub const DEFAULT: Self = Self {
        file_bytes: 512 * 1024 * 1024,
        composition_depth: 64,
        prim_depth: 1024,
        prims: 2_000_000,
        props_per_prim: 4096,
        array_len: 16_777_216,
        string_bytes: 1024 * 1024,
        time_samples: 1_000_000,
        graph_depth: 32,
        graph_nodes: 4096,
        zip_entries: 65_536,
        zip_ratio: 100,
        path_bytes: 1024,
        texture_pixels: 268_435_456,
        diagnostics: 100_000,
    };
}

impl Limits {
    /// 25.5.1 文件大小上限。
    pub fn check_file_bytes(&self, bytes: u64) -> Result<(), &'static str> {
        if bytes > self.file_bytes {
            Err("usd.err.security.limit: file exceeds file_bytes")
        } else {
            Ok(())
        }
    }

    /// 25.5.2 组合弧深度上限（超限 Fatal）。
    pub fn check_composition_depth(&self, depth: u32) -> Result<(), &'static str> {
        if depth > self.composition_depth {
            Err("usd.err.composition.depth: composition depth exceeded")
        } else {
            Ok(())
        }
    }

    /// 25.5.3 数组元素上限（声明长度与实际长度不一致直接 Fatal，由调用方再查）。
    pub fn check_array_len(&self, len: usize) -> Result<(), &'static str> {
        if len > self.array_len {
            Err("usd.err.security.limit: array length exceeds array_len")
        } else {
            Ok(())
        }
    }

    /// 25.5.3 字符串上限。
    pub fn check_string_bytes(&self, bytes: usize) -> Result<(), &'static str> {
        if bytes > self.string_bytes {
            Err("usd.err.security.limit: string exceeds string_bytes")
        } else {
            Ok(())
        }
    }

    /// 25.5.3 prim 属性数上限。
    pub fn check_props_per_prim(&self, count: usize) -> Result<(), &'static str> {
        if count > self.props_per_prim {
            Err("usd.err.security.limit: too many properties on prim")
        } else {
            Ok(())
        }
    }

    /// 25.5.3 prim 总数 / 25.5.4 时间采样数上限。
    pub fn check_prims(&self, count: usize) -> Result<(), &'static str> {
        if count > self.prims {
            Err("usd.err.security.limit: prim count exceeds prims")
        } else {
            Ok(())
        }
    }

    /// 25.5.4 单属性时间采样条数上限。
    pub fn check_time_samples(&self, count: usize) -> Result<(), &'static str> {
        if count > self.time_samples {
            Err("usd.err.security.value: time sample count exceeds time_samples")
        } else {
            Ok(())
        }
    }

    /// 25.5.9 材质图深度 / 节点数上限。
    pub fn check_graph(&self, depth: u32, nodes: usize) -> Result<(), &'static str> {
        if depth > self.graph_depth || nodes > self.graph_nodes {
            Err("usd.warn.graph.unsupported: graph exceeds depth/node limits")
        } else {
            Ok(())
        }
    }

    /// 25.5.7 / 路径字节上限 + 字符检查（不含 `..`、盘符、UNC、URL scheme 由 `AssetPath` 做）。
    pub fn check_path_bytes(&self, bytes: usize) -> Result<(), &'static str> {
        if bytes > self.path_bytes {
            Err("usd.err.security.path: path exceeds path_bytes")
        } else {
            Ok(())
        }
    }

    /// 25.5.10 贴图像素数上限。
    pub fn check_texture_pixels(&self, pixels: u64) -> Result<(), &'static str> {
        if pixels > self.texture_pixels {
            Err("usd.err.security.image: texture exceeds texture_pixels")
        } else {
            Ok(())
        }
    }
}
