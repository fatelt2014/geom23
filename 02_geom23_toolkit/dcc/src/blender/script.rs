// USD 符合性待核：未过契约 §21 三闸
//! 给 Blender 端的最小导入脚本：`bpy.ops.wm.usd_import`。
//! 只负责「把交换文件交给 Blender」，不做轴换算 / 单位缩放 / 材质重建——USD 层自带
//! `upAxis="Z"`、`metersPerUnit=1`、`UsdPreviewSurface`，Blender 的 USD 导入器自己按 §27.9 读。

/// 生成一份可直接 `blender --background --python <script>` 用的导入脚本。
/// `path` 原样写进 `filepath`（脚本由调用方落盘，本层不写文件）。
pub fn import_script(path: &str) -> String {
    format!(
        "import bpy\n\
         \n\
         # geom23 DCC 适配层生成：USD 交换文件导入（upAxis=Z / metersPerUnit=1）。\n\
         # 口径：不读 .blend；几何 / 材质 / 相机 / 灯全由 USD 导入器按文件解析。\n\
         bpy.ops.wm.usd_import(filepath=r\"{path}\")\n\
         bpy.context.scene.unit_settings.system = 'METRIC'\n\
         bpy.context.scene.unit_settings.scale_length = 1.0\n"
    )
}
