// 代码风格鸿蒙化
// 三维/USD 未涉及：二维离屏画布（GPU 档公共入口）
//! 是什么：把「二维顶点色三角形画到离屏 RGBA8 并整幅读回」这件事做成一个双后端外壳：
//!   [`Canvas2d::open`] 按 `api` 选 Vulkan / GLES（`"auto"` = 先 Vulkan 再 GLES），
//!   [`Canvas2d::render`] 每帧传清色 + 三角形列表，读回线性预乘 RGBA8（首行在上）。
//! 谁在用：`03_product/renderer_2d` 的 GPU 档；CPU 档不经过这里。
//! 与 CPU 档的口径关系：颜色一律「线性直通色 + 标准 alpha 混合」→ 目标里是线性预乘结果，
//!   与 `01_sdk/l1_geom23_2d/renderer/09_target.rs` 的 `Target` 同口径；sRGB 编码 / BGRA 打包由上层做。

pub mod gles;
pub mod vk;

/// 是什么：二维 GPU 档的顶点（`#[repr(C)]`，24 字节 = 与 Vulkan / GLES 的步长常量一致）。
///   `pos`：NDC 坐标（x −1 左 → +1 右；y −1 上 → +1 下，CPU 侧折好）；`color`：线性直通 RGBA。
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Vertex2d {
  pub pos: [f32; 2],
  pub color: [f32; 4],
}

/// 是什么：本帧要清屏并重绘的像素矩形（左上角原点、y 向下、已裁到画幅内）。
///   与 CPU 档的「脏矩形」同一思路：GPU 只清/画/解析/回读这块区域，区域外像素沿用上一帧结果
///   （调用方保证区域外应当仍是同一底色；底色变了就传整幅）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
  pub x: u32,
  pub y: u32,
  pub w: u32,
  pub h: u32,
}

impl Region {
  /// 整幅画布区域。
  // - 作用：取整幅范围
  // - 参数：（u32，width：宽）；（u32，height：高）
  // - 返回：（Self，自身）
  // - 常见使用方法：`Region::full(width, height)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub const fn full(width: u32, height: u32) -> Self {
    Self {
      x: 0,
      y: 0,
      w: width,
      h: height,
    }
  }

  /// 空区域（没有像素需要重绘）。
  pub const EMPTY: Self = Self { x: 0, y: 0, w: 0, h: 0 };

  // - 作用：判断是否为空
  // - 参数：（无）
  // - 返回：（bool，是否成立）
  // - 常见使用方法：`Region::is_empty()`
  // - 是否符合鸿蒙代码风格：不符合
  // - 是否涉及USD：非USD
  pub const fn isEmpty(&self) -> bool {
    self.w == 0 || self.h == 0
  }

  /// 回读字节数 = `w × h × 4`。
  pub const fn byteLen(&self) -> usize {
    self.w as usize * self.h as usize * 4
  }
}

/// 是什么：一块已打开的二维离屏 GPU 画布（Vulkan 或 GLES）。
pub enum Canvas2d {
  Vk(vk::VkCanvas),
  Gles(gles::GlesCanvas),
}

impl Canvas2d {
  /// 是什么：按 `api` 打开画布。
  /// 参数：`api`：`"vulkan"` 只试 Vulkan、`"gles"` 只试 GLES、其他（含 `""` / `"auto"`）按 Vulkan → GLES 顺序试；
  ///   `width`/`height` 像素。
  /// 返回：`Ok(画布)`；两个后端都不可用时给合并后的原因。
  pub fn open(api: &str, width: u32, height: u32) -> Result<Self, String> {
    match api {
      "vulkan" | "vk" => vk::VkCanvas::open(width, height).map(Canvas2d::Vk),
      "gles" | "gl" => gles::GlesCanvas::open(width, height).map(Canvas2d::Gles),
      _ => match vk::VkCanvas::open(width, height) {
        Ok(c) => Ok(Canvas2d::Vk(c)),
        Err(vk_err) => match gles::GlesCanvas::open(width, height) {
          Ok(c) => Ok(Canvas2d::Gles(c)),
          Err(gl_err) => Err(format!("Vulkan: {vk_err}；GLES: {gl_err}")),
        },
      },
    }
  }

  /// 后端名：`"Vulkan"` / `"GLES"`。
  pub fn backend(&self) -> &'static str {
    match self {
      Canvas2d::Vk(_) => "Vulkan",
      Canvas2d::Gles(_) => "GLES",
    }
  }

  /// 适配器/渲染器名。
  pub fn adapter(&self) -> &str {
    match self {
      Canvas2d::Vk(c) => c.adapter(),
      Canvas2d::Gles(c) => c.adapter(),
    }
  }

  /// 估算显存占用（字节）。
  pub fn vramBytes(&self) -> u64 {
    match self {
      Canvas2d::Vk(c) => c.vramBytes(),
      Canvas2d::Gles(c) => c.vramBytes(),
    }
  }

  /// 是什么：画一帧（只处理 `region` 这块区域）并把该区域回读。
  /// 参数：`clear` 清色（线性预乘 RGBA）；`verts` 三角形列表（可超出 `region`，越界部分被裁掉）；
  ///   `region` 要清屏 + 绘制 + 回读的像素矩形（须在画幅内；首次或底色变了传 [`Region::full`]）；
  ///   `out` 回读目标（长度须 ≥ `region.byte_len()`；写入紧排 RGBA8、首行在上、线性预乘，按区域宽高排列）。
  /// 返回：`Ok(())`；`Region::is_empty()` 时什么都不做。
  // - 作用：执行渲染
  // - 参数：（[f32; 4]，clear：clear）；（&[Vertex2d]，verts：verts）；（Region，region：region）；（&mut [u8]，out：输出缓冲）
  // - 返回：（Result<(), String>，结果或错误）
  // - 常见使用方法：`Canvas2d::render(clear, verts, region, out)`
  // - 是否符合鸿蒙代码风格：符合
  // - 是否涉及USD：非USD
  pub fn render(&mut self, clear: [f32; 4], verts: &[Vertex2d], region: Region, out: &mut [u8]) -> Result<(), String> {
    match self {
      Canvas2d::Vk(c) => c.render(clear, verts, region, out),
      Canvas2d::Gles(c) => c.render(clear, verts, region, out),
    }
  }

  /// 是否支持「提交 / 隔帧回读」异步流水（目前只有 Vulkan 后端支持；GLES / CPU 走同步）。
  pub fn supportsAsync(&self) -> bool {
    matches!(self, Canvas2d::Vk(_))
  }

  /// 只提交一帧，不等 GPU、不回读（Vulkan 异步流水用；调用方在下一次帧开头调 [`Self::collectAsync`]）。
  pub fn submitAsync(&mut self, clear: [f32; 4], verts: &[Vertex2d], region: Region) -> Result<(), String> {
    match self {
      Canvas2d::Vk(c) => c.submit(clear, verts, region),
      Canvas2d::Gles(_) => Err("该后端不支持异步提交".into()),
    }
  }

  /// 取回上一次 [`Self::submitAsync`] 提交的区域像素（没有待取回帧返回 `Ok(None)`）。
  pub fn collectAsync(&mut self, out: &mut [u8]) -> Result<Option<Region>, String> {
    match self {
      Canvas2d::Vk(c) => c.collect(out),
      Canvas2d::Gles(_) => Ok(None),
    }
  }

  /// 显式释放。
  pub fn destroy(self) {
    match self {
      Canvas2d::Vk(c) => c.destroy(),
      Canvas2d::Gles(c) => c.destroy(),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// 两个后端各画一帧：黑底清屏 + 中央 2/3 画幅红色三角形 + 1/4 透明蓝矩形，核对回读像素。
  /// 没 GPU 的环境（两个后端都开不出来）直接跳过并打印原因。
  #[test]
  fn canvas2dBackendsDrawAndReadback() {
    // 会开真机 GLES 上下文，跟 gles 模块的真机用例抢同一个 display → 共用一个串行锁。
    let _gl_lock = crate::glLock::serialize();
    let (w, h) = (64u32, 48u32);
    let red = [1.0f32, 0.0, 0.0, 1.0];
    let halfBlue = [0.0f32, 0.0, 1.0, 0.5];
    // 两个三角形：左半红三角（覆盖中心），右半 50% 透明蓝矩形。
    let verts = [
      // 红三角（NDC y 向下：-1 是顶）
      Vertex2d {
        pos: [-1.0, -1.0],
        color: red,
      },
      Vertex2d {
        pos: [1.0, -1.0],
        color: red,
      },
      Vertex2d {
        pos: [0.0, 1.0],
        color: red,
      },
      // 右半蓝方块（x 0..0.5 → NDC 0..1, y -1..0）
      Vertex2d {
        pos: [0.0, -1.0],
        color: halfBlue,
      },
      Vertex2d {
        pos: [1.0, -1.0],
        color: halfBlue,
      },
      Vertex2d {
        pos: [1.0, 0.0],
        color: halfBlue,
      },
      Vertex2d {
        pos: [0.0, -1.0],
        color: halfBlue,
      },
      Vertex2d {
        pos: [1.0, 0.0],
        color: halfBlue,
      },
      Vertex2d {
        pos: [0.0, 0.0],
        color: halfBlue,
      },
    ];
    let mut opened = 0;
    for api in ["vulkan", "gles"] {
      let mut canvas = match Canvas2d::open(api, w, h) {
        Ok(c) => c,
        Err(e) => {
          println!("[canvas2d] {api} 不可用：{e}");
          continue;
        }
      };
      opened += 1;
      let full = Region::full(w, h);
      let mut out = vec![0u8; full.byteLen()];
      canvas
        .render([0.0, 0.0, 0.0, 1.0], &verts, full, &mut out)
        .unwrap_or_else(|e| panic!("{api} render 失败：{e}"));
      let px = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * w + x) * 4) as usize;
        [out[i], out[i + 1], out[i + 2], out[i + 3]]
      };
      // 左上角：红三角内（纯红不透明）。
      let tl = px(8, 8);
      assert!(
        tl[0] >= 250 && tl[1] <= 2 && tl[2] <= 2 && tl[3] >= 250,
        "{api} 左上 {tl:?}"
      );
      // 右半蓝方块、红三角之外的像素（y = h/2 稍上、x 靠右）：半透明蓝 0.5 压在黑色不透明底上
      // → 预乘 (0, 0, 0.5, 1)：蓝≈128、alpha≈255、r/g≈0。
      let tr = px(w - 4, h / 2 - 2);
      assert!(
        tr[0] <= 2 && tr[1] <= 2 && tr[2] >= 120 && tr[2] <= 135 && tr[3] >= 250,
        "{api} 右中 {tr:?}"
      );
      // 红三角与蓝方块重叠处（右上角）：先红后 50% 蓝 → 预乘 (0.5, 0, 0.5, 1) → [128, 0, 128, 255]。
      let ov = px(w - 8, 8);
      assert!(
        ov[0] >= 120 && ov[0] <= 135 && ov[1] <= 2 && ov[2] >= 120 && ov[2] <= 135 && ov[3] >= 250,
        "{api} 重叠 {ov:?}"
      );
      // 左下角：黑底（红三角在 y=1 收成一点，覆盖不到左下方外缘）。
      let bl = px(2, h - 2);
      assert!(
        bl[0] <= 2 && bl[1] <= 2 && bl[2] <= 2 && bl[3] >= 250,
        "{api} 左下 {bl:?}"
      );
      println!("[canvas2d] {api} OK · {} · {}", canvas.backend(), canvas.adapter());
      canvas.destroy();
    }
    if opened == 0 {
      println!("[canvas2d] 本机 Vulkan 与 GLES 都不可用，跳过");
    }
  }
}
