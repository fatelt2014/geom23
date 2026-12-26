//! 3D 管线：把一帧里的多个视口排成视图组，并算出每组的提交包围盒
//! （`渲染器内核.md` §6「2D+3D 管线」）。
//!
//! 与 2D 管线同一条纪律：**只排顺序、只分组，不含正交/透视矩阵与着色**（矩阵归
//! `geom23_math`，着色归后端实现方）。同一帧里两个视口可以各用一个渲染器
//! （契约 `RenderSubmission.renderer`），所以分组时必须把「谁要光追」随身带着，
//! 不许把一个视图的渲染器推给同组另一个视图。
//!
//! 交接面与 2D 相同：场景侧只交出 [`ViewDesc`]（相机 id、层序、视口矩形、是否要光追），
//! 场景图与相机本身仍归 `l2_geom23_scene3d`。
//!
//! 组上带 [`ViewGroup::bounds`]：组内所有视口的并集。同一个相机一次视图变换可以画多个
//! 视口，后端需要这个并集来开一次渲染区（或者按视口逐个设 scissor，二者取其一）。

use geom23_contracts::base::Rect2D;

use crate::pass::{PassDesc, PassKind, PassUse};

/// 一个视口的提交描述。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewDesc {
    /// 相机标识（场景侧给，render 只比较相等）。
    pub camera: u64,
    /// 层序，大的在上。
    pub z_order: i32,
    /// 提交区，逻辑单位、Y 向下（契约 `Rect2D` 口径）。
    pub viewport: Rect2D,
    /// 本视图是否走路径追踪。
    pub wants_raytrace: bool,
}

/// 两个矩形的并集（最小外接矩形；转发 `geom23_math::vec2::union_rect`）。
#[must_use]
pub fn union(lhs: Rect2D, rhs: Rect2D) -> Rect2D {
    geom23_math::vec2::union_rect(Some(lhs), rhs)
}

/// 一组共享同一相机的视图（可合并为一次视图变换 + 多次提交）。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewGroup {
    /// 相机标识。
    pub camera: u64,
    /// 组内视图下标，按绘制顺序（z_order 升序）。
    pub views: Vec<usize>,
    /// 组内是否有视图要光追；只要有一个就要，不允许被同组其他视图抹掉。
    pub raytrace: bool,
    /// 组内所有视口的并集（开一次渲染区用）。
    pub bounds: Rect2D,
}

/// 3D 管线（无状态）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Pipeline3d;

impl Pipeline3d {
    /// 本管线在图里占的 pass：几何 + 着色。
    #[must_use]
    pub fn passes() -> Vec<PassDesc> {
        vec![
            PassDesc::new("3d.geometry", PassKind::Geometry)
                .using("3d.color", PassUse::Write)
                .using("3d.depth", PassUse::Clear),
            PassDesc::new("3d.shading", PassKind::Shading)
                .using("3d.color", PassUse::ReadWrite)
                .after("3d.geometry"),
        ]
    }

    /// 按相机分组：z_order 升序稳定排序后，同相机的相邻视图进同一组。
    #[must_use]
    pub fn plan(views: &[ViewDesc]) -> Vec<ViewGroup> {
        let mut order: Vec<usize> = (0..views.len()).collect();
        order.sort_by_key(|index| views[*index].z_order);

        let mut groups: Vec<ViewGroup> = Vec::new();
        let mut current_camera: Option<u64> = None;
        for index in order {
            let view = views[index];
            let extend = current_camera == Some(view.camera) && !groups.is_empty();
            if extend {
                let group = groups.last_mut().expect("刚判过非空");
                group.views.push(index);
                group.raytrace |= view.wants_raytrace;
                group.bounds = union(group.bounds, view.viewport);
            } else {
                groups.push(ViewGroup {
                    camera: view.camera,
                    views: vec![index],
                    raytrace: view.wants_raytrace,
                    bounds: view.viewport,
                });
                current_camera = Some(view.camera);
            }
        }
        groups
    }

    /// 需要走路径追踪的组（`RendererKind::PathTrace` 的派发入口）。
    #[must_use]
    pub fn raytrace_groups(groups: &[ViewGroup]) -> Vec<&ViewGroup> {
        groups.iter().filter(|group| group.raytrace).collect()
    }

    /// 整帧所有视口的总包围盒；没有视图时返回 `None`（空帧不该开渲染区）。
    #[must_use]
    pub fn frame_bounds(groups: &[ViewGroup]) -> Option<Rect2D> {
        groups.iter().map(|group| group.bounds).reduce(union)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect2D {
        Rect2D {
            x,
            y,
            width,
            height,
        }
    }

    fn view(camera: u64, z_order: i32, raytrace: bool) -> ViewDesc {
        ViewDesc {
            camera,
            z_order,
            viewport: rect(0.0, 0.0, 100.0, 100.0),
            wants_raytrace: raytrace,
        }
    }

    #[test]
    fn groups_by_camera_after_sorting() {
        let views = vec![view(1, 30, false), view(0, 10, false), view(1, 20, false)];
        let groups = Pipeline3d::plan(&views);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].camera, 0);
        assert_eq!(groups[0].views, vec![1]);
        assert_eq!(groups[1].camera, 1);
        assert_eq!(groups[1].views, vec![2, 0], "同相机按 z_order 升序");
    }

    #[test]
    fn raytrace_flag_survives_grouping() {
        let views = vec![view(3, 1, false), view(3, 2, true)];
        let groups = Pipeline3d::plan(&views);
        assert_eq!(groups.len(), 1);
        assert!(groups[0].raytrace, "组内有一个要光追就整体标记");
        assert_eq!(Pipeline3d::raytrace_groups(&groups).len(), 1);
    }

    #[test]
    fn switching_back_to_the_same_camera_starts_a_new_group() {
        let views = vec![view(1, 1, false), view(2, 2, false), view(1, 3, false)];
        let groups = Pipeline3d::plan(&views);
        assert_eq!(groups.len(), 3, "只合并相邻同相机，不跨视口重排");
        assert_eq!(Pipeline3d::plan(&[]).len(), 0);
        assert!(Pipeline3d::frame_bounds(&[]).is_none());
    }

    #[test]
    fn group_bounds_cover_every_viewport() {
        let views = vec![
            ViewDesc {
                camera: 7,
                z_order: 0,
                viewport: rect(0.0, 0.0, 10.0, 10.0),
                wants_raytrace: false,
            },
            ViewDesc {
                camera: 7,
                z_order: 1,
                viewport: rect(20.0, 5.0, 10.0, 20.0),
                wants_raytrace: false,
            },
            ViewDesc {
                camera: 8,
                z_order: 2,
                viewport: rect(0.0, 40.0, 5.0, 5.0),
                wants_raytrace: true,
            },
        ];
        let groups = Pipeline3d::plan(&views);
        assert_eq!(groups[0].bounds, rect(0.0, 0.0, 30.0, 25.0));
        assert_eq!(groups[1].bounds, rect(0.0, 40.0, 5.0, 5.0));
        assert_eq!(
            Pipeline3d::frame_bounds(&groups),
            Some(rect(0.0, 0.0, 30.0, 45.0)),
            "整帧包围盒覆盖所有组"
        );
        assert_eq!(Pipeline3d::raytrace_groups(&groups).len(), 1);
    }

    #[test]
    fn passes_clear_depth_before_shading() {
        let passes = Pipeline3d::passes();
        assert_eq!(passes.len(), 2);
        assert_eq!(passes[1].depends_on, vec!["3d.geometry"]);
        assert_eq!(passes[0].uses_resource("3d.depth"), Some(PassUse::Clear));
        assert_eq!(
            passes[1].uses_resource("3d.color"),
            Some(PassUse::ReadWrite),
            "着色读改写同一张颜色"
        );
    }
}
