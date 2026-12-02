#!/usr/bin/env python3
"""Build assets/data/points_people.tsv, the historical map's notable people
at their birthplaces, from "A Brief History of Human Time", the
cross-verified database of notable people (Laouenan et al. 2022,
Scientific Data 9:290; CC BY-NC-SA 4.0 per its LICENSE.txt), pinned in
data-sources.lock.json as `laouenan2022-cvd-v2`. Format: dated_points.py.

- People with a birth year and birthplace coordinates (bpla1, bplo1),
  whose name decodes cleanly; the paper warns the places are unverified.
- Selection: in each century of birth, the most visible (the database's
  ranking_visib_5criteria, 1 = Barack Obama) up to the century's QUOTA, so
  antiquity is not crowded out by the twentieth century.
- Years: from birth to death: updated_death_date, else death; a person
  born from LIVING_FROM on with neither is taken as living (to LAST_YEAR),
  anyone earlier gets the database's estimated death year.
- Category: the domain of influence (level1_main_occ); size 0 to 4 from
  the global visibility rank (RANKS). The details line has the main
  occupation and the citizenship.

Stdlib only, deterministic.

    python3 scripts/convert_notable_people.py              # fetch the pinned file, then convert
    python3 scripts/convert_notable_people.py DATABASE.csv.gz [OUT]
"""
import csv
import gzip
import io
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402

SOURCE = "laouenan2022-cvd-v2"
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "data", "points_people.tsv")
TITLE = "Notable people (birthplaces)"
CATEGORIES = ["Culture", "Science and discovery", "Leadership", "Sports and games", "Other"]
DOMAIN = {"Culture": 0, "Discovery/Science": 1, "Leadership": 2, "Sports/Games": 3}
LIVING_FROM = 1925
LAST_YEAR = 2024
# Smallest global rank (1 is the most visible) of size 4, 3, 2 and 1.
RANKS = [1_000, 10_000, 50_000, 200_000]


def quota(century):
    """How many people born in the century starting at `century` (a
    multiple of 100, -500 for 500 to 401 BCE) are kept."""
    if century < 1500:
        return 400
    if century < 1800:
        return 1000
    if century < 1900:
        return 3000
    return 6000


def size_of(rank):
    return sum(rank <= r for r in RANKS)


def number(s):
    s = (s or "").strip()
    try:
        v = float(s)
    except ValueError:
        return None
    return v if math.isfinite(v) else None


def year(s):
    v = number(s)
    if v is None:
        return None
    y = int(math.floor(v))
    return y or -1


def text(s):
    return " ".join((s or "").replace("_", " ").replace("\t", " ").split())


def person(row):
    """A candidate (rank, point) from a database row, or None."""
    name = text(row.get("name"))
    if not name or "�" in name:
        return None
    born = year(row.get("birth"))
    lat, lon = number(row.get("bpla1")), number(row.get("bplo1"))
    if born is None or lat is None or lon is None or abs(lat) > 90 or abs(lon) > 180 or born > LAST_YEAR:
        return None
    died = year(row.get("updated_death_date")) or year(row.get("death"))
    if died is None:
        died = LAST_YEAR if born >= LIVING_FROM else year(row.get("death_estimation"))
    if died is None or died < born:
        died = born
    died = min(died, LAST_YEAR)
    rank = number(row.get("ranking_visib_5criteria"))
    rank = int(rank) if rank is not None else 10**9
    info = []
    occupation = text(row.get("level3_main_occ")).strip()
    if occupation:
        info.append(occupation)
    citizenship = text(row.get("citizenship_1_b"))
    if citizenship and citizenship != "Missing":
        info.append(citizenship)
    return rank, {"name": name, "lat": lat, "lon": lon, "from": born, "to": died,
                  "category": DOMAIN.get((row.get("level1_main_occ") or "").strip(), 4),
                  "size": size_of(rank), "info": " · ".join(info)}


def convert(rows):
    by_century = {}
    for row in rows:
        got = person(row)
        if got is None:
            continue
        rank, p = got
        century = (p["from"] // 100) * 100
        by_century.setdefault(century, []).append((rank, p["name"], p))
    points = []
    for century in sorted(by_century):
        people = sorted(by_century[century], key=lambda t: (t[0], t[1], t[2]["lat"], t[2]["lon"]))
        points.extend(p for _, _, p in people[: quota(century)])
    points.sort(key=lambda p: (p["from"], -p["size"], p["name"], p["lat"], p["lon"]))
    return dated_points.encode(TITLE, 0, CATEGORIES, points)


def read(path):
    with gzip.open(path, "rb") as f:
        raw = f.read()
    return csv.DictReader(io.StringIO(raw.decode("utf-8", errors="replace"), newline=""))


def main(argv):
    if argv:
        src, out = argv[0], (argv[1] if len(argv) > 1 else OUT)
    else:
        import data_sources

        src, out = data_sources.fetch(SOURCE), OUT
    data = convert(read(src))
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
