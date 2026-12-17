// USD 符合性待核：未过契约 §21 三闸
//! 是什么：平行光（USD `DistantLight`）的角度/色温辅助函数。
//! 参数和返回：from_elevation_azimuth / color_from_kelvin（不定义第二套灯类型；USD 真值在 geom23_usd::light）。
//! 一般用法：方向光只有旋转有意义，位置不影响结果。
//! 用在案例：3D 案例 的投影光源
//! 公式：L = −normalize(direction)；E = illuminance·max(0, N·L)；太阳角直径 α 对应的半影软化约 tan(α/2)
//! 符号：direction 光线传播方向；L 指向光源的单位向量；N 表面法线；illuminance 照度（lux）；α 角直径
//! 核心思想：平行光只有方向有意义，平移光源位置不改变结果；用角直径模拟太阳圆盘大小，角度越大阴影边缘越软

use geom23_core::math::{color::srgb_to_linear, Vec3};

// Toolkit-3d：太阳方位 → 传播方向、色温 → 线性颜色（来源：geometry 案例 `Distant::direction`）。

/// 仰角 / 方位角（**度**）→ **指向光源**的单位向量 `L`（USD 规范 §27.2，`+Z` 为上）。
///
/// ```text
/// L = ( cos(el)·cos(az), cos(el)·sin(az), sin(el) )
/// ```
///
/// 角度定义：`+Z` 为上，`az` 从 `+X` 绕 `+Z` 按右手正向转向 `+Y`（`0°` = 正 X、`90°` = 正 Y），
/// `el` 从水平面起向 `+Z` 为正。
///
/// **唯一换算**：角度 ↔ 方向只允许一份实现，本函数直接委托
/// [`geom23_render::light::Distant::from_angles`]（同一份公式、同一套符号），这里不再写第二遍。
///
/// 方向与符号约定：返回的是 `L`（指向光源）。要传播方向（`t = -L`）的调用方自己取负，
/// 且取负只允许发生一次、必须带注释。
///
/// 角度退化（`el = 90°` 时水平分量为 0）与无穷远都安全：`normalized_or_zero` 兜底；
/// 输入含 NaN / inf 时返回 `Vec3::ZERO`，调用方据此跳过本帧光照。
pub fn from_elevation_azimuth(elev: f32, azim: f32) -> Vec3 {
    geom23_render::light::Distant::from_angles(elev, azim).dir
}

/// 色温（K）→ **线性**颜色（0..1 每通道，黑体近似）。
///
/// 正午约 5800 K 接近白，日落 2000 K 偏橙红，蓝天的 10000 K 偏蓝。
/// 用 Tanner Helland 的经验公式算 sRGB，再经 `core::math::color::srgb_to_linear`
/// 转线性（光照计算必须在线性空间，见 `light::mod`「线性空间」）。
///
/// 这是**色偏**不是绝对亮度：天空散射还要再乘大气透射率，第一版简化成常数。
/// `kelvin` 非有限返回 `Vec3::ZERO`；范围按 100..=40000 K 夹逼（公式适用范围）。
pub fn color_from_kelvin(kelvin: f32) -> Vec3 {
    if !kelvin.is_finite() {
        return Vec3::ZERO;
    }
    let t = (kelvin / 100.0).clamp(1.0, 400.0);
    let r = if t <= 66.0 {
        255.0
    } else {
        329.698_73 * (t - 60.0).powf(-0.133_204_76)
    };
    let g = if t <= 66.0 {
        99.470_8 * t.ln() - 161.119_57
    } else {
        288.122_17 * (t - 60.0).powf(-0.075_514_85)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_73 * (t - 10.0).ln() - 305.044_8
    };
    let to_srgb = |c: f32| (c / 255.0).clamp(0.0, 1.0);
    Vec3::new(
        srgb_to_linear(to_srgb(r)),
        srgb_to_linear(to_srgb(g)),
        srgb_to_linear(to_srgb(b)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 案例里「从表面指向光源」的写法：本函数直接返回 `L`，不得再取负（`11` §八 条 2）。
    fn toward_light(elev: f32, azim: f32) -> Vec3 {
        from_elevation_azimuth(elev, azim)
    }

    #[test]
    fn elevation_azimuth_yields_toward_light_direction() {
        // 头顶：L 朝 +Z。
        let overhead = from_elevation_azimuth(90.0, 0.0);
        assert!((overhead - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-5, "{overhead:?}");
        // 方位 90° 是 +Y 方向（`11` §二：az 从 +X 起、绕 +Z 正向转向 +Y），水平面内。
        let east = from_elevation_azimuth(0.0, 90.0);
        assert!((east - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5, "{east:?}");
        // 水平面下（负仰角）也允许：L 翻到地面下方，不做额外夹逼。
        assert!(from_elevation_azimuth(-30.0, 0.0).z < 0.0);
    }

    #[test]
    fn propagation_and_toward_light_differ_only_by_sign() {
        // 案例 40°/45° 那盏默认太阳：`t = -L` 必须严格互反，且都归一化。
        let light = toward_light(40.0, 45.0);
        // 指向光源 → 传播方向，全函数仅此一次
        let propagation = -light;
        assert!((light + propagation).length() < 1e-6);
        assert!((light.length() - 1.0).abs() < 1e-5);
        // 「指向光源」的那个必须朝上（`z > 0`，`11` §二 的 `+Z` 为上）。
        assert!(light.z > 0.0, "{light:?}");
        let el = 40.0_f32.to_radians();
        let az = 45.0_f32.to_radians();
        let expected = Vec3::new(el.cos() * az.cos(), el.cos() * az.sin(), el.sin()).normalized();
        assert!((light - expected).length() < 1e-6);
    }

    #[test]
    fn non_finite_angles_are_zero_not_nan() {
        let zero = from_elevation_azimuth(f32::NAN, 0.0);
        assert_eq!(zero, Vec3::ZERO);
        let zero = from_elevation_azimuth(0.0, f32::INFINITY);
        assert_eq!(zero, Vec3::ZERO);
        // 归一化后的结果永远有限。
        for elev in [-90.0_f32, -45.0, 0.0, 45.0, 90.0] {
            for azim in [0.0_f32, 37.0, 180.0, 359.0] {
                assert!(from_elevation_azimuth(elev, azim).is_finite());
            }
        }
    }

    #[test]
    fn kelvin_5800_is_near_white_and_2000_is_orange() {
        let noon = color_from_kelvin(5800.0);
        // 线性空间里三通道都接近 1（不是「长度归一化」——那是色偏，不是辐亮度）。
        assert!(noon.x > 0.7 && noon.y > 0.7 && noon.z > 0.7, "noon={noon:?}");
        assert!(noon.x >= noon.y && noon.y >= noon.z, "noon={noon:?}");
        assert!((noon.x - noon.y).abs() < 0.15, "5800 K 要接近白：{noon:?}");

        // 日落：红 > 绿 > 蓝，而且红绿差得明显。
        let sunset = color_from_kelvin(2000.0);
        assert!(sunset.x > sunset.y && sunset.y > sunset.z, "sunset={sunset:?}");
        assert!(sunset.x - sunset.z > 0.2, "sunset={sunset:?}");

        // 10000 K：蓝 > 红。
        let blue = color_from_kelvin(10_000.0);
        assert!(blue.z > blue.x, "10000 K 该偏蓝：{blue:?}");
    }

    #[test]
    fn kelvin_extremes_and_non_finite_are_safe() {
        for k in [f32::NAN, f32::INFINITY, -1.0, 0.0, 50.0, 40_000.0, 1e9] {
            assert!(color_from_kelvin(k).is_finite(), "k={k}");
        }
        // 低于 1900 K 蓝通道被公式截到 0，不出现 NaN（ln 的定义域是这个公式的坑）。
        assert_eq!(color_from_kelvin(1000.0).z, 0.0);
    }
}
