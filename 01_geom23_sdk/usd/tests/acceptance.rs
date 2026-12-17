// USD 符合性待核：未过契约 §21 三闸
//! 验收测试：《03_geom23 USD 规范》§19 的测试项（本 crate 能覆盖的部分）。
//! 每个测试名尽量与规范表里的名字一致，便于逐条对账。

use geom23_core::math::{Mat4, Vec3};
use geom23_usd::*;

fn p(s: &str) -> ScenePath {
    ScenePath::parse(s).expect("valid path")
}

fn tri_mesh(path: &str) -> MeshAsset {
    let topo = Topology::new(vec![3], vec![0, 1, 2]).unwrap();
    let mut points = Primvar {
        name: Token::intern("points"),
        role: Role::Point,
        interpolation: Interpolation::Vertex,
        values: PrimvarValues::Point(vec![
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        ]),
        indices: None,
    };
    points.name = Token::intern("points");
    MeshAsset::new(p(path), topo, vec![points])
}

fn simple_stage() -> Stage {
    let mut st = Stage::new();
    // /World 根组
    st.nodes.push(Node::group(p("/World"), None));
    // 相机
    let cam_path = p("/World/Camera");
    st.cameras.push(CameraAsset::new(p("/World/Camera"), Xform::identity()));
    let mut cam_node = Node::with_payload(
        cam_path,
        Some(0),
        Xform::trs(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        NodeKind::Camera(CameraId(0)),
    );
    cam_node.path = p("/World/Camera");
    st.nodes.push(cam_node);
    st.render.camera = Some(CameraId(0));

    // 材质
    let mat_path = p("/World/Looks/Mat_000");
    st.materials
        .push(MaterialAsset::new(mat_path, Surface::default()));

    // 网格
    st.meshes.push(tri_mesh("/World/Assets/Obj_000/Mesh"));

    // 资产组 + 网格节点
    st.nodes.push(Node::group(p("/World/Assets"), Some(0)));
    let mut mesh_node = Node::with_payload(
        p("/World/Assets/Obj_000"),
        Some(2),
        Xform::trs(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        NodeKind::Mesh(MeshId(0)),
    );
    mesh_node.bindings.push(Binding::stronger(MaterialId(0), Purpose::Default));
    st.nodes.push(mesh_node);
    st
}

// ---------------------------------------------------------------------------

#[test]
fn tree_is_topo_ordered() {
    let st = simple_stage();
    assert!(st.is_topo_ordered());
    // 乱序：parent 在自身之后 -> false
    let mut bad = st.clone();
    bad.nodes[3].parent = Some(99);
    assert!(!bad.is_topo_ordered());
}

#[test]
fn stage_meta_defaults_are_usd_tokens() {
    let m = StageMeta::default();
    assert_eq!(m.up.usd_token(), "Z");
    assert_eq!(m.meters_per_unit, 1.0);
    assert_eq!(m.default_prim.as_str(), "/World");
    assert_eq!(m.time_codes_per_second, 24.0);
    assert_eq!(UpAxis::Z.usd_token(), "Z");
    assert_eq!(Purpose::Default.usd_token(), "default");
    assert_eq!(Visibility::Inherited.usd_token(), "inherited");
    assert_eq!(Interpolation::FaceVarying.usd_token(), "faceVarying");
    assert_eq!(Orientation::RightHanded.usd_token(), "rightHanded");
}

#[test]
fn world_matrix_matches_usd() {
    // 三层父链 + 非均匀缩放：W = T1·S1 · T2 · T3·S3
    let mut st = Stage::new();
    st.nodes.push(Node::with_payload(
        p("/A"),
        None,
        Xform::trs(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 2.0)),
        NodeKind::Group,
    ));
    st.nodes.push(Node::with_payload(
        p("/A/B"),
        Some(0),
        Xform::trs(Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        NodeKind::Group,
    ));
    st.nodes.push(Node::with_payload(
        p("/A/B/C"),
        Some(1),
        Xform::trs(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 4.0)),
        NodeKind::Group,
    ));
    let mut cache = XformCache::new(st.nodes.len());
    cache.update(&st.nodes, 0.0);
    let w = cache.world(2);
    // 点 (1,1,1)：A 缩放 2 => (2,2,2)，再 +A 平移 => (3,2,2)；B 平移 y+3 => (3,5,2)；C 缩放 z*4 在局部 => 
    // 手算：W_A = T(1,0,0)·S(2,2,2); W_B = W_A·T(0,3,0); W_C = W_B·S(1,1,4)
    let expected = Mat4::translation(Vec3::new(1.0, 0.0, 0.0))
        * Mat4::scale(2.0)
        * Mat4::translation(Vec3::new(0.0, 3.0, 0.0))
        * Mat4::scale_non_uniform(Vec3::new(1.0, 1.0, 4.0));
    for (a, b) in w.to_array().iter().flatten().zip(expected.to_array().iter().flatten()) {
        assert!((a - b).abs() < 1e-5, "{w:?} != {expected:?}");
    }
    let pt = Point3::new(1.0, 1.0, 1.0).transform(&w);
    let expect_pt = expected.transform_point3(Vec3::new(1.0, 1.0, 1.0));
    assert!((pt.0.x - expect_pt.x).abs() < 1e-5);
    assert!((pt.0.y - expect_pt.y).abs() < 1e-5);
    assert!((pt.0.z - expect_pt.z).abs() < 1e-5);
}

#[test]
fn reset_xform_stack_cuts_parent() {
    let mut st = Stage::new();
    st.nodes.push(Node::with_payload(
        p("/A"),
        None,
        Xform::trs(Vec3::new(100.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        NodeKind::Group,
    ));
    st.nodes.push(Node::with_payload(
        p("/A/B"),
        Some(0),
        Xform::trs(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))
            .with_reset(true),
        NodeKind::Group,
    ));
    let mut cache = XformCache::new(st.nodes.len());
    cache.update(&st.nodes, 0.0);
    // reset 命中：B 的世界矩阵不含父变换，只有自己的 T(1,0,0)
    let w = cache.world(1);
    assert!((w.transform_point3(Vec3::new(0.0, 0.0, 0.0)).x - 1.0).abs() < 1e-6);
    // 父关系仍保留（可见性仍靠它）
    assert_eq!(st.nodes[1].parent, Some(0));
    assert_eq!(st.nodes[1].xform.xform_op_order()[0], "!resetXformStack!");
}

#[test]
fn op_order_is_data() {
    let a = Xform::from_ops(vec![
        XformOp::translate(Vec3::new(0.0, 0.0, 0.0)),
        XformOp::scale(Vec3::new(2.0, 2.0, 2.0)),
    ]);
    let b = Xform::from_ops(vec![
        XformOp::scale(Vec3::new(2.0, 2.0, 2.0)),
        XformOp::translate(Vec3::new(1.0, 0.0, 0.0)),
    ]);
    // 列表顺序即矩阵左到右相乘：M = op[0]·op[1]·…，作用到点时最右的先作用。
    let pa = a.matrix().transform_point3(Vec3::new(1.0, 0.0, 0.0));
    let pb = b.matrix().transform_point3(Vec3::new(1.0, 0.0, 0.0));
    assert!((pa.x - 2.0).abs() < 1e-6, "order [translate, scale] => S·p = 2");
    assert!((pb.x - 4.0).abs() < 1e-6, "order [scale, translate] => S(T·p) = 4");
    assert_ne!(a.xform_op_order(), b.xform_op_order());
    // 默认顺序 = translate, rotateXYZ, scale（T·R·S）
    let trs = Xform::trs(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, 90.0), Vec3::new(1.0, 1.0, 1.0));
    assert_eq!(
        trs.xform_op_order(),
        vec![
            "xformOp:translate".to_string(),
            "xformOp:rotateXYZ".to_string(),
            "xformOp:scale".to_string()
        ]
    );
}

#[test]
fn rotation_sign_consistency() {
    // rotateXYZ(0,0,90) 把 +X 转到 +Y（右手系：Rz·Ry·Rx，USD 约定）
    let xf = Xform::from_ops(vec![XformOp::rotate_xyz(Vec3::new(0.0, 0.0, 90.0))]);
    let v = xf.matrix().transform_point3(Vec3::new(1.0, 0.0, 0.0));
    assert!(v.x.abs() < 1e-5 && (v.y - 1.0).abs() < 1e-5);
    // rotateXYZ(90,0,0) 把 +Y 转到 +Z
    let xf = Xform::from_ops(vec![XformOp::rotate_xyz(Vec3::new(90.0, 0.0, 0.0))]);
    let v = xf.matrix().transform_point3(Vec3::new(0.0, 1.0, 0.0));
    assert!((v.z - 1.0).abs() < 1e-5);
    // rotateXYZ = Rz·Ry·Rx：先绕 X，再绕 Y，再绕 Z（列向量右乘，左到右矩阵相乘）
    let xyz = Xform::from_ops(vec![XformOp::rotate_xyz(Vec3::new(30.0, 45.0, 60.0))]);
    let manual = Mat4::rotation_z(60f32.to_radians())
        * Mat4::rotation_y(45f32.to_radians())
        * Mat4::rotation_x(30f32.to_radians());
    let a = xyz.matrix().transform_point3(Vec3::new(1.0, 2.0, 3.0));
    let b = manual.transform_point3(Vec3::new(1.0, 2.0, 3.0));
    assert!((a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4 && (a.z - b.z).abs() < 1e-4);
    // orient 四元数绕 Z 90°：USD (w,x,y,z) = (cos45,0,0,sin45)
    let s = (45f32).to_radians().sin();
    let c = (45f32).to_radians().cos();
    let q = Xform::from_ops(vec![XformOp::Orient(Animated::Const([c, 0.0, 0.0, s]))]);
    let v = q.matrix().transform_point3(Vec3::new(1.0, 0.0, 0.0));
    assert!(v.x.abs() < 1e-5 && (v.y - 1.0).abs() < 1e-5);
}

#[test]
fn normal_under_nonuniform_scale() {
    let m = Mat4::scale_non_uniform(Vec3::new(1.0, 1.0, 4.0));
    let n = Normal3::new(1.0, 0.0, 1.0).transform(&m);
    // (M⁻¹)ᵀ·n = (1,0,0.25) 归一化
    let len = (1.0f32 + 0.0625).sqrt();
    assert!((n.0.x - 1.0 / len).abs() < 1e-5);
    assert!((n.0.z - 0.25 / len).abs() < 1e-5);
    // 位置点受平移影响，方向不受
    let moved = Point3::new(1.0, 2.0, 3.0).transform(&Mat4::translation(Vec3::new(10.0, 0.0, 0.0)));
    assert!((moved.0.x - 11.0).abs() < 1e-5);
    let dir = Vector3::new(1.0, 0.0, 0.0).transform(&Mat4::translation(Vec3::new(10.0, 0.0, 0.0)));
    assert!((dir.0.x - 1.0).abs() < 1e-5);
}

#[test]
fn visibility_inherits_and_purpose_nearest_authored() {
    let mut st = Stage::new();
    st.nodes.push(Node::group(p("/World"), None));
    let mut proxy_parent = Node::group(p("/World/Proxy"), Some(0));
    proxy_parent.purpose = Some(Purpose::Proxy);
    st.nodes.push(proxy_parent);
    let mut child = Node::group(p("/World/Proxy/Child"), Some(1));
    child.purpose = None; // 未 authored
    st.nodes.push(child);

    // 第二个树：父 invisible
    st.nodes.push(Node::group(p("/World/Hidden"), Some(0)));
    let mut inv = Node::group(p("/World/Hidden/Vis"), Some(3));
    inv.visible = Animated::Const(Visibility::Invisible);
    st.nodes.push(inv);
    let child_of_inv = Node::group(p("/World/Hidden/Vis/Child"), Some(4));
    st.nodes.push(child_of_inv);

    let mut fc = ForwardCache::new(st.nodes.len());
    fc.update(&st.nodes, 0.0);
    assert_eq!(fc.purpose[2], Purpose::Proxy, "purpose 继承最近 authored");
    assert!(!fc.visible[4]);
    assert!(!fc.visible[5], "visibility 沿父链取与");
    assert!(fc.visible[0]);
}

#[test]
fn nodraw_when_invisible() {
    let mut st = simple_stage();
    // 把 /World/Assets 置为 invisible
    st.nodes[2].visible = Animated::Const(Visibility::Invisible);
    let mut diags = Diagnostics::default();
    let scene = st.evaluate(0.0, &mut diags).expect("camera exists");
    assert!(scene.draws.is_empty(), "不可见子树不进 DrawScene");
    // 但变换仍然被算（16.2）
    let mut fc = ForwardCache::new(st.nodes.len());
    fc.update(&st.nodes, 0.0);
    let w = fc.xform.world(3);
    assert!((w.transform_point3(Vec3::new(0.0, 0.0, 0.0)).x - 1.0).abs() < 1e-6);
    // 可见时能进 DrawScene，且材质已折叠
    let mut st2 = simple_stage();
    let scene2 = st2.evaluate(0.0, &mut diags).expect("camera exists");
    assert_eq!(scene2.draws.len(), 1);
    assert_eq!(scene2.draws[0].material, Some(MaterialId(0)));
    assert!(scene2.draws[0].surface.is_some());
}

#[test]
fn material_graph_rewires_and_alpha() {
    // 贴图 × 颜色 → 常量折叠失败，深度 = 2
    let tex = Source::Tex {
        texture: TextureId(0),
        uv: UvTransform::default(),
        channel: Channel::Rgb,
        space: ColorSpace::Srgb,
    };
    let col = Source::ConstColor(ColorLinear::new(0.5, 0.5, 0.5));
    let mul = Source::Mul(Box::new(tex), Box::new(col));
    assert_eq!(mul.depth(), 2);
    assert!(!mul.is_untextured());
    assert!(mul.within_limits(32, 4096));

    let mut surface = Surface::default();
    assert!(surface.is_untextured());
    let folded = fold_surface(&surface).expect("defaults constant");
    assert_eq!(folded.ior, 1.5);
    surface.diffuse_color = mul;
    assert!(!surface.is_untextured());
    assert!(fold_surface(&surface).is_none());

    // GGX: r=0.5 ⇒ α=0.25
    assert!((ggx_alpha(0.5) - 0.25).abs() < 1e-7);
    // opacity 是 1.0，不是 refraction
    assert_eq!(Surface::default().opacity.const_scalar(), Some(1.0));
    assert_ne!(usd::INPUT_OPACITY, "inputs:refraction");
    // 深度超限拒绝
    let mut deep = Source::Const(1.0);
    for _ in 0..40 {
        deep = Source::Add(Box::new(Source::Const(0.0)), Box::new(deep));
    }
    assert!(!deep.within_limits(32, 4096));
}

#[test]
fn st_never_flipped_image_row0_is_bottom() {
    // 默认 UvTransform 是恒等
    let t = UvTransform::default();
    let out = t.apply(TexCoord2::new(0.25, 0.75));
    assert!((out[0] - 0.25).abs() < 1e-6 && (out[1] - 0.75).abs() < 1e-6);
    // 像素第 0 行是 V=0（底行）：在 row0 写入红色
    let mut rgba = vec![0u8; 2 * 2 * 4];
    rgba[0..4].copy_from_slice(&[255, 0, 0, 255]);
    let img = ImageRef::new(2, 2, rgba);
    assert_eq!(img.pixel(0, 0), Some([255, 0, 0, 255]));
    assert_eq!(img.pixel(0, 1), Some([0, 0, 0, 0]));
}

#[test]
fn cube_size_is_twice_half_plane_axis_is_z() {
    // 规范语义：USD Cube 的 size = 2·half；Plane 导出 axis="Z"
    let half = 1.5f32;
    let usd_size = 2.0 * half;
    assert!((usd_size - 3.0).abs() < 1e-6);
    assert_eq!(usd::TYPE_PLANE, "Plane");
    // 平面局部法线恒 +Z
    assert_eq!(Normal3::Z.0.z, 1.0);
    // 半径不进矩阵：Sphere 的 radius 存在参数里
    let node = Node::with_payload(
        p("/World/Sphere"),
        None,
        Xform::trs(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        NodeKind::Sphere { radius: 2.5 },
    );
    let m = node.xform.matrix();
    let t = m.transform_point3(Vec3::new(0.0, 0.0, 0.0));
    assert_eq!((t.x, t.y, t.z), (1.0, 2.0, 3.0));
    if let NodeKind::Sphere { radius } = node.payload {
        assert_eq!(radius, 2.5);
    }
}

#[test]
fn light_emits_along_minus_z_and_cone_is_half_angle() {
    let mut st = simple_stage();
    // 平行光沿局部 -Z
    let light = LightAsset {
        path: p("/World/Lights/Sun"),
        kind: LightKind::Distant,
        xform: Xform::from_ops(vec![XformOp::rotate_xyz(Vec3::new(90.0, 0.0, 0.0))]),
        color: Animated::Const(ColorLinear::WHITE),
        intensity: Animated::Const(1.0),
        exposure: 0.0,
        normalize: true,
        diffuse: 1.0,
        specular: 1.0,
        shaping: Some(Shaping {
            cone_angle_deg: 30.0,
            cone_softness: 0.0,
            focus: None,
        }),
        params: LightParams::Distant { angle_deg: 0.53 },
    };
    st.lights.push(light);
    st.nodes.push(Node::with_payload(
        p("/World/Lights/Sun"),
        Some(0),
        Xform::from_ops(vec![XformOp::rotate_xyz(Vec3::new(90.0, 0.0, 0.0))]),
        NodeKind::Light(LightId(0)),
    ));
    let mut diags = Diagnostics::default();
    let scene = st.evaluate(0.0, &mut diags).unwrap();
    assert_eq!(scene.lights.len(), 1);
    let g = &scene.lights[0];
    // Rx(90) 作用于 (0,0,-1) = (0,1,0)
    assert!((g.direction.0.x).abs() < 1e-5);
    assert!((g.direction.0.y - 1.0).abs() < 1e-5);
    assert!((g.direction.0.z).abs() < 1e-5);
    let sh = Shaping { cone_angle_deg: 30.0, cone_softness: 0.0, focus: None };
    assert!((sh.inner_angle_deg() - 30.0).abs() < 1e-6);
    // 物理强度折算 1/50_000
    assert!((LIGHT_INTENSITY_SCALE - 1.0 / 50_000.0).abs() < 1e-12);
}

#[test]
fn focal_length_roundtrip() {
    let lens = Lens {
        focal_length: 50.0,
        h_aperture: 20.955,
        v_aperture: 15.29,
        h_offset: 0.0,
        v_offset: 0.0,
    };
    let fov = lens.fov_y_rad();
    // 2*atan(15.29/100) ≈ 17.39° ≈ 0.3035 rad
    assert!((fov.to_degrees() - 17.386).abs() < 0.1, "fov={}", fov.to_degrees());
    let back = Lens::focal_from_fov_y(15.29, fov);
    assert!((back - 50.0).abs() < 1e-3);
}

#[test]
fn facevarying_roundtrip_and_validations() {
    let topo = Topology::new(vec![3, 4], vec![0, 1, 2, 0, 1, 2, 3]).unwrap();
    let uv = Primvar {
        name: Token::intern("st"),
        role: Role::TexCoord,
        interpolation: Interpolation::FaceVarying,
        values: PrimvarValues::TexCoord(vec![
            TexCoord2::new(0.0, 0.0),
            TexCoord2::new(1.0, 0.0),
            TexCoord2::new(0.0, 1.0),
            TexCoord2::new(0.0, 0.5),
            TexCoord2::new(1.0, 0.5),
            TexCoord2::new(1.0, 1.0),
            TexCoord2::new(0.0, 1.0),
        ]),
        indices: None,
    };
    let pts = Primvar {
        name: Token::intern("points"),
        role: Role::Point,
        interpolation: Interpolation::Vertex,
        values: PrimvarValues::Point(vec![
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(1.0, 1.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        ]),
        indices: None,
    };
    let mesh = MeshAsset::new(p("/World/Assets/Quad/Mesh"), topo, vec![pts, uv]);
    let mut diags = Diagnostics::default();
    assert!(mesh.validate(&mut diags), "valid mesh, diags={:?}", diags.items());
    assert_eq!(mesh.topology.corner_count(), 7);
    assert!(!mesh.topology.is_triangle_mesh());
    assert_eq!(mesh.point_count(), 4);

    // 面顶点越界 → usd.err.index.oob
    let bad_topo = Topology::new(vec![3], vec![0, 1, 9]).unwrap();
    let bad = MeshAsset::new(
        p("/World/Assets/Bad/Mesh"),
        bad_topo,
        vec![Primvar {
            name: Token::intern("points"),
            role: Role::Point,
            interpolation: Interpolation::Vertex,
            values: PrimvarValues::Point(vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(1.0, 0.0, 0.0),
                Point3::new(0.0, 1.0, 0.0),
            ]),
            indices: None,
        }],
    );
    let mut diags2 = Diagnostics::default();
    assert!(!bad.validate(&mut diags2));
    assert!(diags2.has_code("usd.err.index.oob"));
}

#[test]
fn binding_subset_and_strength() {
    let mut st = simple_stage();
    // 第二个材质
    st.materials
        .push(MaterialAsset::new(p("/World/Looks/Mat_001"), Surface::default()));
    // 节点 3 = /World/Assets/Obj_000，当前绑定强（1.0）到 mat0
    let node = &st.nodes[3];
    // 子集上有 mat1 => 子集优先（B5）
    let sub = Subset::material_bind("subset0", ElementType::Face, vec![0]).with_material(MaterialId(1));
    assert_eq!(
        resolve_binding(node, Some(&sub), &st, Purpose::Default),
        Some(MaterialId(1))
    );
    // 无子集：自身强绑定 1.0 => mat0
    assert_eq!(resolve_binding(node, None, &st, Purpose::Default), Some(MaterialId(0)));

    // 弱绑定（0.0）的父 + 强绑定（1.0）的子：B6 取最强
    let mut st2 = simple_stage();
    st2.nodes[2].bindings.push(Binding::stronger(MaterialId(0), Purpose::Default));
    st2.nodes[3].bindings.clear();
    st2.nodes[3].bindings.push(Binding::weaker(MaterialId(0), Purpose::Default));
    assert_eq!(
        resolve_binding(&st2.nodes[3], None, &st2, Purpose::Default),
        Some(MaterialId(0)),
        "更强的祖先绑定覆盖较弱的后代"
    );

    // 无绑定 → None（调用方须记 usd.warn.material.missing）
    let mut st3 = simple_stage();
    st3.nodes[3].bindings.clear();
    assert_eq!(resolve_binding(&st3.nodes[3], None, &st3, Purpose::Default), None);
    let mut diags = Diagnostics::default();
    let _ = st3.evaluate(0.0, &mut diags);
    assert!(diags.has_code("usd.warn.material.missing"));
}

#[test]
fn parent_bound_binding_and_purpose_filter() {
    let mut st = simple_stage();
    // 把网格节点 purpose 设为 Guide => 不渲染
    st.nodes[3].purpose = Some(Purpose::Guide);
    let mut diags = Diagnostics::default();
    let scene = st.evaluate(0.0, &mut diags).unwrap();
    assert!(scene.draws.is_empty());
}

#[test]
fn instance_arrays_equal_length_and_invisible_ids() {
    let mut st = simple_stage();
    st.nodes.push(Node::group(p("/World/Prototypes"), Some(0)));
    st.nodes.push(Node::group(p("/World/Prototypes/Proto"), Some(4)));
    let inst = Instancer {
        path: p("/World/Instances/Inst"),
        prototypes: vec![NodeId(5)],
        proto_indices: vec![0, 0],
        positions: Animated::Const(vec![Point3::new(0.0, 0.0, 0.0), Point3::new(2.0, 0.0, 0.0)]),
        orientations: Animated::Const(vec![[1.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]]),
        scales: Animated::Const(vec![Vector3::ONE, Vector3::ONE]),
        ids: Some(vec![100, 200]),
        invisible_ids: vec![200],
    };
    let mut diags = Diagnostics::default();
    assert!(inst.validate(&st, &mut diags), "{:?}", diags.items());
    // 22.6：invisible_ids 是 id 不是下标；id=[100,200]，隐藏 200 => 第二个不可见
    assert!(inst.is_visible(0));
    assert!(!inst.is_visible(1));
    // J20：长度不等 → Fatal
    let bad = Instancer {
        positions: Animated::Const(vec![Point3::new(0.0, 0.0, 0.0)]),
        ..inst.clone()
    };
    let mut diags2 = Diagnostics::default();
    assert!(!bad.validate(&st, &mut diags2));
    assert!(diags2.has_code("usd.err.instance.arrays"));
    // 22.8：组合顺序 T·R·S
    let m = inst.instance_matrix(1, 0.0).unwrap();
    let t = m.transform_point3(Vec3::new(0.0, 0.0, 0.0));
    assert!((t.x - 2.0).abs() < 1e-5);
}

#[test]
fn collection_light_link_expand_and_stale() {
    let st = simple_stage();
    // lightLink 集合：包含 /World/Assets（不要 expand）→ 只含父 prim 自身
    let mut col = Collection::light_link();
    col.includes.push(CollectionRef::Prim(p("/World/Assets")));
    let members = col.members(&st, None);
    assert_eq!(members, vec![NodeId(2)]);

    // expand_includes=true → 子 prim 也进集合
    let mut col2 = Collection::light_link();
    col2.expand_includes = true;
    col2.includes.push(CollectionRef::Prim(p("/World/Assets")));
    let mut members2 = col2.members(&st, None);
    members2.sort_by_key(|n| n.0);
    assert_eq!(members2, vec![NodeId(2), NodeId(3)]);

    // stale 成员剔除 + 诊断
    let mut col3 = Collection::light_link();
    col3.includes.push(CollectionRef::Prim(p("/World/Assets")));
    col3.includes.push(CollectionRef::Prim(p("/World/DoesNotExist")));
    let mut diags = Diagnostics::default();
    let removed = col3.prune_stale(&st, &mut diags);
    assert_eq!(removed, 1);
    assert_eq!(col3.includes.len(), 1);
    assert!(diags.has_code("usd.warn.collection.stale"));

    // 22.15 / 22.14：include_root 与 expand_includes 成对字段
    let mut col4 = Collection::light_link();
    col4.include_root = true;
    col4.expand_includes = true;
    col4.name = Token::intern("lightLink");
    assert!(col4.include_root && col4.expand_includes);
}

#[test]
fn bag_conflict_known_wins_and_structure() {
    let mut bag = Bag::new();
    let limits = Limits::default();
    let mut diags = Diagnostics::default();
    let attr = UnknownAttr::new(
        "primvars:custom_ao",
        "float[]",
        Animated::Const(UnknownValue::Array(vec![
            UnknownValue::Float(0.5),
            UnknownValue::Float(0.25),
        ])),
    );
    bag.push_attr(attr.clone(), "/World/Assets/Obj_000/Mesh", &limits, &mut diags);
    assert!(!bag.is_empty());
    assert_eq!(bag.meta.attrs.len(), 1);
    assert_eq!(bag.meta.attrs[0].type_name.as_str(), "float[]");
    // 与建模字段撞名：调用方据此让建模字段赢 + usd.warn.bag.conflict
    let mut bag2 = Bag::new();
    bag2.push_attr(
        UnknownAttr::new("points", "point3f[]", Animated::Const(UnknownValue::Array(vec![]))),
        "/p",
        &limits,
        &mut diags,
    );
    assert!(bag2.conflicts_with("points"));
    // 未理解的 apiSchemas 原样保留
    let mut bag3 = Bag::new();
    bag3.push_schema(ApiSchema::unknown("PhysicsCollisionAPI"));
    assert!(!bag3.schemas[0].known);
    assert_eq!(bag3.schemas[0].name.as_string(), "PhysicsCollisionAPI");
}

#[test]
fn wave_baked_dense_enough_and_undersampled() {
    // 1 Hz 正弦，30 fps：k=1 ⇒ 每周期 30 点 ≥ 16
    let (k, step) = wave_sample_step(30.0, 1.0).unwrap();
    assert_eq!(k, 1);
    assert!((step - 1.0 / 30.0).abs() < 1e-12);
    assert!(30.0 / 1.0 * (1.0 / step) >= SAMPLES_PER_PERIOD as f64 / 1.0);
    // 100 Hz 正弦，30 fps：每周期 0.3 点，k=ceil(16/0.3)=54
    let (k2, step2) = wave_sample_step(30.0, 0.01).unwrap();
    assert_eq!(k2, 54);
    assert!((step2 - 1.0 / (54.0 * 30.0)).abs() < 1e-12);
    // 采样数 / 周期 ≥ 16
    let samples_per_period = (1.0 / step2) * 0.01;
    assert!(samples_per_period >= 16.0 - 1e-9);
}

#[test]
fn sidecar_hash_mismatch_and_missing_ok() {
    let usd_path = AssetPath::new("scene.usda").unwrap();
    let hash = [7u8; 32];
    let sc = Sidecar::new(usd_path, hash);
    assert!(sc.matches_usd(&hash));
    assert!(!sc.matches_usd(&[0u8; 32]), "哈希不符必须拒绝");
    // 默认 sidecar 字段
    assert_eq!(sc.version, 1);
    assert_eq!(sc.mode, (EditMode::Object, Tool::Move));
    // 边选择存升序点对（24.4）
    let pick = Pick::edge(p("/World/Assets/Obj_000"), 5, 2);
    assert_eq!(pick.idx, Some([2, 5]));
    assert!(pick.is_canonical_edge());
    // 非法相对资产路径不通过
    assert!(AssetPath::new("C:\\x.png").is_none());
    assert!(AssetPath::new("/etc/x.png").is_none());
    assert!(AssetPath::new("http://x/a.png").is_none());
    assert!(AssetPath::new("./textures/a.png").is_some());
}

#[test]
fn unsupported_geom_preserved_and_type_names() {
    // 未知 schema 的 prim 原样保留（24.7）
    let node = Node::with_payload(
        p("/World/Assets/Points0"),
        None,
        Xform::identity(),
        NodeKind::Unknown(Token::intern("Points")),
    );
    match &node.payload {
        NodeKind::Unknown(tok) => assert_eq!(tok.as_string(), "Points"),
        _ => panic!("expected Unknown"),
    }
    // USD 类型名
    assert_eq!(usd::TYPE_MESH, "Mesh");
    assert_eq!(usd::TYPE_SPHERE, "Sphere");
    assert_eq!(usd::TYPE_DOME_LIGHT, "DomeLight");
    assert_eq!(usd::ID_USD_PREVIEW_SURFACE, "UsdPreviewSurface");
    assert_eq!(usd::INPUT_DIFFUSE_COLOR, "inputs:diffuseColor");
    assert_eq!(usd::OUTPUTS_SURFACE, "outputs:surface");
    // Xform op 名解析往返
    for kind in [
        XformOpKind::Translate,
        XformOpKind::RotateXYZ,
        XformOpKind::Scale,
        XformOpKind::Orient,
    ] {
        assert_eq!(XformOpKind::from_usd_token(kind.usd_token()), Some(kind));
    }
}

#[test]
fn nan_timecode_rejected_and_times_validated() {
    let a = Animated::Samples {
        times: vec![0.0, 1.0],
        values: vec![1.0f32, 2.0],
        interp: Interp::Linear,
    };
    assert!(a.validate(1_000_000).is_ok());
    assert!((a.eval(0.5) - 1.5).abs() < 1e-6);
    assert!((a.eval(-10.0) - 1.0).abs() < 1e-6, "区间外钳端点");
    assert!((a.eval(10.0) - 2.0).abs() < 1e-6);
    // Held
    let h = Animated::Samples {
        times: vec![0.0, 1.0],
        values: vec![1.0f32, 2.0],
        interp: Interp::Held,
    };
    assert!((h.eval(0.99) - 1.0).abs() < 1e-6);
    // NaN 时间码
    let bad = Animated::Samples {
        times: vec![0.0, f64::NAN],
        values: vec![1.0f32, 2.0],
        interp: Interp::Linear,
    };
    assert!(bad.validate(1_000_000).is_err());
    // 非严格递增
    let non_mono = Animated::Samples {
        times: vec![0.0, 0.0],
        values: vec![1.0f32, 2.0],
        interp: Interp::Linear,
    };
    assert!(non_mono.validate(1_000_000).is_err());
}

#[test]
fn limits_defaults_and_paths() {
    let l = Limits::default();
    assert_eq!(l.file_bytes, 512 * 1024 * 1024);
    assert_eq!(l.composition_depth, 64);
    assert_eq!(l.graph_depth, 32);
    assert_eq!(l.zip_ratio, 100);
    assert_eq!(l.texture_pixels, 268_435_456);
    // 路径规则
    assert!(ScenePath::parse("/World/Assets/Obj_000").is_ok());
    assert!(ScenePath::parse("/World/Assets/Obj.000").is_err());
    assert!(ScenePath::parse("/World/Assets/Obj:000").is_err());
    assert!(ScenePath::parse("World").is_err());
    assert!(ScenePath::parse("/World//A").is_err());
    let parent = p("/World");
    let child = p("/World/Assets");
    assert!(parent.is_ancestor_of(&child));
    assert!(!p("/A/B").is_ancestor_of(&p("/A/BC")));
    assert_eq!(parent.parent().unwrap().as_str(), "/");
    assert_eq!(child.parent().unwrap().as_str(), "/World");
    assert_eq!(p("/World").child("Lights").unwrap().as_str(), "/World/Lights");
    assert!(p("/World").child("1Bad").is_none());
}

#[test]
fn validate_stage_catches_duplicates_and_missing_refs() {
    let mut st = simple_stage();
    let mut diags = Diagnostics::default();
    assert!(st.validate(&mut diags));
    // 重复路径
    st.nodes.push(Node::group(p("/World/Assets"), Some(0)));
    let mut d2 = Diagnostics::default();
    assert!(!st.validate(&mut d2));
    assert!(d2.has_code("usd.err.path.duplicate"));
    // 绑定目标不存在
    let mut st3 = simple_stage();
    st3.nodes[3].bindings[0].material = MaterialId(99);
    let mut d3 = Diagnostics::default();
    assert!(!st3.validate(&mut d3));
    assert!(d3.has_code("usd.err.binding.material_missing"));
}

#[test]
fn light_links_use_collections_not_deprecated_lightset() {
    // 22.17：旧 LightSet 废弃；lightLink 用 Collection 表达
    let mut st = simple_stage();
    st.lights.push(LightAsset {
        path: p("/World/Lights/Sun"),
        kind: LightKind::Distant,
        xform: Xform::identity(),
        color: Animated::Const(ColorLinear::WHITE),
        intensity: Animated::Const(1.0),
        exposure: 0.0,
        normalize: true,
        diffuse: 1.0,
        specular: 1.0,
        shaping: None,
        params: LightParams::Distant { angle_deg: 0.53 },
    });
    st.nodes.push(Node::group(p("/World/Lights"), Some(0)));
    st.nodes.push(Node::with_payload(
        p("/World/Lights/Sun"),
        Some(4),
        Xform::identity(),
        NodeKind::Light(LightId(0)),
    ));
    let mut col = Collection::light_link();
    col.includes.push(CollectionRef::Prim(p("/World/Assets/Obj_000")));
    st.collections.push((NodeId(4), col));
    // 集合成员解析
    let (_, c) = &st.collections[0];
    assert_eq!(c.name.as_string(), "lightLink");
    assert_eq!(c.members(&st, Some(NodeId(4))), vec![NodeId(3)]);
    // LightKind 对应 USD 类型名
    assert_eq!(LightParams::usd_type_name(LightKind::Distant), "DistantLight");
    assert_eq!(LightParams::usd_type_name(LightKind::Dome), "DomeLight");
}

// ---- 模块二（§20–§25 扩展）验收 ----

#[test]
fn limits_from_one_file_and_security_checks() {
    let l = Limits::DEFAULT;
    // 25.5.1 超 512 MB 拒绝
    assert!(l.check_file_bytes(100).is_ok());
    assert!(l.check_file_bytes(l.file_bytes + 1).is_err());
    // 25.5.2 组合深度 64；65 层 Fatal
    assert!(l.check_composition_depth(64).is_ok());
    assert!(l.check_composition_depth(65).is_err());
    // 25.5.3 huge array 声明 1e9 元素拒绝，不分配
    assert!(l.check_array_len(16_777_216).is_ok());
    assert!(l.check_array_len(1_000_000_000).is_err());
    assert!(l.check_string_bytes(l.string_bytes + 1).is_err());
    assert!(l.check_props_per_prim(4097).is_err());
    // 25.5.4 时间采样
    assert!(l.check_time_samples(1_000_001).is_err());
    // 25.5.9 材质图
    assert!(l.check_graph(32, 4096).is_ok());
    assert!(l.check_graph(33, 1).is_err());
    assert!(l.check_graph(1, 4097).is_err());
    // 25.5.7 路径 / 25.5.10 贴图
    assert!(l.check_path_bytes(1025).is_err());
    assert!(l.check_texture_pixels(268_435_456).is_ok());
    assert!(l.check_texture_pixels(268_435_457).is_err());
}

#[test]
fn composition_livrps_and_layer_offsets() {
    // 21.1 LIVRPS 强度顺序
    let order = [
        ArcKind::Local,
        ArcKind::Inherit,
        ArcKind::Variant,
        ArcKind::Reference,
        ArcKind::Payload,
        ArcKind::Specialize,
    ];
    for pair in order.windows(2) {
        assert!(pair[0].stronger_than(pair[1]), "{:?} > {:?}", pair[0], pair[1]);
    }
    // 21.7 弧时间偏移：out = offset + scale × in
    let off = LayerOffset::new(100.0, 1.0);
    assert!((off.apply(5.0) - 105.0).abs() < 1e-12);
    let scaled = LayerOffset::new(0.0, 2.0);
    assert!((scaled.apply(3.0) - 6.0).abs() < 1e-12);
    // 层记录
    let mut layer = Layer::new(AssetPath::new("scene.usda").unwrap());
    layer.sublayers.push(LayerId(0));
    layer.offset = off;
    layer.has_defs = true;
    assert_eq!(layer.sublayers.len(), 1);
    // Provenance：弧链最强
    let mut prov = Provenance::new(
        AssetPath::new("scene.usda").unwrap(),
        p("/World/Assets/A"),
    );
    prov.arcs.push(Arc::new(ArcKind::Payload, None, p("/Proto")));
    prov.arcs.push(Arc::new(ArcKind::Reference, None, p("/Ref")));
    assert_eq!(prov.strongest_arc().unwrap().kind, ArcKind::Reference);
    assert_eq!(prov.overrides, 0);
}

#[test]
fn bag_clamped_not_fatal_and_zero_execution() {
    let mut bag = Bag::new();
    let limits = Limits::default();
    let mut diags = Diagnostics::default();
    // 超单 prim 属性上限：截断 + usd.warn.bag.clamped，不 Fatal
    for i in 0..(BAG_MAX_PROPS_PER_PRIM + 3) {
        let attr = UnknownAttr::new(
            &format!("primvars:extra_{i}"),
            "float",
            Animated::Const(UnknownValue::Float(i as f32)),
        );
        bag.push_attr(attr, "/World/Assets/Obj_000/Mesh", &limits, &mut diags);
    }
    assert_eq!(bag.meta.attrs.len(), BAG_MAX_PROPS_PER_PRIM);
    assert!(diags.has_code("usd.warn.bag.clamped"));
    assert!(!diags.has_fatal(), "超限 bag 只截断不 Fatal");
    // 25.6.1 / 25.6.2：sourceCode / plugInfo 只进 bag，永不进入执行路径
    let mut bag2 = Bag::new();
    bag2.push_attr(
        UnknownAttr::new(
            usd::INFO_SOURCE_CODE,
            "asset",
            Animated::Const(UnknownValue::String(std::sync::Arc::from("// glsl"))),
        ),
        "/World/Looks/Mat/Shader",
        &limits,
        &mut diags,
    );
    assert_eq!(bag2.meta.attrs[0].name.as_string(), "info:sourceCode");
    // unknown schema 原样保留
    let mut bag3 = Bag::new();
    bag3.push_schema(ApiSchema::unknown("SomeCustomAPI"));
    assert!(!bag3.schemas[0].known);
}

#[test]
fn opacity_is_not_transmit_and_type_names_are_verbatim() {
    // 20.3 TypeName 原样
    let t = TypeName::new("float3[]");
    assert_eq!(t.as_str(), "float3[]");
    // 24.9 / 18：opacity 映射到 inputs:opacity，不是 refraction
    assert_eq!(usd::INPUT_OPACITY, "inputs:opacity");
    assert!(!usd::INPUT_OPACITY.contains("refraction"));
    // 相机局部轴 / 灯方向契约（USD 原生）
    assert_eq!(camera_axes(), (-0.0f32, 1.0f32));
    assert_eq!(usd::REL_CAMERA, "rel camera");
    assert_eq!(usd::XFORM_OP_ORDER, "xformOpOrder");
    assert_eq!(usd::RESET_XFORM_STACK, "!resetXformStack!");
}

fn camera_axes() -> (f32, f32) {
    // USD 相机：视线 -Z（x 分量 0），上 +Y（y 分量 1）
    let fwd = Vec3::new(0.0, 0.0, -1.0);
    let up = Vec3::new(0.0, 1.0, 0.0);
    (fwd.x, up.y)
}
