// USD 符合性待核：未过契约 §21 三闸
//! 是什么：PBR 材质参数与范围校验——基色、金属度、粗糙度、遮挡系数（USD `UsdPreviewSurface` 输入子集）。
//! 参数和返回：`PbrParams`；`clamped()` 夹回合法区间；`validate()` 只判不修正。
//! 一般用法：参数超范围先拒绝或夹取，不把坏值送进 BRDF（粗糙度太小会让金属高光除零）。
//! 用在案例：3D 案例 的球体材质（素材装配层口径，BRDF 求值在 `render::pbr`）
//! 公式：粗糙度下限 [`ROUGHNESS_MIN`]；金属度 / 遮挡夹到 0..1；基色逐通道夹到 0..1。
//! 符号：diffuse_color 基色；metallic 金属度；roughness 粗糙度；occlusion 遮挡系数（USD `inputs:occlusion`）
//! 核心思想：参数合法性在装配层就拦住，渲染侧拿到的永远是合法值；本结构不含贴图槽，贴图走 `texture`。

/// 粗糙度下限：再小会让 GGX 法线分布过尖、高光除零。
pub const ROUGHNESS_MIN: f32 = 0.04;

/// PBR 参数（线性空间）。
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct PbrParams {
    /// 基色（反照率），RGB 0..1。
    pub diffuse_color: [f32; 3],
    /// 金属度 0..1。
    pub metallic: f32,
    /// 粗糙度 [`ROUGHNESS_MIN`]..=1。
    pub roughness: f32,
    /// 遮挡系数 0..1（1 = 无遮挡）。
    pub occlusion: f32,
}

/// 参数越界原因。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PbrError {
    /// 基色通道超出 0..1。
    DiffuseColorOutOfRange,
    /// 金属度超出 0..1。
    MetallicOutOfRange,
    /// 粗糙度小于下限或大于 1。
    RoughnessOutOfRange,
    /// 遮挡系数超出 0..1。
    OcclusionOutOfRange,
}

impl PbrParams {
    /// 逐分量夹回合法区间后的副本（坏值不 panic，按边界值处理）。
    pub fn clamped(&self) -> Self {
        Self {
            diffuse_color: self.diffuse_color.map(|c| c.clamp(0.0, 1.0)),
            metallic: self.metallic.clamp(0.0, 1.0),
            roughness: self.roughness.clamp(ROUGHNESS_MIN, 1.0),
            occlusion: self.occlusion.clamp(0.0, 1.0),
        }
    }

    /// 只判不修正：任一分量越界返回对应原因。
    pub fn validate(&self) -> Result<(), PbrError> {
        if !self.diffuse_color.iter().all(|c| (0.0..=1.0).contains(c)) {
            return Err(PbrError::DiffuseColorOutOfRange);
        }
        if !(0.0..=1.0).contains(&self.metallic) {
            return Err(PbrError::MetallicOutOfRange);
        }
        if self.roughness < ROUGHNESS_MIN || self.roughness > 1.0 {
            return Err(PbrError::RoughnessOutOfRange);
        }
        if !(0.0..=1.0).contains(&self.occlusion) {
            return Err(PbrError::OcclusionOutOfRange);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_pulls_bad_values_into_range() {
        let bad = PbrParams {
            diffuse_color: [1.5, -0.2, 0.3],
            metallic: 2.0,
            roughness: 0.001,
            occlusion: -0.5,
        };
        let c = bad.clamped();
        assert_eq!(c.diffuse_color, [1.0, 0.0, 0.3]);
        assert_eq!(c.metallic, 1.0);
        assert_eq!(c.roughness, ROUGHNESS_MIN);
        assert_eq!(c.occlusion, 0.0);
        assert!(c.validate().is_ok());
    }

    #[test]
    fn validate_flags_each_violation() {
        let ok = PbrParams { diffuse_color: [0.8; 3], metallic: 0.0, roughness: 0.5, occlusion: 1.0 };
        assert!(ok.validate().is_ok());
        assert_eq!(
            PbrParams { roughness: 0.01, ..ok }.validate(),
            Err(PbrError::RoughnessOutOfRange)
        );
        assert_eq!(
            PbrParams { metallic: 1.2, ..ok }.validate(),
            Err(PbrError::MetallicOutOfRange)
        );
        assert_eq!(
            PbrParams { occlusion: 2.0, ..ok }.validate(),
            Err(PbrError::OcclusionOutOfRange)
        );
    }
}
