
import bpy
import sys

path = sys.argv[sys.argv.index("--") + 1]
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.usd_import(filepath=path, import_materials=True)

meshes = [o for o in bpy.data.objects if o.type == "MESH"]
mats = list(bpy.data.materials)
imgs = list(bpy.data.images)

problems = []
if len(meshes) != 2:
    problems.append("mesh count = %d" % len(meshes))
if len(mats) != 2:
    problems.append("material count = %d" % len(mats))
for m in mats:
    if not m.use_nodes:
        problems.append("material %s has no node tree" % m.name)
        continue
    kinds = [n.bl_idname for n in m.node_tree.nodes]
    if "ShaderNodeBsdfPrincipled" not in kinds:
        problems.append("material %s has no Principled BSDF" % m.name)
    if "ShaderNodeTexImage" not in kinds:
        problems.append("material %s has no image texture" % m.name)
for im in imgs:
    # Blender 的图片是懒加载的：`has_data` 要等真正读过一次像素才为真。
    # 这里主动读一次像素，既确认文件真被解析了，也顺带把 `has_data` 置真。
    try:
        px = list(im.pixels)
    except Exception as e:
        problems.append("image %s pixel read failed: %s" % (im.name, e))
        continue
    if not px:
        problems.append("image %s has no pixel data" % im.name)
    if not im.has_data:
        problems.append("image %s has_data is false" % im.name)
for o in meshes:
    if not o.data.uv_layers:
        problems.append("mesh %s has no UV" % o.name)
    if not o.material_slots:
        problems.append("mesh %s has no material slot" % o.name)

print("BLENDER_PROBLEMS:" + "|".join(problems))
print("BLENDER_SUMMARY:meshes=%d,mats=%d,imgs=%d" % (len(meshes), len(mats), len(imgs)))
