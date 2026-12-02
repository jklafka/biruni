#!/usr/bin/env python3
"""Convert data-src/wikidata_events.tsv (from fetch_wikidata_events.py)
into assets/data/points_events.tsv, the historical map's battles, sieges
and treaties as dated points (format: dated_points.py).

    python3 scripts/convert_wikidata_events.py [SNAPSHOT [OUT]]

- Each event is a point from its start to its end year; one that ends in
  the year it starts stays up LINGER years more, so it does not blink past
  while the years play. A span over MAX_SPAN years is taken for a data
  error (a war's dates on a battle) and cut to its first year.
- Category from the family: battle, siege or treaty.
- Size 0 to 4 from the item's sitelinks (Wikipedia articles and other
  Wikimedia pages; SITELINKS), so the famous keep their names zoomed out
  and win when there are too many.
- The details line has the war or other whole it is part of.
Stdlib only, deterministic.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402

MAGIC = "MAPSWDEVENTS1"
TITLE = "Battles, sieges, treaties"
LINGER = 5
MAX_SPAN = 30
LAST_YEAR = 2024
CATEGORIES = ["Battle", "Siege", "Treaty"]
KIND_CATEGORY = {"B": 0, "S": 1, "T": 2}
# Smallest sitelink count of size 1, 2, 3 and 4.
SITELINKS = [5, 15, 30, 60]
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")


def size_of(links):
    return sum(links >= s for s in SITELINKS)


def point(f):
    """The dated point of a snapshot row, or None if it is left out."""
    q, kind, start, end, lat, lon, links, label, part = f
    start, end = int(start), int(end)
    if start == 0 or end == 0 or start > LAST_YEAR:
        return None
    end = min(end, LAST_YEAR)
    if end < start or end - start > MAX_SPAN:
        end = start
    return {
        "name": label, "lat": float(lat), "lon": float(lon), "from": start, "to": end,
        "category": KIND_CATEGORY[kind], "size": size_of(int(links)),
        "info": f"part of {part}" if part else "",
        "_q": int(q[1:]),
    }


def convert(text):
    lines = text.split("\n")
    if not lines[0].startswith(MAGIC + "\t"):
        raise ValueError("not a Wikidata events snapshot")
    points = []
    for line in lines[1:]:
        if not line:
            continue
        f = line.split("\t")
        if len(f) != 9 or f[1] not in KIND_CATEGORY or not f[0].startswith("Q"):
            raise ValueError(f"bad row: {line[:60]!r}")
        p = point(f)
        if p:
            points.append(p)
    points.sort(key=lambda p: (p["from"], -p["size"], p["_q"]))
    for p in points:
        del p["_q"]
    return dated_points.encode(TITLE, LINGER, CATEGORIES, points)


def main(argv):
    src = argv[1] if len(argv) > 1 else os.path.join(ROOT, "data-src", "wikidata_events.tsv")
    out = argv[2] if len(argv) > 2 else os.path.join(ROOT, "assets", "data", "points_events.tsv")
    with open(src, encoding="utf-8", newline="") as f:
        data = convert(f.read())
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv)
