#!/usr/bin/env python3
"""Fetch data-src/wikidata_events.tsv: battles, sieges and treaties with a
date and a place from Wikidata (CC0), for convert_wikidata_events.py.

Asks QLever's Wikidata endpoint (University of Freiburg; a full copy of
Wikidata, refreshed about weekly), one request per family with a pause
between them, for the items that are an instance of battle (Q178561),
siege (Q188055) or treaty (Q131569), or of a subclass of one, and have
- a start: the earliest point in time (P585) or start time (P580) given to
  at least a year's precision;
- an end: the latest end time (P582) to a year or better, if any;
- a place: their own coordinates (P625), else those of their location
  (P276);
with their English label, number of Wikipedia and other sitelinks, and
the English label of a "part of" (P361) item, such as the war. Wikidata's
RDF gives years before 1 CE astronomically (-489 is 490 BCE); the snapshot has
calendar years without a year 0. The browser never asks Wikidata itself;
the committed file is a snapshot (the date is in its header), refreshed
by hand. Stdlib only.

    python3 scripts/fetch_wikidata_events.py

Format (UTF-8, tab-separated, sorted by item; read by
convert_wikidata_events.py):

    MAPSWDEVENTS1  <snapshot date, YYYY-MM-DD>
    <item>  <B|S|T>  <from>  <to>  <lat>  <lon>  <sitelinks>  <label>  <part of label>
"""
import datetime
import json
import os
import sys
import time
import urllib.parse
import urllib.request

MAGIC = "MAPSWDEVENTS1"
ENDPOINT = "https://qlever.dev/api/wikidata"
USER_AGENT = "map-data-fetch/1.0 (python-urllib; one-off batch script)"
# Seconds between requests. (The Wikidata Query Service itself was in an
# outage and limiting clients to one request a minute when this was
# written; QLever answers each family in seconds.)
PAUSE = float(os.environ.get("WDQS_PAUSE", "10"))
ATTEMPTS = 4
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data-src", "wikidata_events.tsv")
FAMILIES = [("B", "Q178561"), ("S", "Q188055"), ("T", "Q131569")]

# QLever needs every prefix declared.
QUERY = """PREFIX wd: <http://www.wikidata.org/entity/>
PREFIX wdt: <http://www.wikidata.org/prop/direct/>
PREFIX p: <http://www.wikidata.org/prop/>
PREFIX psv: <http://www.wikidata.org/prop/statement/value/>
PREFIX wikibase: <http://wikiba.se/ontology#>
PREFIX rdfs: <http://www.w3.org/2000/01/rdf-schema#>
SELECT ?e ?label ?start ?end ?coord ?placeCoord ?links ?part WHERE {
  ?e wdt:P31/wdt:P279* wd:%s .
  { ?e p:P585/psv:P585 ?sv } UNION { ?e p:P580/psv:P580 ?sv }
  ?sv wikibase:timeValue ?start ; wikibase:timePrecision ?sp .
  FILTER(?sp >= 9)
  OPTIONAL { ?e p:P582/psv:P582 ?ev . ?ev wikibase:timeValue ?end ; wikibase:timePrecision ?ep . FILTER(?ep >= 9) }
  OPTIONAL { ?e wdt:P625 ?coord }
  OPTIONAL { ?e wdt:P276/wdt:P625 ?placeCoord }
  FILTER(BOUND(?coord) || BOUND(?placeCoord))
  ?e wikibase:sitelinks ?links .
  OPTIONAL { ?e rdfs:label ?label FILTER(LANG(?label) = "en") }
  OPTIONAL { ?e wdt:P361 ?p . ?p rdfs:label ?part FILTER(LANG(?part) = "en") }
}"""


def ask(query):
    url = ENDPOINT + "?" + urllib.parse.urlencode({"query": query, "format": "json"})
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT,
                                               "Accept": "application/sparql-results+json"})
    for attempt in range(ATTEMPTS):
        try:
            with urllib.request.urlopen(req, timeout=120) as r:
                return json.load(r)["results"]["bindings"]
        except Exception as err:  # noqa: BLE001 (retry anything, then give up)
            if attempt == ATTEMPTS - 1:
                raise
            wait = PAUSE * (attempt + 1)
            retry_after = getattr(err, "headers", None) and err.headers.get("Retry-After")
            if retry_after and retry_after.isdigit():
                wait = max(wait, int(retry_after) + 1)
            print(f"retrying in {wait:.0f} s after {err}", file=sys.stderr)
            time.sleep(wait)
    return []


def item(uri):
    return uri.rsplit("/", 1)[-1]


def calendar_year(xsd):
    """A calendar year (no year 0) from a WDQS dateTime, which counts
    astronomically: "-0489-08-07T00:00:00Z" is 490 BCE."""
    s = xsd.strip()
    neg = s.startswith("-")
    y = int(s[1:].split("-", 1)[0] if neg else s.split("-", 1)[0])
    y = -y if neg else y
    return y if y > 0 else y - 1


def point(wkt):
    """(lat, lon) from "Point(lon lat)" (any case), or None (also for
    other globes, which come with the globe's item first)."""
    if not wkt or not wkt.upper().startswith("POINT("):
        return None
    try:
        lon, lat = (float(x) for x in wkt[6:-1].split())
    except ValueError:
        return None
    if abs(lat) > 90 or abs(lon) > 180:
        return None
    return lat, lon


def clean(s):
    return " ".join((s or "").replace("\t", " ").split())


def rows_from_bindings(kind, bindings, rows):
    """Merge one request's bindings into rows {item: row}: the earliest
    start, the latest end, the item's own coordinates first (else the
    first location's, by lowest coordinate text), and the first "part of"
    label in order."""
    for b in bindings:
        def get(k):
            return b.get(k, {}).get("value", "")
        q = item(get("e"))
        label = clean(get("label"))
        if not label:
            continue
        start = calendar_year(get("start"))
        end = calendar_year(get("end")) if get("end") else None
        own, place = point(get("coord")), point(get("placeCoord"))
        r = rows.setdefault(q, {"kind": kind, "from": start, "to": start, "own": None, "place": None,
                                "links": int(get("links") or 0), "label": label, "part": ""})
        r["from"] = min(r["from"], start)
        r["to"] = max(r["to"], start, end if end is not None else start)
        if own and (r["own"] is None or own < r["own"]):
            r["own"] = own
        if place and (r["place"] is None or place < r["place"]):
            r["place"] = place
        part = clean(get("part"))
        if part and (not r["part"] or part < r["part"]):
            r["part"] = part
    return rows


def render(rows, date):
    out = [f"{MAGIC}\t{date}"]
    for q in sorted(rows, key=lambda q: int(q[1:])):
        r = rows[q]
        if not (r["own"] or r["place"]):
            continue  # only coordinates on another globe
        lat, lon = r["own"] or r["place"]
        out.append("\t".join([q, r["kind"], str(r["from"]), str(r["to"]), f"{lat:.4f}", f"{lon:.4f}",
                              str(r["links"]), r["label"], r["part"]]))
    return "\n".join(out) + "\n"


def main():
    rows = {}
    for n, (kind, root) in enumerate(FAMILIES):
        if n:
            time.sleep(PAUSE)
        got = ask(QUERY % root)
        rows_from_bindings(kind, got, rows)
        print(f"{kind}: {len(got)} rows, {len(rows)} events", file=sys.stderr)
    date = datetime.date.today().isoformat()
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(render(rows, date))
    print(f"wrote {OUT}: {len(rows)} events", file=sys.stderr)


if __name__ == "__main__":
    main()
