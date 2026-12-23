"""Builds the 8 writers' 3D bodies and texture atlases from the reference sheets.
usage: make_writers.py FRONT_ROSTER BACKSIDE_5to8 BACKSIDE_1to4 OUT_DIR"""
import sys, struct
import numpy as np, cv2

H = 1.75                 # metres
STEP = 7                 # mesh cell in sprite pixels
TW, TH, CH = 512, 1024, 960
COL_F, COL_B, COL_S = 384, 384, 256   # atlas columns

def biggest(mask):
    n, lab, st, _ = cv2.connectedComponentsWithStats(mask.astype(np.uint8), 8)
    i = 1 + np.argmax(st[1:, cv2.CC_STAT_AREA])
    return lab == i

def normalise(bgr, mask):
    """512x1024, figure 960 tall, centred, feet on the bottom edge."""
    ys, xs = np.nonzero(mask)
    x0, x1, y0, y1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1
    s = CH / (y1 - y0)
    w = min(TW, int(round((x1 - x0) * s)))
    img = cv2.resize(bgr[y0:y1, x0:x1], (w, CH), interpolation=cv2.INTER_CUBIC)
    a = cv2.resize(mask[y0:y1, x0:x1].astype(np.uint8) * 255, (w, CH), interpolation=cv2.INTER_LINEAR)
    out = np.zeros((TH, TW, 4), np.uint8)
    ox = (TW - w) // 2
    out[TH - CH:, ox:ox + w, :3] = img
    out[TH - CH:, ox:ox + w, 3] = a
    return out

def front_cells(path):
    im = cv2.imread(path)
    W, Hh = im.shape[1], im.shape[0]
    out = []
    for r, (top, bot) in enumerate([(80, 1104), (1183, Hh)]):
        for c in range(4):
            cell = im[top:bot, c * W // 4:(c + 1) * W // 4]
            diff = np.abs(cell.astype(int) - 128).max(axis=2)
            m = biggest(cv2.morphologyEx((diff > 5).astype(np.uint8), cv2.MORPH_OPEN, np.ones((3, 3))))
            m = cv2.morphologyEx(m.astype(np.uint8), cv2.MORPH_CLOSE, np.ones((5, 5))) > 0
            out.append(normalise(cell, cv2.erode(m.astype(np.uint8), np.ones((3, 3))) > 0))
    return out

def sheet_cells(path):
    """two rows of four; cut each row at the emptiest column between figures"""
    im = cv2.imread(path, cv2.IMREAD_UNCHANGED)
    solid = im[..., 3] > 128
    W, mid = im.shape[1], im.shape[0] // 2
    out = []
    for band in (slice(0, mid), slice(mid, None)):
        col = solid[band].sum(axis=0)
        cuts = [0]
        for k in (1, 2, 3):
            lo = k * W // 4 - 60
            cuts.append(lo + int(np.argmin(col[lo:lo + 120])))
        cuts.append(W)
        for a, b in zip(cuts, cuts[1:]):
            m = biggest(solid[band, a:b])
            out.append(normalise(im[band, a:b, :3], cv2.erode(m.astype(np.uint8), np.ones((3, 3))) > 0))
    return out[:4], out[4:]   # backs, right sides

def bleed(rgba):
    """spread edge colours outward so the mesh never samples empty pixels"""
    hole = (rgba[..., 3] < 200).astype(np.uint8)
    rgb = rgba[..., :3].copy()
    known = hole == 0
    for _ in range(40):
        k = np.ones((3, 3), np.float32)
        cnt = cv2.filter2D(known.astype(np.float32), -1, k)
        acc = cv2.filter2D(rgb.astype(np.float32) * known[..., None], -1, k)
        new = (~known) & (cnt > 0)
        rgb[new] = (acc[new] / cnt[new][:, None]).astype(np.uint8)
        known |= new
    rgb[~known] = np.median(rgba[..., :3][rgba[..., 3] >= 200], axis=0).astype(np.uint8)
    return rgb

def runs(row):
    d = np.diff(np.concatenate([[0], row.astype(np.int8), [0]]))
    return list(zip(np.nonzero(d == 1)[0], np.nonzero(d == -1)[0]))

def extent(mask, y):
    for o in range(60):
        for yy in (y - o, y + o):
            if 0 <= yy < TH and mask[yy].any():
                xs = np.nonzero(mask[yy])[0]
                return float(xs[0]), float(xs[-1] + 1)
    return TW / 2 - 1.0, TW / 2 + 1.0

def build(front, back, side):
    mf, mb, ms = front[..., 3] > 127, back[..., 3] > 127, side[..., 3] > 127
    mpx = H / CH
    # side profile per row: nose/front is on the right of the image
    zlo = np.zeros(TH); zhi = np.zeros(TH)
    for y in range(TH):
        a, b = extent(ms, y)
        zlo[y] = (TW / 2 - b) * mpx; zhi[y] = (TW / 2 - a) * mpx
    zlo = cv2.GaussianBlur(zlo.reshape(-1, 1), (1, 15), 0).ravel()
    zhi = cv2.GaussianBlur(zhi.reshape(-1, 1), (1, 15), 0).ravel()
    zc, half = (zlo + zhi) / 2, np.maximum((zhi - zlo) / 2, 0.02)
    # rounded thickness across every run of the front silhouette
    thick = np.zeros((TH, TW), np.float32)
    for y in range(TH):
        for a, b in runs(mf[y]):
            hw = (b - a) / 2
            x = np.arange(a, b) + 0.5
            t = np.sqrt(np.clip(1 - ((x - a - hw) / hw) ** 2, 0, 1))
            d = half[y] * min(1.0, (2 * hw * mpx) / (2 * half[y] * 1.1)) ** 0.7
            thick[y, a:b] = d * (0.25 + 0.75 * t)
    blur = cv2.GaussianBlur(thick, (0, 0), 5)
    weight = cv2.GaussianBlur(mf.astype(np.float32), (0, 0), 5)
    thick = np.where(mf, blur / np.maximum(weight, 1e-3), 0)

    # grid over the silhouette; outside corners snap back onto its outline
    cont, _ = cv2.findContours(mf.astype(np.uint8), cv2.RETR_LIST, cv2.CHAIN_APPROX_NONE)
    outline = np.concatenate([c[:, 0, :] for c in cont]).astype(np.float32)
    ys = np.arange(TH - CH, TH + STEP, STEP).clip(max=TH - 1)
    xs = np.arange(0, TW, STEP)
    cells = []
    for j in range(len(ys) - 1):
        for i in range(len(xs) - 1):
            if mf[ys[j]:ys[j + 1] + 1, xs[i]:xs[i + 1] + 1].mean() > 0.2:
                cells.append((j, i))
    index, pts = {}, []
    def vert(j, i):
        if (j, i) not in index:
            p = np.array([xs[i], ys[j]], np.float32); edge = False
            if not mf[ys[j], xs[i]]:
                k = np.argmin(((outline - p) ** 2).sum(axis=1))
                p = outline[k]; edge = True
            index[(j, i)] = len(pts); pts.append((p[0], p[1], edge))
        return index[(j, i)]
    quads = [(vert(j, i), vert(j, i + 1), vert(j + 1, i + 1), vert(j + 1, i)) for j, i in cells]
    used = {}
    for q in quads:
        for a, b in zip(q, q[1:] + q[:1]):
            used[(a, b)] = True
    rim = [(a, b) for (a, b) in used if (b, a) not in used]

    n = len(pts)
    pos = np.zeros((2 * n, 3))
    for k, (px, py, edge) in enumerate(pts):
        yy, xx = int(py), int(px)
        t = thick[yy, xx]
        if edge or t == 0:
            t = half[yy] * 0.12
        wx = -(px - TW / 2) * mpx
        wy = (TH - 1 - py) * mpx
        pos[k] = (wx, wy, zc[yy] - t)          # front faces -Z
        pos[n + k] = (wx, wy, zc[yy] + t)
    tris = []
    for a, b, c, d in quads:
        tris += [(a, b, c), (a, c, d), (n + a, n + c, n + b), (n + a, n + d, n + c)]
    for a, b in rim:
        tris += [(a, n + a, n + b), (a, n + b, b)]
    tris = np.array(tris)
    # make sure faces point outward (CCW seen from outside)
    v = pos[tris]
    if np.einsum('ij,ij->i', v[:, 0], np.cross(v[:, 1], v[:, 2])).sum() < 0:
        tris = tris[:, ::-1]
    v = pos[tris]
    fn = np.cross(v[:, 1] - v[:, 0], v[:, 2] - v[:, 0])
    vn = np.zeros_like(pos)
    for c in range(3):
        np.add.at(vn, tris[:, c], fn)
    vn /= np.maximum(np.linalg.norm(vn, axis=1, keepdims=True), 1e-9)

    # legs swing from the hip; hands and cans stay with the body
    hip = int(TH - CH + CH * 0.54)
    knee = int(TH - CH + CH * 0.76)
    lo, hi = extent(mf, knee)
    legs = runs(mf[knee])
    mid = (legs[0][1] + legs[-1][0]) / 2 if len(legs) > 1 else (lo + hi) / 2

    # atlas: front | back | side
    atlas = np.zeros((TH, COL_F + COL_B + COL_S, 3), np.uint8)
    crop = (TW - COL_F) // 2
    atlas[:, :COL_F] = bleed(front)[:, crop:crop + COL_F]
    atlas[:, COL_F:COL_F + COL_B] = bleed(back)[:, crop:crop + COL_B]
    scrop = (TW - COL_S) // 2
    atlas[:, COL_F + COL_B:] = bleed(side)[:, scrop:scrop + COL_S]
    aw = atlas.shape[1]
    bext = [extent(mb, y) for y in range(TH)]
    fext = [extent(mf, y) for y in range(TH)]
    sext = [extent(ms, y) for y in range(TH)]

    parts = [([], {}, []) for _ in range(3)]   # verts, index, tris
    for t in tris:
        p = pos[t]
        nrm = np.cross(p[1] - p[0], p[2] - p[0]); nrm /= max(np.linalg.norm(nrm), 1e-9)
        c = p.mean(axis=0)
        cx, cy = TW / 2 - c[0] / mpx, TH - 1 - c[1] / mpx
        # the side photo only belongs on the outermost flanks; inner sides keep front/back
        smooth = vn[t].mean(axis=0); smooth /= max(np.linalg.norm(smooth), 1e-9)
        ra, rb = fext[int(np.clip(cy, 0, TH - 1))]
        outer = min(cx - ra, rb - cx) < 14
        which = 2 if (abs(smooth[0]) > 0.8 and outer) else (0 if smooth[2] < 0 else 1)
        part = 0
        if cy > hip and lo - 12 <= cx <= hi + 12:
            part = 1 if cx < mid else 2
        verts, idx, out = parts[part]
        tri = []
        for k in t:
            key = (int(k), which)
            if key not in idx:
                x, y, z = pos[k]
                px, py = TW / 2 - x / mpx, TH - 1 - y / mpx
                row = int(np.clip(py, 0, TH - 1))
                if which == 0:
                    u = np.clip(px - crop, 1, COL_F - 1)
                elif which == 1:
                    (fa, fb), (ba, bb) = fext[row], bext[row]
                    f = np.clip((px - fa) / max(fb - fa, 1), 0, 1)
                    u = COL_F + np.clip(bb - f * (bb - ba) - crop, 2, COL_B - 2)
                else:
                    a, b = sext[row]
                    f = np.clip((zhi[row] - z) / max(zhi[row] - zlo[row], 1e-3), 0.04, 0.96)
                    u = COL_F + COL_B + np.clip(a + f * (b - a) - scrop, 2, COL_S - 2)
                idx[key] = len(verts)
                verts.append((*pos[k], *vn[k], u / aw, np.clip(py, 0, TH - 1) / TH))
            tri.append(idx[key])
        out.append(tri)
    pivot_y = (TH - 1 - hip) * mpx
    blob = struct.pack('<f', pivot_y)
    for verts, _, out in parts:
        blob += struct.pack('<II', len(verts), len(out) * 3)
        blob += np.array(verts, '<f4').tobytes() + np.array(out, '<u4').tobytes()
    return blob, atlas, parts

if __name__ == '__main__':
    roster, sheet58, sheet14, out = sys.argv[1:5]
    fronts = front_cells(roster)
    b1, s1 = sheet_cells(sheet14)
    b5, s5 = sheet_cells(sheet58)
    for i, (f, b, s) in enumerate(zip(fronts, b1 + b5, s1 + s5)):
        blob, atlas, parts = build(f, b, s)
        open(f'{out}/w{i + 1}.bin', 'wb').write(blob)
        cv2.imwrite(f'{out}/w{i + 1}.png', atlas, [cv2.IMWRITE_PNG_COMPRESSION, 9])
        # portrait for character select
        cv2.imwrite(f'{out}/p{i + 1}.png', cv2.resize(f, (128, 256), interpolation=cv2.INTER_AREA))
        print(i + 1, [len(p[2]) for p in parts], len(blob))
