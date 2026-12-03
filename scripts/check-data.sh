#!/usr/bin/env bash
# Check that assets/data/ is exactly what scripts/convert_geojson.py generates
# from data-src/. Run from anywhere; CI runs it too (job "Data").
set -euo pipefail
cd "$(dirname "$0")/.."

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

python3 scripts/convert_geojson.py data-src "$tmp" > /dev/null
# The hazards points, from the committed NOAA snapshot (scripts/fetch_noaa_hazards.py).
python3 scripts/convert_noaa_hazards.py data-src/noaa_hazards.tsv "$tmp/points_hazards.tsv" 2> /dev/null
# Battles, sieges and treaties, from the committed Wikidata snapshot (scripts/fetch_wikidata_events.py).
python3 scripts/convert_wikidata_events.py data-src/wikidata_events.tsv "$tmp/points_events.tsv" 2> /dev/null
python3 scripts/test_frame_box.py > /dev/null 2>&1 || { python3 scripts/test_frame_box.py; exit 1; }
python3 scripts/test_hash_data.py > /dev/null 2>&1 || { python3 scripts/test_hash_data.py; exit 1; }
python3 scripts/test_data_sources.py > /dev/null 2>&1 || { python3 scripts/test_data_sources.py; exit 1; }
python3 scripts/test_validate_data.py > /dev/null 2>&1 || { python3 scripts/test_validate_data.py; exit 1; }
python3 scripts/test_publish_data.py > /dev/null 2>&1 || { python3 scripts/test_publish_data.py; exit 1; }
python3 scripts/test_tile_pack.py > /dev/null 2>&1 || { python3 scripts/test_tile_pack.py; exit 1; }
python3 scripts/test_old_maps.py > /dev/null 2>&1 || { python3 scripts/test_old_maps.py; exit 1; }
python3 scripts/test_convert_stars.py > /dev/null 2>&1 || { python3 scripts/test_convert_stars.py; exit 1; }
python3 scripts/test_convert_constellations.py > /dev/null 2>&1 || { python3 scripts/test_convert_constellations.py; exit 1; }
python3 scripts/test_fetch_space.py > /dev/null 2>&1 || { python3 scripts/test_fetch_space.py; exit 1; }
python3 scripts/test_hist_format.py > /dev/null 2>&1 || { python3 scripts/test_hist_format.py; exit 1; }
python3 scripts/test_dated_points.py > /dev/null 2>&1 || { python3 scripts/test_dated_points.py; exit 1; }
python3 scripts/test_noaa_hazards.py > /dev/null 2>&1 || { python3 scripts/test_noaa_hazards.py; exit 1; }
python3 scripts/test_wikidata_events.py > /dev/null 2>&1 || { python3 scripts/test_wikidata_events.py; exit 1; }
python3 scripts/test_make_population_density.py > /dev/null 2>&1 || { python3 scripts/test_make_population_density.py; exit 1; }
python3 scripts/test_convert_cliopatria.py > /dev/null 2>&1 || { python3 scripts/test_convert_cliopatria.py; exit 1; }
python3 scripts/test_convert_glottolog.py > /dev/null 2>&1 || { python3 scripts/test_convert_glottolog.py; exit 1; }
python3 scripts/test_convert_seshat_languages.py > /dev/null 2>&1 || { python3 scripts/test_convert_seshat_languages.py; exit 1; }
python3 scripts/test_fetch_wikidata_languages.py > /dev/null 2>&1 || { python3 scripts/test_fetch_wikidata_languages.py; exit 1; }
python3 scripts/test_convert_dplace.py > /dev/null 2>&1 || { python3 scripts/test_convert_dplace.py; exit 1; }
python3 scripts/test_convert_merdith.py > /dev/null 2>&1 || { python3 scripts/test_convert_merdith.py; exit 1; }
python3 scripts/test_convert_itinere.py > /dev/null 2>&1 || { python3 scripts/test_convert_itinere.py; exit 1; }
python3 scripts/test_convert_cliwoc.py > /dev/null 2>&1 || { python3 scripts/test_convert_cliwoc.py; exit 1; }
python3 scripts/test_convert_awmc.py > /dev/null 2>&1 || { python3 scripts/test_convert_awmc.py; exit 1; }
python3 scripts/test_convert_reba_cities.py > /dev/null 2>&1 || { python3 scripts/test_convert_reba_cities.py; exit 1; }
python3 scripts/test_convert_pleiades.py > /dev/null 2>&1 || { python3 scripts/test_convert_pleiades.py; exit 1; }
python3 scripts/test_convert_p3k14c.py > /dev/null 2>&1 || { python3 scripts/test_convert_p3k14c.py; exit 1; }
python3 scripts/test_convert_notable_people.py > /dev/null 2>&1 || { python3 scripts/test_convert_notable_people.py; exit 1; }
python3 scripts/test_convert_darmc_shipwrecks.py > /dev/null 2>&1 || { python3 scripts/test_convert_darmc_shipwrecks.py; exit 1; }
# Lockfile schema and license keys only; no network.
python3 scripts/data_sources.py check > /dev/null || { python3 scripts/data_sources.py check; exit 1; }

drift=()
for f in "$tmp"/*; do
  name="$(basename "$f")"
  if [ ! -f "assets/data/$name" ]; then
    drift+=("$name (generated but not committed)")
  elif ! cmp -s "$f" "assets/data/$name"; then
    drift+=("$name (differs)")
  fi
done
# Hand-processed from pinned downloads (scripts/make_blue_marble.py,
# scripts/make_terrain.py, scripts/make_night_lights.py, scripts/make_milky_way.py,
# scripts/make_population_density.py);
# CI cannot fetch them, so they are checked for shape only (below), not regenerated.
external=(blue_marble.webp night_lights.webp terrain.webp milky_way.webp population_density.webp
  planet_earth.webp planet_moon.webp planet_mars.webp planet_mercury.webp planet_jupiter.webp)
is_external() { local x; for x in "${external[@]}"; do [ "$x" = "$1" ] && return 0; done; return 1; }

# The tile pack list (docs/tile-streaming.md): written by scripts/make_tiles.py
# when packs are published to R2, so schema-checked only.
python3 -c 'import sys; sys.path.insert(0, "scripts"); import validate_data as v
try:
    v.check_tilesets(open("assets/data/tilesets.json", "rb").read())
except v.Bad as e:
    sys.exit(f"assets/data/tilesets.json: {e}")' || drift+=("tilesets.json (invalid, see above)")
# The historical map packs (scripts/make_old_maps.py), the same way.
python3 -c 'import sys; sys.path.insert(0, "scripts"); import validate_data as v
try:
    v.check_old_maps(open("assets/data/old_maps.json", "rb").read())
except v.Bad as e:
    sys.exit(f"assets/data/old_maps.json: {e}")' || drift+=("old_maps.json (invalid, see above)")

for f in assets/data/*; do
  name="$(basename "$f")"
  is_external "$name" && continue
  [ "$name" = tilesets.json ] && continue
  [ "$name" = old_maps.json ] && continue
  [ "$name" = stars.bin ] && continue
  [ "$name" = constellations.bin ] && continue
  [ "$name" = space.bin ] && continue
  [ "$name" = history_borders.bin ] && continue
  [ "$name" = history_languages.tsv ] && continue
  [ "$name" = languages.tsv ] && continue
  [ "$name" = societies.tsv ] && continue
  [ "$name" = paleo_coastlines.bin ] && continue
  [ "$name" = paleo_rotations.tsv ] && continue
  [ "$name" = lines_roman_roads.bin ] && continue
  [ "$name" = lines_ship_tracks.bin ] && continue
  [ "$name" = lines_awmc_works.bin ] && continue
  [ "$name" = lines_roman_provinces.bin ] && continue
  [ "$name" = points_cities.tsv ] && continue
  [ "$name" = points_pleiades.tsv ] && continue
  [ "$name" = points_radiocarbon.tsv ] && continue
  [ "$name" = points_people.tsv ] && continue
  [ "$name" = points_shipwrecks.tsv ] && continue
  [ -e "$tmp/$name" ] || drift+=("$name (committed but no longer generated)")
done

# Each image layer must be a 4096x2048 WebP under 2 MB (what the renderer
# expects); the sky's Milky Way and the planet maps are 2048x1024.
for name in "${external[@]}"; do
  img="assets/data/$name"
  if [ ! -f "$img" ]; then
    drift+=("$name (missing; see the make_*.py script that builds it)")
    continue
  fi
  size="$(wc -c < "$img" | tr -d ' ')"
  # RIFF....WEBPVP8 , then for lossy: canvas size at bytes 26..29 (14-bit LE).
  # Lossless (VP8L, the density codes must stay exact): a 0x2f signature,
  # then width - 1 and height - 1 in 14 bits each.
  dims="$(python3 - "$img" <<'PY'
import struct, sys
d = open(sys.argv[1], "rb").read(40)
w = h = 0
if d[:4] == b"RIFF" and d[8:12] == b"WEBP" and d[12:16] == b"VP8 ":
    w, h = struct.unpack("<HH", d[26:30])
    w, h = w & 0x3FFF, h & 0x3FFF
elif d[:4] == b"RIFF" and d[8:12] == b"WEBP" and d[12:16] == b"VP8L" and d[20] == 0x2F:
    bits = struct.unpack("<I", d[21:25])[0]
    w, h = (bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1
print(w, h)
PY
)"
  want="4096 2048"
  case "$name" in milky_way.webp | planet_*.webp) want="2048 1024" ;; esac
  [ "$dims" = "$want" ] || drift+=("$name is not a ${want/ /x} WebP (got: $dims)")
  [ "$size" -lt 2097152 ] || drift+=("$name is $size bytes, over the 2 MB budget")
done

# The star catalog (scripts/convert_stars.py) comes from the pinned HYG
# download, which CI does not fetch: check that it decodes and looks sane.
python3 - <<'PY' || drift+=("stars.bin (see above; rebuild with scripts/convert_stars.py)")
import sys
sys.path.insert(0, "scripts")
import convert_stars as cs
data = open("assets/data/stars.bin", "rb").read()
stars = cs.decode(data)
names = sum(1 for s in stars if s[4])
problems = []
if not 30000 <= len(stars) <= 60000:
    problems.append(f"{len(stars)} stars")
if names < 300:
    problems.append(f"only {names} names")
if len(data) > 1 << 20:
    problems.append(f"{len(data)} bytes, over 1 MB")
if any(s[2] > cs.MAG_LIMIT + 0.05 for s in stars):
    problems.append("stars fainter than the limit")
if problems:
    sys.exit("assets/data/stars.bin: " + ", ".join(problems))
PY

# Spacecraft and small bodies (scripts/fetch_space.py): a snapshot from JPL
# that deploys replace with fresh data. CI does not ask JPL; check that the
# snapshot decodes and looks sane.
python3 scripts/fetch_space.py --check assets/data/space.bin || drift+=("space.bin (see above; refetch with scripts/fetch_space.py)")

# Historical borders (scripts/convert_cliopatria.py), from the pinned
# Cliopatria download, which CI does not fetch: decodable, the full span,
# at most 255 polities in any year (the ID raster is 8-bit), under 4 MB.
python3 - <<'PY' || drift+=("history_borders.bin (see above; rebuild with scripts/convert_cliopatria.py)")
import sys
sys.path.insert(0, "scripts")
import hist_format as hf
data = open("assets/data/history_borders.bin", "rb").read()
scale, _, names, _, records = hf.decode(data)
problems = []
if scale != hf.SCALE_YEARS:
    problems.append("not in calendar years")
if (min(r[1] for r in records), max(r[2] for r in records)) != (-3400, 2024):
    problems.append("does not span 3400 BCE to 2024")
events = {}
for r in records:
    events[r[1]] = events.get(r[1], 0) + 1
    events[r[2] + 1] = events.get(r[2] + 1, 0) - 1
live = peak = 0
for year in sorted(events):
    live += events[year]
    peak = max(peak, live)
if peak > 255:
    problems.append(f"{peak} polities at once, over 255")
if len(data) > 4 << 20:
    problems.append(f"{len(data)} bytes, over 4 MB")
if problems:
    sys.exit("assets/data/history_borders.bin: " + ", ".join(problems))
PY

# Roman roads (scripts/convert_itinere.py), from the pinned Itiner-e
# download, which CI does not fetch: a decodable HIST file of lines, in
# calendar years, tags 1 to 3 (the styles in src/dated_lines.rs), under 2 MB.
python3 - <<'PY' || drift+=("lines_roman_roads.bin (see above; rebuild with scripts/convert_itinere.py)")
import sys
sys.path.insert(0, "scripts")
import hist_format as hf
data = open("assets/data/lines_roman_roads.bin", "rb").read()
scale, _, names, _, records = hf.decode(data)
problems = []
if hf.kind_of(data) != hf.KIND_LINES:
    problems.append("not a file of lines")
if scale != hf.SCALE_YEARS:
    problems.append("not in calendar years")
if len(records) < 10000 or any(not 1 <= r[5] <= 3 for r in records):
    problems.append("too few records or a tag outside 1..3")
if len(data) > 2 << 20:
    problems.append(f"{len(data)} bytes, over 2 MB")
if problems:
    sys.exit("assets/data/lines_roman_roads.bin: " + ", ".join(problems))
PY

# Ship tracks (scripts/convert_cliwoc.py), from the pinned CLIWOC Slim
# GeoPackage, which CI does not fetch: a decodable HIST file of lines, in
# calendar years from 1662 to 1859, tags 1 to 5 (the nations in
# src/dated_lines.rs), under 2 MB.
python3 - <<'PY' || drift+=("lines_ship_tracks.bin (see above; rebuild with scripts/convert_cliwoc.py)")
import sys
sys.path.insert(0, "scripts")
import hist_format as hf
data = open("assets/data/lines_ship_tracks.bin", "rb").read()
scale, _, names, _, records = hf.decode(data)
problems = []
if hf.kind_of(data) != hf.KIND_LINES or scale != hf.SCALE_YEARS:
    problems.append("not lines in calendar years")
if len(records) < 3000 or any(not 1 <= r[5] <= 5 for r in records):
    problems.append("too few records or a tag outside 1..5")
if min(r[1] for r in records) < 1600 or max(r[2] for r in records) > 1900:
    problems.append("years outside 1600..1900")
if len(data) > 2 << 20:
    problems.append(f"{len(data)} bytes, over 2 MB")
if problems:
    sys.exit("assets/data/lines_ship_tracks.bin: " + ", ".join(problems))
PY

# AWMC's aqueducts, canals and walls and Roman provinces
# (scripts/convert_awmc.py), from the pinned GeoJSON, which CI does not
# fetch: decodable HIST files of lines in calendar years, within the
# Barrington periods (750 BCE to 640 CE), tags in the styles of
# src/dated_lines.rs, under 1 MB.
python3 - <<'PY' || drift+=("lines_awmc_works.bin or lines_roman_provinces.bin (see above; rebuild with scripts/convert_awmc.py)")
import sys
sys.path.insert(0, "scripts")
import hist_format as hf
problems = []
for name, tags, least in (("lines_awmc_works.bin", 3, 300), ("lines_roman_provinces.bin", 2, 100)):
    data = open("assets/data/" + name, "rb").read()
    scale, _, _, _, records = hf.decode(data)
    if hf.kind_of(data) != hf.KIND_LINES or scale != hf.SCALE_YEARS:
        problems.append(f"{name}: not lines in calendar years")
    if len(records) < least or any(not 1 <= r[5] <= tags for r in records):
        problems.append(f"{name}: too few records or a tag outside 1..{tags}")
    if any(r[1] < -750 or r[2] > 640 for r in records):
        problems.append(f"{name}: years outside 750 BCE..640 CE")
    if len(data) > 1 << 20:
        problems.append(f"{name}: {len(data)} bytes, over 1 MB")
if problems:
    sys.exit(", ".join(problems))
PY

# Historical cities (scripts/convert_reba_cities.py), from the pinned
# figshare tables, which CI does not fetch: decodable dated points, one
# category, 3700 BCE to 2024, under 2 MB.
python3 - <<'PY' || drift+=("points_cities.tsv (see above; rebuild with scripts/convert_reba_cities.py)")
import sys
sys.path.insert(0, "scripts")
import dated_points as dp
data = open("assets/data/points_cities.tsv", "rb").read()
_, _, cats, points = dp.decode(data)
problems = []
if len(cats) != 1 or len(points) < 5000:
    problems.append(f"{len(cats)} categories, {len(points)} points")
if (min(p["from"] for p in points), max(p["to"] for p in points)) != (-3700, 2024):
    problems.append("does not span 3700 BCE to 2024")
if len(data) > 2 << 20:
    problems.append(f"{len(data)} bytes, over 2 MB")
if problems:
    sys.exit("assets/data/points_cities.tsv: " + ", ".join(problems))
PY

# Ancient places (scripts/convert_pleiades.py), from the pinned Pleiades
# tables, which CI does not fetch: decodable dated points in eight
# categories, a few hundred well-known places (size 3 and up), under 2 MB.
python3 - <<'PY' || drift+=("points_pleiades.tsv (see above; rebuild with scripts/convert_pleiades.py)")
import sys
sys.path.insert(0, "scripts")
import dated_points as dp
data = open("assets/data/points_pleiades.tsv", "rb").read()
_, _, cats, points = dp.decode(data)
problems = []
if len(cats) != 8 or len(points) < 10000:
    problems.append(f"{len(cats)} categories, {len(points)} points")
if not 50 <= sum(p["size"] >= 3 for p in points) <= 1000:
    problems.append("an unlikely number of well-known places")
if len(data) > 2 << 20:
    problems.append(f"{len(data)} bytes, over 2 MB")
if problems:
    sys.exit("assets/data/points_pleiades.tsv: " + ", ".join(problems))
PY

# Radiocarbon-dated sites (scripts/convert_p3k14c.py), from the pinned
# p3k14c table and IntCal20, which CI does not fetch: decodable dated points,
# sites and areas, all reaching the slider's first year, under 2 MB.
python3 - <<'PY' || drift+=("points_radiocarbon.tsv (see above; rebuild with scripts/convert_p3k14c.py)")
import sys
sys.path.insert(0, "scripts")
import dated_points as dp
data = open("assets/data/points_radiocarbon.tsv", "rb").read()
_, _, cats, points = dp.decode(data)
problems = []
if len(cats) != 2 or len(points) < 10000:
    problems.append(f"{len(cats)} categories, {len(points)} points")
if any(p["to"] < -3399 or p["to"] > 1950 for p in points):
    problems.append("a phase outside 3399 BCE to 1950")
if len(data) > 2 << 20:
    problems.append(f"{len(data)} bytes, over 2 MB")
if problems:
    sys.exit("assets/data/points_radiocarbon.tsv: " + ", ".join(problems))
PY

# Shipwrecks (scripts/convert_darmc_shipwrecks.py), from the pinned DARMC
# workbook, which CI does not fetch: decodable dated points in five cargo
# categories, between 500 BCE and 1700, under 1 MB.
python3 - <<'PY' || drift+=("points_shipwrecks.tsv (see above; rebuild with scripts/convert_darmc_shipwrecks.py)")
import sys
sys.path.insert(0, "scripts")
import dated_points as dp
data = open("assets/data/points_shipwrecks.tsv", "rb").read()
_, _, cats, points = dp.decode(data)
problems = []
if len(cats) != 5 or len(points) < 1000:
    problems.append(f"{len(cats)} categories, {len(points)} points")
if any(p["from"] < -500 or p["to"] > 1700 for p in points):
    problems.append("years outside 500 BCE..1700")
if len(data) > 1 << 20:
    problems.append(f"{len(data)} bytes, over 1 MB")
if problems:
    sys.exit("assets/data/points_shipwrecks.tsv: " + ", ".join(problems))
PY

# Notable people (scripts/convert_notable_people.py), from the pinned
# database (CC BY-NC-SA, its own file), which CI does not fetch: decodable
# dated points in five domains, antiquity included, under 2 MB.
python3 - <<'PY' || drift+=("points_people.tsv (see above; rebuild with scripts/convert_notable_people.py)")
import sys
sys.path.insert(0, "scripts")
import dated_points as dp
data = open("assets/data/points_people.tsv", "rb").read()
_, _, cats, points = dp.decode(data)
problems = []
if len(cats) != 5 or len(points) < 10000:
    problems.append(f"{len(cats)} categories, {len(points)} points")
if sum(p["from"] < 1 for p in points) < 500:
    problems.append("too few people born BCE")
if len(data) > 2 << 20:
    problems.append(f"{len(data)} bytes, over 2 MB")
if problems:
    sys.exit("assets/data/points_people.tsv: " + ", ".join(problems))
PY

# Constellation figures (scripts/convert_constellations.py), from pinned
# Stellarium and HYG downloads: all 88, decodable.
python3 - <<'PY' || drift+=("constellations.bin (see above; rebuild with scripts/convert_constellations.py)")
import sys
sys.path.insert(0, "scripts")
import convert_constellations as cc
figs = cc.decode(open("assets/data/constellations.bin", "rb").read())
if len(figs) != 88:
    sys.exit(f"assets/data/constellations.bin: {len(figs)} constellations, expected 88")
PY

if [ ${#drift[@]} -gt 0 ]; then
  echo "error: assets/data/ is out of date with data-src/ and scripts/convert_geojson.py:" >&2
  printf '  - %s\n' "${drift[@]}" >&2
  echo "Regenerate and commit with: python3 scripts/convert_geojson.py" >&2
  exit 1
fi
echo "assets/data/ matches the generated output."
