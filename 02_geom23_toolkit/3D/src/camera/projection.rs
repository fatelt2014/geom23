// USD 符合性待核：未过契约 §21 三闸
//! 是什么：投影参数与矩阵生成。
//! 参数和返回：Projection 枚举；matrix(aspect, reverse_z, jitter)；depth_range()。
//! 一般用法：深度范围按 Vulkan 的 0 到 1，反向 Z 可选。
//! 用在案例：3D 案例 的阴影相机
//! 公式：透视 m22 = (far + near)/(near − far)，m32 = 2·far·near/(near − far)；反向 Z 时交换 near 与 far，使 z 由 1 递减到 0
//! 符号：near、far 近远平面距离；m_ij 列主序矩阵元素；z 深度值（ZeroToOne 区间 [0,1]）
//! 核心思想：优先「反向 Z 加浮点深度」，把精度集中到远处、缓解 z-fighting；深度范围随后端切换（Vulkan 为 0..1），业务层不许手改矩阵元素

// 本文件不落地类型：投影的唯一实现在 `core::math::projection`（见文件头「归属」）。
// 旧标记 `// TODO(M3): Projection.` 已作废，不要照它再起一份枚举。
