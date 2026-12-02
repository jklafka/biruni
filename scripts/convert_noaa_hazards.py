#!/usr/bin/env python3
"""Convert data-src/noaa_hazards.tsv (from fetch_noaa_hazards.py) into
assets/data/points_hazards.tsv, the historical map's earthquakes, volcanic
eruptions and tsunamis as dated points (format: dated_points.py).

    python3 scripts/convert_noaa_hazards.py [SNAPSHOT [OUT]]

- Every earthquake and eruption with a position is a point in its year;
  tsunamis only when NCEI rates them probable or definite (validity 3 or
  4) and an earthquake did not cause them (those are the earthquakes'
  "tsunami"), so landslides, volcanoes and storms.
- Size 0 to 4 is the larger of the event's strength (magnitude, VEI) and
  its deaths, so the big and the deadly keep their names zoomed out.
- Names are the first place NCEI gives, in title case ("Antakya
  (Antioch)"); the details line has the strength, deaths and full place.
Stdlib only, deterministic.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dated_points  # noqa: E402

MAGIC = "MAPSNOAA1"
TITLE = "Earthquakes, eruptions, tsunamis"
LINGER = 10
CATEGORIES = ["Earthquake", "Volcanic eruption", "Tsunami"]
KIND_CATEGORY = {"E": 0, "V": 1, "T": 2}
# NCEI's tsunami cause codes.
CAUSES = {
    0: "unknown cause", 1: "earthquake", 2: "questionable earthquake",
    3: "earthquake and landslide", 4: "volcano and earthquake",
    5: "volcano, earthquake and landslide", 6: "volcano", 7: "volcano and landslide",
    8: "landslide", 9: "meteorological", 10: "explosion", 11: "astronomical tide",
}
EARTHQUAKE_CAUSES = {1, 2, 3}
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")


def title(s):
    """Title case for NCEI's capitals: "XI'AN, SHAANXI" -> "Xi'an, Shaanxi"."""
    s = s.strip().title()
    return re.sub(r"'([A-Z])", lambda m: "'" + m.group(1).lower(), s)


def place_parts(place, country):
    """(name, full place) from NCEI's "COUNTRY: PLACE, PLACE", "COUNTRY:
    REGION: PLACE" or "PLACE, COUNTRY"."""
    rest = place.split(":", 1)[1] if ":" in place else place
    parts = [title(p) for p in re.split(r"[,:]", rest) if p.strip()]
    country = title(country) if country else ""
    if country and parts and parts[-1].lower() == country.lower():
        parts = parts[:-1]
    name = parts[0] if parts else (country or "Unknown place")
    full = ", ".join(parts + ([country] if country else []))
    return name, full


def size_of(kind, value, deaths):
    strength = 0
    if value is not None:
        if kind == "E":
            strength = 0 if value < 6 else 1 if value < 7 else 2 if value < 7.8 else 3 if value < 8.5 else 4
        elif kind == "V":
            strength = 0 if value < 3 else min(4, int(value) - 2)
    toll = 0
    if deaths is not None:
        toll = 0 if deaths < 100 else 1 if deaths < 1000 else 2 if deaths < 10000 else 3 if deaths < 100000 else 4
    return max(strength, toll)


def _float(s):
    try:
        return float(s) if s else None
    except ValueError:
        return None


def deaths_text(n):
    return "1 death" if n == 1 else f"{n:,} deaths"


def point(f):
    """The dated point of a snapshot row, or None if it is left out."""
    kind, _id, year, _m, _d, lat, lon, place, country, value, deaths, extra = f
    year, lat, lon = int(year), float(lat), float(lon)
    if year == 0:
        return None
    value, deaths = _float(value), _float(deaths)
    deaths = int(deaths) if deaths is not None else None
    info = []
    if kind == "E":
        name, full = place_parts(place, country)
        if value is not None:
            info.append(f"M{value:g}")
    elif kind == "V":
        name = title(place) or "Unknown volcano"
        full = ", ".join(p for p in (title(extra) if extra != country else "", title(country)) if p)
        if value is not None:
            info.append(f"VEI {value:g}")
    else:
        cause, _, validity = extra.partition(":")
        cause, validity = int(cause or 0), int(validity or 0)
        if validity < 3 or cause in EARTHQUAKE_CAUSES:
            return None
        name, full = place_parts(place, country)
        info.append(f"from {CAUSES.get(cause, 'unknown cause')}")
        if value is not None:
            info.append(f"waves to {value:g} m")
    if deaths:
        info.append(deaths_text(deaths))
    if full and full != name:
        info.append(full)
    if kind == "E" and extra == "1":
        info.append("tsunami")
    return {
        "name": name, "lat": lat, "lon": lon, "from": year, "to": year,
        "category": KIND_CATEGORY[kind], "size": size_of(kind, value, deaths),
        "info": " · ".join(info),
    }


def convert(text):
    lines = text.split("\n")
    if not lines[0].startswith(MAGIC + "\t"):
        raise ValueError("not a NOAA hazards snapshot")
    points = []
    for line in lines[1:]:
        if not line:
            continue
        f = line.split("\t")
        if len(f) != 12 or f[0] not in KIND_CATEGORY:
            raise ValueError(f"bad row: {line[:60]!r}")
        p = point(f)
        if p:
            points.append(p)
    # By year, then as the snapshot has them (kind, id).
    points.sort(key=lambda p: p["from"])
    return dated_points.encode(TITLE, LINGER, CATEGORIES, points)


def main(argv):
    src = argv[1] if len(argv) > 1 else os.path.join(ROOT, "data-src", "noaa_hazards.tsv")
    out = argv[2] if len(argv) > 2 else os.path.join(ROOT, "assets", "data", "points_hazards.tsv")
    with open(src, encoding="utf-8", newline="") as f:
        data = convert(f.read())
    with open(out, "wb") as f:
        f.write(data)
    n = data.count(b"\nP\t")
    print(f"wrote {out}: {n} points, {len(data):,} bytes", file=sys.stderr)


if __name__ == "__main__":
    main(sys.argv)
