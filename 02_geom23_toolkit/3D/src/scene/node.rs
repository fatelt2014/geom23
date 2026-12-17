// USD 符合性待核：未过契约 §21 三闸
//! 是什么：节点数据（USD 适配）。节点即 USD `Prim` 的数据投影：路径、父、`Xform`（xformOpOrder）、
//! `visible` / `purpose` / `active`、`payload`（NodeKind）与材质绑定。
//! 参数和返回：`Node` / `NodeKind` / `Xform` / `XformOp` / `Binding` 均来自 `geom23_usd`。
//! 一般用法：节点只存池 id，不拥有资源（§13.3 / J10）；变换不存世界矩阵（§5.3.3）。
//! 用在案例：暂无。
//!
//! 依据：《03_geom23 USD 规范》§4（场景树）/ §5（变换树）/ §9（绑定）。

pub use geom23_usd::{
    Binding, Kind, MaterialId, Node, NodeId, NodeKind, Purpose, ScenePath, Visibility, Xform,
    XformOp, XformOpKind,
};
