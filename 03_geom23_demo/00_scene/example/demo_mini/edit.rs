// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**案例层的编辑写入语义**——「拖平移把手 / 拖旋转把手 / 改朝向目标」这三件事
//!   落到对象矩阵上的规则，从 `mod.rs` 里搬出来单独住。
//! 参数和返回：`drag(&mut scene, id, delta_world) -> bool`、`turn(&mut scene, id, turn) -> bool`、
//!   `set_aim(&mut scene, id, aim) -> bool`；返回 `bool` = 这次有没有真的写回（没写回 ⇒ 调用方可跳过重绘）。
//! 一般用法：壳拿到「抓住了某轴 + 这一帧的位移」就调 `edit::drag(&mut scene, id, delta)`。
//! 用在案例：`demo_mini` 的壳（`shell.rs::drag_selected`）、单测（`set_aim` 造 `LookAt` 那一档）。
//!
//! # 为什么不留在 `mod.rs`
//!
//! `mod.rs` 的文件头把边界写死了：场景只做「选什么 + 接进来 + 摊进 `Plan`」，
//! **不碰编辑**。而下面这三件事全是编辑语义，不是场景真值：
//!
//! - `LookAt` 对象被平移时**顺手把朝向按新位置派生一遍**（拖的时候物体一直盯着目标）；
//! - `LookAt` 对象被旋转时**短路**（朝向是派生的，写进去下一帧就被覆盖——写了也留不住）；
//! - 增量数值的合法性检查（`NaN` / `inf` 一进来就写进矩阵，之后整帧画面都是 `NaN`）。
//!
//! 住在场景文件里的后果：`MiniScene` 的公开面上多出两个**写入口**，而文件头的接口清单
//! 只承诺「读真值 + 摊 Plan」。下一个案例照抄这份场景时，会把「拖拽语义」一起抄走，
//! 于是同一套规则有 N 份实现。现在场景只留 [`Part::set_transform`]（矩阵写入的原子口），
//! 语义活在调用它的这一层。
//!
//! # 这是案例**内部**的写入口，不是 `03_edit` 的公共出口
//!
//! 名字里的 `edit` 指「本案例怎么把拖动落到矩阵上」，不是编辑段的 API。元素级编辑（点 / 线 / 面）、
//! 工具与选择框、撤销栈都在 `03_geom23_demo/03_edit`（`geom23-demo-editmod`），
//! 那条路只认对象级选中集，与本文件的三个写入口互不调用。
//! 判据：本文件删掉，`03_edit` 一行不用改；`03_edit` 删掉，本文件也不必改。
//! 它之所以叫 `edit` 而不是 `drag`，是因为将来它还要长「改灯光的照射目标」「改 UV 偏移」
//! 这类**案例层**写入，共用一条「写之前先校验、写之后只有一个真值」的规矩。
//!
//! # 数值校验为什么在这里
//!
//! 「输入合不合法」是**调用方**的事：场景只该接受「一个合法变换」。所以 `is_finite` 守在这三个
//! 入口上——从这里往下，矩阵里出现的数一定是有穷的；这一层之上（壳里算像素→世界增量）不重复守。
//! 反过来，把校验埋进 `set_transform` 就等于让「写矩阵」这件原子事去猜调用方想表达什么。

use geom23_core::math::{Quat, Vec3};

use super::{Aim, MiniScene, Part};
use crate::select::ObjId;

/// 拿**可写**的那一件：整个 crate 里唯一的可变访问点，只服务本文件的三个写入口。
///
/// 它住在这里而不是 `MiniScene::part_by_id_mut`：场景文件的公开面与私有面都该只有「读真值」，
/// 一个 `&mut Part` 的口子留在场景上，等于场景自己承认「外部可以改我」。
/// 现在这个口子在编辑这一层，场景那边连方法都没有——读者一眼能看出「谁在写」。
fn part_mut(scene: &mut MiniScene, id: ObjId) -> Option<&mut Part> {
    scene.parts.iter_mut().find(|p| p.id == id)
}

/// **写入口①：拖移动把手**（世界位移）。
///
/// - `Free`：只平移，旋转原样保留；
/// - `LookAt`：先算新位置，再由「新位置 → 目标」算朝向写回——拖的时候物体一直盯着目标，
///   **目标点本身不被移动把手改动**（改目标是旋转把手将来的事）；
/// - 位置与目标重合（`Aim::direction_from` 给 `None`）：保留上一帧旋转，不写 `NaN`。
///
/// 返回有没有真的写回：`false` = 这次拖动没有产生变化（含「位移不合法」）。
pub fn drag(scene: &mut MiniScene, id: ObjId, delta_world: Vec3) -> bool {
    if !is_finite_vec(delta_world) {
        return false;
    }
    match part_mut(scene, id) {
        Some(part) => drag_move(part, delta_world),
        None => false,
    }
}

/// **写入口②：转旋转把手**（世界空间增量旋转）。
///
/// `LookAt` 对象会**短路**（返回 `false`）：朝向是从位置派生的，写进去留不住。
/// 短路在这里、不在 `handles`：环照旧画、照旧可点可高亮，只是不写真值。
pub fn turn(scene: &mut MiniScene, id: ObjId, turn: Quat) -> bool {
    if !(turn.x.is_finite() && turn.y.is_finite() && turn.z.is_finite() && turn.w.is_finite()) {
        return false;
    }
    match part_mut(scene, id) {
        Some(part) => drag_rotate(part, turn),
        None => false,
    }
}

/// **写入口③：换朝向来源**（`Free` ↔ `LookAt { target }`）。
///
/// 生产路径暂时只有测试在用，但它必须是**生产形状**：上一版测试直接写 `parts[i].aim = ...`，
/// 等于「朝向来源只能靠改私有字段才能变」——将来「拖灯改照射目标」要接进来时，
/// 会发现唯一能改朝向的路是 `pub(crate)` 之外的越界写法。这一条就是那条路。
///
/// 换成 `LookAt` 之后**立刻按当前位置派生一次朝向**：否则「设了目标但矩阵还指着旧方向」，
/// 要等下一次平移才对上，中间那一帧是错的。
///
/// `allow(dead_code)` 的理由：当前唯一调用方是本文件的测试（`cargo build` 看不见），
/// 但它是**生产形状**——将来「拖灯改照射目标」接进来就调这一条，不该那时才发现只有越界写法。
#[allow(dead_code)]
pub fn set_aim(scene: &mut MiniScene, id: ObjId, aim: Aim) -> bool {
    let Some(part) = part_mut(scene, id) else {
        return false;
    };
    part.aim = aim;
    let (position, _, scale) = part.decompose();
    if let Some(dir) = part.aim.direction_from(position) {
        if let Some(q) = Aim::look_at_quat(dir) {
            part.set_transform(position, q, scale);
        }
    }
    true
}

/// 平移 + 立即派生朝向。`Part` 只管矩阵，这里管「平移之后朝向怎么跟上」。
///
/// 反解只做**一次**（`decompose()`），三个数一起用：位置要加增量、旋转可能被派生覆盖、
/// 缩放原样带回——分三次反解只是多算两遍同一个矩阵。
fn drag_move(part: &mut Part, delta_world: Vec3) -> bool {
    let (position, rotation, scale) = part.decompose();
    let position = position + delta_world;
    let rotation = match part.aim.direction_from(position) {
        Some(dir) => Aim::look_at_quat(dir).unwrap_or(rotation),
        None => rotation,
    };
    part.set_transform(position, rotation, scale);
    true
}

/// 绕自身原点转一个增量。
///
/// 将来若要「拖环改目标点」（转灯照别处），只改这一处：把 `q` 应用到自己身上之后，
/// 反解出新的 `target` 写回 `aim`，仍是派生链，不引入第二份真值。
fn drag_rotate(part: &mut Part, q: Quat) -> bool {
    if part.aim.is_look_at() {
        return false;
    }
    let (position, rotation, scale) = part.decompose();
    part.set_transform(position, (q * rotation).normalized(), scale);
    true
}

fn is_finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo_mini::names::Obj;

    /// `LookAt`：拖平移会顺带把朝向重新派生，目标点不动。
    #[test]
    fn a_look_at_object_reaims_itself_after_a_move() {
        let (mut scene, names) = MiniScene::new();
        let id = names.id(Obj::Cube);
        let before = scene.center_of(id).expect("号还在");

        assert!(super::set_aim(
            &mut scene,
            id,
            Aim::LookAt {
                target: Vec3::new(0.0, 0.0, 3.0)
            }
        ));
        assert!(drag(&mut scene, id, Vec3::new(1.0, 0.0, 0.0)));

        let after = scene.center_of(id).expect("号还在");
        assert!((after - before).length() > 0.9, "位置该真的挪了：{after:?}");
        // USD规范要求：朝向 = 从新位置指向目标；相机 / 灯的局部 −Z 是前向，`LookAt` 的本地 −Z 对齐这条方向（规范 §27.1–27.2）。
        let part = scene.part_by_id(id).expect("号还在");
        let dir = (Vec3::new(0.0, 0.0, 3.0) - part.position()).normalized();
        let minus_z = part.rotation().rotate_vec3(Vec3::new(0.0, 0.0, -1.0));
        assert!((minus_z - dir).length() < 1e-4, "局部 −Z 该指向目标：{minus_z:?} / {dir:?}");
        // 目标点不被移动把手改动：改目标是旋转把手将来的事。
        assert_eq!(
            part.aim,
            Aim::LookAt {
                target: Vec3::new(0.0, 0.0, 3.0)
            },
            "目标该原地不动"
        );
    }

    /// `LookAt` 下旋转把手短路：不写真值，但也不报错（壳照样画环、照样高亮）。
    #[test]
    fn a_look_at_object_refuses_a_spin() {
        let (mut scene, names) = MiniScene::new();
        let id = names.id(Obj::Cube);
        super::set_aim(&mut scene, id, Aim::LookAt { target: Vec3::Z });
        let before = scene.model_of(id).expect("号还在");
        let q = Quat::from_axis_angle(Vec3::Z, 0.5);
        assert!(!turn(&mut scene, id, q), "`LookAt` 下旋转把手不该写入");
        assert_eq!(scene.model_of(id).expect("号还在"), before, "矩阵一个数都不许动");
    }

    /// `Free` 下旋转把手真的写进矩阵。
    #[test]
    fn a_free_object_takes_the_spin() {
        let (mut scene, names) = MiniScene::new();
        let id = names.id(Obj::Cube);
        let q = Quat::from_axis_angle(Vec3::Z, 0.5);
        assert!(turn(&mut scene, id, q), "自由朝向该写");
        let part = scene.part_by_id(id).expect("号还在");
        // 转过的角度该对得上（`angle()` 给的是 [0, π] 的无符号角）。
        assert!((part.rotation().angle() - 0.5).abs() < 1e-4);
    }

    /// 不合法的增量一律不写：进来的 `NaN` 不许污染矩阵。
    #[test]
    fn a_non_finite_delta_is_rejected() {
        let (mut scene, names) = MiniScene::new();
        let id = names.id(Obj::Cube);
        let before = scene.model_of(id).expect("号还在");
        assert!(!drag(&mut scene, id, Vec3::new(f32::NAN, 0.0, 0.0)));
        assert!(!turn(
            &mut scene,
            id,
            Quat {
                x: f32::INFINITY,
                y: 0.0,
                z: 0.0,
                w: 1.0
            }
        ));
        assert_eq!(scene.model_of(id).expect("号还在").cols[3], before.cols[3], "矩阵不该动");
    }
}
