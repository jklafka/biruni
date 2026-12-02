#!/usr/bin/env python3
"""Fetch data-src/noaa_hazards.tsv: NOAA NCEI's significant earthquakes,
volcanic eruptions and tsunami events (US government works, public domain;
cite the three databases, see DATA_LICENSES.md), for the historical map's
hazards points (`convert_noaa_hazards.py`).

It asks NCEI's Hazard Service API one page at a time with a pause between
requests. The browser never asks NCEI; the committed file is a snapshot
(the date is in its header), refreshed by hand. Stdlib only.

    python3 scripts/fetch_noaa_hazards.py

Format (UTF-8, tab-separated, a header line, then rows sorted by kind and
id; read by convert_noaa_hazards.py):

    MAPSNOAA1  <snapshot date, YYYY-MM-DD>
    <kind E|V|T>  <id>  <year>  <month>  <day>  <lat>  <lon>  <place>
        <country>  <value>  <deaths>  <extra>

- value: the earthquake's magnitude, the eruption's VEI, the tsunami's
  maximum water height in metres; empty when unknown.
- deaths: the total deaths (with secondary effects) where given, else the
  direct ones; empty when unknown.
- extra: E: 1 if it caused a tsunami; V: the volcano's location; T: the
  cause code and validity, "cause:validity".
Rows without a year or coordinates are dropped.
"""
import datetime
import json
import os
import sys
import time
import urllib.request

MAGIC = "MAPSNOAA1"
API = "https://www.ngdc.noaa.gov/hazel/hazard-service/api/v1/"
ENDPOINTS = (("E", "earthquakes"), ("V", "volcanoes"), ("T", "tsunamis/events"))
USER_AGENT = "map-data-fetch/1.0 (python-urllib; one-off batch script)"
PAUSE = 1.0  # seconds between requests
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data-src", "noaa_hazards.tsv")


def _text(v):
    return "" if v is None else " ".join(str(v).split())


def _num(v):
    """A number as short text, or empty."""
    if v is None or isinstance(v, bool):
        return ""
    try:
        x = float(v)
    except (TypeError, ValueError):
        return ""
    if x != x or x in (float("inf"), float("-inf")):
        return ""
    return str(int(x)) if x == int(x) else f"{x:g}"


def row(kind, item):
    """The snapshot row of one API item, or None without year or position."""
    year, lat, lon = item.get("year"), item.get("latitude"), item.get("longitude")
    if not isinstance(year, int) or _num(lat) == "" or _num(lon) == "":
        return None
    deaths = item.get("deathsTotal", item.get("deaths"))
    if kind == "E":
        place, value = item.get("locationName"), item.get("eqMagnitude")
        extra = "1" if item.get("tsunamiEventId") else "0"
    elif kind == "V":
        place, value, extra = item.get("name"), item.get("vei"), _text(item.get("location"))
    else:
        place, value = item.get("locationName"), item.get("maxWaterHeight")
        extra = f"{_num(item.get('causeCode'))}:{_num(item.get('eventValidity'))}"
    return [kind, str(item["id"]), str(year), _num(item.get("month")), _num(item.get("day")),
            _num(lat), _num(lon), _text(place), _text(item.get("country")), _num(value),
            _num(deaths), extra]


def rows_from_pages(kind, pages):
    """Rows from an endpoint's decoded JSON pages."""
    out = []
    for page in pages:
        for item in page.get("items", []):
            r = row(kind, item)
            if r:
                out.append(r)
    return out


def write(rows, date):
    """The snapshot's text: header, then rows sorted by kind and id."""
    order = {k: i for i, (k, _) in enumerate(ENDPOINTS)}
    rows = sorted(rows, key=lambda r: (order[r[0]], int(r[1])))
    return "".join(["\t".join([MAGIC, date]) + "\n"] + ["\t".join(r) + "\n" for r in rows])


def fetch_pages(path):
    pages, page, total = [], 1, 1
    while page <= total:
        req = urllib.request.Request(f"{API}{path}?page={page}", headers={"User-Agent": USER_AGENT})
        with urllib.request.urlopen(req, timeout=120) as r:
            data = json.load(r)
        pages.append(data)
        total = int(data.get("totalPages", 1))
        print(f"{path}: page {page}/{total}", file=sys.stderr)
        page += 1
        time.sleep(PAUSE)
    return pages


def main():
    rows = []
    for kind, path in ENDPOINTS:
        rows += rows_from_pages(kind, fetch_pages(path))
    text = write(rows, datetime.date.today().isoformat())
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"wrote {OUT}: {len(rows)} rows", file=sys.stderr)


if __name__ == "__main__":
    main()
