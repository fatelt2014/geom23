// 代码风格鸿蒙化
// USD 涉及：无（本模块只做上屏桥接，不碰 USD）。

//! 引擎上屏桥：把每个运行时的线性帧缓冲接到 SDK `geom23_render::presenter::Presenter`。
//!
//! - 像素面：`PresenterImpl::with_frame_buffer` + 每帧 `replace_frame_buffer` 乒乓换缓冲（零拷贝，
//!   旧 `Vec<f32>` 换回给 `ImageBuffer` 做下一帧可写画布）；
//! - 编码：linear → sRGB 在 `Presenter::present` / `PresenterImpl::present_into` 里只做一次，
//!   引擎不再另调 `encode_srgb`；Windows 热路径用 `present_into` 直接排成 BGRA 写入宿主持久
//!   DIB 位内存（无二次换色、无整帧 Vec 拷贝），再由 `WindowsHost::blit_prepared` 上屏；
//!   `HostDisplayEncoder` 零拷贝移动与 `return_encoded_buffer` 回收仍保留给 RGBA/交换链回退路径；
//! - 尺寸：运行时按客户区物理像素出帧，交给 Presenter 校验的租约 `extent`
//!   取待上屏帧的物理尺寸（代次 / 原生句柄 / 能力快照仍用宿主真实租约），上屏 1:1 不再拉伸；
//! - 代次变化（窗口重建 Surface）：把当前帧像素从旧上屏器无损取出重建 Presenter，不丢帧；
//! - 首次尺寸不符先 `reconfigure` 再重试一次；代次校验失败同样重建后重试一次。

use std::sync::{Arc, Mutex};
use std::time::Instant;

use geom23_contracts::base::Extent2D;
use geom23_contracts::error::{ContractError, Result as ContractResult};
use geom23_contracts::pixel::PixelBufferHandle;
use geom23_contracts::present::{PresentMode, PresentOutcome, Presenter};
use geom23_contracts::surface::SurfaceProvider;
use geom23_image::buffer::ImageBuffer;
use geom23_platform::windows::WindowsHost;
use geom23_render::presenter::{DisplayEncoder, EncodedFrame, PixelByteOrder, PresenterImpl};

use crate::error::StudioError;

/// 当前帧像素在 Presenter 像素源里的固定句柄。
const FRAME_HANDLE: PixelBufferHandle = PixelBufferHandle(1);

/// W4 临时分段探针开关（`GEOM23_W4_PROBE=1`）：输出编码/上屏各自毫秒，不影响常规测量。
fn w4_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("GEOM23_W4_PROBE").is_ok())
}

/// 编码结果槽：复用 `Vec<u8>` 容量，避免每帧分配两三 MB。
#[derive(Default)]
struct CapturedFrame {
    extent: Option<Extent2D>,
    bytes: Vec<u8>,
}

/// 交换链写入方：把 SDK 编好的 sRGB 帧抄进槽，供 `PresentBridge::present` 交给宿主窗口。
struct HostDisplayEncoder {
    slot: Arc<Mutex<CapturedFrame>>,
}

impl DisplayEncoder for HostDisplayEncoder {
    fn encode(&mut self, frame: &EncodedFrame) -> ContractResult<()> {
        let mut slot = self
            .slot
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        slot.extent = Some(frame.extent);
        slot.bytes.clear();
        slot.bytes.extend_from_slice(&frame.bytes);
        Ok(())
    }

    fn encode_mut(&mut self, frame: &mut EncodedFrame) -> ContractResult<()> {
        let mut slot = self
            .slot
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        slot.extent = Some(frame.extent);
        // 上一帧消费完后字节缓冲已被 bridge 收回 Presenter，正常路径下这里是空 Vec；
        // 直接移动可避免每帧整幅 sRGB 拷贝。
        slot.bytes = std::mem::take(&mut frame.bytes);
        Ok(())
    }
}

/// 引擎侧上屏桥（每个运行时持有一份）。
pub(crate) struct PresentBridge {
    presenter: Option<PresenterImpl>,
    captured: Arc<Mutex<CapturedFrame>>,
    extent: Extent2D,
}

impl PresentBridge {
    /// 新建空桥：首帧 [`Self::load_frame`] 时按画幅建 `PresenterImpl` 与可换像素缓冲。
    pub(crate) fn new() -> Self {
        Self {
            presenter: None,
            captured: Arc::new(Mutex::new(CapturedFrame::default())),
            extent: Extent2D {
                width: 0,
                height: 0,
            },
        }
    }

    /// 用当前帧像素构建带编码器的上屏器。
    fn fresh_presenter(
        extent: Extent2D,
        handle: PixelBufferHandle,
        texels: Vec<f32>,
        slot: &Arc<Mutex<CapturedFrame>>,
    ) -> PresenterImpl {
        PresenterImpl::new()
            .with_depth(geom23_render::presenter::EncodeDepth::Eight)
            .with_frame_buffer(extent, handle, texels)
            .with_encoder(Box::new(HostDisplayEncoder {
                slot: Arc::clone(slot),
            }))
    }

    /// 把本帧线性像素交给上屏器（零拷贝换缓冲），返回换回的旧缓冲包成的可写画布供下一帧用。
    ///
    /// `texels` 长度必须等于 `width × height × 4`；画幅变了会重建上屏器（旧画幅缓冲丢弃）。
    pub(crate) fn load_frame(
        &mut self,
        extent: Extent2D,
        texels: Vec<f32>,
    ) -> Result<ImageBuffer, StudioError> {
        let expected = extent.width as usize * extent.height as usize * 4;
        if texels.len() != expected {
            return Err(StudioError::new(format!(
                "上屏桥：帧像素长度不符（{} ≠ {expected}）",
                texels.len()
            )));
        }
        if self.presenter.is_none() || self.extent != extent {
            self.presenter = Some(Self::fresh_presenter(
                extent,
                FRAME_HANDLE,
                vec![0.0; expected],
                &self.captured,
            ));
            self.extent = extent;
        }
        let old = self
            .presenter
            .as_mut()
            .and_then(|presenter| presenter.replace_frame_buffer(extent, FRAME_HANDLE, texels))
            .ok_or_else(|| StudioError::new("上屏桥：内置像素缓冲缺失，无法换帧"))?;
        if old.len() != expected {
            return Err(StudioError::new(format!(
                "上屏桥：换回缓冲长度不符（{} ≠ {expected}）",
                old.len()
            )));
        }
        ImageBuffer::from_vec(extent, 4, old)
            .map_err(|error| StudioError::new(format!("上屏桥：重建帧画布失败：{error}")))
    }

    /// 用当前帧像素与同一编码槽重建上屏器（代次 / 画幅变化时无损迁移）。
    fn rebuild_with_current_frame(&mut self) -> Result<(), StudioError> {
        let Some(presenter) = self.presenter.as_mut() else {
            return Err(StudioError::new("上屏桥：上屏器尚未初始化"));
        };
        let Some((extent, handle, texels)) = presenter.take_frame_buffer() else {
            return Err(StudioError::new("上屏桥：内置像素缓冲缺失，无法重建上屏器"));
        };
        self.presenter = Some(Self::fresh_presenter(
            extent,
            handle,
            texels,
            &self.captured,
        ));
        self.extent = extent;
        Ok(())
    }

    /// 把当前帧经 SDK `Presenter` 编码并呈现到宿主窗口。
    ///
    /// `Suboptimal`（画幅变化）先 `reconfigure` 后重试一次；`StaleGeneration`（Surface 重建）
    /// 重建上屏器后重试一次；`Skipped`（Surface 不可见）不算错误，不动宿主最近帧。
    pub(crate) fn present(&mut self, host: &mut WindowsHost) -> Result<(), StudioError> {
        if self.presenter.is_none() {
            return Err(StudioError::new("上屏桥：尚未载入任何帧"));
        }
        let base = host.acquire();
        if base.native.is_null() {
            return Ok(());
        }
        // Windows CPU 铺窗按帧物理像素 1:1 呈现，Presenter 校验的尺寸取待上屏帧的物理画幅。
        let mut lease = base;
        lease.extent = self.extent;

        // 代次已变（Surface 重建）：先无损迁移当前帧并重建上屏器，让新代次首帧就上屏。
        let stale = self
            .presenter
            .as_ref()
            .and_then(|presenter| presenter.generation())
            .is_some_and(|current| current != lease.generation);
        if stale {
            self.rebuild_with_current_frame()?;
        }

        let probe = w4_probe_enabled();
        for attempt in 0..2 {
            let (width, height) = (self.extent.width, self.extent.height);
            // 持久 DIB 直写：编码阶段直接输出 BGRA 到宿主位内存，省掉 RGBA→BGRA 单线程遍历、
            // 每帧 `resize(0)` 清零、`Vec` 移动与编码器槽的锁搬运。DIB 尺寸变化时由宿主重建。
            let mut bits = host
                .prepare_bgra_frame(width, height)
                .map_err(|error| StudioError::new(format!("准备上屏 DIB 失败：{error}")))?;
            let encode_start = Instant::now();
            let outcome = self
                .presenter
                .as_mut()
                .expect("上屏器已初始化")
                .present_into(&lease, FRAME_HANDLE, &mut bits, PixelByteOrder::Bgra);
            let encode_ms = encode_start.elapsed().as_secs_f64() * 1e3;
            // `bits` 的最后一次使用是上面的编码调用；此后宿主可变借用已结束，可立即 blit。
            match outcome {
                Ok(PresentOutcome::Presented) => {
                    let blit_start = Instant::now();
                    host.blit_prepared()
                        .map_err(|error| StudioError::new(format!("上屏失败：{error}")))?;
                    let blit_ms = blit_start.elapsed().as_secs_f64() * 1e3;
                    if probe {
                        eprintln!(
                            "w4probe\tencode_ms={encode_ms:.3}\tblit_ms={blit_ms:.3}\tframe={width}x{height}"
                        );
                    }
                    return Ok(());
                }
                Ok(PresentOutcome::Skipped) => return Ok(()),
                Ok(PresentOutcome::Suboptimal) if attempt == 0 => {
                    let presenter = self.presenter.as_mut().expect("上屏器已初始化");
                    presenter
                        .reconfigure(&lease.caps, lease.extent, PresentMode::Fifo)
                        .map_err(|error| {
                            StudioError::new(format!("上屏重建交换链失败：{error}"))
                        })?;
                }
                Ok(PresentOutcome::Suboptimal) => return Ok(()),
                Err(ContractError::StaleGeneration { .. }) if attempt == 0 => {
                    self.rebuild_with_current_frame()?;
                    // 重建后的上屏器会重新接纳当前租约代次。
                    let mut next = lease;
                    next.generation = base.generation;
                    lease = next;
                }
                Err(error) => {
                    return Err(StudioError::new(format!("上屏失败：{error}")));
                }
            }
        }
        Ok(())
    }
}
