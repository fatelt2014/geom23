// USD 符合性待核：未过契约 §21 三闸
//! 是什么：覆盖层像素与窗口 / 软光栅之间的**合成**（后端无关：只认字节，不认 egui）。
//! 参数和返回：`pt_rect_px`（pt 矩形 → 像素矩形）、`to_argb`（一层的预乘 RGBA → 不透明 `0xAARRGGBB`）、
//!   `composite`（一层按 over 并进软光栅帧的指定矩形）、`panel_bg`（底板色，取自主题）。
//! 一般用法：`Layer::paint` 画完一层调 `to_argb`；`Overlay::present` / `composite` 只搬已经算好的块。
//! 用在案例：`03_geom23_demo` 下全部带窗口的案例（经 `Overlay`）。
//!
//! **这里不再有「整屏压板」**：旧写法 `flatten_rect` 每帧把整窗 4.1M 像素压一遍底板色，只为了贴出
//! 两扇 500×1600 的面板——那是把 UI 当 3D 帧的一部分在合成。现在一块**层**自带矩形，
//! 只在它自己脏了的时候压一次（`00_doc/00_必读/03_geom23 USD 规范.md §三`）。

use geom23_render::soft::SoftRenderer;
use geom23_ui::theme::Theme;

/// 面板底板色（不透明，`0x00RRGGBB`）：取 `Theme::studio().background`（#262626）。
///
/// 为什么要有它：贴图走 `present_bgra_at`（整块 32 位搬像素，不看 alpha），
/// 一层里没画到的像素（圆角外、投影边上）必须已经落成底板色，否则就是一圈黑边。
/// **这是「层的底色」，不是「UI 的第二个背景色」**——底色只有主题那一份，这里只是取出来用。
pub fn panel_bg() -> u32 {
    let c = Theme::studio().background;
    ((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32
}

/// pt 矩形 → 像素矩形 `(x0, y0, w, h)`（左闭右开，四舍五入到整像素）。
/// 面板像素按像素坐标切，像素比一变就必须跟着换算，否则 2 倍 DPI 下只贴上四分之一块面板。
pub fn pt_rect_px(rect: [f32; 4], scale: f32) -> (u32, u32, u32, u32) {
    let [x, y, w, h] = rect;
    let s = |v: f32| -> u32 { (v.max(0.0) * scale).round() as u32 };
    (s(x), s(y), s(w), s(h))
}

/// 一层的预乘 RGBA 像素**落到底板色上**，变成整块不透明 `0xAARRGGBB`。
///
/// 只处理这一层自己的像素（`src` 的长度 = 层宽 × 层高 × 4）：`out` 与 `src` 一一对应，
/// 不再有「从整窗里切一块」的下标换算。层脏了才调一次，所以这张表建一次就够。
pub fn to_argb(src: &[u8], bg: u32, out: &mut Vec<u32>) {
    let n = src.len() / 4;
    to_argb_rows(src, bg, n as u32, (0, u32::MAX), out);
}

/// 同一个换算，但**只落 `[y0, y1)` 这些行**（层内行带级脏区用）。
///
/// `width` 是一层的像素宽，行号按它折算下标；`out` 一次建好（`Vec` 长度 = 层像素数），
/// 之后每次只改写变了的行——否则「重画 3 条带」又要整块 83 万像素重转一遍 `0xAARRGGBB`，
/// 省下来的光栅时间原样赔进去。
pub fn to_argb_rows(src: &[u8], bg: u32, width: u32, rows: (u32, u32), out: &mut Vec<u32>) {
    let (br, bgg, bb) = ((bg >> 16) & 0xFF, (bg >> 8) & 0xFF, bg & 0xFF);
    let n = src.len() / 4;
    if out.len() != n {
        out.clear();
        out.resize(n, 0xFF00_0000 | bg);
    }
    let w = (width as usize).max(1);
    let (y0, y1) = (rows.0 as usize, (rows.1 as usize).min(n.div_ceil(w)));
    if y0 >= y1 {
        return;
    }
    // 底板按 alpha 的补偿**查表**：`bg·(255-a)/255` 只有 256 种可能，逐像素就剩三次加法。
    let mut tbl = [[0u32; 3]; 256];
    for (a, e) in tbl.iter_mut().enumerate() {
        let inv = 255 - a as u32;
        *e = [
            (br * inv + 127) / 255,
            (bgg * inv + 127) / 255,
            (bb * inv + 127) / 255,
        ];
    }
    let start = y0 * w;
    let end = (y1 * w).min(n);
    for (i, px) in src[start * 4..end * 4].as_chunks::<4>().0.iter().enumerate() {
        let a = px[3] as usize;
        // 面板绝大部分像素是不透明的，这一支直接搬字节。
        let (cr, cg, cb) = if a == 255 {
            (px[0] as u32, px[1] as u32, px[2] as u32)
        } else {
            let e = &tbl[a];
            (
                (px[0] as u32 + e[0]).min(255),
                (px[1] as u32 + e[1]).min(255),
                (px[2] as u32 + e[2]).min(255),
            )
        };
        out[start + i] = 0xFF00_0000 | (cr << 16) | (cg << 8) | cb;
    }
}

/// 把一层的预乘 RGBA 像素按 `over` 并进软光栅帧的 `rect`（`(x, y, w, h)` 像素）。
///
/// CPU 档想把面板半透明地压进 3D 帧时用这条（调试台）：只摸自己那块矩形，
/// 面板只占屏幕一角，没必要把四百万像素走一遍。矩形越界自动裁。
pub fn composite(soft: &mut SoftRenderer, src: &[u8], size: (u32, u32), rect: (u32, u32, u32, u32)) {
    let (dw, dh) = (soft.target().width().max(1), soft.target().height().max(1));
    let (sw, _) = (size.0 as usize, size.1 as usize);
    if sw == 0 || size.1 == 0 {
        return;
    }
    let (x0, y0) = (rect.0.min(dw), rect.1.min(dh));
    let w = (rect.2).min(dw.saturating_sub(x0)) as usize;
    let h = (rect.3).min(dh.saturating_sub(y0)) as usize;
    if w == 0 || h == 0 {
        return;
    }
    let dst = soft.target_mut().pixels_mut();
    for row in 0..h {
        let base = row * sw;
        let dbase = (y0 as usize + row) * dw as usize + x0 as usize;
        for col in 0..w {
            let Some(px) = src.get((base + col) * 4..(base + col) * 4 + 4) else {
                break;
            };
            let a = px[3] as u32;
            if a == 0 {
                continue;
            }
            let Some(slot) = dst.get_mut(dbase + col) else {
                break;
            };
            let d = *slot;
            let inv = 255 - a;
            // 源是**预乘** RGBA：`s + d·(1−a)`。
            let over = |s: u8, dv: u32| -> u32 { ((s as u32) + (dv * inv + 127) / 255).min(255) };
            let r = over(px[0], (d >> 16) & 0xFF);
            let g = over(px[1], (d >> 8) & 0xFF);
            let b = over(px[2], d & 0xFF);
            *slot = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 全透明像素落成底板色；半透明纯红透出一半（R 抬高、G 仍近底板）。
    #[test]
    fn transparent_pixels_become_the_panel_background() {
        // 2×1 像素：左全透明，右半透明纯红（预乘）。
        let src = [0u8, 0, 0, 0, 128, 0, 0, 128];
        let mut out = Vec::new();
        to_argb(&src, panel_bg(), &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], 0xFF00_0000 | panel_bg(), "透明像素 = 底板色");
        let r = (out[1] >> 16) & 0xFF;
        let g = (out[1] >> 8) & 0xFF;
        assert!(r > 0x80 && g < 0x40, "半透明红：R 抬高、G 仍近底板");
        assert_eq!((out[1] >> 24) & 0xFF, 0xFF, "落地之后一律不透明");
    }

    /// 底板色只有主题那一份：`#262626`，不是案例里的第二个灰。
    #[test]
    fn panel_background_comes_from_the_theme() {
        assert_eq!(panel_bg(), 0x0026_2626);
    }

    /// pt → px：2 倍 DPI 下整块翻倍。
    #[test]
    fn pt_rect_scales_with_dpi() {
        assert_eq!(pt_rect_px([10.0, 20.0, 30.0, 40.0], 2.0), (20, 40, 60, 80));
    }
}
