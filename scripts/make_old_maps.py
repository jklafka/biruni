#!/usr/bin/env python3
"""Build tile packs of georeferenced historical maps (the old map overlays).

Each map is a scan from the David Rumsey Map Collection (images CC BY-NC-SA
3.0) georeferenced in Allmaps (control points and border, CC0). The
georeferencing is a committed extract, data-src/old_maps.json; the scans are
pinned in data-sources.lock.json as `rumsey-<map id>` (an IIIF image request
at a fixed width, whose bytes the image server repeats exactly).

A map is warped into the equirectangular pyramid of docs/tile-streaming.md
the way Allmaps draws it: the control points are projected to Web Mercator,
and a transform from that plane to image pixels (the map's own kind: an
order 1 to 3 polynomial, Helmert or thin-plate spline) is fitted by least
squares. Every texel of a tile is then lon/lat -> Mercator -> image pixel,
sampled bilinearly from the image reduced to about the level's resolution.
Outside the map's border (its resource mask) the tile is transparent. A map
whose drawing runs past the antimeridian is tried at lon - 360 and lon + 360
too. Packs keep levels 0 to M, only the tiles the map covers (the rest
absent), as RGBA WebP; M is the deepest level that upsamples the scan by
at most 1.25x, and at most MAX_LEVEL.

    python3 scripts/make_old_maps.py extract DUMP ID [ID ...]
        Add or refresh maps in data-src/old_maps.json from an Allmaps dump
        (files.allmaps.org/maps.ndjson); titles from its manifest labels.
        Dates and authors are filled in by hand after checking each map's
        Rumsey record.

    python3 scripts/make_old_maps.py pin [ID ...]
        Add the lockfile entries of the scans at the width the map needs
        (downloads each once to hash it).

    python3 scripts/make_old_maps.py build [ID ...] [--catalog PATH]
        Write .data-cache/tiles/oldmap-<id>.<sha16>.tiles for each map (all
        maps by default) and its entry in assets/data/old_maps.json. Upload
        the packs to R2 before merging that change (the publish-tiles
        workflow does both).

    python3 scripts/make_old_maps.py fixture ID OUT [--max-level Z]
        A pack of one map, for tests.

Needs NumPy and Pillow with WebP support.
"""
import argparse
import hashlib
import io
import json
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tile_pack  # noqa: E402

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
SOURCES = os.path.join(ROOT, "data-src", "old_maps.json")
CATALOG = os.path.join(ROOT, "assets", "data", "old_maps.json")
LOCKFILE = os.path.join(ROOT, "data-sources.lock.json")
CACHE = os.path.join(ROOT, ".data-cache", "tiles")
BASE_URL = "https://biruni-data.jklafka.cloud"  # deploy.yml R2_BASE_URL
MIN_LEVEL = 0
MAX_LEVEL = 7
QUALITY = 80
CATALOG_VERSION = 1
SOURCES_VERSION = 1
# Earth radius of EPSG:3857, as Allmaps uses.
R = 6378137.0
# Web Mercator is cut here; texels nearer the poles use this latitude.
MAX_LAT = 89.5
# How much a level may upsample the scan, and how much finer than the
# deepest level the downloaded scan is.
UPSAMPLE = 1.25
DOWNLOAD_MARGIN = 1.5
# Largest scan to download, in pixels (about 300 MB as RGB in memory).
MAX_PIXELS = 100_000_000
LICENSE = "rumsey"
IMAGE_LICENSE = "CC BY-NC-SA 3.0"
CREDIT = "David Rumsey Map Collection, David Rumsey Map Center, Stanford University Libraries"


# --- Geometry -------------------------------------------------------------

def mercator(lon, lat):
    """EPSG:3857 metres of degrees (NumPy arrays or floats); latitude is
    clamped to +-MAX_LAT."""
    import numpy as np

    lat = np.clip(lat, -MAX_LAT, MAX_LAT)
    return (R * np.radians(lon),
            R * np.log(np.tan(np.pi / 4 + np.radians(lat) / 2)))


def _terms(x, y, order):
    import numpy as np

    cols = [np.ones_like(x)]
    for n in range(1, order + 1):
        for k in range(n + 1):
            cols.append(x ** (n - k) * y ** k)
    return np.stack(cols, axis=-1)


def _tps_kernel(r2):
    import numpy as np

    with np.errstate(divide="ignore", invalid="ignore"):
        out = 0.5 * r2 * np.log(r2)
    return np.where(r2 > 0, out, 0.0)


class Transform:
    """A fitted map from points `src` to `dst` (both (N, 2)): kind
    "polynomial" (order 1 to 3), "helmert" or "thinPlateSpline". Coordinates
    are centred and scaled by one factor before fitting, which leaves every
    kind's result unchanged (the spline's included) and keeps the solve
    well conditioned."""

    MIN_POINTS = {"helmert": 2, "thinPlateSpline": 3}

    def __init__(self, src, dst, kind="polynomial", order=1):
        import numpy as np

        src = np.asarray(src, float)
        dst = np.asarray(dst, float)
        if src.shape != dst.shape or src.ndim != 2 or src.shape[1] != 2:
            raise ValueError("want two (N, 2) arrays of the same shape")
        if kind == "polynomial":
            if order not in (1, 2, 3):
                raise ValueError(f"polynomial order {order}")
            need = (order + 1) * (order + 2) // 2
        elif kind in self.MIN_POINTS:
            need = self.MIN_POINTS[kind]
        else:
            raise ValueError(f"unknown transformation {kind!r}")
        if len(src) < need:
            raise ValueError(f"{kind} needs at least {need} points, got {len(src)}")
        if not (np.isfinite(src).all() and np.isfinite(dst).all()):
            raise ValueError("points are not finite")
        self.kind, self.order = kind, order
        self.center = src.mean(axis=0)
        spread = np.abs(src - self.center).max()
        if spread == 0:
            raise ValueError("all control points coincide")
        self.scale = 1.0 / spread
        p = (src - self.center) * self.scale
        if kind == "polynomial":
            a = _terms(p[:, 0], p[:, 1], order)
            self.coef, _, rank, _ = np.linalg.lstsq(a, dst, rcond=None)
            if rank < a.shape[1]:
                raise ValueError("control points are degenerate (collinear?)")
        elif kind == "helmert":
            # [u, v] = [a -b; b a] [x, y] + [tx, ty]
            n = len(p)
            a = np.zeros((2 * n, 4))
            a[0::2] = np.stack([p[:, 0], -p[:, 1], np.ones(n), np.zeros(n)], axis=1)
            a[1::2] = np.stack([p[:, 1], p[:, 0], np.zeros(n), np.ones(n)], axis=1)
            self.coef = np.linalg.lstsq(a, dst.reshape(-1), rcond=None)[0]
        else:
            n = len(p)
            d2 = ((p[:, None, :] - p[None, :, :]) ** 2).sum(-1)
            m = np.zeros((n + 3, n + 3))
            m[:n, :n] = _tps_kernel(d2)
            m[:n, n:] = _terms(p[:, 0], p[:, 1], 1)
            m[n:, :n] = m[:n, n:].T
            rhs = np.zeros((n + 3, 2))
            rhs[:n] = dst
            try:
                self.coef = np.linalg.solve(m, rhs)
            except np.linalg.LinAlgError as e:
                raise ValueError(f"thin-plate spline: {e}") from None
            self.points = p

    def __call__(self, x, y):
        """Apply to arrays of x and y; returns (u, v) of the same shape."""
        import numpy as np

        x = np.asarray(x, float)
        y = np.asarray(y, float)
        px = (x - self.center[0]) * self.scale
        py = (y - self.center[1]) * self.scale
        if self.kind == "polynomial":
            out = _terms(px, py, self.order) @ self.coef
            return out[..., 0], out[..., 1]
        if self.kind == "helmert":
            a, b, tx, ty = self.coef
            return a * px - b * py + tx, b * px + a * py + ty
        n = len(self.points)
        flat = np.stack([px.reshape(-1), py.reshape(-1)], axis=1)
        out = _terms(flat[:, 0], flat[:, 1], 1) @ self.coef[n:]
        # In chunks, so a tile's 66,564 texels against many points stays small.
        for i in range(0, len(flat), 8192):
            d2 = ((flat[i:i + 8192, None, :] - self.points[None, :, :]) ** 2).sum(-1)
            out[i:i + 8192] += _tps_kernel(d2) @ self.coef[:n]
        return out[:, 0].reshape(px.shape), out[:, 1].reshape(px.shape)


def to_image(m):
    """The transform from Web Mercator metres to image pixels of map `m`
    (an entry of data-src/old_maps.json), in full-size pixels."""
    import numpy as np

    g = np.asarray(m["gcps"], float)
    x, y = mercator(g[:, 2], g[:, 3])
    t = m["transformation"]
    return Transform(np.stack([x, y], axis=1), g[:, :2], t["type"], t.get("order", 1))


def tile_lonlat(z, x, y, size=tile_pack.TILE_SIZE, border=tile_pack.BORDER):
    """Lon and lat of the texel centres of tile (z, x, y) and its border, as
    (n, n) arrays, n = size + 2 * border; row 0 north. Border texels past
    +-180 keep going (the warp wraps them) and past the poles are clamped."""
    import numpy as np

    cols, rows = tile_pack.grid(z)
    i = np.arange(-border, size + border) + 0.5
    lon = -180 + 360 * (x * size + i) / (cols * size)
    lat = 90 - 180 * (y * size + i) / (rows * size)
    lat = np.clip(lat, -90, 90)
    return np.meshgrid(lon, lat)


def mask_bounds(m):
    """(west, south, east, north) of the map's geographic border, degrees;
    west and east may run past +-180."""
    ring = m["geo_mask"]
    lons = [p[0] for p in ring]
    lats = [p[1] for p in ring]
    return min(lons), min(lats), max(lons), max(lats)


def tiles_touching(z, bounds):
    """The (x, y) of level z that touch `bounds`, west/east wrapped."""
    west, south, east, north = bounds
    cols, rows = tile_pack.grid(z)
    if east - west >= 360:
        xs = range(cols)
    else:
        a = math.floor((west + 180) / 360 * cols)
        b = math.ceil((east + 180) / 360 * cols)
        xs = sorted({i % cols for i in range(a, max(b, a + 1))})
    y0 = max(0, math.floor((90 - north) / 180 * rows))
    y1 = min(rows, math.ceil((90 - south) / 180 * rows))
    return [(x, y) for y in range(y0, max(y1, y0 + 1)) for x in xs]


def scan_pixels_per_texel(m, transform=None, samples=12):
    """Full-size scan pixels per texel at level MAX_LEVEL, the median over a
    grid of points inside the map's border (from the Jacobian of the
    transform there)."""
    import numpy as np

    t = transform or to_image(m)
    west, south, east, north = mask_bounds(m)
    texel = 360 / (tile_pack.grid(MAX_LEVEL)[0] * tile_pack.TILE_SIZE)
    lon, lat = np.meshgrid(np.linspace(west, east, samples + 2)[1:-1],
                           np.linspace(south, north, samples + 2)[1:-1])
    lat = np.clip(lat, -MAX_LAT + 1, MAX_LAT - 1)

    def px(lo, la):
        return np.stack(t(*mercator(lo, la)), axis=-1)

    p = px(lon, lat)
    dx = (px(lon + texel, lat) - p)
    dy = (px(lon, lat - texel) - p)
    area = np.abs(dx[..., 0] * dy[..., 1] - dx[..., 1] * dy[..., 0])
    inside = point_in_polygon(p[..., 0], p[..., 1], m["resource_mask"])
    vals = np.sqrt(area[inside] if inside.any() else area)
    vals = vals[np.isfinite(vals) & (vals > 0)]
    if not len(vals):
        raise ValueError(f"{m['id']}: cannot measure the scan's resolution")
    return float(np.median(vals))


def max_level(px_per_texel_at_max):
    """Deepest level, at most MAX_LEVEL, whose texels take at least
    1 / UPSAMPLE scan pixels each."""
    s = px_per_texel_at_max
    z = MAX_LEVEL
    while z > MIN_LEVEL and s < 1 / UPSAMPLE:
        z -= 1
        s *= 2
    return z


def download_width(m, px_per_texel_at_max):
    """Width to fetch the scan at: enough for its deepest level with
    DOWNLOAD_MARGIN to spare, never more than full size or MAX_PIXELS."""
    z = max_level(px_per_texel_at_max)
    s = px_per_texel_at_max * 2 ** (MAX_LEVEL - z)  # full-size px per texel at z
    f = min(1.0, DOWNLOAD_MARGIN / s)
    w, h = m["image"]["width"], m["image"]["height"]
    f = min(f, math.sqrt(MAX_PIXELS / (w * h)))
    return max(1, round(w * f))


def point_in_polygon(x, y, ring):
    """Even-odd test of arrays x, y against a ring [[x, y], ...]."""
    import numpy as np

    inside = np.zeros(np.shape(x), bool)
    n = len(ring)
    for i in range(n):
        x0, y0 = ring[i]
        x1, y1 = ring[(i + 1) % n]
        if y0 == y1:
            continue
        cross = (y0 > y) != (y1 > y)
        with np.errstate(divide="ignore", invalid="ignore"):
            at = x0 + (y - y0) * (x1 - x0) / (y1 - y0)
        inside ^= cross & (x < at)
    return inside


# --- Warping --------------------------------------------------------------

class Scan:
    """A map's scan as RGB plus alpha (its border, drawn at the scan's
    size), with halved copies for coarse levels. `scale` is downloaded
    pixels per full-size pixel."""

    def __init__(self, image, m):
        import numpy as np
        from PIL import Image, ImageDraw

        im = image.convert("RGB")
        self.scale = im.size[0] / m["image"]["width"]
        mask = Image.new("L", im.size, 0)
        ring = [(x * self.scale, y * self.scale) for x, y in m["resource_mask"]]
        ImageDraw.Draw(mask).polygon(ring, fill=255)
        rgba = im.copy()
        rgba.putalpha(mask)
        self.levels = [np.asarray(rgba, dtype=np.float32)]
        while min(rgba.size) > 64:
            rgba = rgba.reduce(2)
            self.levels.append(np.asarray(rgba, dtype=np.float32))

    def sample(self, px, py, step):
        """RGBA at full-size pixel coordinates (arrays) from the copy whose
        pixels are nearest `step` full-size pixels without being coarser;
        transparent outside the scan."""
        import numpy as np

        k = 0
        while k + 1 < len(self.levels) and 2 ** (k + 1) <= step * self.scale:
            k += 1
        a = self.levels[k]
        h, w = a.shape[:2]
        f = self.scale / 2 ** k
        x = px * f - 0.5
        y = py * f - 0.5
        ok = np.isfinite(x) & np.isfinite(y) & (x > -1) & (y > -1) & (x < w) & (y < h)
        x = np.where(ok, x, 0)
        y = np.where(ok, y, 0)
        x0 = np.floor(x).astype(int)
        y0 = np.floor(y).astype(int)
        fx = (x - x0)[..., None]
        fy = (y - y0)[..., None]
        xa, xb = np.clip(x0, 0, w - 1), np.clip(x0 + 1, 0, w - 1)
        ya, yb = np.clip(y0, 0, h - 1), np.clip(y0 + 1, 0, h - 1)
        top = a[ya, xa] * (1 - fx) + a[ya, xb] * fx
        bot = a[yb, xa] * (1 - fx) + a[yb, xb] * fx
        out = top * (1 - fy) + bot * fy
        out[~ok] = 0
        return out


def warp_tile(scan, transform, z, x, y, step):
    """RGBA uint8 array of tile (z, x, y) with its border, or None if the map
    leaves it empty. `step` is full-size scan pixels per texel at level z."""
    import numpy as np

    lon, lat = tile_lonlat(z, x, y)
    best = None
    for shift in (0, -360, 360):
        u, v = transform(*mercator(lon + shift, lat))
        rgba = scan.sample(u, v, step)
        if best is None:
            best = rgba
        else:
            take = rgba[..., 3] > best[..., 3]
            best[take] = rgba[take]
    if not (best[..., 3] >= 1).any():
        return None
    return np.clip(np.rint(best), 0, 255).astype(np.uint8)


def encode(rgba):
    from PIL import Image

    buf = io.BytesIO()
    Image.fromarray(rgba, "RGBA").save(buf, "WEBP", quality=QUALITY, method=4)
    return buf.getvalue()


def cut(m, image, top=None):
    """{(z, x, y): WebP bytes} of map `m` from its downloaded scan, levels
    MIN_LEVEL..top (default: the map's own deepest level)."""
    t = to_image(m)
    s = scan_pixels_per_texel(m, t)
    top = max_level(s) if top is None else top
    scan = Scan(image, m)
    bounds = mask_bounds(m)
    tiles = {}
    for z in range(MIN_LEVEL, top + 1):
        step = s * 2 ** (MAX_LEVEL - z)
        for x, y in tiles_touching(z, bounds):
            rgba = warp_tile(scan, t, z, x, y, step)
            if rgba is not None:
                tiles[(z, x, y)] = encode(rgba)
        print(f"{m['id']}: level {z}, {len(tiles)} tiles", file=sys.stderr)
    return tiles, top


# --- Sources --------------------------------------------------------------

def load_sources(path=SOURCES):
    if not os.path.exists(path):
        return {"version": SOURCES_VERSION, "maps": []}
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def sources_text(doc):
    doc["maps"].sort(key=lambda m: m["id"])
    return json.dumps(doc, indent=1, ensure_ascii=False, sort_keys=True) + "\n"


def from_annotation(a):
    """A data-src/old_maps.json entry from an Allmaps map annotation."""
    res = a["resource"]
    mid = a["id"].rsplit("/", 1)[-1]
    label = ""
    for part in res.get("partOf", []):
        for lab in part.get("label", {}).values():
            label = label or (lab[0] if lab else "")
    manifest = next((q["id"] for p in res.get("partOf", []) for q in p.get("partOf", [])
                     if q.get("type") == "Manifest"), "")
    t = a.get("transformation") or {"type": "polynomial", "options": {"order": 1}}
    kind = t.get("type", "polynomial")
    trans = {"type": kind}
    if kind == "polynomial":
        trans["order"] = int(t.get("options", {}).get("order", 1))
    ring = a["geoMask"]["coordinates"][0]
    if ring[0] == ring[-1]:
        ring = ring[:-1]
    return {
        "id": mid,
        "allmaps": a.get("_allmaps", {}).get("version", a["id"]),
        "manifest": manifest,
        "image": {"service": res["id"], "width": res["width"], "height": res["height"]},
        "title": " ".join(label.split()),
        "date": None,
        "author": None,
        "gcps": [[g["resource"][0], g["resource"][1], g["geo"][0], g["geo"][1]] for g in a["gcps"]],
        "resource_mask": [list(p) for p in a["resourceMask"]],
        "geo_mask": [[round(p[0], 6), round(p[1], 6)] for p in ring],
        "transformation": trans,
    }


def extract(dump, ids, path=SOURCES):
    want = set(ids)
    found = {}
    with open(dump, encoding="utf-8") as f:
        for line in f:
            if not any(i in line for i in want):
                continue
            a = json.loads(line)
            mid = a["id"].rsplit("/", 1)[-1]
            if mid in want:
                found[mid] = from_annotation(a)
    missing = want - set(found)
    if missing:
        sys.exit(f"not in the dump: {', '.join(sorted(missing))}")
    doc = load_sources(path)
    old = {m["id"]: m for m in doc["maps"]}
    for mid, m in found.items():
        if mid in old:  # keep what was checked by hand
            m["date"], m["author"] = old[mid].get("date"), old[mid].get("author")
            m["title"] = old[mid].get("title") or m["title"]
        old[mid] = m
    doc["maps"] = list(old.values())
    with open(path, "wb") as f:
        f.write(sources_text(doc).encode("utf-8"))
    print(f"{path}: {len(doc['maps'])} maps")


def source_name(m):
    return f"rumsey-{m['id']}"


def image_url(m, width):
    return f"{m['image']['service']}/full/{width},/0/default.jpg"


def pin(ids, path=SOURCES, lock=LOCKFILE):
    import data_sources

    def write_lock(locked):
        with open(lock, "wb") as f:
            f.write(data_sources.dump_lock(locked))

    doc = load_sources(path)
    maps = [m for m in doc["maps"] if not ids or m["id"] in ids]
    failed = []
    for m in maps:
        name = source_name(m)
        width = download_width(m, scan_pixels_per_texel(m))
        url = image_url(m, width)
        locked = data_sources.load_lock(lock)
        added = name not in {e["name"] for e in locked["sources"]}
        if added:
            locked["sources"].append({"name": name, "url": url, "version": "", "sha256": "0" * 64,
                                      "size": 0, "license": LICENSE})
            locked["sources"].sort(key=lambda e: e["name"])
            write_lock(locked)
        try:
            data_sources.bump(name, url=url, version=f"{m['title'] or m['id']}, {width} px wide",
                              lock=lock)
        except Exception as e:  # keep going; never leave a placeholder behind
            print(f"FAILED {name}: {e}", file=sys.stderr)
            failed.append(m["id"])
            if added:
                locked = data_sources.load_lock(lock)
                locked["sources"] = [s for s in locked["sources"] if s["name"] != name]
                write_lock(locked)
            continue
        print(f"pinned {name}: {url}", file=sys.stderr)
    if failed:
        sys.exit(f"could not pin {len(failed)} scans: {' '.join(failed)}")


def scan_image(m):
    import data_sources
    from PIL import Image

    Image.MAX_IMAGE_PIXELS = None  # pinned by hash, at most MAX_PIXELS wide
    try:
        im = Image.open(data_sources.fetch(source_name(m)))
    except (data_sources.DataSourceError, OSError) as e:
        sys.exit(f"error: {e}")
    im.load()
    return im


# --- Catalog --------------------------------------------------------------

def load_catalog(path):
    if not os.path.exists(path):
        return {"version": CATALOG_VERSION, "maps": []}
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def catalog_text(doc):
    doc["maps"].sort(key=lambda e: e["id"])
    return json.dumps(doc, indent=2, ensure_ascii=False, sort_keys=True) + "\n"


def catalog_entry(m, name, data, top):
    west, south, east, north = mask_bounds(m)
    return {
        "id": m["id"],
        "title": m["title"],
        "date": m["date"],
        "author": m["author"],
        "bounds": [round(west, 4), round(max(south, -90), 4), round(east, 4), round(min(north, 90), 4)],
        "url": f"{BASE_URL}/files/{name}",
        "sha256": hashlib.sha256(data).hexdigest(),
        "size": len(data),
        "min_level": MIN_LEVEL,
        "max_level": top,
        "tile_size": tile_pack.TILE_SIZE,
        "format": "webp",
        "source": m["manifest"],
        "georeference": m["allmaps"],
        "license": IMAGE_LICENSE,
        "credit": CREDIT,
    }


def pack(m, top=None):
    tiles, top = cut(m, scan_image(m), top)
    data = tile_pack.write(MIN_LEVEL, top, tiles)
    tile_pack.check(data)
    return data, top


def build(ids, catalog_path, path=SOURCES, keep_going=False):
    """Build the packs of the given maps (all if none) and list them in the
    catalog. With keep_going, a map whose scan fails to download or warp is
    skipped and reported, and the rest still go into the catalog."""
    doc = load_sources(path)
    maps = [m for m in doc["maps"] if not ids or m["id"] in ids]
    if ids and len(maps) != len(set(ids)):
        sys.exit("unknown map id")
    cat = load_catalog(catalog_path)
    failed = []
    for m in maps:
        try:
            data, top = pack(m)
        except Exception as e:
            if not keep_going:
                raise
            print(f"FAILED {m['id']}: {e}", file=sys.stderr)
            failed.append(m["id"])
            continue
        name = f"oldmap-{m['id']}.{hashlib.sha256(data).hexdigest()[:16]}.tiles"
        os.makedirs(CACHE, exist_ok=True)
        with open(os.path.join(CACHE, name), "wb") as f:
            f.write(data)
        cat["maps"] = [e for e in cat["maps"] if e["id"] != m["id"]]
        cat["maps"].append(catalog_entry(m, name, data, top))
        with open(catalog_path, "wb") as f:
            f.write(catalog_text(cat).encode("utf-8"))
        print(f"wrote {name}: {len(data)} bytes, levels {MIN_LEVEL}-{top}")
    if failed:
        print(f"skipped {len(failed)} maps, build them again later: {' '.join(failed)}")
    return failed


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    e = sub.add_parser("extract")
    e.add_argument("dump")
    e.add_argument("ids", nargs="+")
    q = sub.add_parser("pin")
    q.add_argument("ids", nargs="*")
    b = sub.add_parser("build")
    b.add_argument("ids", nargs="*")
    b.add_argument("--catalog", default=CATALOG)
    b.add_argument("--keep-going", action="store_true",
                   help="skip maps whose scan fails (reported at the end) instead of stopping")
    f = sub.add_parser("fixture")
    f.add_argument("id")
    f.add_argument("out")
    f.add_argument("--max-level", type=int)
    a = p.parse_args(argv)
    if a.cmd == "extract":
        extract(a.dump, a.ids)
    elif a.cmd == "pin":
        pin(a.ids)
    elif a.cmd == "build":
        build(a.ids, a.catalog, keep_going=a.keep_going)
    else:
        m = next((m for m in load_sources()["maps"] if m["id"] == a.id), None)
        if m is None:
            sys.exit(f"unknown map {a.id}")
        data, top = pack(m, a.max_level)
        with open(a.out, "wb") as f:
            f.write(data)
        print(f"wrote {a.out}: {len(data)} bytes, levels {MIN_LEVEL}-{top}")


if __name__ == "__main__":
    main()
