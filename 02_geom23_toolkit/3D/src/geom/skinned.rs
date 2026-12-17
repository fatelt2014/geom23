// USD 符合性待核：未过契约 §21 三闸
//! 是什么：蒙皮网格：骨骼权重与动画绑定（**骨架**：只有签名，没有实现，直接调用会编译失败）。
//! 参数和返回：create_skinned_mesh(desc) -> Mesh
//! 一般用法：现在 `anim` 只有时间轴、没有蒙皮；补的时候把权重放在顶点属性，姿态矩阵每帧算一次。
//! 用在案例：暂无
//!
//! 设计签名（只作标准留档，注释形式，**不要取消注释就直接调**）：
// pub fn create_skinned_mesh(desc: SkinnedMeshDesc) -> Mesh
//!
//! 清单条目：`00_doc/00_必读/08_API清单.md` A3 `CreateSkinnedMesh`
