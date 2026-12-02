#!/usr/bin/env python3
"""The dated points format (MAPSDATED1): places, sites and events of the
historical map, each valid for a span of years. One file per dataset in
assets/data; src/dated.rs reads it and lists the datasets the app knows.
Converters for the datasets import this module and call `encode`.

UTF-8, LF line ends, tab-separated, a final newline:

    MAPSDATED1
    T <title> <linger>
    C <label>                      (one per category, in order, at least one)
    P <name> <lat> <lon> <from> <to> <category> <size> <info>

- linger: years (0 to 1000) a point stays shown after its `to` year, so a
  single-year event (from == to) does not blink past while the years play.
- lat, lon: degrees, written with at most 4 decimals.
- from, to: calendar years without a year 0 (-1 is 1 BCE), from <= to,
  |year| <= 100000. A point shows in year t when from <= t <= to + linger.
- category: index into the C lines (at most 256).
- size: 0 to 4. Bigger dots are drawn first, keep their names when zoomed
  out (3 and up) and win when there are too many on screen.
- info: shown on hover; may be empty. No tabs or newlines in any text.

Stdlib only, deterministic: records are written in the order given.
"""
import math

MAGIC = "MAPSDATED1"
MAX_SIZE = 4
MAX_LINGER = 1000
YEAR_LIMIT = 100_000


class Bad(ValueError):
    pass


def _text(s, what):
    if not isinstance(s, str) or "\t" in s or "\n" in s or "\r" in s:
        raise Bad(f"{what}: text with a tab or newline: {s!r}")
    return s


def _coord(x):
    """Degrees with at most 4 decimals, no trailing zeros, no -0."""
    s = f"{round(x, 4):.4f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def _year(y, what):
    if not isinstance(y, int) or y == 0 or abs(y) > YEAR_LIMIT:
        raise Bad(f"{what}: bad year {y!r}")
    return y


def encode(title, linger, categories, points):
    """The file's bytes. `points` are dicts with name, lat, lon, from, to,
    category, size and optional info. Raises Bad on anything src/dated.rs
    would skip or refuse."""
    if not isinstance(linger, int) or not 0 <= linger <= MAX_LINGER:
        raise Bad(f"bad linger {linger!r}")
    if not categories or len(categories) > 256:
        raise Bad("need 1 to 256 categories")
    out = [MAGIC, f"T\t{_text(title, 'title')}\t{linger}"]
    for c in categories:
        if not _text(c, "category"):
            raise Bad("empty category")
        out.append(f"C\t{c}")
    for p in points:
        name = _text(p["name"], "name")
        if not name:
            raise Bad("empty name")
        lat, lon = float(p["lat"]), float(p["lon"])
        if not (math.isfinite(lat) and math.isfinite(lon) and abs(lat) <= 90 and abs(lon) <= 180):
            raise Bad(f"{name}: bad coordinates {lat}, {lon}")
        start, end = _year(p["from"], name), _year(p["to"], name)
        if start > end:
            raise Bad(f"{name}: from after to")
        cat, size = p["category"], p["size"]
        if not (isinstance(cat, int) and 0 <= cat < len(categories)):
            raise Bad(f"{name}: bad category {cat!r}")
        if not (isinstance(size, int) and 0 <= size <= MAX_SIZE):
            raise Bad(f"{name}: bad size {size!r}")
        info = _text(p.get("info", ""), name)
        out.append(
            f"P\t{name}\t{_coord(lat)}\t{_coord(lon)}\t{start}\t{end}\t{cat}\t{size}\t{info}"
        )
    return ("\n".join(out) + "\n").encode("utf-8")


def decode(data):
    """(title, linger, categories, points) from a file's bytes, strictly:
    any malformed line raises Bad (src/dated.rs is lenient, the build is
    not)."""
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError:
        raise Bad("invalid UTF-8") from None
    if not text.endswith("\n"):
        raise Bad("missing final newline")
    lines = text[:-1].split("\n")
    if lines[0] != MAGIC:
        raise Bad(f"header is not {MAGIC}")
    if len(lines) < 2:
        raise Bad("no T line")
    t = lines[1].split("\t")
    if len(t) != 3 or t[0] != "T" or not t[2].isdigit() or int(t[2]) > MAX_LINGER:
        raise Bad("line 2: not a T line")
    title, linger = t[1], int(t[2])
    categories, points = [], []
    for number, line in enumerate(lines[2:], start=3):
        f = line.split("\t")
        if f[0] == "C" and len(f) == 2 and f[1] and not points:
            categories.append(f[1])
            if len(categories) > 256:
                raise Bad("more than 256 categories")
        elif f[0] == "P" and len(f) == 9 and f[1]:
            try:
                lat, lon = float(f[2]), float(f[3])
                start, end, cat, size = (int(x) for x in f[4:8])
            except ValueError:
                raise Bad(f"line {number}: bad number") from None
            if not (math.isfinite(lat) and math.isfinite(lon) and abs(lat) <= 90 and abs(lon) <= 180):
                raise Bad(f"line {number}: coordinates out of range")
            if 0 in (start, end) or max(abs(start), abs(end)) > YEAR_LIMIT or start > end:
                raise Bad(f"line {number}: bad years")
            if not 0 <= cat < len(categories):
                raise Bad(f"line {number}: unknown category")
            if not 0 <= size <= MAX_SIZE:
                raise Bad(f"line {number}: bad size")
            points.append(
                {"name": f[1], "lat": lat, "lon": lon, "from": start, "to": end,
                 "category": cat, "size": size, "info": f[8]}
            )
        else:
            raise Bad(f"line {number}: not a C or P line of the right width")
    if not categories:
        raise Bad("no categories")
    if not points:
        raise Bad("no points")
    return title, linger, categories, points
