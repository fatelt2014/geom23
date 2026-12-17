// USD 符合性待核：未过契约 §21 三闸
//! `usda` 语法树（解析中间态，只在本模块内使用）。

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Bool(bool),
    /// `is_int` 为真表示源码没有小数点 / 指数。
    Num(f64, bool),
    Str(String),
    /// 未加引号的裸记号（`true` 之外的裸词，如 `rightHanded`）。
    Token(String),
    Asset(String),
    Path(String),
    Tuple(Vec<Val>),
    Array(Vec<Val>),
    Dict(Vec<(String, Val)>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Prop {
    pub name: String,
    /// 属性类型名（`float3`、`token[]`、`uniform token` 的 `token[]` 等）；`rel` 为 `None`。
    pub type_name: Option<String>,
    pub is_rel: bool,
    /// 常量值；`samples` 非空时忽略。
    pub value: Option<Val>,
    /// `.timeSamples = { t: v, ... }`。
    pub samples: Option<Vec<(f64, Val)>>,
    /// 属性元数据 `( interpolation = "held" )`。
    pub meta: Vec<(String, Val)>,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Prim {
    /// `def` / `over` / `class`。
    pub spec: String,
    pub type_name: Option<String>,
    pub name: String,
    pub meta: Vec<(String, Val)>,
    pub props: Vec<Prop>,
    pub children: Vec<Prim>,
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Layer {
    pub meta: Vec<(String, Val)>,
    pub prims: Vec<Prim>,
}
