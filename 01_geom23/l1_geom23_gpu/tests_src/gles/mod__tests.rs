//! 本文件是 `01_geom23_sdk/gpu/src/gles/mod.rs` 里 `mod tests` 的测试内容（测试一律进 `test/`，见 `00_必读/05` 第 23 条）。
//! 挂法：那个文件里写着 `#[cfg(test)] #[path = "../../../../test/geom23-gpu/src/gles/mod__tests.rs"] mod tests;`，
//!   所以这里仍是原模块的子模块——`use super::*`、私有项、`crate::` 路径照旧，改这里等于改那边的内联测试。
//! 跑法：`cargo test -p geom23-gpu --lib`（要额外 feature 的，看原文件里的跑法注释）。

use super::*;

// 真机 EGL/ANGLE 用例抢同一个 display，统一用 crate::glLock::serialize() 串行（原因见该文件）。

/// 版本串两种写法都要认：ANGLE 报三段（`3.0.0`），核心规范报两段（`3.0`）。
#[test]
fn version_string_parses_two_and_three_components() {
  assert_eq!(parseEsVersion("OpenGL ES 3.0.0 (ANGLE 2.1.22318)"), Some((3, 0)));
  assert_eq!(parseEsVersion("OpenGL ES 3.1"), Some((3, 1)));
  assert_eq!(parseEsVersion("OpenGL ES 2.0 (ANGLE)"), Some((2, 0)));
  assert_eq!(parseEsVersion("Vulkan 1.3.302"), None);
  // 只有主版本号时按 0 次版处理，不当作解析失败。
  assert_eq!(parseEsVersion("OpenGL ES 3"), Some((3, 0)));
}

/// 定位逻辑不许 panic：找不到就是 `None`，找到了必须两份库齐。
#[test]
fn locate_returns_a_complete_pair() {
  if let Some((dir, _)) = locate() {
    assert!(dir.join("libEGL.dll").is_file());
    assert!(dir.join("libGLESv2.dll").is_file());
  }
}

/// 版本号排序把 125 > 99（按数字段比，不按字符串）。
#[test]
fn version_order_is_numeric() {
  let mut versions: Vec<(Vec<u32>, PathBuf)> = vec![
    (vec![99, 0, 0, 0], PathBuf::from("a")),
    (vec![125, 0, 0, 0], PathBuf::from("b")),
  ];
  versions.sort_by(|a, b| b.0.cmp(&a.0));
  assert_eq!(versions[0].1, PathBuf::from("b"));
}

/// #9：诊断开关默认值钉在 `cfg!(debug_assertions)`——release 为假，逐调用查询/同步默认关。
#[test]
fn diagnostics_default_tracks_debug_assertions() {
  assert_eq!(diagnosticsEnabled(), cfg!(debug_assertions));
}

/// 0x502 / 上限 0 的死因分类：GL 报错（未 current/早查询）与「值真为 0」必须分开，
/// 且都不许被当成有效上限继续建纹理。
#[test]
fn limit_query_classification_distinguishes_error_zero_and_ok() {
  let err = classifyLimitQuery(0x502, 0, "图像内核").expect("0x502 必须判失败");
  assert!(err.contains("0x502"), "实际：{err}");
  assert!(err.contains("上下文"), "必须点出未 current 这个常见死因：{err}");

  let zero = classifyLimitQuery(0, 0, "图像内核").expect("值 0 必须判失败");
  assert!(zero.contains("读到 0"), "实际：{zero}");

  assert!(classifyLimitQuery(0, -1, "x").is_some(), "负值同样拒绝");
  assert!(classifyLimitQuery(0, 4096, "x").is_none(), "正常上限不报错");
}

/// 最小可画实例（全零推送常量）：只为触发 VBO/IBO 上传与 draw，不校验像素。
fn dummy_instance() -> crate::scene::SceneInstance {
  crate::scene::SceneInstance {
    push: crate::scene::PushConstants {
      mvp: [0.0; 16],
      light: [0.0; 4],
      base: [0.0; 4],
      params: [0.0; 4],
      extra: [0.0; 4],
      anim: [0.0; 4],
      model: [[0.0; 4]; 3],
      nmat: [[0.0; 4]; 3],
      sky: [0.0; 4],
    },
    firstIndex: 0,
    index_count: 3,
    vertexOffset: 0,
    twoSided: false,
    specular_color: [0.5; 3],
    texture: 0,
    emissive: [0.0; 4],
  }
}

/// 真机（有 ANGLE/ES3 时）钉住三件事：
/// 1) 几何首帧真实上传 VBO+IBO 字节、键不变的第二帧上传为 0；
/// 2) resize 后 FBO 尺寸 / requestedExtent / 读回缓冲长度三者一致；
/// 3) 读回从 FBO 走通（不依赖默认帧缓冲）。
/// 无 GLES 运行时的环境（CI/无 ANGLE）与既有 `locate_returns_a_complete_pair` 一样跳过。
#[test]
fn fbo_resize_and_vbo_upload_counters_on_real_context() {
  let _gl_lock = crate::glLock::serialize();
  let Ok(mut p) = GlesPresenter::forOffscreen(64, 64) else {
    eprintln!("跳过：本机无可用 GLES/ANGLE 运行时");
    return;
  };
  if p.gl3.is_none() {
    eprintln!("跳过：ES3 入口缺失，FBO/读回路径不可用");
    return;
  }
  let pos = [[0.0f32; 3]; 3];
  let nrm = [[0.0f32; 3]; 3];
  let idx = [0u32, 1, 2];
  let mesh = crate::scene::SceneMesh {
    positions: &pos,
    normals: &nrm,
    uvs: &[],
    indices: &idx,
  };
  let inst = dummy_instance();

  // 首帧：3 顶点×32B + 3 下标×4B = 108B，1 个几何批次，1 次 draw。
  let mut px = Vec::new();
  p.drawSceneCapture([0.1, 0.2, 0.3, 1.0], &mesh, &[inst], &mut px)
    .expect("首帧离屏绘制+读回应成功");
  assert_eq!(px.len(), 64 * 64 * 4, "读回长度必须等于 FBO/视口尺寸");
  let c1 = p.drainFrameCounters();
  eprintln!(
    "[FBO] 首帧 extent={:?} 读回={}B uploads={} uploadedBytes={} drawCalls={}",
    p.requestedExtent(),
    px.len(),
    c1.uploads,
    c1.uploadedBytes,
    c1.drawCalls
  );
  assert_eq!(c1.uploads, 1, "几何变化首帧应计 1 次上传批次");
  assert_eq!(c1.uploadedBytes, 108, "VBO+IBO 真实字节：{:?}", c1);
  assert_eq!(c1.drawCalls, 1);

  // 第二帧同一几何：键不变，VBO/IBO 不重灌，上传量归零。
  let mut px2 = Vec::new();
  p.drawSceneCapture([0.1, 0.2, 0.3, 1.0], &mesh, &[inst], &mut px2)
    .expect("第二帧应成功");
  let c2 = p.drainFrameCounters();
  eprintln!(
    "[FBO] 次帧(同几何) 读回={}B uploads={} uploadedBytes={} drawCalls={}",
    px2.len(),
    c2.uploads,
    c2.uploadedBytes,
    c2.drawCalls
  );
  assert_eq!(c2.uploads, 0, "键不变不得重灌");
  assert_eq!(c2.uploadedBytes, 0);
  assert_eq!(c2.drawCalls, 1);

  // resize 到 80x40：extent、FBO、读回长度一次对齐。
  p.resize(80, 40).expect("resize 应成功");
  assert_eq!(p.requestedExtent(), (80, 40));
  assert_eq!(p.sceneFboExtent(), Some((80, 40)), "FBO 必须随 resize 重建");
  let mut px3 = Vec::new();
  p.drawSceneCapture([0.1, 0.2, 0.3, 1.0], &mesh, &[inst], &mut px3)
    .expect("resize 后绘制+读回应成功");
  eprintln!(
    "[FBO] resize 后 extent={:?} fbo={:?} 读回={}B",
    p.requestedExtent(),
    p.sceneFboExtent(),
    px3.len()
  );
  assert_eq!(px3.len(), 80 * 40 * 4, "resize 后读回尺寸必须是新尺寸");
}

/// 真机钉住「几何键透传」：两帧的摊平切片是**不同分配**（地址不同）但几何键相同，
/// VBO/IBO 不得重灌；键换掉才重灌。走的是 render 侧 GLES 提交点用的 `*_keyed` 入口。
/// 无 GLES 运行时的环境（CI/无 ANGLE）与既有真机用例一样跳过。
#[test]
fn geometry_key_passthrough_skips_reupload_on_real_context() {
  let _gl_lock = crate::glLock::serialize();
  let Ok(mut p) = GlesPresenter::forOffscreen(32, 32) else {
    eprintln!("跳过：本机无可用 GLES/ANGLE 运行时");
    return;
  };
  if p.gl3.is_none() {
    eprintln!("跳过：ES3 入口缺失，场景通路不可用");
    return;
  }
  // 每次调用都新分配一份内容相同的摊平切片：地址必然不同，只有键能证明「几何没变」。
  let mesh = || crate::scene::SceneMesh {
    positions: Box::leak(vec![[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].into_boxed_slice()),
    normals: Box::leak(vec![[0.0f32, 0.0, 1.0]; 3].into_boxed_slice()),
    uvs: &[],
    indices: Box::leak(vec![0u32, 1, 2].into_boxed_slice()),
  };
  let inst = dummy_instance();

  let mut px = Vec::new();
  p.drawSceneCaptureKeyed([0.0; 4], &mesh(), &[inst], Some(0x1111_2222), &mut px)
    .expect("首帧应成功");
  let c1 = p.drainFrameCounters();
  assert_eq!(c1.uploads, 1, "首帧必须上传一次几何：{:?}", c1);
  assert_eq!(c1.uploadedBytes, 108, "3 顶点×32B + 3 下标×4B：{:?}", c1);

  // 地址变了、键没变 ⇒ 仍然是同一份几何，不许重灌。
  let mut px2 = Vec::new();
  p.drawSceneCaptureKeyed([0.0; 4], &mesh(), &[inst], Some(0x1111_2222), &mut px2)
    .expect("次帧应成功");
  let c2 = p.drainFrameCounters();
  eprintln!("[key] 同键异分配 uploads={} bytes={}", c2.uploads, c2.uploadedBytes);
  assert_eq!(c2.uploads, 0, "键不变不得重灌（地址变不算几何变）：{:?}", c2);
  assert_eq!(c2.uploadedBytes, 0);

  // 键换了 ⇒ 必须重灌。
  let mut px3 = Vec::new();
  p.drawSceneCaptureKeyed([0.0; 4], &mesh(), &[inst], Some(0x3333_4444), &mut px3)
    .expect("换键帧应成功");
  let c3 = p.drainFrameCounters();
  eprintln!("[key] 换键 uploads={} bytes={}", c3.uploads, c3.uploadedBytes);
  assert_eq!(c3.uploads, 1, "几何键变化必须重灌：{:?}", c3);
  assert_eq!(c3.uploadedBytes, 108);
}

/// 复现并钉死历史故障：另一 presenter `destroy` 把线程解绑后，上限查询报
/// 0x502/读到 0；显式 `ensureCurrent` 后恢复。无运行时跳过。
#[test]
fn unbound_context_is_classified_then_recovered() {
  let _gl_lock = crate::glLock::serialize();
  let Ok(mut p) = GlesPresenter::forOffscreen(32, 32) else {
    eprintln!("跳过：本机无可用 GLES/ANGLE 运行时");
    return;
  };
  let Some(gl3) = p.gl3 else {
    eprintln!("跳过：ES3 入口缺失");
    return;
  };
  assert!(queryMaxTextureSize(&p.gl, &gl3, "建上下文").is_ok());

  // 模拟「同线程另一个 presenter 被 destroy 后 eglMakeCurrent(NULL)」的派生次序。
  unsafe {
    (p.egl.makeCurrent)(
      p.display,
      ffi::EGL_NO_HANDLE as ffi::EglSurface,
      ffi::EGL_NO_HANDLE as ffi::EglSurface,
      ffi::EGL_NO_HANDLE as ffi::EglContext,
    );
  }
  p.current = false;

  let err =
    queryMaxTextureSize(&p.gl, &gl3, "解绑后查询").expect_err("无 current 上下文时上限查询必须报错，不许静默返回 0");
  let msg = err.to_string();
  eprintln!("[0x502] 解绑后查询被分类为：{msg}");
  assert!(
    msg.contains("上下文") || msg.contains("0x502"),
    "必须点出未 current/GL 错误这一死因，实际：{msg}"
  );

  // 显式重新绑定后恢复，证明不是设备真的上限为 0。
  p.ensureCurrent().expect("重新 makeCurrent 应成功");
  let recovered = queryMaxTextureSize(&p.gl, &gl3, "恢复后").expect("重新 current 后上限查询应恢复");
  eprintln!("[0x502] 重新 makeCurrent 后 GL_MAX_TEXTURE_SIZE={recovered}");
}

/// 隔离参数表纹理管线：R32F 上传 → `texelFetch` 读回，跨多行/大槽位号必须原样回来。
/// 用来判定「平涂」断在 gles 上传/绑定/折行这一段，还是在内核打包/着色器那一段。
/// 无 GLES 运行时的环境跳过；只在真机上下文跑。
#[test]
fn image_params_texture_roundtrips_on_real_context() {
  let _gl_lock = crate::glLock::serialize();
  let Ok(p) = GlesPresenter::forOffscreen(64, 64) else {
    eprintln!("跳过：本机无可用 GLES/ANGLE 运行时");
    return;
  };
  let Some(gl3) = p.gl3 else {
    eprintln!("跳过：ES3 入口缺失，参数表纹理管线不可用");
    return;
  };
  // 槽位：0=0.75，1=0.25，1025（x=1,y=1）=0.42，4296（三角槽基址附近）=0.13。
  let mut table = vec![0.0f32; 4297];
  table[0] = 0.75;
  table[1] = 0.25;
  table[1025] = 0.42;
  table[4296] = 0.13;
  let fragment = "#version 300 es\nprecision highp float;\nprecision highp sampler2D;\nuniform highp sampler2D u_params;\nout vec4 frag_color;\nvoid main() { vec4 v0 = texelFetch(u_params, ivec2(0, 0), 0); vec4 v1 = texelFetch(u_params, ivec2(1, 0), 0); vec4 v2 = texelFetch(u_params, ivec2(1025 % 1024, 1025 / 1024), 0); vec4 v3 = texelFetch(u_params, ivec2(4296 % 1024, 4296 / 1024), 0); frag_color = vec4(v0.r, v1.r, v2.r, v3.r); }";
  let kernel = image::ImageKernelEs3 {
    name: "params_roundtrip",
    fragment,
    // 这张内核只读 `u_params`，没有附加表。
    extraTables: 0,
  };
  let mut img =
    image::Es3ImageKernel::new(&p.gl, &gl3, &p.extensions, 64, 64, &kernel).expect("passthrough 内核应建得起来");
  let out = img.run(&table).expect("派发应成功");
  let c = [out[0], out[1], out[2], out[3]];
  let want = [0.75, 0.25, 0.42, 0.13];
  eprintln!(
    "[rt] 槽 0/1/1025/4296 = {:.4} {:.4} {:.4} {:.4}",
    c[0], c[1], c[2], c[3]
  );
  for (i, (got, exp)) in c.iter().zip(want.iter()).enumerate() {
    assert!((got - exp).abs() < 1.0e-3, "槽 {i} 应读到 {exp}，实际 {got}");
  }
}
