//! `geom23_usd`：USD 层（能力层 `l1_`，设计见 `l1_geom23_usd/usd.md`）。
//!
//! # 定位
//!
//! 只回答「USD 里有什么、怎么读出来、怎么写回去」：stage、prim、attr、compose、time、
//! schema、notify、convert。**不负责**场景组织与编辑规则（属 scene3d）、渲染、网格建模、
//! 动画曲线求值、非 USD 格式（`usd.md` §1 §12）。
//!
//! # 实现方式（`usd.md` §3，已定为方案 B）
//!
//! **用 Rust 自己实现 OpenUSD**，不绑定 OpenUSD 库：家族底线是零第三方依赖、契约 §10-10
//! 禁 vendor 类型、`需求与目标` 要求「无 C++ 也能读」。因此本 crate 保持
//! `#![forbid(unsafe_code)]` 且只依赖 `geom23_contracts` + `geom23_math`，
//! 解析 `.usda`、组合（层 / 引用 / 继承 / 变体）、时间采样全部自己写。
//!
//! 与 OpenUSD 的一致性靠「以官方行为为验收口径」保证（`usd.md` §13），不靠链接它的库。
//! 骨架期尚未接通的入口一律返回 [`error::UsdError::Unsupported`] 并注明所属期，
//! 走的是本 crate 自己的实现路线，不存在 FFI 通道。
//!
//! # 依赖口径（`usd.md` §9）
//!
//! | 依赖 | 用途 |
//! | --- | --- |
//! | `geom23_contracts` | `space`（`SpaceConvention` / `AffineTransform` / `to_family`）、`camera`、`light`、`material`、`usd`（`ComposeLevel`）、`base`、`error` |
//! | `geom23_math` | 矩阵与向量运算（变换合成、单位步进） |
//! | `geom23_num`（待建） | 采样曲线求值与统计；建库前不另造轮子 |
//!
//! 不依赖 `geom23_mesh`：网格数据类型的互转放在 `geom23_mesh` 的 convert 模块（§10），
//! 本 crate 只按 USD 属性名读写数组。
//!
//! # 数据约定（`usd.md` §7）
//!
//! - 坐标：USD 默认右手系、Y 上、正面 +Z（`00_doc/00_契约.md` §2.1）。
//! - 单位：以 stage 声明的 `metersPerUnit` 为准，读出时经 [`space_convert`] 归一到米。
//! - 时间：对外统一秒；`秒 = timecode / timeCodesPerSecond`，只在边界换算一次（§2.5）。
//! - 数值：对外 `f64`；`float` / `int` 一律在 [`value_convert`] 收口。
//! - 色彩：线性空间；特性文件归 `geom23_image` 的 ICC（本 crate 只存 `Color4`）。
//!
//! # 目录（对应 `usd.md` §5 的八个模块）
//!
//! | 文件夹 | 职责 | 对外模块 |
//! | --- | --- | --- |
//! | `00_base` | 内部错误（出 crate 转 `ContractError`） | [`error`] |
//! | `01_stage` | 打开 / 新建 / 保存场景，stage 元数据与共享数据 | [`stage`] [`metadata`] [`data`] |
//! | `02_prim` | 节点路径、句柄、层级遍历与查找 | [`path`] [`prim`] [`traverse`] |
//! | `03_attr` | 属性值域、属性读写、关系 | [`value`] [`attr`] [`relation`] |
//! | `04_compose` | 引用、内部继承、变体、层与编辑目标 | [`mod@reference`] [`inherit`] [`variant`] [`layer`] |
//! | `05_time` | 时间采样读写与取值 | [`time_sample`] |
//! | `06_schema` | 网格、变换、相机、灯光、材质与贴图（网格类型取自 `geom23_contracts::mesh`） | [`mesh_schema`] [`xform`] [`camera`] [`light`] [`material`] [`texture`] |
//! | `07_notify` | 变更汇总与订阅 | [`change`] [`notifier`] |
//! | `08_convert` | USD 值与契约值互转、元数据 ↔ `SpaceConvention` | [`value_convert`] [`space_convert`] |
//! | `09_serial` | `.usda` 文本读写（自研词法 / 语法 / 序列化） | [`usda_write`] [`usda_parse`] |
//!
//! 文件夹与文件都按 `NN_` 序号排列，`lib.rs` 用 `#[path]` 让物理路径与对外模块名解耦
//! （与 `l0_geom23_contracts`、`l1_geom23_math`、`l1_geom23_mesh` 一致；workspace 的
//! `rustfmt.toml` 已关掉 `reorder_modules`）。
//!
//! # 骨架状态（2026-12-25，对应 `usd.md` §14 的落地顺序）
//!
//! | 期 | 模块 | 状态 |
//! | --- | --- | --- |
//! | 一 | —（方案 A 的前提） | 已取消：实现方式定为**方案 B（纯 Rust 自己实现）**，不做 OpenUSD 绑定 |
//! | 二 | [`stage`] [`prim`] [`attr`] [`path`] [`metadata`] [`value`] [`traverse`] [`data`] | **已落地**：`Stage` 持 `Rc<RefCell<StageData>>`，`open` / `create` / `save` / `save_to` / `define_prim` / `remove_prim` 与 prim / attr / relation 读写全部走真数据；契约 `UsdReader` / `UsdWriter` 由 `Stage` 实现 |
//! | 二·五 | [`usda_write`] [`usda_parse`] | **已落地**：`.usda` 文本读写（`def`/`over`/`class`、属性、关系、连接、stage 与节点元数据、未知键原样保留）；隔行之外的重合特性（引用 / 变体 / 时间采样）按 `Unsupported` 报出 |
//! | 三 | [`mesh_schema`] [`xform`] [`camera`] [`light`] [`material`] [`texture`] | 网格类型已统一取 `geom23_contracts::mesh`；`material`（材质 → 表面着色器 → 输入）与 `texture`（`UsdUVTexture` / `UsdPrimvarReader_*` / `UsdTransform2d` 读入，映射到 7 条材质通道）**已落地**；`xform` / `camera` / `light` 仍只有结构与签名 |
//! | 四 | [`time_sample`] [`mod@reference`] [`inherit`] [`variant`] [`layer`] [`change`] [`notifier`] | 变更通知与 `Change` 已落地；其余只有结构与签名 |
//! | 五 | [`value_convert`] [`space_convert`] | 值互转、元数据 ↔ `SpaceConvention`**已落地**；`MaterialDesc` 的字符串驻留待 §10 对接 |
//!
//! ```text
//! // 方案 B（纯 Rust）待补的 API（十行提醒）
//! 1  priv usda 词法：token / 数字（含 1e-3、inf）/ 字符串 / 括号层级，位置信息留行号
//! 2  priv usda 语法：`def` / `class` / `over` / 属性 / `rel` / metadata / `timeSamples`
//! 3  priv 值解析：把 token 落到 crate::value::Value，再按 SdfValueTypeName 校验类型
//! 4  priv 写出：稳定顺序（层 → prim → attr 名），浮点用最短往返表示，不丢精度
//! 5  priv 组合：LIVRPS 里先做 Local → Inherits → Variants → References → Payload
//! 6  priv 时间采样：按 stage 的 timeCodesPerSecond 与 interpolation 求值，只在边界换算
//! 7  priv 引用加载：外部文件只经 contracts::fs 的根沙箱，递归深度要给上限、成环要报错
//! 8  priv 错误映射：解析错误带行号，文件不存在/类型不符分别报 Io / TypeMismatch
//! 9  pub 以上都封在本 crate 私有模块，对外只露本文件列出的类型
//! 10 与 OpenUSD 的一致性只靠 §13 验收对拍，不链接它的库，也不引入第三方 crate
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[path = "00_base/01_error.rs"]
pub mod error;

#[path = "01_stage/01_stage.rs"]
pub mod stage;
#[path = "01_stage/02_metadata.rs"]
pub mod metadata;
#[path = "01_stage/03_data.rs"]
pub mod data;

#[path = "02_prim/01_path.rs"]
pub mod path;
#[path = "02_prim/02_prim.rs"]
pub mod prim;
#[path = "02_prim/03_traverse.rs"]
pub mod traverse;

#[path = "03_attr/01_value.rs"]
pub mod value;
#[path = "03_attr/02_attr.rs"]
pub mod attr;
#[path = "03_attr/03_relation.rs"]
pub mod relation;

#[path = "04_compose/01_reference.rs"]
pub mod reference;
#[path = "04_compose/02_inherit.rs"]
pub mod inherit;
#[path = "04_compose/03_variant.rs"]
pub mod variant;
#[path = "04_compose/04_layer.rs"]
pub mod layer;

#[path = "05_time/01_sample.rs"]
pub mod time_sample;

#[path = "06_schema/01_mesh.rs"]
pub mod mesh_schema;
#[path = "06_schema/02_xform.rs"]
pub mod xform;
#[path = "06_schema/03_camera.rs"]
pub mod camera;
#[path = "06_schema/04_light.rs"]
pub mod light;
#[path = "06_schema/05_material.rs"]
pub mod material;
#[path = "06_schema/06_texture.rs"]
pub mod texture;

#[path = "07_notify/01_change.rs"]
pub mod change;
#[path = "07_notify/02_notifier.rs"]
pub mod notifier;

#[path = "08_convert/01_value_convert.rs"]
pub mod value_convert;
#[path = "08_convert/02_space_convert.rs"]
pub mod space_convert;

#[path = "09_serial/01_usda_write.rs"]
pub mod usda_write;
#[path = "09_serial/02_usda_parse.rs"]
pub mod usda_parse;

#[cfg(test)]
mod contract_alignment {
    //! 依赖口径的编译期证据：通用量与边界转换只有契约层一份（`00_doc/00_契约.md` §10-12）。

    #[test]
    fn space_convention_comes_from_contracts() {
        let space = geom23_contracts::space::USD_DEFAULT;
        let transform =
            geom23_contracts::space::to_family(&space).expect("USD 默认 stage 是合法约定");
        // 家族规范本身恒等：单位步进 1、上轴 Y、正面 +Z
        assert_eq!(
            transform,
            geom23_contracts::space::AffineTransform::IDENTITY
        );
        assert_eq!(
            crate::metadata::StageMetadata::default().space().up_axis,
            space.up_axis
        );
    }

    #[test]
    fn mesh_data_types_come_from_contracts() {
        // `usd.md` §11 第一种处理方式：网格数据类型住契约层，本 crate 与 geom23_mesh 互不依赖。
        let uvs: geom23_contracts::mesh::UvSet = crate::mesh_schema::uv_set(
            vec![[0.0, 0.0]],
            geom23_contracts::mesh::Interpolation::FaceVarying,
        );
        assert_eq!(uvs.name, "primvars:st");
        assert_eq!(uvs.len(), 1);

        let mut mesh = geom23_contracts::mesh::Mesh::new();
        mesh.points = vec![[0.0, 0.0, 0.0]];
        assert_eq!(mesh.vertex_count(), 1);
        assert_eq!(
            geom23_contracts::mesh::Mesh::default(),
            geom23_contracts::mesh::Mesh::new()
        );
    }
}
