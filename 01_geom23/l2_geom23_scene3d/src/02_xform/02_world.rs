//! 变换求值（`3d场景.md` §6）：局部变换、世界变换、四元数与欧拉角互转。
//!
//! 口径与 `geom23_contracts` §2.2 一致：行主序 4×4、行向量左乘 `p' = p * M`、平移在第 4 行。
//! 一组 `XformOps` 的合成顺序按 OpenUSD 的 `xformOpOrder`：**列表里靠后的操作先作用于点**
//! （`[translate, rotate, scale]` = 先缩放、再旋转、最后平移，与
//! [`geom23_math::transform`] 的 `p' = ((p - pivot) * S * R) + pivot + translate` 同一套语义）。
//!
//! 世界变换 = 自身局部 × 父级局部 × …，遇 `!resetXformStack!`（[`XformOps::reset_stack`]）
//! 处断开父级，正是 USD 的重置堆栈语义。
//!
//! 相机 / 屏幕空间的互转不在这里：相机矩阵在 [`crate::view`]，射线在 [`crate::pick`]。

use geom23_contracts::base::{Quat, Vector3};
use geom23_contracts::space::AffineTransform;
use geom23_math::mat::Mat4;
use geom23_math::quat3;

use crate::error::{Result, SceneError};
use crate::node::{NodeId, NodeKind};
use crate::scene::Scene3d;
use crate::xform_op::{XformOp, XformOps};

/// 行向量口径的矩阵乘法：`p' = p * lhs * rhs`，即先施加 `lhs` 再施加 `rhs`。
#[must_use]
pub fn multiply(lhs: AffineTransform, rhs: AffineTransform) -> AffineTransform {
    let matrix = Mat4::from_rows(lhs.rows()).mul(&Mat4::from_rows(rhs.rows()));
    AffineTransform::from_rows(matrix.rows)
}

/// 一个操作对应的矩阵。
#[must_use]
pub fn op_matrix(op: &XformOp) -> AffineTransform {
    let matrix = match op {
        XformOp::Translate(offset) => Mat4::translation(*offset),
        XformOp::Rotate(rotate) => quat3::to_mat4(*rotate),
        XformOp::Scale(scale) => Mat4::scaling(*scale),
        XformOp::Transform(matrix) => Mat4::from_rows(matrix.rows()),
    };
    AffineTransform::from_rows(matrix.rows)
}

/// 一组操作合成一个矩阵（`xformOpOrder` 语义：靠后的先作用于点）。
#[must_use]
pub fn ops_transform(ops: &XformOps) -> AffineTransform {
    ops.ops.iter().fold(AffineTransform::IDENTITY, |acc, op| {
        multiply(op_matrix(op), acc)
    })
}

/// 节点的局部变换（自身 `XformOps` 合成，`3d场景.md` §6）。
///
/// 非变换节点（分组 / 网格 / 相机 / 灯光）返回单位阵：这些节点自身不改换坐标。
pub fn local_transform(scene: &Scene3d, node: NodeId) -> Result<AffineTransform> {
    match scene.kind(node)? {
        NodeKind::Xform(ops) => Ok(ops_transform(ops)),
        _ => Ok(AffineTransform::IDENTITY),
    }
}

/// 节点的世界变换（根向下逐级相乘，遇 `!resetXformStack!` 断开）。
pub fn world_transform(scene: &Scene3d, node: NodeId) -> Result<AffineTransform> {
    let mut total = local_transform(scene, node)?;
    let mut current = node;
    while !resets_stack(scene, current)? {
        let Some(parent) = scene.node(current)?.parent else {
            break;
        };
        total = multiply(total, local_transform(scene, parent)?);
        current = parent;
    }
    Ok(total)
}

/// 四元数 → 欧拉角（度，USD 的 XYZ 顺序），只用于显示与输入。
pub fn to_euler_deg(quat: Quat) -> Result<Vector3> {
    Ok(quat3::to_euler_xyz(quat))
}

/// 欧拉角（度，USD 的 XYZ 顺序）→ 四元数；非单位输入会被归一。
pub fn from_euler_deg(degrees: Vector3) -> Result<Quat> {
    if !(degrees.x.is_finite() && degrees.y.is_finite() && degrees.z.is_finite()) {
        return Err(SceneError::InvalidParam("euler angles must be finite"));
    }
    Ok(quat3::from_euler_xyz(degrees))
}

/// 这一级是否声明了 `!resetXformStack!`（非变换节点没有堆栈，按不重置算）。
fn resets_stack(scene: &Scene3d, node: NodeId) -> Result<bool> {
    Ok(match scene.kind(node)? {
        NodeKind::Xform(ops) => ops.reset_stack,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_contracts::base::Point3D;

    fn v(x: f64, y: f64, z: f64) -> Vector3 {
        Vector3 { x, y, z }
    }

    fn p(x: f64, y: f64, z: f64) -> Point3D {
        Point3D { x, y, z }
    }

    fn apply(matrix: AffineTransform, point: Point3D) -> Point3D {
        Mat4::from_rows(matrix.rows()).mul_point(point)
    }

    fn xform_node(scene: &mut Scene3d, parent: NodeId, ops: Vec<XformOp>) -> NodeId {
        scene
            .add_child(parent, NodeKind::Xform(XformOps::with_ops(ops)))
            .unwrap()
    }

    /// 挂到根上：先取出根编号，避免在 `&mut Scene3d` 上同时读 `scene.root`。
    fn root_xform(scene: &mut Scene3d, ops: Vec<XformOp>) -> NodeId {
        let root = scene.root;
        xform_node(scene, root, ops)
    }

    #[test]
    fn later_ops_reach_the_point_first() {
        // [translate, scale]：先缩放再平移，平移本身不被放大（USD 的标准 TRS 口径）
        let mut scene = Scene3d::new();
        let node = root_xform(
            &mut scene,
            vec![
                XformOp::Translate(v(0.0, 1.0, 0.0)),
                XformOp::Scale(v(2.0, 2.0, 2.0)),
            ],
        );
        let local = local_transform(&scene, node).unwrap();
        let moved = apply(local, p(1.0, 0.0, 0.0));
        assert!((moved.x - 2.0).abs() < 1e-12, "x = {}", moved.x);
        assert!((moved.y - 1.0).abs() < 1e-12, "y = {}", moved.y);
    }

    #[test]
    fn rotation_turns_x_into_y() {
        let mut scene = Scene3d::new();
        let node = root_xform(
            &mut scene,
            vec![XformOp::Rotate(quat3::from_euler_xyz(v(0.0, 0.0, 90.0)))],
        );
        let turned = apply(local_transform(&scene, node).unwrap(), p(1.0, 0.0, 0.0));
        assert!(turned.x.abs() < 1e-12, "x = {}", turned.x);
        assert!((turned.y - 1.0).abs() < 1e-12, "y = {}", turned.y);
    }

    #[test]
    fn world_transform_stacks_child_before_parent() {
        let mut scene = Scene3d::new();
        let parent = root_xform(&mut scene, vec![XformOp::Translate(v(0.0, 0.0, 10.0))]);
        let child = xform_node(
            &mut scene,
            parent,
            vec![XformOp::Translate(v(0.0, 1.0, 0.0))],
        );

        let world = world_transform(&scene, child).unwrap();
        let moved = apply(world, p(0.0, 0.0, 0.0));
        assert!((moved.y - 1.0).abs() < 1e-12);
        assert!((moved.z - 10.0).abs() < 1e-12);
        assert_eq!(
            world_transform(&scene, parent).unwrap(),
            local_transform(&scene, parent).unwrap()
        );
    }

    #[test]
    fn reset_stack_cuts_the_parent_chain() {
        let mut scene = Scene3d::new();
        let parent = root_xform(&mut scene, vec![XformOp::Translate(v(0.0, 0.0, 10.0))]);
        let child = xform_node(
            &mut scene,
            parent,
            vec![XformOp::Translate(v(0.0, 1.0, 0.0))],
        );
        if let NodeKind::Xform(ops) = &mut scene.node_mut(child).unwrap().kind {
            ops.reset_stack = true;
        }

        let world = world_transform(&scene, child).unwrap();
        let moved = apply(world, p(0.0, 0.0, 0.0));
        assert!((moved.y - 1.0).abs() < 1e-12);
        assert!(moved.z.abs() < 1e-12, "父级平移必须被断开，z = {}", moved.z);
    }

    #[test]
    fn non_xform_nodes_are_identity() {
        let mut scene = Scene3d::new();
        let group = scene.add_child(scene.root, NodeKind::Group).unwrap();
        assert_eq!(
            local_transform(&scene, group).unwrap(),
            AffineTransform::IDENTITY
        );
        assert_eq!(
            world_transform(&scene, group).unwrap(),
            AffineTransform::IDENTITY
        );
    }

    #[test]
    fn euler_and_quat_round_trip() {
        let degrees = v(20.0, -35.0, 12.5);
        let quat = from_euler_deg(degrees).unwrap();
        let back = to_euler_deg(quat).unwrap();
        assert!((back.x - degrees.x).abs() < 1e-9, "x = {}", back.x);
        assert!((back.y - degrees.y).abs() < 1e-9, "y = {}", back.y);
        assert!((back.z - degrees.z).abs() < 1e-9, "z = {}", back.z);
        assert!(matches!(
            from_euler_deg(v(f64::NAN, 0.0, 0.0)),
            Err(SceneError::InvalidParam(_))
        ));
    }

    #[test]
    fn missing_nodes_are_reported() {
        let scene = Scene3d::new();
        assert!(matches!(
            local_transform(&scene, NodeId::from_index(9)),
            Err(SceneError::NotFound(_))
        ));
    }
}
