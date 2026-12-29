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

VOX = 0.016          # metres per voxel
CELL = 12            # texels per mesh face, with a 1 px border
ATLAS_W = 1020

def sample(img, x, y):
    """bilinear lookup of an image at float pixel positions"""
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = (x - x0)[:, None], (y - y0)[:, None]
    h, w = img.shape[:2]
    at = lambda i, j: img[np.clip(j, 0, h - 1), np.clip(i, 0, w - 1)].astype(np.float32)
    return ((at(x0, y0) * (1 - fx) + at(x0 + 1, y0) * fx) * (1 - fy)
            + (at(x0, y0 + 1) * (1 - fx) + at(x0 + 1, y0 + 1) * fx) * fy)

def surface_nets(f):
    """closed smooth quad mesh around the region where f > 0 (indices are voxel coords)"""
    nx, ny, nz = f.shape
    inside = f > 0
    total = np.zeros((nx - 1, ny - 1, nz - 1, 3)); count = np.zeros((nx - 1, ny - 1, nz - 1))
    for axis in range(3):
        a = [slice(None)] * 3; b = [slice(None)] * 3
        a[axis], b[axis] = slice(0, -1), slice(1, None)
        cross = inside[tuple(a)] != inside[tuple(b)]
        idx = np.argwhere(cross)
        fa, fb = f[tuple(a)][cross], f[tuple(b)][cross]
        pt = idx.astype(float); pt[:, axis] += fa / (fa - fb)
        u, v = (axis + 1) % 3, (axis + 2) % 3
        for du in (0, -1):
            for dv in (0, -1):
                c = idx.copy(); c[:, u] += du; c[:, v] += dv
                ok = (c[:, u] >= 0) & (c[:, v] >= 0) & (c[:, u] < f.shape[u] - 1) & (c[:, v] < f.shape[v] - 1)
                np.add.at(total, tuple(c[ok].T), pt[ok]); np.add.at(count, tuple(c[ok].T), 1)
    vid = -np.ones(count.shape, int); used = count > 0
    vid[used] = np.arange(used.sum())
    verts = total[used] / count[used][:, None]
    quads = []
    for axis in range(3):
        a = [slice(None)] * 3; b = [slice(None)] * 3
        a[axis], b[axis] = slice(0, -1), slice(1, None)
        cross = inside[tuple(a)] != inside[tuple(b)]
        u, v = (axis + 1) % 3, (axis + 2) % 3
        for i in np.argwhere(cross):
            if i[u] == 0 or i[v] == 0:
                continue
            q = []
            for du, dv in ((-1, -1), (0, -1), (0, 0), (-1, 0)):
                c = i.copy(); c[u] += du; c[v] += dv
                q.append(vid[tuple(c)])
            if not inside[tuple(i)]:
                q.reverse()
            quads.append(q)
    return verts, np.array(quads)

def build(front, back, side):
    mf, mb, ms = front[..., 3] > 127, back[..., 3] > 127, side[..., 3] > 127
    mpx = H / CH
    fext = [extent(mf, y) for y in range(TH)]
    bext = [extent(mb, y) for y in range(TH)]
    sext = [extent(ms, y) for y in range(TH)]
    # side profile per row: the nose is on the right of the side image
    zlo = np.array([(TW / 2 - b) * mpx for a, b in sext])
    zhi = np.array([(TW / 2 - a) * mpx for a, b in sext])
    zlo = cv2.GaussianBlur(zlo.reshape(-1, 1), (1, 9), 0).ravel()
    zhi = cv2.GaussianBlur(zhi.reshape(-1, 1), (1, 9), 0).ravel()

    # solid volume: each run of the front silhouette gets a rounded cross-section
    xs = np.arange(-0.56, 0.561, VOX)
    ys = np.arange(-2 * VOX, H + 3 * VOX, VOX)
    zs = np.arange(zlo.min() - 3 * VOX, zhi.max() + 3 * VOX, VOX)
    vol = np.zeros((len(xs), len(ys), len(zs)), np.float32)
    Z = zs[None, :]
    for j, wy in enumerate(ys):
        # average a few sub-samples so thin things and edges come out smooth
        for off in (-0.33, 0.0, 0.33):
            row = int(round(TH - 1 - (wy + off * VOX) / mpx))
            if not TH - CH <= row < TH:
                continue
            zc, half = (zlo[row] + zhi[row]) / 2, max((zhi[row] - zlo[row]) / 2, 0.02)
            occ = np.zeros((len(xs), len(zs)), bool)
            px = TW / 2 - xs / mpx
            for a, b in runs(mf[row]):
                c, hw = (a + b) / 2, max((b - a) / 2, 2.0)
                width = 2 * hw * mpx
                depth = half * min(1.0, width / (2 * half * 0.85)) ** 0.6
                dx = np.abs((px - c) / hw)[:, None]
                dz = np.abs((Z - zc) / depth)
                occ |= (dx ** 2.6 + dz ** 2.3) <= 1.0
            vol[:, j] += occ / 3.0
    from scipy.ndimage import gaussian_filter
    vol = gaussian_filter(vol, 0.8)
    verts, quads = surface_nets(vol - 0.42)
    pos = np.stack([xs[0] + verts[:, 0] * VOX, ys[0] + verts[:, 1] * VOX, zs[0] + verts[:, 2] * VOX], axis=1)
    pos[:, 1] = np.maximum(pos[:, 1], 0.0)
    # relax the stair steps a little
    edges = np.concatenate([quads[:, [k, (k + 1) % 4]] for k in range(4)])
    for _ in range(2):
        acc = np.zeros_like(pos); n = np.zeros(len(pos))
        np.add.at(acc, edges[:, 0], pos[edges[:, 1]]); np.add.at(n, edges[:, 0], 1)
        pos = 0.5 * pos + 0.5 * acc / np.maximum(n, 1)[:, None]

    q = pos[quads]
    fn = np.cross(q[:, 2] - q[:, 0], q[:, 3] - q[:, 1])
    if np.einsum('ij,ij->i', q.mean(axis=1) - q.mean(axis=(0, 1)), fn).sum() < 0:
        quads = quads[:, ::-1]; q = pos[quads]; fn = -fn
    vn = np.zeros_like(pos)
    for c in range(4):
        np.add.at(vn, quads[:, c], fn)
    vn /= np.maximum(np.linalg.norm(vn, axis=1, keepdims=True), 1e-9)

    # bake one little square of texture per face, blending the three photos by
    # which way each point faces, so there are no seams between them
    n = len(quads)
    per_row = ATLAS_W // CELL
    ah = ((n + per_row - 1) // per_row) * CELL
    s = np.clip((np.arange(CELL) - 0.5) / (CELL - 2), 0, 1)
    su, sv = np.meshgrid(s, s)
    weights = np.stack([(1 - su) * (1 - sv), su * (1 - sv), su * sv, (1 - su) * sv], axis=-1).reshape(-1, 4)
    P = np.einsum('tk,nkc->ntc', weights, pos[quads]).reshape(-1, 3)
    N = np.einsum('tk,nkc->ntc', weights, vn[quads]).reshape(-1, 3)
    N /= np.maximum(np.linalg.norm(N, axis=1, keepdims=True), 1e-9)
    px = TW / 2 - P[:, 0] / mpx
    py = np.clip(TH - 1 - P[:, 1] / mpx, TH - CH, TH - 1)
    row = py.astype(int)
    fe, be, se = np.array(fext)[row], np.array(bext)[row], np.array(sext)[row]
    fimg, bimg, simg = bleed(front), bleed(back), bleed(side)
    inset = np.clip(px, fe[:, 0] + 2, np.maximum(fe[:, 1] - 3, fe[:, 0] + 2))
    cf = sample(fimg, inset, py)
    frac = np.clip((px - fe[:, 0]) / np.maximum(fe[:, 1] - fe[:, 0], 1), 0.02, 0.98)
    cb = sample(bimg, be[:, 1] - frac * (be[:, 1] - be[:, 0]), py)
    zf = np.clip((zhi[row] - P[:, 2]) / np.maximum(zhi[row] - zlo[row], 1e-3), 0.04, 0.96)
    cs = sample(simg, se[:, 0] + zf * (se[:, 1] - se[:, 0]), py)
    # the side photo only shows the outer flanks, not the insides of arms and legs
    outer = np.clip((24 - np.minimum(px - fe[:, 0], fe[:, 1] - px)) / 14, 0, 1)
    head = np.clip((TH - CH + CH * 0.15 - py) / 20, 0, 1)
    body = (py > TH - CH + CH * 0.18) & (py < TH - CH + CH * 0.60)
    wf = np.clip(-N[:, 2], 0, 1) ** 4 + 2e-3 * (N[:, 2] <= 0) + 1e-5
    wb = np.clip(N[:, 2], 0, 1) ** 4 + 2e-3 * (N[:, 2] > 0) + 1e-5
    ws = np.abs(N[:, 0]) ** 6 * outer * (1 - head)
    # on the head, the profile takes over only where the surface really is side-on
    flank = np.clip((np.abs(N[:, 0]) - 0.78) / 0.18, 0, 1)
    ws = ws + flank * flank * 2.0 * head
    # the profile photo has the hand and can in front of the legs: leave them off
    hips = (py > TH - CH + CH * 0.53) & (py < TH - CH + CH * 0.92)
    ws = np.where(hips, 0.0, ws)
    # behind the arm the side photo shows the backpack, so take the back photo there
    ws = np.where(body & (zf > 0.62), ws * 0.1, ws)
    col = (cf * wf[:, None] + cb * wb[:, None] + cs * ws[:, None]) / (wf + wb + ws)[:, None]
    atlas = np.zeros((ah, ATLAS_W, 3), np.uint8)
    tiles = col.reshape(n, CELL, CELL, 3).clip(0, 255).astype(np.uint8)
    for i in range(n):
        y, x = divmod(i, per_row)
        atlas[y * CELL:(y + 1) * CELL, x * CELL:(x + 1) * CELL] = tiles[i]

    # legs swing from the hip; hands and cans stay with the body
    hip = TH - CH + CH * 0.54
    hip_y = (TH - 1 - hip) * mpx
    knee = int(TH - CH + CH * 0.76)
    legs = runs(mf[knee]); lo, hi = extent(mf, knee)
    mid = (legs[0][1] + legs[-1][0]) / 2 if len(legs) > 1 else (lo + hi) / 2
    parts = [([], []) for _ in range(3)]
    for i, quad in enumerate(quads):
        c = pos[quad].mean(axis=0)
        cx, cy = TW / 2 - c[0] / mpx, TH - 1 - c[1] / mpx
        leg = 0
        if lo - 12 <= cx <= hi + 12:
            leg = 1 if cx < mid else 2
        # a short overlap at the hip hides the join while walking
        where = [leg] if (cy > hip and leg) else [0]
        if leg and hip - 30 < cy <= hip + 14:
            where = [0, leg]
        y, x = divmod(i, per_row)
        corners = [(1, 1), (CELL - 1, 1), (CELL - 1, CELL - 1), (1, CELL - 1)]
        for part in where:
            vs, tri = parts[part]
            base = len(vs)
            for k, (du, dv) in zip(quad, corners):
                vs.append((*pos[k], *vn[k], (x * CELL + du) / ATLAS_W, (y * CELL + dv) / ah))
            tri += [base, base + 1, base + 2, base, base + 2, base + 3]
    blob = struct.pack('<f', hip_y)
    for vs, tri in parts:
        blob += struct.pack('<II', len(vs), len(tri))
        blob += np.array(vs, '<f4').tobytes() + np.array(tri, '<u4').tobytes()
    return blob, atlas, parts

if __name__ == '__main__':
    roster, sheet58, sheet14, out = sys.argv[1:5]
    fronts = front_cells(roster)
    b1, s1 = sheet_cells(sheet14)
    b5, s5 = sheet_cells(sheet58)
    for i, (f, b, s) in enumerate(zip(fronts, b1 + b5, s1 + s5)):
        blob, atlas, parts = build(f, b, s)
        open(f'{out}/w{i + 1}.bin', 'wb').write(blob)
        # 256 colours keeps the phone download small
        from PIL import Image
        Image.fromarray(atlas[..., ::-1].copy()).quantize(256, dither=Image.Dither.NONE).save(f'{out}/w{i + 1}.png')
        # portrait for character select
        cv2.imwrite(f'{out}/p{i + 1}.png', cv2.resize(f, (128, 256), interpolation=cv2.INTER_AREA))
        print(i + 1, [len(p[1]) // 3 for p in parts], len(blob), atlas.shape)
