"""Models every 3D object of Kosh and writes web/models/*.glb
blender -b --factory-startup -P models/build.py            Front of a vehicle looks along +X, sizes in metres."""
import bpy, math, os, random
from mathutils import Vector, Matrix, noise
OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'web', 'models'); os.makedirs(OUT, exist_ok=True)
MATS = dict(orange=('#F26A1B', .38, 0), white=('#F4F2EC', .36, 0), black=('#16191B', .62, 0), rubber=('#1B1C1E', .9, 0), steel=('#9BA3A8', .34, .9), dark=('#2C3236', .5, .4), glass=('#10202B', .06, .3), head=('#FFF6DE', .2, 0), tail=('#D8150F', .3, 0), amber=('#FFA012', .3, 0), red=('#C8231C', .5, 0), vest=('#D6F32B', .5, 0),
            green=('#1E6B4A', .55, 0), lid=('#154C36', .5, 0), cab=('#1F8F4E', .34, 0), skin=('#4DB973', .4, 0), rib=('#3BA362', .4, 0), deep=('#14693A', .42, 0), leaf=('#6DBB4A', .36, 0), leaf2=('#8CCB66', .42, 0), teal=('#12806A', .36, 0), teal2=('#2FA48B', .42, 0), pine=('#0F5B45', .4, 0), steelgreen=('#2F8F5B', .45, .25), hdpe=('#39A85C', .58, 0), hdpelid=('#1F7A41', .5, 0), moss=('#2B7650', .6, .1), inox=('#C9D0CD', .28, .85), paving=('#A9ADA8', .8, 0), rubbish=('#6E6A5C', .95, 0), card=('#B08A5B', .9, 0), zinc=('#8E979B', .42, .75), bag=('#22262B', .32, 0), bagblue=('#2F5FA8', .34, 0), baggrey=('#B9BDBE', .4, 0), sofa=('#8A4B3A', .9, 0), wood=('#9A744C', .8, 0), yellow=('#F2B21B', .42, 0))
def mat(n):
    m = bpy.data.materials.get(n)
    if m: return m
    c, r, k = MATS[n]; m = bpy.data.materials.new(n); m.use_nodes = True; b = m.node_tree.nodes['Principled BSDF']
    rgb = [int(c[i:i + 2], 16) / 255 for i in (1, 3, 5)]; rgb = [x / 12.92 if x < .04045 else ((x + .055) / 1.055) ** 2.4 for x in rgb]
    b.inputs['Base Color'].default_value = (*rgb, 1); b.inputs['Roughness'].default_value = r; b.inputs['Metallic'].default_value = k
    if n in ('head', 'tail', 'amber'): b.inputs['Emission Color'].default_value = (*rgb, 1); b.inputs['Emission Strength'].default_value = .6
    return m
def done(o, m, bevel=0, seg=2, group=None):
    o.data.materials.clear(); o.data.materials.append(mat(m)); bpy.context.view_layer.objects.active = o
    if bevel: q = o.modifiers.new('b', 'BEVEL'); q.width = bevel; q.segments = seg; q.limit_method = 'ANGLE'; q.angle_limit = .6; q.harden_normals = True; bpy.ops.object.modifier_apply(modifier='b')
    for p in o.data.polygons: p.use_smooth = True
    for x in bpy.context.selected_objects: x.select_set(False)
    o.select_set(True); bpy.ops.object.shade_auto_smooth(angle=.6) if hasattr(bpy.ops.object, 'shade_auto_smooth') else None
    for md in list(o.modifiers): bpy.ops.object.modifier_apply(modifier=md.name)
    (group if group is not None else PARTS).append(o); return o
def mesh(v, f):
    m = bpy.data.meshes.new('m'); m.from_pydata(v, [], f); m.update(); o = bpy.data.objects.new('o', m); bpy.context.collection.objects.link(o); return o
def box(x0, x1, y0, y1, z0, z1, m, bevel=.02, seg=2, group=None):
    v = [(x, y, z) for x in (x0, x1) for y in (y0, y1) for z in (z0, z1)]
    return done(mesh(v, [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]), m, bevel, seg, group)
def slab(pts, y0, y1, m, bevel=.03, seg=2, group=None):
    """A side view (x, z) given a width."""
    n = len(pts); s = sum(pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1] for i in range(n)); pts = pts if s > 0 else pts[::-1]
    v = [(x, y0, z) for x, z in pts] + [(x, y1, z) for x, z in pts]; f = [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1))] + [(i, i + n, (i + 1) % n + n, (i + 1) % n) for i in range(n)]
    return done(mesh(v, f), m, bevel, seg, group)
def tube(a, b, r, m, n=12, group=None, bevel=0):
    a, b = Vector(a), Vector(b); d = b - a; bpy.ops.mesh.primitive_cylinder_add(vertices=n, radius=r, depth=d.length, location=(a + b) / 2, rotation=d.to_track_quat('Z', 'Y').to_euler()); o = bpy.context.object; bpy.ops.object.transform_apply(); return done(o, m, bevel, 2, group)
def join(parts, name, pivot=(0, 0, 0)):
    for x in bpy.context.selected_objects: x.select_set(False)
    for p in parts: p.select_set(True)
    bpy.context.view_layer.objects.active = parts[0]
    if len(parts) > 1: bpy.ops.object.join()
    o = bpy.context.object; o.name = name; o.data.transform(Matrix.Translation(-Vector(pivot))); o.location = pivot; return o
def clear(): bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(); PARTS.clear()
def save(name):
    bpy.ops.object.select_all(action='SELECT'); bpy.ops.export_scene.gltf(filepath=os.path.join(OUT, name + '.glb'), export_format='GLB', export_apply=True, export_yup=True, export_texcoords=False, export_animations=False)
    print('MODEL', name, sum(len(p.vertices) - 2 for o in bpy.context.scene.objects if o.type == 'MESH' for p in o.data.polygons), 'triangles')
PARTS = []

def wheel(x, y, out, dual):
    g = []; r = .5
    for k in range(2 if dual else 1):
        w = .29; c = y - out * (k * .34); tube((x, c - w / 2, r), (x, c + w / 2, r), r, 'rubber', 36, g, .045)
    f = y + out * .148; tube((x, f - out * .05, r), (x, f + out * .004, r), .3, 'steel', 28, g, .02); tube((x, f, r), (x, f + out * (.02 if dual else .07), r), .13, 'dark', 20, g, .015)
    for i in range(10): a = i * math.tau / 10; tube((x + math.cos(a) * .2, f, r + math.sin(a) * .2), (x + math.cos(a) * .2, f + out * .03, r + math.sin(a) * .2), .018, 'dark', 6, g)
    return g
def cab(c='cab', dark='deep', top=3.14):
    """Low city cab, front at x = 4.66."""
    W = 1.24; h = lambda z: z if z < 1.8 else 1.8 + (z - 1.8) * (top - 1.8) / 1.34
    slab([(2.62, .52), (4.52, .46), (4.64, .62), (4.66, 1.25), (4.58, 1.75), (4.36, h(2.95)), (4.2, h(3.14)), (2.72, h(3.14)), (2.62, h(3.04))], -W, W, c, .09, 4)
    slab([(4.628, 1.32), (4.60, 1.72), (4.405, h(2.80)), (4.43, h(2.81)), (4.635, 1.74), (4.66, 1.33)], -1.12, 1.12, 'glass', .02)
    box(4.33, 4.44, -1.14, 1.14, h(2.84), h(2.98), 'black', .02); box(4.6, 4.72, -1.18, 1.18, .42, .74, dark, .05, 3); box(4.63, 4.69, -.72, .72, .84, 1.2, 'black', .03)
    for k in range(4): box(4.675, 4.7, -.66, .66, .88 + k * .078, .915 + k * .078, 'steel', .008)
    for s in (-1, 1):
        box(4.6, 4.7, *sorted((s * .78, s * 1.16)), .84, 1.05, 'black', .03); tube((4.66, s * .88, .945), (4.715, s * .88, .945), .075, 'head', 20); tube((4.66, s * 1.06, .945), (4.712, s * 1.06, .945), .055, 'head', 20); box(4.62, 4.7, *sorted((s * 1.0, s * 1.2)), 1.09, 1.14, 'amber', .01)
        y = sorted((s * (W - .01), s * (W + .012))); slab([(2.86, 1.6), (4.42, 1.5), (4.22, h(2.78)), (2.86, h(2.78))], *y, 'glass', .01)
        box(3.5, 3.54, *sorted((s * W, s * (W + .02))), 1.52, h(2.78), 'black', .005); box(2.95, 3.2, *sorted((s * W, s * (W + .035))), 1.36, 1.41, 'black', .012); box(2.76, 2.79, *sorted((s * W, s * (W + .008))), .72, h(2.9), 'dark', 0); box(4.44, 4.465, *sorted((s * (W - .02), s * (W + .006))), .66, 1.5, 'dark', 0)
        for z in (.34, .58): box(2.72, 2.95, *sorted((s * .95, s * (W + .02))), z, z + .05, 'steel', .01)
        tube((4.3, s * W, h(2.9)), (4.5, s * 1.5, h(2.84)), .018, 'black', 8); tube((4.3, s * W, 1.9), (4.5, s * 1.5, 1.98), .018, 'black', 8); box(4.46, 4.55, *sorted((s * 1.38, s * 1.6)), 2.02, h(2.56), 'black', .035, 3); box(4.455, 4.463, *sorted((s * 1.41, s * 1.57)), 2.07, h(2.5), 'steel', .004); tube((4.66, s * .1, 1.36), (4.56, s * .78, 1.9), .012, 'black', 6)
        slab([(3.35 + math.cos(a) * .64, .5 + math.sin(a) * .64) for a in [math.pi * k / 14 for k in range(15)]], *sorted((s * .7, s * (W + .008))), 'black', .01)
def frame(back, xs=()):
    for s in (-1, 1): box(back, 4.2, s * .42 - .06, s * .42 + .06, .62, .86, 'dark')
    for x in xs: box(x - .05, x + .05, -.42, .42, .66, .82, 'dark')
def beacon(top=3.14):
    g = []
    for y in (-.7, .7): tube((4.0, y, top), (4.0, y, top + .06), .09, 'black', 16, g); tube((4.0, y, top + .06), (4.0, y, top + .22), .075, 'amber', 18, g, .02)
    join(g, 'beacon', (4.0, 0, top + .06))
def wheels(axles):
    i = 0
    for x, d in axles:
        for s in (-1, 1): join(wheel(x, s * (1.07 if d else 1.13), s, d), f'wheel{i}', (x, 0, .5)); i += 1
def loader(name, d=0., roof=3.3, skin='skin', rib='rib', c='cab', axles=((3.35, False), (-1.5, True), (-2.85, True)), ribs=6):
    """Rear loader with packing plate. d moves the back forward, which makes the short one."""
    clear(); W = 1.24; B = -3.08 + d; frame(-4.1 + d, [B + .3 + k * 1.1 for k in range(int((2 - B) / 1.1))]); cab(c)
    k = (roof - 1) / 2.3; sec = [(-W, 1.0), (W, 1.0), (W + .02, 1.3), (W, 1 + 1.9 * k), (W - .1, 1 + 2.18 * k), (W - .32, roof), (-W + .32, roof), (-W + .1, 1 + 2.18 * k), (-W, 1 + 1.9 * k), (-W - .02, 1.3)]; n = len(sec)
    hull = lambda a, b, q, m, bev: done(mesh([(x, y, z) for x in (a, b) for y, z in q], [tuple(range(n))[::-1], tuple(range(n, 2 * n))] + [(i, (i + 1) % n, (i + 1) % n + n, i + n) for i in range(n)]), m, bev, 3)
    hull(B, 2.42, sec, skin, .03); X = [B + .12 + (2.3 - B - .12) * i / (ribs - 1) for i in range(ribs)]; mid = (1 + roof) / 2
    for x in X: hull(x - .055, x + .055, [(y * 1.028, mid + (z - mid) * 1.022) for y, z in sec], rib, .014)
    for s in (-1, 1):
        y = sorted((s * (W + .012), s * (W + .03)))
        for a, b in zip(X, X[1:]): box(a + .07, b - .07, *y, 1.34, 1.66, 'white', 0); box(a + .07, b - .07, *y, 1.7, 1.77, 'vest', .004)
        u = -.9 if d == 0 else .2 + d * .3
        for z in (.5, .74): box(u, 1.95, *sorted((s * 1.12, s * 1.2)), z, z + .1, 'steel', .02)
        for x in (u + .1, (u + 1.95) / 2, 1.85): box(x - .03, x + .03, *sorted((s * .8, s * 1.15)), .48, .95, 'dark', .01)
        for x, dual in axles:
            if dual: slab([(x + math.cos(a) * .62, .5 + math.sin(a) * .5) for a in [math.pi * k / 10 for k in range(11)]], *sorted((s * .62, s * (W - .02))), 'black', .01)
        for x in X: box(x - .05, x + .05, *sorted((s * W, s * (W + .025))), 1.06, 1.1, 'amber', .004)
    box(2.44, 2.6, -.9, .9, 1.0, 2.6, 'dark', .03); tube((2.52, .98, .9), (2.52, .98, 3.42), .07, 'steel', 16); tube((2.52, -.95, 1.1), (2.52, -.95, 2.4), .16, 'black', 20, None, .03); tube((.7, .74, .78), (1.6, .74, .78), .28, 'steel', 24, None, .04)
    join(PARTS, 'body'); g = []; up = lambda q: [(x + d, z if z < 1.6 else 1.6 + (z - 1.6) * (roof - .03 - 1.6) / 1.67) for x, z in q]; Z = lambda z: up([(0, z)])[0][1]
    T = up([(-3.1, .98), (-3.1, 3.27), (-3.42, 3.27), (-3.85, 3.02), (-4.42, 2.2), (-4.5, 1.95), (-4.1, 1.95), (-3.95, 1.5), (-4.62, 1.25), (-4.62, 1.02), (-4.2, .74), (-3.5, .74)])
    for s in (-1, 1): slab(T, *sorted((s * 1.14, s * (W + .01))), c, .02, 2, g)
    slab(up([(-3.1, 1.0), (-3.1, 3.26), (-3.42, 3.26), (-3.85, 3.01), (-4.42, 2.19), (-4.36, 2.13), (-3.7, 2.3), (-3.5, 1.4), (-3.5, 1.0)]), -1.15, 1.15, skin, .02, 2, g); slab(up([(-3.45, .78), (-4.2, .78), (-4.6, 1.04), (-4.6, 1.24), (-4.5, 1.24), (-4.15, .98), (-3.45, .98)]), -1.15, 1.15, 'steel', .01, 2, g); slab(up([(-3.52, .98), (-3.52, 2.2), (-3.7, 2.2), (-3.95, 1.5), (-3.8, 1.02)]), -1.13, 1.13, 'black', .02, 2, g)
    for s in (-1, 1):
        tube((-3.3 + d, s * 1.31, 1.25), (-3.55 + d, s * 1.31, Z(2.2)), .05, 'dark', 14, g); tube((-3.55 + d, s * 1.31, Z(2.2)), (-3.72 + d, s * 1.31, Z(2.85)), .03, 'steel', 12, g); box(-4.66 + d, -4.6 + d, *sorted((s * .9, s * 1.22)), .78, .98, 'black', .01, 2, g)
        for k, m in enumerate(('tail', 'amber', 'head')): box(-4.68 + d, -4.655 + d, *sorted((s * (.93 + k * .095), s * (1.01 + k * .095))), .82, .94, m, .008, 2, g)
        box(-5.0 + d, -4.62 + d, *sorted((s * .72, s * 1.2)), .46, .51, 'steel', .01, 2, g); tube((-4.62 + d, s * .96, .5), (-4.55 + d, s * .96, .8), .025, 'dark', 8, g); tube((-4.56 + d, s * 1.29, 1.5), (-4.5 + d, s * 1.29, Z(2.1)), .02, 'vest', 8, g)
    for k in range(8): y = -1.0 + k * .25; slab(up([(-3.89, 2.93), (-4.0, 2.77), (-3.975, 2.755), (-3.865, 2.915)]), y, y + .125, 'red' if k % 2 else 'white', 0, 1, g)
    join(g, 'tailgate', (-3.15 + d, 0, roof - .1)); lift(-4.55 + d); beacon(); wheels(axles); save(name)
def lift(x, w=1.):
    g = []
    for s in (-1, 1): slab([(x, 1.16), (x, 1.34), (x - .31, 1.3), (x - .37, 1.0), (x - .29, .98), (x - .23, 1.18)], *sorted((s * .6 * w, s * .7 * w)), 'dark', .01, 2, g)
    box(x - .38, x - .29, -.95 * w, .95 * w, .96, 1.06, 'steel', .015, 2, g)
    for k in range(9): box(x - .43, x - .35, (-.86 + k * .2) * w, (-.8 + k * .2) * w, 1.0, 1.16, 'steel', .01, 2, g)
    join(g, 'lift', (x, 0, 1.3))
def mini():
    """Small tipper for narrow lanes: open tub, little bin lift, no packing."""
    clear(); W = .86
    slab([(1.3, .36), (2.42, .34), (2.5, .5), (2.5, .95), (2.38, 1.25), (1.98, 2.0), (1.84, 2.06), (1.3, 2.06), (1.24, 1.98)], -W, W, 'leaf', .08, 4); slab([(2.475, .98), (2.38, 1.22), (2.02, 1.9), (2.045, 1.91), (2.405, 1.24), (2.5, .99)], -.76, .76, 'glass', .015); box(2.42, 2.53, -.84, .84, .3, .5, 'black', .04, 3); box(2.49, 2.515, -.42, .42, .66, .78, 'black', .015)
    for s in (-1, 1):
        tube((2.46, s * .64, .74), (2.535, s * .64, .74), .09, 'head', 22); tube((2.46, s * .64, .74), (2.525, s * .64, .74), .115, 'black', 22); box(2.48, 2.52, *sorted((s * .5, s * .78)), .56, .6, 'amber', .008); y = sorted((s * (W - .01), s * (W + .01))); slab([(1.42, 1.1), (2.3, 1.1), (1.95, 1.86), (1.42, 1.86)], *y, 'glass', .01); box(1.5, 1.68, *sorted((s * W, s * (W + .028))), .98, 1.02, 'black', .008); box(1.36, 1.38, *sorted((s * W, s * (W + .006))), .5, 1.95, 'dark', 0)
        tube((2.2, s * W, 1.25), (2.28, s * 1.06, 1.35), .014, 'black', 8); box(2.24, 2.3, *sorted((s * .99, s * 1.14)), 1.3, 1.56, 'black', .025, 3); box(-2.1, 1.3, *sorted((s * .36, s * .46)), .46, .58, 'dark', .01)
    box(-2.1, 1.25, -.8, .8, .56, .62, 'dark', .01); join(PARTS, 'body'); g = []; R = 1.0
    q = [(-2.16, .68), (1.14, .68), (1.18, 1.62), (1.18, 1.66), (-2.3, 1.66), (-2.3, 1.62)]
    for s in (-1, 1): slab(q, *sorted((s * .84, s * .9)), 'leaf2', .012, 2, g); box(-2.3, 1.2, *sorted((s * .82, s * .94)), 1.62, 1.7, 'leaf', .02, 2, g); box(-2.1, 1.05, *sorted((s * .9, s * .912)), 1.08, 1.26, 'white', 0, 1, g); box(-2.1, 1.05, *sorted((s * .9, s * .914)), 1.29, 1.34, 'vest', 0, 1, g)
    for s in (-1, 1):
        for k in range(5): x = -2.0 + k * .74; box(x - .03, x + .03, *sorted((s * .9, s * .94)), .7, 1.64, 'leaf', .01, 2, g)
    box(-2.16, 1.14, -.86, .86, .68, .74, 'leaf', .01, 2, g); box(1.12, 1.18, -.86, .86, .7, 1.66, 'leaf2', .01, 2, g); box(-2.28, -2.2, -.86, .86, .7, 1.5, 'leaf2', .01, 2, g); box(-2.05, 1.05, -.8, .8, .76, 1.2, 'rubbish', .12, 3, g); random.seed(3)
    for k in range(7):
        bpy.ops.mesh.primitive_uv_sphere_add(segments=14, ring_count=9, radius=.27 + random.random() * .1, location=(-1.8 + k * .43, -.4 + (k % 3) * .4, 1.3)); o = bpy.context.object
        for v in o.data.vertices: v.co *= 1 + noise.noise(v.co * 4 + Vector((k, 0, 0))) * .3; v.co.z *= .75
        bpy.ops.object.transform_apply(); done(o, ('bag', 'baggrey', 'bagblue')[k % 3], 0, 1, g)
    join(g, 'tub', (-2.1, 0, .66)); g = []
    for s in (-1, 1): box(-2.5, -2.28, *sorted((s * .46, s * .54)), .62, .78, 'dark', .01, 2, g); box(-2.36, -2.3, *sorted((s * .66, s * .84)), .5, .66, 'tail', .01, 2, g)
    box(-2.54, -2.46, -.62, .62, .74, .84, 'steel', .012, 2, g); [box(-2.58, -2.5, -.52 + k * .2, -.47 + k * .2, .78, .92, 'steel', .006, 1, g) for k in range(6)]; join(g, 'lift', (-2.3, 0, .75))
    g = []; tube((1.6, 0, 2.06), (1.6, 0, 2.1), .08, 'black', 14, g); tube((1.6, 0, 2.1), (1.6, 0, 2.24), .065, 'amber', 16, g, .02); join(g, 'beacon', (1.6, 0, 2.1)); i = 0
    for x in (1.75, -1.15):
        for s in (-1, 1):
            g = []; r = .31; c = s * .74; tube((x, c - .1, r), (x, c + .1, r), r, 'rubber', 30, g, .03); tube((x, c + s * .02, r), (x, c + s * .105, r), .19, 'steel', 20, g, .012); tube((x, c, r), (x, c + s * .12, r), .07, 'dark', 14, g); join(g, f'wheel{i}', (x, 0, r)); i += 1
    save('truck_mini')
def skipbox(dx=0, dz=0, g=None):
    """Open trapezoid skip, 7 m3, lugs for the chains."""
    L0, L1, H, w0, w1 = 1.15, 1.9, 1.45, .82, .92; v = [(x * s, y * t, z) for z, x, y in ((.0, L0, w0), (H, L1, w1)) for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1))]; v = [(x + dx, y, z + dz) for x, y, z in v]
    i = [(x * s * .96 + dx, y * t * .95, z + dz) for z, x, y in ((.06, L0, w0), (H, L1, w1)) for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    done(mesh(v, [(3, 2, 1, 0)] + [(k, (k + 1) % 4, (k + 1) % 4 + 4, k + 4) for k in range(4)]), 'moss', 0, 1, g); done(mesh(i, [(0, 1, 2, 3)] + [(k + 4, (k + 1) % 4 + 4, (k + 1) % 4, k) for k in range(4)]), 'pine', 0, 1, g)
    for s in (-1, 1): box(-L1 - .04 + dx, L1 + .04 + dx, *sorted((s * w1 - .05, s * w1 + .05)), H - .04 + dz, H + .06 + dz, 'moss', .015, 2, g); box(*sorted((s * L1 - .05 + dx, s * L1 + .05 + dx)), -w1, w1, H - .04 + dz, H + .06 + dz, 'moss', .015, 2, g)
    for s in (-1, 1):
        for x in (-.95, -.32, .32, .95): slab([(x - .04 + dx, .05 + dz), (x + .04 + dx, .05 + dz), (x * 1.25 + .04 + dx, H + dz), (x * 1.25 - .04 + dx, H + dz)], *sorted((s * .86, s * .96)), 'moss', .01, 2, g)
        for x in (-1.1, 1.1): tube((x + dx, s * .9, .95 + dz), (x + dx, s * 1.08, .95 + dz), .05, 'steel', 12, g)
def heap(dx, dz, g):
    random.seed(9); nx, ny = 15, 8; v = []
    for i in range(nx):
        for j in range(ny): a, b = i / (nx - 1) * 2 - 1, j / (ny - 1) * 2 - 1; v.append((a * 1.78 + dx, b * .85, 1.2 + dz + .34 * (1 - a * a) * (1 - b ** 4) + noise.noise(Vector((i * .8, j * .9, 1))) * .16))
    done(mesh(v, [(i * ny + j, (i + 1) * ny + j, (i + 1) * ny + j + 1, i * ny + j + 1) for i in range(nx - 1) for j in range(ny - 1)]), 'rubbish', 0, 1, g)
    for k in range(9):
        x, y = random.uniform(-1.3, 1.3), random.uniform(-.55, .55); s = random.uniform(.14, .26); o = box(-s, s, -s * .7, s * .7, -s * .6, s * .6, ('card', 'wood', 'baggrey', 'sofa')[k % 4], .02, 2, g); o.data.transform(Matrix.Rotation(random.random() * 3, 4, 'Z') @ Matrix.Rotation(random.uniform(-.5, .5), 4, 'X')); o.data.transform(Matrix.Translation((x + dx, y, 1.5 + dz)))
def skiploader():
    """Lifts whole skips with two arms and chains."""
    clear(); W = 1.24; d = .55; frame(-3.3, (-3, -2, -1, .2, 1.4)); cab('teal', 'pine'); box(-3.3, 2.4, -1.05, 1.05, .9, 1.02, 'teal', .03)
    for s in (-1, 1):
        box(1.0, 2.3, *sorted((s * .7, s * 1.18)), .48, .9, 'steel', .05, 3); slab([(-2.0 + math.cos(a) * .64, .5 + math.sin(a) * .55) for a in [math.pi * k / 10 for k in range(11)]], *sorted((s * .62, s * 1.22)), 'black', .01); box(-3.3, 2.4, *sorted((s * 1.05, s * 1.14)), .88, 1.1, 'teal2', .02); box(-3.1, 2.2, *sorted((s * 1.14, s * 1.15)), .93, 1.05, 'vest', 0)
        box(-3.36, -3.3, *sorted((s * .8, s * 1.15)), .62, .8, 'tail', .01); box(-3.34, -3.2, *sorted((s * .66, s * .84)), .3, .88, 'dark', .02); slab([(-3.0, 1.0), (-2.4, 1.0), (-2.5, 1.5), (-2.9, 1.5)], *sorted((s * 1.02, s * 1.22)), 'teal', .03)
    box(2.36, 2.5, -1.1, 1.1, 1.0, 2.5, 'teal2', .04); [box(2.34, 2.52, -1.05 + k * .42, -1.0 + k * .42, 1.0, 2.5, 'teal', .01) for k in range(6)]; join(PARTS, 'body'); g = []
    for s in (-1, 1): slab([(-2.82, 1.2), (-2.56, 1.2), (-1.1, 3.0), (-.3, 3.16), (-.28, 3.38), (-1.3, 3.26), (-2.86, 1.42)], *sorted((s * 1.05, s * 1.2)), 'teal2', .025, 2, g); tube((-.9, s * 1.1, 1.15), (-1.35, s * 1.1, 2.6), .07, 'dark', 14, g); tube((-1.25, s * 1.1, 2.3), (-1.4, s * 1.1, 2.86), .045, 'inox', 12, g)
    tube((-.35, -1.15, 3.27), (-.35, 1.15, 3.27), .06, 'steel', 14, g); join(g, 'arms', (-2.7, 0, 1.25)); g = []; skipbox(-.35, 1.04, g); heap(-.35, 1.04, g)
    for s in (-1, 1):
        for x in (-1.45, .75): tube((x, s * 1.08, 2.0), (-.35, s * 1.08, 3.26), .022, 'steel', 6, g)
    join(g, 'load', (-.35, 0, 1.04)); beacon(); wheels(((3.35, False), (-2.0, True))); save('truck_skip')
def crane():
    """Empties underground containers: folding crane behind the cab, open high body."""
    clear(); W = 1.24; frame(-4.1, (-3.3, -2.2, -.8, .6, 1.8)); cab('pine', 'deep'); random.seed(2)
    for s in (-1, 1):
        box(-4.2, 1.3, *sorted((s * 1.16, s * W)), 1.0, 2.9, 'teal', .02); box(-4.24, 1.34, *sorted((s * 1.12, s * 1.3)), 2.86, 2.98, 'pine', .03)
        for k in range(8): x = -4.05 + k * .74; box(x - .04, x + .04, *sorted((s * W, s * 1.3)), 1.0, 2.9, 'pine', .012)
        box(-4.1, 1.2, *sorted((s * W, s * 1.25)), 1.3, 1.56, 'white', 0); box(-4.1, 1.2, *sorted((s * W, s * 1.252)), 1.6, 1.67, 'vest', 0); tube((1.9, s * .5, .3), (1.9, s * 1.2, .3), .06, 'steel', 12); box(1.78, 2.02, *sorted((s * 1.08, s * 1.28)), .1, .9, 'dark', .02); box(1.7, 2.1, *sorted((s * 1.02, s * 1.34)), .06, .12, 'steel', .01)
        for x in (-1.5, -2.85): slab([(x + math.cos(a) * .62, .5 + math.sin(a) * .5) for a in [math.pi * k / 10 for k in range(11)]], *sorted((s * .62, s * (W - .02))), 'black', .01)
        box(-4.28, -4.2, *sorted((s * .8, s * 1.15)), .66, .84, 'tail', .01); box(-.6, 1.4, *sorted((s * .8, s * 1.16)), .48, .92, 'steel', .05, 3)
    box(-4.2, 1.3, -W, W, .9, 1.02, 'pine', .02); box(1.24, 1.32, -W, W, 1.0, 2.9, 'teal', .02); box(-4.24, -4.16, -W, W, 1.0, 2.9, 'teal', .02); box(-4.1, 1.2, -1.14, 1.14, 1.05, 2.3, 'rubbish', .2, 3); box(1.45, 2.4, -.95, .95, .88, 1.2, 'dark', .04); tube((1.9, 0, 1.2), (1.9, 0, 1.7), .3, 'pine', 24, None, .03); join(PARTS, 'body'); g = []
    tube((1.9, 0, 1.6), (1.9, 0, 3.35), .18, 'teal2', 20, g, .02); box(1.68, 2.12, -.2, .2, 3.2, 3.62, 'pine', .05, 3, g); slab([(1.95, 3.3), (1.95, 3.62), (-.9, 4.05), (-1.1, 4.0), (-1.1, 3.8), (-.9, 3.72)], -.13, .13, 'teal2', .025, 2, g); slab([(-1.1, 3.72), (-.85, 3.72), (-.85, 4.08), (-2.9, 3.6), (-2.9, 3.42), (-1.1, 3.78)][:0] or [(-.8, 3.74), (-.9, 4.02), (-3.0, 3.66), (-3.0, 3.5)], -.1, .1, 'leaf2', .02, 2, g)
    tube((1.75, .0, 2.5), (.5, .0, 3.55), .07, 'dark', 14, g); tube((.9, 0, 3.2), (.3, 0, 3.72), .045, 'inox', 12, g); tube((-.5, .0, 4.12), (-1.9, .0, 3.92), .05, 'inox', 12, g); tube((-2.95, 0, 3.52), (-2.95, 0, 3.2), .018, 'steel', 6, g); box(-3.05, -2.85, -.1, .1, 3.04, 3.2, 'amber', .03, 3, g); tube((-2.95, 0, 3.04), (-2.95, 0, 2.9), .03, 'steel', 8, g); join(g, 'crane', (1.9, 0, 1.6)); beacon(); wheels(((3.35, False), (-1.5, True), (-2.85, True))); save('truck_crane')
def container(name='bin_steel', w=1.37, d=1.0, h=1.18, body='steelgreen', lid='deep'):
    clear(); a, b = .8, 1.0; z0 = .2
    def ring(k, z, g=0): return [(-d / 2 * k - g, -w / 2 * k - g, z), (d / 2 * k + g, -w / 2 * k - g, z), (d / 2 * k + g, w / 2 * k + g, z), (-d / 2 * k - g, w / 2 * k + g, z)]
    v = ring(a, z0) + ring(b, h); done(mesh(v, [(3, 2, 1, 0), (4, 5, 6, 7)] + [(i, (i + 1) % 4, (i + 1) % 4 + 4, i + 4) for i in range(4)]), body, .04, 3)
    v = ring(b, h - .07, .035) + ring(b, h + .01, .04); done(mesh(v, [(3, 2, 1, 0), (4, 5, 6, 7)] + [(i, (i + 1) % 4, (i + 1) % 4 + 4, i + 4) for i in range(4)]), body, .015)
    for s in (-1, 1):
        for y in (-.42, -.14, .14, .42): slab([(s * (d / 2 * .84 + .0), z0 + .08), (s * (d / 2 * .84 + .03), z0 + .08), (s * (d / 2 * .985 + .03), h - .1), (s * (d / 2 * .985), h - .1)], y * w / 1.37 - .03, y * w / 1.37 + .03, body, .008)
        tube((-.16, s * (w / 2 + .06), h - .16), (.16, s * (w / 2 + .06), h - .16), .028, 'steel', 10)
        for x in (-1, 1): tube((x * .28, s * .42 * w / 1.37 - .03, .09), (x * .28, s * .42 * w / 1.37 + .03, .09), .09, 'rubber', 18, None, .012); box(x * .28 - .05, x * .28 + .05, s * .42 * w / 1.37 - .045, s * .42 * w / 1.37 + .045, .15, .22, 'steel', .01)
    join(PARTS, 'body'); g = []; n = 9; v = []; f = []
    for i in range(n + 1): t = math.pi * i / n; x, z = -math.cos(t) * (d / 2 + .03), h + .015 + math.sin(t) * .22; v += [(x, -w / 2 - .03, z), (x, w / 2 + .03, z)]
    for i in range(n): f.append((i * 2, i * 2 + 1, i * 2 + 3, i * 2 + 2))
    f += [tuple(i * 2 for i in range(n + 1))[::-1], tuple(i * 2 + 1 for i in range(n + 1)), (1, 0, n * 2, n * 2 + 1)]; done(mesh(v, f), lid, .012, 2, g)
    for y in (-.45, -.15, .15, .45): done(mesh([(-math.cos(math.pi * i / 9) * (d / 2 + .045), y * w / 1.37 + s, h + .02 + math.sin(math.pi * i / 9) * .235) for i in range(1, 9) for s in (-.02, .02)], [(i * 2, i * 2 + 1, i * 2 + 3, i * 2 + 2) for i in range(7)]), lid, 0, 1, g)
    tube((d / 2 + .05, -.3, h + .06), (d / 2 + .05, .3, h + .06), .018, 'black', 8, g); join(g, 'lid', (-d / 2, 0, h + .02)); save(name)
def house():
    clear(); z0 = .08
    v = [(-.2, -.19, z0), (.2, -.19, z0), (.2, .19, z0), (-.2, .19, z0), (-.27, -.24, .86), (.27, -.24, .86), (.27, .24, .86), (-.27, .24, .86)]; done(mesh(v, [(3, 2, 1, 0), (4, 5, 6, 7)] + [(i, (i + 1) % 4, (i + 1) % 4 + 4, i + 4) for i in range(4)]), 'green', .03, 3)
    for s in (-1, 1): tube((-.2, s * .2, .1), (-.2, s * .25, .1), .1, 'rubber', 18, None, .01)
    tube((-.34, -.2, .88), (-.34, .2, .88), .016, 'green', 8); slab([(-.3, .87), (.29, .87), (.31, .9), (.1, .95), (-.3, .94)], -.255, .255, 'lid', .02, 3); [tube((.262, -.16 + k * .08, .5), (.272, -.16 + k * .08, .5), .0, 'lid', 3) for k in ()]; box(.235, .262, -.13, .13, .5, .68, 'white', .006); join(PARTS, 'body'); save('bin_house')
def plastic():
    """1.1 m3 in plastic: soft corners, flat ribbed lid, foot pedal."""
    clear(); d, w, h = 1.06, 1.36, 1.16; z0 = .22; q = lambda k, z: [(-d / 2 * k, -w / 2 * k, z), (d / 2 * k, -w / 2 * k, z), (d / 2 * k, w / 2 * k, z), (-d / 2 * k, w / 2 * k, z)]
    done(mesh(q(.78, z0) + q(1, h), [(3, 2, 1, 0), (4, 5, 6, 7)] + [(i, (i + 1) % 4, (i + 1) % 4 + 4, i + 4) for i in range(4)]), 'hdpe', .13, 5); box(-d / 2 - .04, d / 2 + .04, -w / 2 - .04, w / 2 + .04, h - .08, h, 'hdpe', .035, 3)
    for s in (-1, 1):
        box(-.3, .3, *sorted((s * (w / 2 - .03), s * (w / 2 + .1))), h - .2, h - .13, 'hdpelid', .025, 3); tube((-.18, s * (w / 2 + .12), h - .17), (.18, s * (w / 2 + .12), h - .17), .035, 'hdpelid', 14, None, .01)
        for y in (-.36, 0, .36): slab([(s * .43, .34), (s * .465, .34), (s * .55, h - .16), (s * .5, h - .16)], y - .09, y + .09, 'hdpelid', .012)
        for x in (-1, 1): tube((x * .3, s * .42 - .035, .1), (x * .3, s * .42 + .035, .1), .1, 'rubber', 20, None, .014); tube((x * .3, s * .42 - .04, .1), (x * .3, s * .42 + .04, .1), .045, 'steel', 12); box(x * .3 - .055, x * .3 + .055, s * .42 - .05, s * .42 + .05, .17, .26, 'steel', .012)
    box(.56, .64, -.3, .3, .2, .24, 'black', .01); box(.53, .545, -.18, .18, .68, .9, 'white', .004); join(PARTS, 'body'); g = []; slab([(-.56, h + .01), (.58, h + .01), (.6, h + .05), (.46, h + .13), (-.5, h + .17), (-.58, h + .1)], -w / 2 - .05, w / 2 + .05, 'hdpelid', .035, 4, g)
    for y in (-.45, -.15, .15, .45): slab([(-.46, h + .165), (.42, h + .13), (.42, h + .155), (-.46, h + .195)], y - .05, y + .05, 'hdpelid', .01, 2, g)
    box(.56, .64, -.22, .22, h + .03, h + .07, 'black', .012, 2, g); join(g, 'lid', (-.58, 0, h + .04)); save('bin_plastic')
def underground():
    """Above ground only a pillar with a drum; 5 m3 of waste hang below the paving."""
    clear(); box(-.95, .95, -.95, .95, .0, .07, 'inox', .012); box(-.9, .9, -.9, .9, .05, .085, 'paving', .004)
    for k in range(-2, 3): box(-.9, .9, k * .36 - .006, k * .36 + .006, .083, .088, 'dark', 0); box(k * .36 - .006, k * .36 + .006, -.9, .9, .083, .088, 'dark', 0)
    slab([(-.3, .08), (.34, .08), (.34, .78), (.2, 1.22), (-.12, 1.3), (-.3, 1.22)], -.34, .34, 'cab', .07, 4); slab([(-.305, .1), (-.32, .1), (-.32, 1.2), (-.305, 1.2)], -.2, .2, 'deep', 0); box(.3, .352, -.24, .24, .2, .62, 'inox', .01); box(.345, .358, -.12, .12, .3, .52, 'white', .004)
    for s in (-1, 1): box(-.26, .3, *sorted((s * .34, s * .352)), .9, .96, 'vest', 0)
    tube((-.05, 0, 1.28), (-.05, 0, 1.42), .035, 'steel', 12); bpy.ops.mesh.primitive_torus_add(major_radius=.075, minor_radius=.016, location=(-.05, 0, 1.47), rotation=(math.pi / 2, 0, 0)); o = bpy.context.object; bpy.ops.object.transform_apply(); done(o, 'steel'); join(PARTS, 'body'); g = []
    slab([(.345, .8), (.215, 1.19), (.24, 1.2), (.375, .81)], -.25, .25, 'inox', .012, 2, g); tube((.37, -.14, .9), (.37, .14, .9), .016, 'black', 10, g); join(g, 'lid', (.22, 0, 1.2)); save('bin_underground')
def skip(): clear(); skipbox(g=PARTS); join(PARTS, 'body'); g = []; heap(0, 0, g); join(g, 'heap'); save('bin_skip')
def bags():
    clear(); random.seed(4)
    for k, (x, y, z, r, m) in enumerate([(0, 0, .3, .36, 'bag'), (.5, .15, .27, .31, 'bag'), (-.5, -.1, .28, .33, 'bagblue'), (.1, .6, .26, .3, 'baggrey'), (-.35, .5, .24, .29, 'bag'), (.2, -.5, .25, .3, 'bag'), (-.1, .15, .72, .3, 'bag'), (.3, .25, .68, .25, 'baggrey')]):
        bpy.ops.mesh.primitive_uv_sphere_add(segments=18, ring_count=12, radius=r, location=(x, y, z)); o = bpy.context.object
        for q in o.data.vertices: p = q.co.normalized(); n = noise.noise(p * 2.6 + Vector((k * 7, 0, 0))) * .2 + abs(noise.noise(p * 4 + Vector((k, 3, 0)))) * .05; q.co *= 1 + n; q.co.z *= .84; q.co.z += max(0, p.z - .88) * r * 2.6; 
        for q in o.data.vertices: q.co.z = max(q.co.z, -z + .01)
        bpy.ops.object.transform_apply(); done(o, m)
    join(PARTS, 'pile'); save('bags')
    clear(); box(-.45, .45, -.95, .95, .14, .42, 'sofa', .07, 3); box(-.5, -.25, -.95, .95, .3, .86, 'sofa', .09, 3)
    for s in (-1, 1): box(-.45, .42, *sorted((s * .82, s * 1.06)), .14, .62, 'sofa', .08, 3); box(-.22, .46, *sorted((s * .02, s * .8)), .4, .54, 'sofa', .06, 3)
    for x in (-.35, .35):
        for y in (-.85, .85): tube((x, y, 0), (x, y, .15), .03, 'wood', 8)
    join(PARTS, 'sofa'); save('sofa')
def digger():
    clear()
    for s in (-1, 1): slab([(-1.7, .35), (-1.5, .05), (1.5, .05), (1.75, .35), (1.55, .78), (-1.5, .78)], *sorted((s * .85, s * 1.35)), 'rubber', .06, 3); [tube((x, s * .84, .35), (x, s * 1.37, .35), .2, 'dark', 16) for x in (-1.1, -.4, .4, 1.1)]
    box(-1, 1, -.9, .9, .5, .9, 'dark', .04); join(PARTS, 'tracks'); g = []
    box(-2.0, 1.3, -1.25, 1.25, .95, 1.5, 'yellow', .08, 3, g); box(-2.1, -.6, -1.2, 1.2, 1.5, 2.1, 'yellow', .12, 3, g); slab([(.0, 1.5), (1.35, 1.5), (1.3, 2.2), (1.0, 2.95), (.0, 2.95)], .25, 1.2, 'glass', .05, 3, g); box(-.05, 1.05, .2, 1.25, 2.92, 3.02, 'yellow', .03, 2, g)
    slab([(.9, 1.3), (1.3, 1.25), (2.6, 3.5), (4.3, 4.2), (4.2, 4.5), (2.3, 3.95)], -.5, -.1, 'yellow', .04, 3, g); slab([(4.0, 4.55), (4.5, 4.4), (5.3, 1.9), (5.05, 1.8)], -.45, -.15, 'yellow', .04, 3, g); tube((1.2, -.3, 1.9), (2.3, -.3, 3.3), .07, 'steel', 12, g); slab([(5.0, 2.0), (5.4, 1.95), (5.5, 1.3), (5.1, .7), (4.4, .9), (4.7, 1.3)], -.85, .25, 'dark', .03, 2, g); join(g, 'top', (0, 0, .9)); save('digger')
loader('truck_large'); loader('truck_medium', 1.5, 3.1, 'leaf2', 'leaf', 'leaf', ((3.35, False), (-1.05, True)), 5); mini(); skiploader(); crane(); container(); plastic(); house(); underground(); skip(); bags(); digger()
# One picture of everything, to look at.
if os.environ.get('LOOK'):
    clear(); at = {'truck_large': (0, 0), 'truck_medium': (0, 4.2), 'truck_mini': (0, 8), 'truck_skip': (0, -4.2), 'truck_crane': (0, -8.4), 'bin_steel': (-9, -4), 'bin_plastic': (-9, -1.8), 'bin_house': (-9, 0), 'bin_underground': (-9, 2), 'bin_skip': (-9.5, 5), 'bags': (-10.6, -3)}
    for n, p in at.items():
        bpy.ops.import_scene.gltf(filepath=os.path.join(OUT, n + '.glb'))
        for o in bpy.context.selected_objects:
            if o.parent is None: o.location.x += p[0]; o.location.y += p[1]
    bpy.ops.mesh.primitive_plane_add(size=80); bpy.context.object.data.materials.append(mat('zinc')); s = bpy.context.scene; s.render.engine = 'BLENDER_EEVEE' if 'BLENDER_EEVEE' in [e.identifier for e in s.render.bl_rna.properties['engine'].enum_items] else 'BLENDER_EEVEE_NEXT'
    w = bpy.data.worlds.new('w'); s.world = w; w.use_nodes = True; w.node_tree.nodes['Background'].inputs[0].default_value = (.75, .85, 1, 1); w.node_tree.nodes['Background'].inputs[1].default_value = .7
    bpy.ops.object.light_add(type='SUN', rotation=(.7, .25, .6)); bpy.context.object.data.energy = 4; s.render.resolution_x, s.render.resolution_y = 1600, 900; s.view_settings.view_transform = 'Standard'
    for i, (loc, aim) in enumerate([((17, -19, 9), (0, 0, 1)), ((-17, -14, 7), (-1, 0, 1)), ((-3.6, -1.5, 2.6), (-9.2, .2, .7))]):
        bpy.ops.object.camera_add(location=loc); c = bpy.context.object; c.rotation_euler = (Vector(aim) - Vector(loc)).to_track_quat('-Z', 'Y').to_euler(); c.data.lens = 50; s.camera = c; s.render.filepath = os.path.join(os.environ['LOOK'], f'look{i}.png'); bpy.ops.render.render(write_still=True)
