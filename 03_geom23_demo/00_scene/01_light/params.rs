// USD 符合性待核：未过契约 §21 三闸
//! 是什么：灯光系统的**参数表**——面板画什么、能调什么、每一项的量程与值格式，全在这一张表里。
//! 参数和返回：`Param`（一个可调项）+ `LampField`（一盏灯上的 USD 字段）+ `Group`（功能分组）。
//! 一般用法：案例拿到 `Lighting` 后调 `Lighting::spec()` 就能交出整套滑条的数据；无头场景直接读 `rows()`。
//! 用在案例：`geom23-demo-light` 本体；任何接入灯光系统的案例（面板由本文件画，案例不碰）。
//! 规范：`00_doc/00_必读/03_geom23 USD 规范.md`（天光 23 项）、
//!   `00_doc/00_必读/03_geom23 USD 规范.md` §10（USD 六种灯 + `Shaping` + `xformOp:rotateXYZ`）、
//!   `09_问题清单`「两份灯类型并存」。
//!
//! 为什么参数表归插件而不是案例：同一项参数（比如大气浑浊度）如果每个案例各写一份滑条，
//! 量程与单位迟早分叉——`demo_min` 的浑浊度曾经是 1–8、早期案例 是 1–12，同一份 SDK 出两种画面。
//! 表放在插件里，案例只负责「摆在哪」，量程只有一处。
//!
//! 为什么灯的字段**不带灯的编号**：天光只有一套（`SkyLight` 是单个字段），而六种灯是**列表**
//! （可以打第 2 盏、第 3 盏）。`LampKind` 只能说明「哪种」，说明不了「哪一盏」——
//! 编号由 `Param::Lamp { lamp, field }` 带，同类的第二盏才分得清。

use super::Lamp;
use super::LampKind;
use super::Lighting;
use geom23_core::math::Vec3;

/// 一盏灯上可调的字段（字段名对齐 USD 灯 schema 的输入名，§10 / §18）。
///
/// 这些字段在 `Lamp` 里是**并集**（结构体只有一个，字段按 `kind` 用），
/// 所以同一张字段表能画六种灯——类型专属的字段只是「这类灯用不上」而已（见 [`Self::belongs_to`]）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LampField {
    /// 是否进场景。
    Enabled,
    /// 强度（`inputs:intensity`）。
    Intensity,
    /// 发光体半径（米，`inputs:radius`）——**不是**衰减参考半径。
    Radius,
    /// 位置 X / Y / Z（米，节点变换平移）。
    X,
    Y,
    Z,
    /// 线性颜色 R / G / B（`inputs:color`，`0..=1`）。
    R,
    G,
    B,
    /// USD `xformOp:rotateXYZ`（度，`Rz·Ry·Rx`）：灯沿局部 `−Z` 发射（§10.1 / §27.2）。
    RotX,
    RotY,
    RotZ,
    /// USD `Shaping.cone_angle_deg`（半角，度）。
    ConeAngle,
    /// USD `Shaping.cone_softness`（`0..=1`）。
    ConeSoftness,
    /// USD `RectLight.inputs:width`（**全长**，米）。
    Width,
    /// USD `RectLight/CylinderLight.inputs:height`（**全长**，米）。
    Height,
}

impl LampField {
    /// 面板左列的标签。行名**不带灯名前缀**：面板一次只显示一盏，当前是哪一盏写在分组标题上。
    pub fn label(self) -> &'static str {
        match self {
            LampField::Enabled => "开关",
            LampField::Intensity => "强度",
            LampField::Radius => "半径",
            LampField::X => "位置 X",
            LampField::Y => "位置 Y",
            LampField::Z => "位置 Z",
            LampField::R => "颜色 R",
            LampField::G => "颜色 G",
            LampField::B => "颜色 B",
            LampField::RotX => "旋转 X",
            LampField::RotY => "旋转 Y",
            LampField::RotZ => "旋转 Z",
            LampField::ConeAngle => "锥角",
            LampField::ConeSoftness => "锥柔化",
            LampField::Width => "宽",
            LampField::Height => "高",
        }
    }

    /// 量程。开关型给 `0..=1`（滑条拖过一半就是「开」）。
    pub fn range(self) -> (f32, f32) {
        match self {
            LampField::Enabled => (0.0, 1.0),
            // 线性辐射亮度口径，1.0 ≈ 一盏正常台灯；上限 4 留出过曝余量。
            // 注意这是**滑条**的档位，不是数据定义域：导入的 `intensity = 50` 照样是 50。
            LampField::Intensity => Lamp::UI_INTENSITY,
            LampField::Radius => Lamp::UI_RADIUS,
            LampField::X => Lamp::UI_POS_X,
            LampField::Y => Lamp::UI_POS_Y,
            LampField::Z => Lamp::UI_POS_Z,
            LampField::R | LampField::G | LampField::B => (0.0, 1.0),
            LampField::RotX | LampField::RotY | LampField::RotZ => Lamp::UI_ROT,
            LampField::ConeAngle => Lamp::UI_CONE_ANGLE,
            LampField::ConeSoftness => Lamp::UI_CONE_SOFTNESS,
            LampField::Width | LampField::Height => Lamp::UI_SIZE,
        }
    }

    /// 是不是开关型（值文本画「开 / 关」，滑条拖过一半就翻）。
    pub fn is_switch(self) -> bool {
        matches!(self, LampField::Enabled)
    }

    /// 这一类灯用不用得上这个字段。USD 灯 schema 的输入项按种类不同（§10）——
    /// 面板按它决定画哪些行，`Lamp::to_light` 按 `kind` 决定读哪些字段。
    pub fn belongs_to(self, kind: LampKind) -> bool {
        use LampKind::*;
        match self {
            LampField::Enabled
            | LampField::Intensity
            | LampField::R
            | LampField::G
            | LampField::B => true,
            LampField::Radius => matches!(kind, Sphere | Disk | Cylinder),
            LampField::X | LampField::Y | LampField::Z => {
                matches!(kind, Sphere | Rect | Disk | Cylinder)
            }
            LampField::RotX | LampField::RotY | LampField::RotZ => kind != Dome,
            LampField::ConeAngle | LampField::ConeSoftness => kind != Dome,
            LampField::Width => kind == Rect,
            LampField::Height => matches!(kind, Rect | Cylinder),
        }
    }

    /// 读这一盏灯的当前值。开关型返回 `0` / `1`。
    pub fn get(self, lamp: &Lamp) -> f32 {
        match self {
            LampField::Enabled => lamp.enabled() as u8 as f32,
            LampField::Intensity => lamp.intensity(),
            LampField::Radius => lamp.radius(),
            LampField::X => lamp.pos().x,
            LampField::Y => lamp.pos().y,
            LampField::Z => lamp.pos().z,
            LampField::R => lamp.color()[0],
            LampField::G => lamp.color()[1],
            LampField::B => lamp.color()[2],
            LampField::RotX => lamp.rotation_deg().x,
            LampField::RotY => lamp.rotation_deg().y,
            LampField::RotZ => lamp.rotation_deg().z,
            LampField::ConeAngle => lamp.cone_angle_deg(),
            LampField::ConeSoftness => lamp.cone_softness(),
            LampField::Width => lamp.width(),
            LampField::Height => lamp.height(),
        }
    }

    /// 写回这一盏灯。**只写插件自己的字段**：场景里的灯是 `apply()` 从这一份算出来的。
    ///
    /// 每一项都转给 `Lamp` 上那一对 get / set（滑杆量程常量在 `Lamp::UI_*`，数据定义域在
    /// setter 里，各自只有一处）；颜色与旋转是「读一个通道、写整组」，所以先读回整组再改一维。
    ///
    /// 返回：`false` = 值落在定义域外，**原值没动**（调用方据此记诊断，别静默吞）。
    pub fn set(self, lamp: &mut Lamp, value: f32) -> bool {
        match self {
            LampField::Enabled => {
                lamp.set_enabled(value > 0.5);
                true
            }
            LampField::Intensity => lamp.set_intensity(value),
            LampField::Radius => lamp.set_radius(value),
            LampField::X => lamp.set_pos(Vec3::new(value, lamp.pos().y, lamp.pos().z)),
            LampField::Y => lamp.set_pos(Vec3::new(lamp.pos().x, value, lamp.pos().z)),
            LampField::Z => lamp.set_pos(Vec3::new(lamp.pos().x, lamp.pos().y, value)),
            LampField::R => {
                let mut c = lamp.color();
                c[0] = value;
                lamp.set_color(c)
            }
            LampField::G => {
                let mut c = lamp.color();
                c[1] = value;
                lamp.set_color(c)
            }
            LampField::B => {
                let mut c = lamp.color();
                c[2] = value;
                lamp.set_color(c)
            }
            LampField::RotX => {
                let mut r = lamp.rotation_deg();
                r.x = value;
                lamp.set_rotation_deg(r)
            }
            LampField::RotY => {
                let mut r = lamp.rotation_deg();
                r.y = value;
                lamp.set_rotation_deg(r)
            }
            LampField::RotZ => {
                let mut r = lamp.rotation_deg();
                r.z = value;
                lamp.set_rotation_deg(r)
            }
            LampField::ConeAngle => lamp.set_cone_angle_deg(value),
            LampField::ConeSoftness => lamp.set_cone_softness(value),
            LampField::Width => lamp.set_width(value),
            LampField::Height => lamp.set_height(value),
        }
    }

    /// 值文本（面板右列）：单位与小数位与 早期案例 的同名行走。
    pub fn value_text(self, lamp: &Lamp) -> String {
        let v = self.get(lamp);
        match self {
            LampField::Enabled => {
                if v > 0.5 {
                    "开".to_owned()
                } else {
                    "关".to_owned()
                }
            }
            LampField::Intensity | LampField::R | LampField::G | LampField::B
            | LampField::ConeSoftness => format!("{v:.2}"),
            LampField::Radius | LampField::Width | LampField::Height => format!("{v:.1}m"),
            LampField::X | LampField::Y | LampField::Z => format!("{v:+.1}m"),
            LampField::RotX | LampField::RotY | LampField::RotZ | LampField::ConeAngle => {
                format!("{v:.0}°")
            }
        }
    }
}

/// 灯字段的稳定键：一张表生 `key()` / `from_key()` 与 `ALL`（`00_doc/00_必读/03_geom23 USD 规范.md` §五）。
///
/// 键用 `域.名` 的点分小写写法，**改行名不改键**：面板只交数据（字符串键），回写靠它对齐。
macro_rules! lamp_field_keys {
    ($($variant:ident => $key:literal),* $(,)?) => {
        impl LampField {
            /// 全部字段（遍历与 `from_key` 用）。
            pub const ALL: &'static [LampField] = &[$(LampField::$variant),*];

            /// 稳定键。
            pub fn key(self) -> &'static str {
                match self {
                    $(LampField::$variant => $key),*
                }
            }

            /// 键 → 字段；不认识的键给 `None`（版本不一致时安静跳过）。
            pub fn from_key(key: &str) -> Option<LampField> {
                Self::ALL.iter().copied().find(|f| f.key() == key)
            }
        }
    };
}

lamp_field_keys! {
    Enabled => "enabled",
    Intensity => "intensity",
    Radius => "radius",
    X => "x",
    Y => "y",
    Z => "z",
    R => "r",
    G => "g",
    B => "b",
    RotX => "rot.x",
    RotY => "rot.y",
    RotZ => "rot.z",
    ConeAngle => "cone.angle",
    ConeSoftness => "cone.softness",
    Width => "width",
    Height => "height",
}

/// 一个可调参数：要么是天光那 23 项之一（天光只有一套，不需要下标），
/// 要么是**某一盏灯**上的某个字段（六种灯可以有多盏，所以要 `lamp` 下标）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Param {
    // ── 天光（23 项）────────────────────────────────────────────────────
    /// 太阳高度角（度，`SunState`）。
    SunElevation,
    /// 太阳方位角（度，`SunState`）。
    SunAzimuth,
    /// 地平线阈值（度，`SunDesc::e_min`）：低于它不算直射、进月光档。
    SunEMin,
    /// 月光辐照度（`SunDesc::e_moon`）。
    SunEMoon,
    /// 月光色温（K，`SunDesc::t_moon`）。
    SunTMoon,
    /// 大气总开关（关掉只换天空，DomeLight 辐照度逐位不变）。
    AtmoEnabled,
    /// 浑浊度（米氏散射的倍率来源）。
    Turbidity,
    /// 瑞利散射倍率。
    BetaR,
    /// 米氏散射倍率。
    BetaM,
    /// 臭氧吸收倍率。
    Ozone,
    /// 地面反照率（地平线附近的回弹光）。
    GroundAlbedo,
    /// 天空里画不画太阳圆盘。
    SunDisk,
    /// Dome 环境光「夜间」色调 R / G / B。
    NightR,
    NightG,
    NightB,
    /// Dome 环境光「黄昏」色调 R / G / B。
    DuskR,
    DuskG,
    DuskB,
    /// Dome 环境光「白天」色调 R / G / B。
    DayR,
    DayG,
    DayB,
    /// Dome 环境光的内置太阳方位参考角（度）。
    AmbientARef,
    /// Dome 环境光是否随太阳方位旋转。
    AmbientRotate,

    // ── 某一盏灯（USD 六种灯，可以有多盏）───────────────────────────────
    /// `lamp` 是 `Lighting::lamps` 的下标；`field` 决定读写哪一项。
    Lamp { lamp: usize, field: LampField },
}

impl Param {
    /// 面板左列的标签。天光那 23 条与 `demo_min` 逐字相同（同一张表）。
    pub fn label(self) -> &'static str {
        match self {
            Param::SunElevation => "高度",
            Param::SunAzimuth => "方位",
            Param::SunEMin => "月光阈值",
            Param::SunEMoon => "月光照度",
            Param::SunTMoon => "月色温",
            Param::AtmoEnabled => "大气开关",
            Param::Turbidity => "浊度",
            Param::BetaR => "瑞利 β 倍率",
            Param::BetaM => "米氏 β 倍率",
            Param::Ozone => "臭氧",
            Param::GroundAlbedo => "地面反照率",
            Param::SunDisk => "太阳盘",
            Param::NightR => "夜色 R",
            Param::NightG => "夜色 G",
            Param::NightB => "夜色 B",
            Param::DuskR => "昏色 R",
            Param::DuskG => "昏色 G",
            Param::DuskB => "昏色 B",
            Param::DayR => "昼色 R",
            Param::DayG => "昼色 G",
            Param::DayB => "昼色 B",
            Param::AmbientARef => "参考方位",
            Param::AmbientRotate => "随太阳旋转",
            Param::Lamp { field, .. } => field.label(),
        }
    }

    /// 量程：天光那一半与 `demo_min` 的同名行**逐条相同**；开关型给 `0..=1`。
    pub fn range(self) -> (f32, f32) {
        match self {
            Param::SunElevation => (-20.0, 90.0),
            Param::SunAzimuth | Param::AmbientARef => (0.0, 360.0),
            Param::AtmoEnabled | Param::SunDisk | Param::AmbientRotate => (0.0, 1.0),
            Param::SunEMin => (-5.0, 5.0),
            Param::SunEMoon => (0.0, 5.0),
            Param::SunTMoon => (2_000.0, 20_000.0),
            Param::Turbidity => (1.0, 12.0),
            Param::BetaR | Param::BetaM | Param::Ozone => (0.0, 3.0),
            Param::GroundAlbedo => (0.0, 1.0),
            Param::NightR | Param::NightG | Param::NightB | Param::DuskR | Param::DuskG
            | Param::DuskB | Param::DayR | Param::DayG | Param::DayB => (0.0, 1.0),
            Param::Lamp { field, .. } => field.range(),
        }
    }

    /// 读当前值。开关型返回 `0` / `1`；灯的下标越界时返回 `0`（面板可能比 `lamps` 晚一帧）。
    pub fn get(self, l: &Lighting) -> f32 {
        let sky = &l.sky;
        match self {
            Param::SunElevation => sky.state.elevation_deg,
            Param::SunAzimuth => sky.state.azimuth_deg,
            Param::SunEMin => sky.sun.e_min,
            Param::SunEMoon => sky.sun.e_moon,
            Param::SunTMoon => sky.sun.t_moon,
            Param::AtmoEnabled => sky.atmosphere.enabled as u8 as f32,
            Param::Turbidity => sky.atmosphere.turbidity,
            Param::BetaR => sky.atmosphere.beta_r_scale,
            Param::BetaM => sky.atmosphere.beta_m_scale,
            Param::Ozone => sky.atmosphere.ozone,
            Param::GroundAlbedo => sky.atmosphere.ground_diffuse_color,
            Param::SunDisk => sky.atmosphere.sun_disk as u8 as f32,
            Param::NightR => sky.dome.tint_night[0],
            Param::NightG => sky.dome.tint_night[1],
            Param::NightB => sky.dome.tint_night[2],
            Param::DuskR => sky.dome.tint_dusk[0],
            Param::DuskG => sky.dome.tint_dusk[1],
            Param::DuskB => sky.dome.tint_dusk[2],
            Param::DayR => sky.dome.tint_day[0],
            Param::DayG => sky.dome.tint_day[1],
            Param::DayB => sky.dome.tint_day[2],
            Param::AmbientARef => sky.dome.a_ref_deg,
            Param::AmbientRotate => sky.dome.rotate_with_sun as u8 as f32,
            Param::Lamp { lamp, field } => l.lamps.get(lamp).map_or(0.0, |x| field.get(x)),
        }
    }

    /// 写回。**只写插件自己的字段**：场景里的灯是 `apply()` 从这一份算出来的，不是第二份真值。
    ///
    /// 返回：`true` = 已写进真值；`false` = 该值落在定义域外、真值未动（调用方记诊断）。
    pub fn set(self, l: &mut Lighting, value: f32) -> bool {
        // 天光那一组不走 Lamp 的 setter：保持「直接写」的旧口径，但同样按定义域把门。
        // 灯的那一组交给 `Lamp::set_*`，它们返回是否接受（见 `params.rs` 的 `LampField::set`）。
        let finite = value.is_finite();
        match self {
            Param::SunElevation => {
                if !finite || !(-90.0..=90.0).contains(&value) {
                    return false;
                }
                let azim = l.sky.state.azimuth_deg;
                l.sky.state = geom23_render::sky::SunState::from_angles(value, azim);
                true
            }
            Param::SunAzimuth => {
                if !finite {
                    return false;
                }
                let elev = l.sky.state.elevation_deg;
                l.sky.state = geom23_render::sky::SunState::from_angles(elev, value);
                true
            }
            Param::SunEMin => {
                if !finite || value < 0.0 {
                    return false;
                }
                l.sky.sun.e_min = value;
                true
            }
            Param::SunEMoon => {
                if !finite || value < 0.0 {
                    return false;
                }
                l.sky.sun.e_moon = value;
                true
            }
            Param::SunTMoon => {
                if !finite {
                    return false;
                }
                l.sky.sun.t_moon = value;
                true
            }
            Param::AtmoEnabled => {
                l.sky.atmosphere.enabled = value > 0.5;
                true
            }
            Param::Turbidity => {
                if !finite || value < 0.0 {
                    return false;
                }
                l.sky.atmosphere.turbidity = value;
                true
            }
            Param::BetaR => {
                if !finite || value < 0.0 {
                    return false;
                }
                l.sky.atmosphere.beta_r_scale = value;
                true
            }
            Param::BetaM => {
                if !finite || value < 0.0 {
                    return false;
                }
                l.sky.atmosphere.beta_m_scale = value;
                true
            }
            Param::Ozone => {
                if !finite || value < 0.0 {
                    return false;
                }
                l.sky.atmosphere.ozone = value;
                true
            }
            Param::GroundAlbedo => {
                if !finite || !(0.0..=1.0).contains(&value) {
                    return false;
                }
                l.sky.atmosphere.ground_diffuse_color = value;
                true
            }
            Param::SunDisk => {
                l.sky.atmosphere.sun_disk = value > 0.5;
                true
            }
            Param::NightR => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_night[0] = value;
                true
            }
            Param::NightG => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_night[1] = value;
                true
            }
            Param::NightB => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_night[2] = value;
                true
            }
            Param::DuskR => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_dusk[0] = value;
                true
            }
            Param::DuskG => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_dusk[1] = value;
                true
            }
            Param::DuskB => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_dusk[2] = value;
                true
            }
            Param::DayR => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_day[0] = value;
                true
            }
            Param::DayG => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_day[1] = value;
                true
            }
            Param::DayB => {
                if !finite {
                    return false;
                }
                l.sky.dome.tint_day[2] = value;
                true
            }
            Param::AmbientARef => {
                if !finite {
                    return false;
                }
                l.sky.dome.a_ref_deg = value;
                true
            }
            Param::AmbientRotate => {
                l.sky.dome.rotate_with_sun = value > 0.5;
                true
            }
            // 下标越界就什么也不写：宁可这一帧不动，也不要 panic 掉整个面板。
            Param::Lamp { lamp, field } => {
                if let Some(x) = l.lamps.get_mut(lamp) {
                    return field.set(x, value);
                }
                false
            }
        }
    }

    /// 值文本（面板右列）。
    pub fn value_text(self, l: &Lighting) -> String {
        let v = self.get(l);
        match self {
            Param::AtmoEnabled | Param::SunDisk | Param::AmbientRotate => {
                if v > 0.5 {
                    "开".to_owned()
                } else {
                    "关".to_owned()
                }
            }
            Param::SunElevation | Param::SunAzimuth | Param::AmbientARef => format!("{v:.0}°"),
            Param::SunEMin => format!("{v:.2}°"),
            Param::SunEMoon | Param::Turbidity | Param::BetaR | Param::BetaM | Param::Ozone
            | Param::GroundAlbedo => format!("{v:.2}"),
            Param::SunTMoon => format!("{v:.0}K"),
            Param::NightR | Param::NightG | Param::NightB | Param::DuskR | Param::DuskG
            | Param::DuskB | Param::DayR | Param::DayG | Param::DayB => format!("{v:.3}"),
            Param::Lamp { lamp, field } => {
                l.lamps.get(lamp).map_or_else(String::new, |x| field.value_text(x))
            }
        }
    }
}

/// 面板的一个分组：标题 + 参数。**顺序就是面板顺序**，不另存一份布局。
/// 天光 23 项的稳定键（同一张表生 `sky_key` / `sky_from_key` / `SKY`）。
///
/// 回写键的完整写法是 `key()` 的返回值：天光是 `sky.<名>`，灯是 `lamp.<下标>.<字段键>`。
macro_rules! sky_keys {
    ($($variant:ident => $key:literal),* $(,)?) => {
        impl Param {
            /// 天光那 23 项（灯不在这张表里，它跟着灯列表走）。
            pub const SKY: &'static [Param] = &[$(Param::$variant),*];

            /// 天光的稳定键（不含 `sky.` 前缀）。
            pub fn sky_key(self) -> &'static str {
                match self {
                    $(Param::$variant => $key,)*
                    Param::Lamp { .. } => "lamp",
                }
            }

            /// 天光键 → 参数；灯或不认识的键给 `None`。
            pub fn sky_from_key(key: &str) -> Option<Param> {
                Self::SKY.iter().copied().find(|p| p.sky_key() == key)
            }
        }
    };
}

sky_keys! {
    SunElevation => "sun.elev",
    SunAzimuth => "sun.azim",
    SunEMin => "sun.emin",
    SunEMoon => "sun.emoon",
    SunTMoon => "sun.tmoon",
    AtmoEnabled => "atmo.on",
    Turbidity => "atmo.turb",
    BetaR => "atmo.betar",
    BetaM => "atmo.betam",
    Ozone => "atmo.ozone",
    GroundAlbedo => "atmo.ground",
    SunDisk => "atmo.sundisk",
    NightR => "amb.night.r",
    NightG => "amb.night.g",
    NightB => "amb.night.b",
    DuskR => "amb.dusk.r",
    DuskG => "amb.dusk.g",
    DuskB => "amb.dusk.b",
    DayR => "amb.day.r",
    DayG => "amb.day.g",
    DayB => "amb.day.b",
    AmbientARef => "amb.aref",
    AmbientRotate => "amb.rotate",
}

impl Param {
    /// 面板回写用的完整键：`sky.<名>` / `lamp.<下标>.<字段键>`。
    pub fn key(self) -> String {
        match self {
            Param::Lamp { lamp, field } => format!("lamp.{lamp}.{}", field.key()),
            other => format!("sky.{}", other.sky_key()),
        }
    }

    /// 完整键 → 参数；不认识的键给 `None`。
    pub fn from_key(key: &str) -> Option<Param> {
        if let Some(rest) = key.strip_prefix("sky.") {
            return Self::sky_from_key(rest);
        }
        let rest = key.strip_prefix("lamp.")?;
        let (index, field) = rest.split_once('.')?;
        Some(Param::Lamp {
            lamp: index.parse().ok()?,
            field: LampField::from_key(field)?,
        })
    }
}

/// 一个分组：小标题 + 它那几项（`GROUPS` 是面板上从天光那一段摊出来的三段）。
pub struct Group {
    pub title: &'static str,
    pub params: &'static [Param],
}

/// 天光三层各一组。为什么只有三层而「其他灯光」不在里面：其他灯光是**按盏**编辑的
/// （Blender 的灯数据块模型——一次只编辑一盏），行表随选中的类型变，不是固定分组。
pub const GROUPS: [Group; 3] = [
    Group {
        title: "太阳光（SunState + SunDesc）",
        params: &[
            Param::SunElevation,
            Param::SunAzimuth,
            Param::SunEMin,
            Param::SunEMoon,
            Param::SunTMoon,
        ],
    },
    Group {
        title: "大气环境（AtmosphereDesc）",
        params: &[
            Param::AtmoEnabled,
            Param::Turbidity,
            Param::BetaR,
            Param::BetaM,
            Param::Ozone,
            Param::GroundAlbedo,
            Param::SunDisk,
        ],
    },
    Group {
        title: "环境照明（DomeDesc）",
        params: &[
            Param::NightR,
            Param::NightG,
            Param::NightB,
            Param::DuskR,
            Param::DuskG,
            Param::DuskB,
            Param::DayR,
            Param::DayG,
            Param::DayB,
            Param::AmbientARef,
            Param::AmbientRotate,
        ],
    },
];

/// 平行光的行：开关 / 强度 / 颜色 / 旋转 / 锥形整形（USD `DistantLight`，无位置、无半径）。
pub const DISTANT_FIELDS: [LampField; 10] = [
    LampField::Enabled,
    LampField::Intensity,
    LampField::R,
    LampField::G,
    LampField::B,
    LampField::RotX,
    LampField::RotY,
    LampField::RotZ,
    LampField::ConeAngle,
    LampField::ConeSoftness,
];

/// 球光的行：主体 + 旋转 + `Shaping`（USD `SphereLight`）。
pub const SPHERE_FIELDS: [LampField; 14] = [
    LampField::Enabled,
    LampField::Intensity,
    LampField::Radius,
    LampField::R,
    LampField::G,
    LampField::B,
    LampField::X,
    LampField::Y,
    LampField::Z,
    LampField::RotX,
    LampField::RotY,
    LampField::RotZ,
    LampField::ConeAngle,
    LampField::ConeSoftness,
];

/// 圆盘光的行：与球光同构（半径是圆盘半径，USD `DiskLight`）。
pub const DISK_FIELDS: [LampField; 14] = SPHERE_FIELDS;

/// 矩形光的行：主体 + 旋转 + 全长 `width`/`height` + `Shaping`（USD `RectLight`）。
pub const RECT_FIELDS: [LampField; 15] = [
    LampField::Enabled,
    LampField::Intensity,
    LampField::R,
    LampField::G,
    LampField::B,
    LampField::X,
    LampField::Y,
    LampField::Z,
    LampField::RotX,
    LampField::RotY,
    LampField::RotZ,
    LampField::Width,
    LampField::Height,
    LampField::ConeAngle,
    LampField::ConeSoftness,
];

/// 柱面光的行：主体 + 旋转 + 全长 `height` + `Shaping`（USD `CylinderLight`）。
pub const CYLINDER_FIELDS: [LampField; 15] = [
    LampField::Enabled,
    LampField::Intensity,
    LampField::Radius,
    LampField::R,
    LampField::G,
    LampField::B,
    LampField::X,
    LampField::Y,
    LampField::Z,
    LampField::RotX,
    LampField::RotY,
    LampField::RotZ,
    LampField::Height,
    LampField::ConeAngle,
    LampField::ConeSoftness,
];

/// 穹顶光的行：环境照明只有颜色与强度（USD `DomeLight`，§10.4）。
pub const DOME_FIELDS: [LampField; 5] = [
    LampField::Enabled,
    LampField::Intensity,
    LampField::R,
    LampField::G,
    LampField::B,
];

/// 某一类灯在面板上的字段表（**只画选中的那一盏**，下标由调用方补）。
pub fn lamp_fields(kind: LampKind) -> &'static [LampField] {
    match kind {
        LampKind::Distant => &DISTANT_FIELDS,
        LampKind::Sphere => &SPHERE_FIELDS,
        LampKind::Rect => &RECT_FIELDS,
        LampKind::Disk => &DISK_FIELDS,
        LampKind::Cylinder => &CYLINDER_FIELDS,
        LampKind::Dome => &DOME_FIELDS,
    }
}

/// 全部字段，每个**只列一次**。`params()` 用它，
/// 「每一项都读写通」这条测试才不会被同一字段的多份副本骗过去。
pub const ALL_FIELDS: [LampField; 16] = [
    LampField::Enabled,
    LampField::Intensity,
    LampField::Radius,
    LampField::R,
    LampField::G,
    LampField::B,
    LampField::X,
    LampField::Y,
    LampField::Z,
    LampField::RotX,
    LampField::RotY,
    LampField::RotZ,
    LampField::ConeAngle,
    LampField::ConeSoftness,
    LampField::Width,
    LampField::Height,
];

/// 全部参数（天光 23 + 灯字段 16 = 39 项）。灯的字段挂在第 0 盏上：
/// 字段本身与「第几盏」无关（见文件头的说明）。
pub fn params() -> impl Iterator<Item = Param> {
    GROUPS
        .iter()
        .flat_map(|g| g.params.iter().copied())
        .chain(ALL_FIELDS.iter().map(|f| Param::Lamp { lamp: 0, field: *f }))
}
