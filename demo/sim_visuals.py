"""Looks for the simulation pictures. Drawing only: nothing here can move a robot.

`render_pick2.py` and `render_keepout.py` use this module to draw what a run
already did. The rule it keeps:

* The physics model and the guard never see a visual part. A picture is drawn
  from a second, separate model. The only thing copied into it is the joint
  positions of the run (`Stage.show`).
* The second model starts from the same source as the first (the demo's
  MODEL_XML, or the arm's URDF). Parts are added to its bodies; no body, joint,
  frame or original geom is changed. `test_sim_visuals.py` checks this.
* Added parts have no mass and cannot collide, and sit in geom group
  VISUAL_GROUP. The original shapes stay in the model, in COLLISION_GROUP, and
  `Stage(collision=True)` draws them instead of the parts.
* A part is named after what it shows (`"column#7"`). `test_sim_pictures.py`
  measures which parts lie outside the shapes the physics or HUN uses, and
  requires the picture to name each of them.

Rendering is MuJoCo's own Filament backend (physically based), which is part of
the `mujoco` package the demo already needs. Meshes are made here from numbers,
so there are no asset files.
"""
import math
import os

import mujoco
import numpy as np
from PIL import Image, ImageDraw, ImageFont

VISUAL_GROUP = 1
COLLISION_GROUP = 3

# name: (rgba, metallic, roughness)
MATERIALS = {
    "paint": ((0.80, 0.81, 0.80, 1), 0.0, 0.42),        # powder-coated castings
    "housing": ((0.23, 0.245, 0.265, 1), 0.0, 0.50),    # polymer joint covers
    "aluminium": ((0.72, 0.74, 0.77, 1), 0.80, 0.42),    # machined, clear anodised
    "steel": ((0.50, 0.52, 0.55, 1), 0.85, 0.38),
    "bolt": ((0.20, 0.205, 0.215, 1), 0.6, 0.42),         # black-oxide screws
    "rubber": ((0.10, 0.10, 0.11, 1), 0.0, 0.85),
    "workpiece": ((0.10, 0.33, 0.68, 1), 0.45, 0.40),   # blue-anodised block
    "obstacle": ((0.40, 0.42, 0.44, 1), 0.55, 0.52),    # painted/brushed steel
    # State colours. Each has one meaning, in every picture.
    "keepout": ((0.96, 0.62, 0.10, 0.12), 0.0, 1.0),
    "keepout_edge": ((0.93, 0.55, 0.05, 1), 0.0, 1.0),
    "contact": ((0.55, 0.20, 0.70, 1), 0.0, 0.9),
    "body_model": ((0.30, 0.55, 0.85, 0.22), 0.0, 1.0),  # capsules a check uses
    "body_model_hit": ((0.80, 0.16, 0.07, 0.42), 0.0, 1.0),
}
MARKS = {"keepout", "keepout_edge", "contact", "body_model", "body_model_hit"}
# The same colours for 2D labels.
INK = {
    "text": (28, 32, 38), "muted": (92, 99, 108), "rule": (196, 200, 205), "paper": (255, 255, 255),
    "accepted": (13, 122, 84), "rejected": (190, 48, 26), "keepout": (196, 116, 8),
    "contact": (128, 52, 164), "workpiece": (38, 84, 158), "body_model": (62, 116, 180),
}


# ---------------------------------------------------------------- mesh makers
class Mesh:
    """Triangles with their own normals, so chamfers stay crisp."""

    def __init__(self, v, n, f):
        self.v, self.n, self.f = np.asarray(v, float), np.asarray(n, float), np.asarray(f, int)

    def at(self, pos=(0, 0, 0), rot=None):
        r = np.eye(3) if rot is None else np.asarray(rot, float)
        return Mesh(self.v @ r.T + np.asarray(pos, float), self.n @ r.T, self.f)


def merge(meshes):
    off, v, n, f = 0, [], [], []
    for m in meshes:
        v.append(m.v); n.append(m.n); f.append(m.f + off)
        off += len(m.v)
    return Mesh(np.concatenate(v), np.concatenate(n), np.concatenate(f))


def rot(axis, angle):
    c, s = math.cos(angle), math.sin(angle)
    return np.array({"x": [[1, 0, 0], [0, c, -s], [0, s, c]],
                     "y": [[c, 0, s], [0, 1, 0], [-s, 0, c]],
                     "z": [[c, -s, 0], [s, c, 0], [0, 0, 1]]}[axis])


ALONG = {"z": np.eye(3), "y": rot("x", -math.pi / 2), "x": rot("y", math.pi / 2)}


def _edge_normals(points, closed, crease=math.radians(32)):
    """Start and end normal of each edge of a 2D outline (outside on the right
    of the direction of travel); shared where the outline is nearly smooth."""
    p = np.asarray(points, float)
    q = np.roll(p, -1, 0) if closed else p[1:]
    d = q - (p if closed else p[:-1])
    e = np.stack([d[:, 1], -d[:, 0]], 1)
    e /= np.linalg.norm(e, axis=1, keepdims=True)
    k = len(e)
    a, b = e.copy(), e.copy()
    for i in range(k):
        for arr, j in ((a, i - 1), (b, i + 1)):
            if not closed and not 0 <= j < k:
                continue
            if e[i] @ e[j % k] > math.cos(crease):
                s = e[i] + e[j % k]
                arr[i] = s / np.linalg.norm(s)
    return a, b


def lathe(profile, axis="z", segments=64):
    """Turn a profile [(radius, height), ...], bottom to top, about an axis."""
    pr = np.asarray(profile, float)
    na, nb = _edge_normals(pr, closed=False)
    t = np.linspace(0, 2 * math.pi, segments + 1)
    c, s, o = np.cos(t), np.sin(t), np.ones(segments + 1)
    v, n, f = [], [], []
    for i in range(len(pr) - 1):
        base = sum(len(x) for x in v)
        for (r, z), (nr, nz) in ((pr[i], na[i]), (pr[i + 1], nb[i])):
            v.append(np.stack([r * c, r * s, z * o], 1))
            n.append(np.stack([nr * c, nr * s, nz * o], 1))
        for k in range(segments):
            a0, a1, b0, b1 = base + k, base + k + 1, base + segments + 1 + k, base + segments + 2 + k
            if pr[i][0] > 1e-9:
                f.append((a0, a1, b1))
            if pr[i + 1][0] > 1e-9:
                f.append((a0, b1, b0))
    return Mesh(np.concatenate(v), np.concatenate(n), f).at(rot=ALONG[axis])


def cylinder(r, lo, hi, axis="z", chamfer=0.0015, segments=64):
    c = min(chamfer, r * 0.45, abs(hi - lo) * 0.45)
    return lathe([(0, lo), (r - c, lo), (r, lo + c), (r, hi - c), (r - c, hi), (0, hi)], axis, segments)


def extrude(outline, lo, hi, axis="z", chamfer=0.0015):
    """Prism over a counter-clockwise outline that is star-shaped about its mean."""
    p = np.asarray(outline, float)
    na, nb = _edge_normals(p, closed=True)
    vn = nb[np.arange(len(p)) - 1] + na
    vn /= np.linalg.norm(vn, axis=1, keepdims=True)
    inner = p - vn * chamfer
    rings = [(inner, lo, -1), (p, lo + chamfer, 0), (p, hi - chamfer, 0), (inner, hi, 1)]
    k, v, n, f = len(p), [], [], []
    for (pa, za, _), (pb, zb, _), slope in zip(rings[:-1], rings[1:], (-1, 0, 1)):
        for i in range(k):
            j, b = (i + 1) % k, sum(len(x) for x in v)
            v.append([(*pa[i], za), (*pa[j], za), (*pb[j], zb), (*pb[i], zb)])
            m = np.array([(*na[i], slope), (*nb[i], slope), (*nb[i], slope), (*na[i], slope)], float)
            n.append(m / np.linalg.norm(m, axis=1, keepdims=True))
            f += [(b, b + 1, b + 2), (b, b + 2, b + 3)]
    for z, sign in ((lo, -1), (hi, 1)):
        b = sum(len(x) for x in v)
        v.append([(*inner.mean(0), z)] + [(*q, z) for q in inner])
        n.append([(0, 0, sign)] * (k + 1))
        for i in range(k):
            t = (b, b + 1 + i, b + 1 + (i + 1) % k)
            f.append(t if sign > 0 else t[::-1])
    m = Mesh(np.concatenate([np.asarray(x, float) for x in v]), np.concatenate([np.asarray(x, float) for x in n]), f)
    return m.at(rot=ALONG[axis])


def rounded_rect(hx, hy, r, steps=6):
    out = []
    for cx, cy, a0 in ((hx - r, hy - r, 0), (r - hx, hy - r, 90), (r - hx, r - hy, 180), (hx - r, r - hy, 270)):
        out += [(cx + r * math.cos(math.radians(a0 + 90 * i / steps)), cy + r * math.sin(math.radians(a0 + 90 * i / steps)))
                for i in range(steps + 1)]
    return out


def box(half, pos=(0, 0, 0), chamfer=0.0015):
    """A box with chamfered edges; its outer faces are exactly at +-half."""
    hx, hy, hz = half
    r = min(chamfer * 1.5, hx * 0.9, hy * 0.9)
    return extrude(rounded_rect(hx, hy, r, 3), -hz, hz, chamfer=min(chamfer, hz * 0.45)).at(pos)


def lever(r0, z0, r1, z1, lo, hi, chamfer=0.0015):
    """Side plate: the convex hull of a circle (radius r0) at height z0 and one
    (radius r1) at z1, from y=lo to y=hi."""
    a = math.asin(max(-1.0, min(1.0, (r0 - r1) / (z1 - z0))))
    top = np.linspace(a, math.pi - a, 20)
    bottom = np.linspace(math.pi - a, 2 * math.pi + a, 28)
    out = [(r1 * math.cos(t), z1 + r1 * math.sin(t)) for t in top] + [(r0 * math.cos(t), z0 + r0 * math.sin(t)) for t in bottom]
    # drawn in (x, z), extruded along +y: rotate z-up prism about x
    m = extrude([(x, -z) for x, z in out][::-1], lo, hi, chamfer=chamfer)
    return m.at(rot=ALONG["y"])


def bolts(radius, count, face, axis="y", head=0.0032, height=0.0022, phase=0.0, sign=1):
    """Ring of socket-head screws standing on the plane `face`."""
    lo, hi = sorted((face, face + sign * height))
    out = []
    for i in range(count):
        t = phase + 2 * math.pi * i / count
        m = cylinder(head, lo, hi, chamfer=0.0005, segments=14).at((radius * math.cos(t), radius * math.sin(t), 0))
        out.append(m.at(rot=ALONG[axis]))
    return merge(out)


# ------------------------------------------------------------ building a model
class Builder:
    """Adds visual parts to the bodies of an MjSpec."""

    def __init__(self, spec):
        self.spec, self.count = spec, 0
        for name, (rgba, metallic, roughness) in MATERIALS.items():
            m = spec.add_material(name=name, rgba=rgba)
            m.metallic, m.roughness = metallic, roughness
        for g in spec.geoms:
            g.group = COLLISION_GROUP

    def _name(self, what):
        self.count += 1
        return f"{what}#{self.count}"

    def part(self, body, what, material, *meshes):
        """Add meshes to `body`; `what` is the word a label or a note uses."""
        m, name = merge(meshes), self._name(what)
        self.spec.add_mesh(name=name, uservert=m.v.ravel(), usernormal=m.n.ravel(), userface=m.f.ravel(),
                           inertia=mujoco.mjtMeshInertia.mjMESH_INERTIA_SHELL)
        self._geom(body, name, material, type=mujoco.mjtGeom.mjGEOM_MESH, meshname=name)

    def _geom(self, body, name, material, group=VISUAL_GROUP, **kw):
        return body.add_geom(name=name, material=material, group=group, mass=0, contype=0, conaffinity=0, **kw)

    # machine parts shared by the arms: joints turn about y, links run along z
    def joint_covers(self, body, z, r, y, depth=0.028):
        """Motor cover on the near side of a joint, encoder cap on the far side,
        both standing on the fork's outer faces at +-y."""
        at, k = (0, 0, z), depth / 0.028
        cover = [(0, 0), (r - 0.004, 0), (r - 0.004, 0.018 * k), (r - 0.007, 0.025 * k), (r - 0.012, depth), (0, depth)]
        self.part(body, "joint cover", "housing", lathe(cover, "y").at(rot=rot("z", math.pi)).at((0, -y, z)),
                  cylinder(r - 0.006, y, y + 0.009 * k, "y").at(at))
        self.part(body, "joint cover", "aluminium", cylinder(r - 0.018, -y - depth - 0.0015 * k, -y - depth + 0.001, "y", 0.0005).at(at))
        self.part(body, "joint cover", "bolt", bolts(r - 0.0105, 6, y + 0.009 * k, head=0.0024, height=0.0014 * k).at(at))

    def link(self, body, end, tube, hub, hub_half, fork=None, collar=0.004, cover=0.028):
        """A link from its joint to `end`: hub, tube of radius `tube`, and with
        fork=(plate radius, inner y, outer y) a fork around the next joint, whose
        motor cover is `cover` deep."""
        rf, yi, yo = fork or (0, 0, 0)
        top = end - (rf + 0.043 if fork else 0)
        rings = [cylinder(tube + collar, hub + 0.012, hub + 0.020)]
        if fork:
            rings.append(cylinder(tube + collar, top - 0.008, top))
        self.part(body, "hub", "aluminium", cylinder(hub, -hub_half, hub_half, "y"))
        self.part(body, "collar", "aluminium", *rings)
        self.part(body, "tube", "paint", cylinder(tube - 0.003, hub - 0.014, hub + 0.012), cylinder(tube, hub + 0.020, top, chamfer=0.001))
        self.part(body, "bolt", "bolt", bolts(tube + collar - 0.003, 8, hub + 0.012, axis="z", head=0.0021, sign=-1))
        if fork:
            low = end - rf - 0.027
            self.part(body, "fork", "paint", extrude(rounded_rect(tube + 0.001, yo, 0.006), top, low + 0.006, chamfer=0.002),
                      lever(rf - 0.006, low, rf, end, yi, yo), lever(rf - 0.006, low, rf, end, -yo, -yi))
            self.joint_covers(body, end, rf, yo, cover)

    def surroundings(self, floor_z=0.0, size=1.0):
        self.floor(floor_z)
        self.lights(size)

    def line(self, a, b, radius, what, material):
        a, b = np.asarray(a, float), np.asarray(b, float)
        if np.linalg.norm(b - a) < 1e-6:
            return
        self._geom(self.spec.worldbody, self._name(what), material,
                   type=mujoco.mjtGeom.mjGEOM_CAPSULE, fromto=[*a, *b], size=[radius, 0, 0])

    def ball(self, p, radius, what, material):
        self._geom(self.spec.worldbody, self._name(what), material,
                   type=mujoco.mjtGeom.mjGEOM_SPHERE, pos=p, size=[radius, 0, 0])

    def zone(self, name, lo, hi, edge=0.004, front_only=False):
        """A keep-out box, exactly lo..hi: solid edges and tinted faces, or only
        its y=lo face tinted, for a zone so large it would tint the picture.
        The edge lines, `edge` thick to each side, lie inside the box: their
        outer sides are its faces, so no line reaches past the boundary."""
        lo, hi = np.asarray(lo, float), np.asarray(hi, float)
        far = np.array([hi[0], lo[1] + 0.001, hi[2]]) if front_only else hi
        self._geom(self.spec.worldbody, self._name(f"keep-out {name}"), "keepout",
                   type=mujoco.mjtGeom.mjGEOM_BOX, pos=(lo + far) / 2, size=(far - lo) / 2)
        c = np.array([[(lo + edge, hi - edge)[(i >> k) & 1][k] for k in range(3)] for i in range(8)])
        for i in range(8):
            for k in range(3):
                if not (i >> k) & 1:
                    self.line(c[i], c[i | (1 << k)], edge, f"edge of {name}", "keepout_edge")

    def floor(self, z=0.0, half=40.0, tile=0.5):
        """Sealed concrete with a measuring grid: joints every `tile` metres."""
        px, rng = 512, np.random.default_rng(7)
        noise = np.zeros((px, px))
        for cell, amp in ((4, 2.0), (32, 1.6), (256, 1.2)):
            g = rng.standard_normal((cell, cell))
            im = Image.fromarray(np.tile(g, (3, 3)).astype(np.float32)).resize((3 * px, 3 * px), Image.BICUBIC)
            noise += amp * np.asarray(im)[px:2 * px, px:2 * px]
        img = np.repeat((112 + noise)[..., None], 3, 2)
        for i in range(5):  # a fine line every tile/5, a joint at the edge
            c, w, k = (i * px) // 5, (2 if i == 0 else 1), (0.66 if i == 0 else 0.90)
            for j in range(c - w, c + w):
                img[j % px, :], img[:, j % px] = img[j % px, :] * k, img[:, j % px] * k
        t = self.spec.add_texture(name="floor_tex", type=mujoco.mjtTexture.mjTEXTURE_2D, width=px, height=px, nchannel=3)
        t.data = np.clip(img, 0, 255).astype(np.uint8).tobytes()
        m = self.spec.add_material(name="floor_mat", texrepeat=[1 / tile, 1 / tile], texuniform=True)
        m.metallic, m.roughness = 0.0, 0.62
        m.textures[mujoco.mjtTextureRole.mjTEXROLE_RGB] = "floor_tex"
        self._geom(self.spec.worldbody, "vis_floor", "floor_mat", type=mujoco.mjtGeom.mjGEOM_PLANE,
                   pos=[0, 0, z], size=[half, half, 0.1])

    def lights(self, size=1.0):
        """Directional key with a soft shadow, weak fill and rim, sky light, and
        a floor that darkens with distance. `size` scales the falloff."""
        w = self.spec.worldbody
        for name, toward, strength, shadow in (("key", (0.1, -1.8, 2.6), 88000, True),
                                               ("fill", (2.4, -0.7, 0.9), 26000, False),
                                               ("rim", (-0.6, 2.0, 1.5), 22000, False)):
            o = np.asarray(toward, float)
            l = w.add_light(name="vis_" + name, pos=o, dir=-o / np.linalg.norm(o))
            l.type = mujoco.mjtLightType.mjLIGHT_DIRECTIONAL
            l.intensity, l.castshadow, l.bulbradius, l.diffuse = strength, shadow, 0.05, [1, 1, 1]
        ibl = os.path.join(os.path.dirname(mujoco.__file__), "assets", "ibl.ktx")
        # a KTX file has its cube faces inside, so MuJoCo wants it declared 2D
        self.spec.add_texture(name="vis_sky", type=mujoco.mjtTexture.mjTEXTURE_2D, file=ibl)
        l = w.add_light(name="vis_sky", texture="vis_sky", intensity=9500)
        l.type, l.castshadow = mujoco.mjtLightType.mjLIGHT_IMAGE, False
        for name, value in (("shadows.map_size", [4096]), ("ao.bent_normals", [1]), ("cg.temperature", [-0.06]),
                            ("fog.enabled", [1]), ("fog.color", [0.62, 0.65, 0.68]), ("fog.density", [0.16 / size]),
                            ("fog.distance", [2.0 * size])):
            self.spec.add_numeric(name="filament." + name, data=value)
        self.spec.add_text(name="filament.shadows.type", data="pcss")


# ------------------------------------------------------------------ rendering
def camera(lookat, distance, azimuth, elevation):
    c = mujoco.MjvCamera()
    c.type = mujoco.mjtCamera.mjCAMERA_FREE
    c.lookat[:], c.distance, c.azimuth, c.elevation = lookat, distance, azimuth, elevation
    return c


def default_camera(model):
    """The camera the first storyboard used: MuJoCo's default for `model`."""
    c = mujoco.MjvCamera()
    mujoco.mjv_defaultFreeCamera(model, c)
    return c


_context = None


class Stage:
    """Draws one visual model. It holds no physics state of its own: `show`
    copies joint positions in and runs forward kinematics, never a step."""

    def __init__(self, spec, fovy=None, collision=False, background=(0.112, 0.121, 0.130)):
        global _context
        from mujoco import mjrf
        from mujoco.rendering.filament import model_scene, renderer
        if fovy:
            spec.visual.global_.fovy = fovy
        self.model = spec.compile()
        self.data = mujoco.MjData(self.model)
        if _context is None:
            cfg = mjrf.ContextConfig()  # named, so the backend does not vary by machine
            cfg.graphics_api = mjrf.GraphicsApi.GRAPHICS_API_OPENGL
            _context = mjrf.Context(cfg)
        self._view = renderer.View
        self._r = renderer.Renderer(_context)
        _context.set_clear_color(list(background))
        self._scene = model_scene.ModelScene(_context, self.model, self._r.scene("s"))
        self._scene.scene.set_msaa(4)
        opt = mujoco.MjvOption()
        opt.geomgroup[:] = 0
        opt.geomgroup[COLLISION_GROUP if collision else VISUAL_GROUP] = 1
        opt.sitegroup[:] = 0
        self._scene._renderables.set_options(opt)

    def close(self):
        """Free GPU objects, users before what they use (Filament aborts otherwise)."""
        m = self._scene
        for name in ("_renderables", "_lights", "_scene", "_resources"):
            delattr(m, name)
        self._scene = self._r = None

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def show(self, qpos):
        self.data.qpos[:] = qpos
        mujoco.mj_kinematics(self.model, self.data)
        mujoco.mj_comPos(self.model, self.data)
        mujoco.mj_camlight(self.model, self.data)
        self._scene.update(self.data)
        # Zones, edges and checked bodies are marks, not objects: unlit, so the
        # colour is the legend's, and without a shadow.
        for i in range(self.model.ngeom):
            material = self.model.geom_matid[i]
            if material >= 0 and self.model.material(material).name in MARKS:
                r = self._scene.get_renderable(mujoco.mjtObj.mjOBJ_GEOM, i)
                m = r.get_material()
                m.decor = True
                r.set_material(m)

    def find(self, what, body=None):
        """Where a label for the first part called `what` points: the middle of
        its corners nearest the camera of the last `shoot`."""
        m, d = self.model, self.data
        for i in range(m.ngeom):
            if m.geom(i).name.split("#")[0] == what and body in (None, m.body(m.geom_bodyid[i]).name):
                k = m.geom_dataid[i]
                v = m.mesh_vert[m.mesh_vertadr[k]:m.mesh_vertadr[k] + m.mesh_vertnum[k]] @ d.geom_xmat[i].reshape(3, 3).T + d.geom_xpos[i]
                depth = v @ self._forward
                return v[depth <= np.quantile(depth, 0.08)].mean(0)
        raise KeyError(what)

    def shoot(self, cam, width, height, scale=2):
        """Render at `scale` times the size, then average down."""
        w, h = width * scale, height * scale
        px = np.zeros((h, w, 3), np.uint8)
        self._r.target("out", px)
        gl = mujoco.mjv_camera2GLCamera(self.model, self.data, cam)
        gl.frustum_width = 0  # follow the viewport's aspect
        self._forward = np.array(gl.forward)
        self._r.render([self._view(scene="s", target="out", camera=gl, haze=False)])
        return Image.fromarray(px).resize((width, height), Image.LANCZOS), Projection(gl, width, height)


class Projection:
    """World point -> pixel, for the camera a picture was taken with."""

    def __init__(self, gl, width, height):
        self.pos, self.fwd, self.up = np.array(gl.pos), np.array(gl.forward), np.array(gl.up)
        self.right = np.cross(self.fwd, self.up)
        self.w, self.h = width, height
        self.k = gl.frustum_near / ((gl.frustum_top - gl.frustum_bottom) / 2) * height / 2

    def __call__(self, p):
        d = np.asarray(p, float) - self.pos
        z = d @ self.fwd
        return self.w / 2 + self.k * (d @ self.right) / z, self.h / 2 - self.k * (d @ self.up) / z


# ------------------------------------------------------------------ 2D labels
def font(size, bold=False):
    path = os.path.join(os.path.dirname(mujoco.__file__), "studio", "assets", "AtkinsonHyperlegibleNext[wght].ttf")
    try:
        f = ImageFont.truetype(path, size)
        f.set_variation_by_axes([680 if bold else 420])
        return f
    except OSError:
        return ImageFont.load_default(size)


def callout(draw, tip, at, text, color, size=17, anchor="la"):
    """A label with a thin leader line to the thing it names."""
    f = font(size, True)
    x0, y0, x1, y1 = draw.textbbox(at, text, font=f, anchor=anchor)
    pad = 5
    bx = (x0 - pad - 2, y0 - pad, x1 + pad + 2, y1 + pad)
    start = (min(max(tip[0], bx[0]), bx[2]), min(max(tip[1], bx[1]), bx[3]))
    draw.line([start, tip], fill=(255, 255, 255), width=5)
    draw.line([start, tip], fill=color, width=2)
    draw.ellipse([tip[0] - 4, tip[1] - 4, tip[0] + 4, tip[1] + 4], fill=color, outline=(255, 255, 255))
    draw.rounded_rectangle(bx, 4, fill=(255, 255, 255), outline=color, width=1)
    draw.text(at, text, font=f, fill=color, anchor=anchor)


def trace(draw, px, points, color, dash=False, marks=()):
    """A path drawn over the picture, so no part of the robot hides it."""
    p = [px(q) for q in points]
    p = [q for i, q in enumerate(p) if i in (0, len(p) - 1) or math.dist(q, p[i - 1]) > 0.02]
    runs = [p]
    if dash:  # 14 px on, 9 px off
        s = np.concatenate([[0], np.cumsum([math.dist(a, b) for a, b in zip(p[:-1], p[1:])])])
        at = lambda d: tuple(np.interp(d, s, [q[i] for q in p]) for i in (0, 1))
        runs = [[at(min(d + e, s[-1])) for e in (0, 7, 14)] for d in np.arange(0, s[-1], 23)]
    for width, ink in ((8, (255, 255, 255)), (4, color)):
        for r in runs:
            draw.line(r, fill=ink, width=width, joint="curve")
    for x, y in [px(q) for q in marks]:
        draw.ellipse([x - 4, y - 4, x + 4, y + 4], fill=color, outline=(255, 255, 255))
    x, y = p[-1]
    draw.ellipse([x - 7, y - 7, x + 7, y + 7], fill=(255, 255, 255) if dash else color, outline=color if dash else (255, 255, 255), width=2)


def legend(draw, x, y, items, size=17, gap=30):
    """items: (kind, colour, text), kind one of line, dash, box, tag, swatch, dot."""
    f = font(size)
    for kind, color, text in items:
        w, m = 30, y + size // 2 + 2
        if kind == "line":
            draw.line([(x, m), (x + w, m)], fill=color, width=4)
        elif kind == "dash":
            for i in range(3):
                draw.line([(x + i * 11, m), (x + i * 11 + 7, m)], fill=color, width=4)
        elif kind == "box":
            tint = tuple(int(255 - (255 - c) * 0.25) for c in color)
            draw.rectangle([x, m - 8, x + w, m + 8], fill=tint, outline=color, width=2)
        elif kind == "tag":
            draw.rounded_rectangle([x, m - 8, x + w, m + 8], 4, fill=(255, 255, 255), outline=color, width=2)
        elif kind == "dot":
            w = 14
            draw.ellipse([x, m - 6, x + 12, m + 6], fill=color)
        else:
            w = 18
            draw.rectangle([x, m - 8, x + w - 2, m + 8], fill=color)
        draw.text((x + w + 9, y), text, font=f, fill=INK["text"])
        x += w + 9 + draw.textlength(text, font=f) + gap
    return x
