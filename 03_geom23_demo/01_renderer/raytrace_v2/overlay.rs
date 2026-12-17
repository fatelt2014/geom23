// USD 符合性待核：未过契约 §21 三闸
//! 是什么：**追图整幅接管后的 overlay 批次**——把 3D 把手层叠到一张已经算好的追图上。
//!
//! 参数和返回：`composite_handles(soft, bgra, size, handles, cam)`；
//!   合成结果留在 `soft` 的目标里，调用方直接上屏那一块像素。
//! 一般用法：追图渲染器出完图 → 调本函数 → `frame.present_bgra(soft.target().pixels(), ..)`。
//! 用在案例：`00_scene/example/demo_mini`（最小场景走光追 V2 时仍要能拖把手）。
//! 公式：**本文件不写任何公式**——把手几何归 `02_geom23_toolkit/handler`，着色归 SDK 的软光栅。
//!
//! ## 为什么需要这一批
//!
//! 路径追踪是**整幅接管**语义：渲染器一次交出整张图，没有「场景层 / 把手层」之分。
//! 而编辑器的把手（轴、盒子、选中描边）必须**压在模型之上**（Blender 观感：被物体挡住照样显示），
//! 光栅那条链靠「场景画完 → 清深度 → 画 unlit 把手」兑现，追图这条链原先**没有这一批**，
//! 表现就是「切到光追就抓不到轴」。
//!
//! ## 为什么不放案例里
//!
//! 手把几何归 `handler`、呈现归 `01_renderer`；案例只负责「递选中集」与「上屏」。
//! 把合成写进案例 = 每个走追图的案例各抄一遍（同一个坑抄两遍就会漂）。
//!
//! ## 像素格式
//!
//! 追图交的是 BGRA（`a<<24 | r<<16 | g<<8 | b`，与 SDK 的 `soft::pack` 同序），
//! 所以这里可以**整块拷贝**进颜色缓冲，不必逐像素拆包再装包。

use geom23_core::math::Mat4;
use geom23_handler::Handler;
use geom23_render::soft::SoftRenderer;
use geom23_render::Camera;

/// 放大时「显示像素 → 源像素」的下标：显示像素**中心**所在的那个源像素。
///
/// 公式：`s = ⌊(x + ½) · src / dst⌋`，夹到 `0..=src−1`；
/// 符号：`x` 显示侧下标（0 起）、`dst` 显示边长、`src` 源边长。
/// 核心思想：点采样取的是「这点落在哪个像素里」，所以先移到像素中心再映射；
/// `x · src / dst` 取的是块左上角，整数除法又会再往左截一次，放大倍数非整数时整幅偏半像素。
fn src_index(x: usize, dst: usize, src: usize) -> usize {
    if src <= 1 {
        return 0;
    }
    let s = ((x as f32 + 0.5) * src as f32 / dst.max(1) as f32) as usize;
    s.min(src - 1)
}

/// 把追图（BGRA）与 3D 把手层合成到一块软目标里。
///
/// 顺序（与光栅那条链同一口径）：
///
/// 1. **不清颜色**，只清深度——颜色缓冲留给追图的像素（`begin_frame_keep_color`）；
/// 2. 追图的 BGRA 整块写进颜色缓冲；
/// 3. 把手层 unlit 画上去（深度已清 = 不参与遮挡，永远压在最上层）。
///
/// `handles` 为空时只做前两步（纯贴图），不额外开批次。
pub fn composite_handles(
    soft: &mut SoftRenderer,
    bgra: &[u32],
    render: (u32, u32),
    display: (u32, u32),
    handles: &Handler,
    cam: &Camera,
) {
    let (rw, rh) = (render.0.max(1), render.1.max(1));
    let (dw, dh) = (display.0.max(1), display.1.max(1));
    soft.resize(dw, dh);
    // 不清颜色：这一帧的颜色缓冲就是追图。
    soft.begin_frame_keep_color();
    {
        let dst = soft.target_mut().pixels_mut();
        if rw == dw && rh == dh {
            let n = dst.len().min(bgra.len());
            dst[..n].copy_from_slice(&bgra[..n]);
        } else {
            // 最近邻放大：显示像素 (x, y) 的**中心**落在源图 `((x+0.5)·rw/dw, (y+0.5)·rh/dh)`，
            // 取该点所在的那个源像素（见 [`src_index`]）。
            //
            // 为什么是「中心」而不是「左上角」：`x·rw/dw` 取的是显示块左上角映射到的源像素，
            // 放大倍数不是整数时整幅会系统性偏半个显示像素（3:2 最明显：`x·rw/dw` 的整数除法
            // 把 4 个显示像素压到中间两个源像素上，左右各少一列）。光追整幅接管后这张图就是
            // 最终画面，偏半个像素看得见；代价仍只是一次乘除，不引入插值。
            //
            // 为什么最近邻够用：光追本来就在多帧累积收敛，1/2 分辨率放大后的
            // 锯齿在下一轮累积里自然被抹平；省下的时间是成倍的（像素数按平方走）。
            for y in 0..dh as usize {
                let sy = src_index(y, dh as usize, rh as usize);
                let srow = &bgra[sy * rw as usize..(sy + 1) * rw as usize];
                let drow = &mut dst[y * dw as usize..(y + 1) * dw as usize];
                for (x, d) in drow.iter_mut().enumerate() {
                    *d = srow[src_index(x, dw as usize, rw as usize)];
                }
            }
        }
    }
    if handles.is_empty() {
        return;
    }
    // 把手层：unlit（不吃光照）、压在场景之上（深度已清）。
    // 把手按**显示分辨率**烘（屏幕上的手柄要恒定像素大小）。
    let vp = *cam.view_projection();
    for o in handles.bake(cam, dh as f32) {
        soft.draw_mesh_unlit(&o.mesh.view(), &Mat4::IDENTITY, &vp, o.base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use geom23_core::math::Vec3;

    /// 3:2、非整数比（渲染 6×4 → 显示 4×3，横向 1.5×、纵向 1.333×）：四角各查一次。
    ///
    /// 源图每像素写自己的下标，显示侧四角必须落在源图**四角**；
    /// `x·rw/dw` 那种整数除法会把左右两列压到中间两列（右上取到 4 而不是 5），正是本条的偏差。
    #[test]
    fn upscale_half_pixel_centers() {
        let (rw, rh) = (6u32, 4u32);
        let (dw, dh) = (4u32, 3u32);
        let bgra: Vec<u32> = (0..(rw * rh) as usize).map(|i| i as u32 + 1).collect();
        let mut soft = SoftRenderer::new(dw, dh);
        let cam = Camera::from_eye_target(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::ZERO,
            Vec3::Y,
            dw as f32 / dh as f32,
        );
        composite_handles(
            &mut soft,
            &bgra,
            (rw, rh),
            (dw, dh),
            &Handler::new(),
            &cam,
        );

        let px = soft.target().pixels();
        // 四角：左上 → 源 (0,0)、右上 → 源 (5,0)、左下 → 源 (0,3)、右下 → 源 (5,3)。
        for (x, y, sx, sy) in [
            (0usize, 0usize, 0usize, 0usize),
            (3, 0, 5, 0),
            (0, 2, 0, 3),
            (3, 2, 5, 3),
        ] {
            let want = (sy * rw as usize + sx) as u32 + 1;
            assert_eq!(
                px[y * dw as usize + x],
                want,
                "显示 ({x},{y}) 中心落在源 ({sx},{sy})：应取 {want}，实取 {}",
                px[y * dw as usize + x]
            );
        }
        // 中间两行/列按像素中心走，不是按左上角：
        // x=1 → ⌊1.5·1.5⌋ = 2、x=2 → ⌊2.5·1.5⌋ = 3、y=1 → ⌊1.5·4/3⌋ = 2。
        assert_eq!(px[1], 2 + 1, "x=1 取源列 2");
        assert_eq!(px[2], 3 + 1, "x=2 取源列 3");
        assert_eq!(px[dw as usize], 2 * 6 + 1, "y=1 取源行 2");
    }
}
