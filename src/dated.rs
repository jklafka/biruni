//! Dated points on the historical map: places, sites and events, each valid
//! for a span of years, shown with the year panel (`&points=`). One file
//! per dataset, all in one format; the datasets the app knows are in
//! [`CATALOG`]. Browser-free: the overlay draws what this returns, and
//! `dated_app.rs` does the loading and the UI.
//!
//! The format (`MAPSDATED1`, UTF-8 TSV, written by `scripts/dated_points.py`,
//! which documents it in full):
//!
//! ```text
//! MAPSDATED1
//! T  <title>  <linger>               one line: title, years an event stays shown
//! C  <label>                         categories, in order (at least one)
//! P  <name>  <lat>  <lon>  <from>  <to>  <category>  <size>  <info>
//! ```
//!
//! Years are calendar years without a year 0 (−1 is 1 BCE), as in the year
//! panel. A point is shown in year `t` when `from <= t <= to + linger`, so a
//! single-year event (`from == to`) stays up for `linger` years after it.
//! `size` is 0 to [`MAX_SIZE`]: bigger dots are drawn first, keep their
//! names at any altitude from [`NAMED_SIZE`] up, and win when there are more
//! than [`MAX_DOTS`] on screen.

use crate::camera::Camera;
use crate::credits::Credit;
use crate::history::{add_years, format_year};
use crate::labels::facing;
use crate::languages::{Dot, DOT_PX, HIT_PX, NAMES_BELOW_ALT};
use crate::stars::{overlaps, Rect};

/// First line of a dated points file.
pub const MAGIC: &str = "MAPSDATED1";
/// Largest size class.
pub const MAX_SIZE: u8 = 4;
/// Points of this size or bigger keep their names when zoomed out.
pub const NAMED_SIZE: u8 = 3;
/// Most dots drawn at once, over all datasets.
pub const MAX_DOTS: usize = 3000;
/// Most names at once, over all datasets.
pub const MAX_NAMES: usize = 80;
/// Years outside this are refused (generous: the slider covers less).
pub const YEAR_LIMIT: i64 = 100_000;
/// Longest a single event may linger, in years.
pub const MAX_LINGER: i64 = 1000;

/// A dataset the app can show. Each dataset PR adds one entry.
pub struct Entry {
    /// The id in `&points=` (ASCII letters and digits).
    pub id: &'static str,
    /// The file in `assets/data`.
    pub file: &'static str,
    /// The button text in the year panel's menu.
    pub title: &'static str,
    /// Colors of the categories, in order (repeating if there are more).
    pub colors: &'static [&'static str],
    pub credit: &'static Credit,
}

/// The datasets, in menu order.
pub const CATALOG: &[Entry] = &[
    Entry {
        id: "cities",
        file: "points_cities.tsv",
        title: "Cities and their populations",
        colors: &["#ffd166"],
        credit: &crate::credits::REBA_CITIES,
    },
    Entry {
        id: "pleiades",
        file: "points_pleiades.tsv",
        title: "Ancient places (Pleiades)",
        // scripts/convert_pleiades.py CATEGORIES, in order.
        colors: &[
            "#edc948", "#e15759", "#b07aa1", "#9c755f", "#59a14f", "#4e9be6", "#bab0ac", "#76b7b2",
        ],
        credit: &crate::credits::PLEIADES,
    },
    Entry {
        id: "radiocarbon",
        file: "points_radiocarbon.tsv",
        title: "Radiocarbon-dated sites",
        // Site, area (province or county).
        colors: &["#f28e2b", "#a0a0a0"],
        credit: &crate::credits::P3K14C,
    },
    Entry {
        id: "people",
        file: "points_people.tsv",
        title: "Notable people (birthplaces)",
        // Culture, science and discovery, leadership, sports and games, other.
        colors: &["#c77dff", "#4cc9f0", "#f9c74f", "#90be6d", "#adb5bd"],
        credit: &crate::credits::LAOUENAN_PEOPLE,
    },
    Entry {
        id: "shipwrecks",
        file: "points_shipwrecks.tsv",
        title: "Shipwrecks (1 to 1500 CE)",
        // Amphoras, other pottery, stone and marble, metal and coins, other.
        colors: &["#e76f51", "#f4a261", "#e9e4d4", "#8ecae6", "#9a9a9a"],
        credit: &crate::credits::DARMC_SHIPWRECKS,
    },
    Entry {
        id: "events",
        file: "points_events.tsv",
        title: "Battles, sieges, treaties",
        // Battle, siege, treaty.
        colors: &["#d62728", "#ff7f0e", "#17becf"],
        credit: &crate::credits::WIKIDATA_EVENTS,
    },
    Entry {
        id: "hazards",
        file: "points_hazards.tsv",
        title: "Earthquakes, eruptions, tsunamis",
        // Earthquake, volcanic eruption, tsunami.
        colors: &["#e6194b", "#f58231", "#42d4f4"],
        credit: &crate::credits::NOAA_HAZARDS,
    },
];

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    /// Radians.
    pub lat: f64,
    pub lon: f64,
    pub from: i64,
    pub to: i64,
    pub category: u8,
    pub size: u8,
    /// Shown on hover, may be empty.
    pub info: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dataset {
    pub title: String,
    pub linger: i64,
    pub categories: Vec<String>,
    pub points: Vec<Point>,
}

fn valid_year(y: i64) -> bool {
    y != 0 && y.abs() <= YEAR_LIMIT
}

/// Parse a dated points file. Malformed P lines are skipped; a wrong
/// header, a missing T line or no categories is an error.
pub fn parse(text: &str) -> Result<Dataset, String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(MAGIC) {
        return Err("not a dated points file (bad header)".into());
    }
    let mut head: Option<(String, i64)> = None;
    let mut categories = Vec::new();
    let mut points = Vec::new();
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["T", title, linger] if head.is_none() => {
                let linger = linger
                    .parse::<i64>()
                    .ok()
                    .filter(|l| (0..=MAX_LINGER).contains(l))
                    .ok_or("bad linger")?;
                head = Some((title.to_string(), linger));
            }
            ["C", label] if points.is_empty() && !label.is_empty() => {
                if categories.len() == 256 {
                    return Err("more than 256 categories".into());
                }
                categories.push(label.to_string());
            }
            ["P", name, lat, lon, from, to, cat, size, info] if !name.is_empty() => {
                let (Ok(lat), Ok(lon)) = (lat.parse::<f64>(), lon.parse::<f64>()) else {
                    continue;
                };
                if !(lat.is_finite() && lon.is_finite() && lat.abs() <= 90.0 && lon.abs() <= 180.0)
                {
                    continue;
                }
                let (Ok(from), Ok(to)) = (from.parse::<i64>(), to.parse::<i64>()) else {
                    continue;
                };
                if !(valid_year(from) && valid_year(to) && from <= to) {
                    continue;
                }
                let Some(category) = cat
                    .parse::<u8>()
                    .ok()
                    .filter(|&c| (c as usize) < categories.len())
                else {
                    continue;
                };
                let Some(size) = size.parse::<u8>().ok().filter(|&s| s <= MAX_SIZE) else {
                    continue;
                };
                points.push(Point {
                    name: name.to_string(),
                    lat: lat.to_radians(),
                    lon: lon.to_radians(),
                    from,
                    to,
                    category,
                    size,
                    info: info.to_string(),
                });
            }
            _ => {}
        }
    }
    let (title, linger) = head.ok_or("no T line")?;
    if categories.is_empty() {
        return Err("no categories".into());
    }
    Ok(Dataset {
        title,
        linger,
        categories,
        points,
    })
}

impl Dataset {
    /// Whether point `i` shows in year `t`.
    pub fn shows(&self, i: usize, t: i64) -> bool {
        let p = &self.points[i];
        p.from <= t && t <= add_years(p.to, self.linger)
    }

    /// The points shown in year `t`, biggest first, then in file order.
    pub fn active(&self, t: i64) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.points.len())
            .filter(|&i| self.shows(i, t))
            .collect();
        out.sort_by_key(|&i| std::cmp::Reverse(self.points[i].size));
        out
    }

    /// The color of point `i` from a palette (repeating).
    pub fn color(&self, colors: &[&'static str], i: usize) -> &'static str {
        if colors.is_empty() {
            return "#ffffff";
        }
        colors[self.points[i].category as usize % colors.len()]
    }

    /// HUD text: "Rome · City · Population 450,000 · 100 BCE – 300".
    pub fn describe(&self, i: usize) -> String {
        let p = &self.points[i];
        let mut parts = vec![p.name.clone()];
        if self.categories.len() > 1 {
            parts.push(self.categories[p.category as usize].clone());
        }
        if !p.info.is_empty() {
            parts.push(p.info.clone());
        }
        parts.push(format_years(p.from, p.to));
        parts.join(" · ")
    }

    /// The legend: (color, label) for each category.
    pub fn legend(&self, colors: &[&'static str]) -> Vec<(&'static str, String)> {
        self.categories
            .iter()
            .enumerate()
            .map(|(c, label)| {
                let color = colors.get(c % colors.len().max(1)).copied();
                (color.unwrap_or("#ffffff"), label.clone())
            })
            .collect()
    }
}

/// "1200", or "1200 – 1350", or "500 BCE – 300".
pub fn format_years(from: i64, to: i64) -> String {
    if from == to {
        format_year(from)
    } else {
        format!("{} – {}", format_year(from), format_year(to))
    }
}

/// Dot radius in CSS pixels for a size class.
pub fn radius(size: u8) -> f64 {
    DOT_PX * (1.0 + 0.5 * size.min(MAX_SIZE) as f64)
}

/// A dated point on screen: its dataset (index into the caller's list),
/// the point, where it is and how big.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub set: usize,
    pub dot: Dot,
    pub r: f64,
    pub size: u8,
}

/// The shown points of several datasets on screen and on the near side of
/// the globe: `sets` gives each dataset with its active points (biggest
/// first, see [`Dataset::active`]). Biggest first over all datasets, at most
/// [`MAX_DOTS`].
pub fn screen_marks(cam: &Camera, sets: &[(&Dataset, &[usize])]) -> Vec<Mark> {
    let mut out = Vec::new();
    for (s, (data, active)) in sets.iter().enumerate() {
        for &i in active.iter() {
            let p = &data.points[i];
            if facing(cam, p.lat, p.lon) <= 0.0 {
                continue;
            }
            let Some((x, y)) = cam.project(p.lat, p.lon) else {
                continue;
            };
            let r = radius(p.size);
            if !((-r..cam.width + r).contains(&x) && (-r..cam.height + r).contains(&y)) {
                continue;
            }
            out.push(Mark {
                set: s,
                dot: Dot { index: i, x, y },
                r,
                size: p.size,
            });
        }
    }
    // Stable: equal sizes keep dataset and file order.
    out.sort_by_key(|m| std::cmp::Reverse(m.size));
    out.truncate(MAX_DOTS);
    out
}

/// The rectangle a name takes when it starts at (x, y) (as
/// `languages::place_names` lays them out).
pub fn name_rect(x: f64, y: f64, text: &str) -> Rect {
    (x, y - 7.0, x + 6.2 * text.chars().count() as f64, y + 7.0)
}

/// Names right of their dots, clear of `avoid` and of each other, biggest
/// first: all sizes below [`NAMES_BELOW_ALT`], only [`NAMED_SIZE`] and up
/// above it. Returns (mark index, x, y).
pub fn place_names(
    cam: &Camera,
    marks: &[Mark],
    name: impl Fn(&Mark) -> String,
    avoid: &[Rect],
) -> Vec<(usize, f64, f64)> {
    let zoomed = cam.alt <= NAMES_BELOW_ALT;
    let mut placed = avoid.to_vec();
    let mut out = Vec::new();
    for (k, m) in marks.iter().enumerate() {
        if !zoomed && m.size < NAMED_SIZE {
            continue;
        }
        let text = name(m);
        let (x, y) = (m.dot.x + m.r + 4.0, m.dot.y);
        let r = name_rect(x, y, &text);
        if r.2 > cam.width || r.1 < 0.0 || r.3 > cam.height {
            continue;
        }
        if placed.iter().any(|p| overlaps(&r, p)) {
            continue;
        }
        placed.push(r);
        out.push((k, x, y));
        if out.len() == MAX_NAMES {
            break;
        }
    }
    out
}

/// The mark under a screen point: within its radius plus a margin (at
/// least [`HIT_PX`]), the nearest center winning.
pub fn nearest(marks: &[Mark], x: f64, y: f64) -> Option<&Mark> {
    marks
        .iter()
        .map(|m| ((m.dot.x - x).hypot(m.dot.y - y), m))
        .filter(|(d, m)| *d <= HIT_PX.max(m.r + 3.0))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, m)| m)
}

/// The dataset ids in `&<key>=a,b` (`points`, or `lines` for the dated
/// lines): well-formed ids, without repeats, in order (whether the catalog
/// has them is for the caller to check).
pub fn parse_ids(hash: &str, key: &str) -> Vec<String> {
    let prefix = format!("{key}=");
    let Some(v) = hash
        .trim_start_matches('#')
        .split('&')
        .skip(1)
        .find_map(|kv| kv.strip_prefix(prefix.as_str()))
    else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for id in v.split(',') {
        let ok = !id.is_empty() && id.len() <= 16 && id.chars().all(|c| c.is_ascii_alphanumeric());
        if ok && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    out
}

/// `&<key>=a,b`, or nothing for no datasets.
pub fn format_ids(key: &str, ids: &[&str]) -> String {
    if ids.is_empty() {
        String::new()
    } else {
        format!("&{key}={}", ids.join(","))
    }
}

/// Search entries: each name once per dataset (its first point), labeled
/// with the dataset's title.
pub fn places(data: &Dataset) -> Vec<crate::search::Place> {
    let mut seen = std::collections::HashSet::new();
    data.points
        .iter()
        .filter(|p| seen.insert(p.name.as_str()))
        .map(|p| crate::search::Place {
            kind: crate::search::Kind::Dated,
            name: p.name.clone(),
            country: format!("{} · {}", data.title, format_years(p.from, p.to)),
            lat: p.lat.to_degrees(),
            lon: p.lon.to_degrees(),
            population: 0,
            extent_deg: 0.0,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    /// The fixture `scripts/test_dated_points.py` writes.
    const TINY: &str = include_str!("../scripts/testdata/tiny_dated.tsv");

    fn tiny() -> Dataset {
        parse(TINY).unwrap()
    }

    #[test]
    fn parses_the_fixture() {
        let d = tiny();
        assert_eq!(d.title, "Tiny places");
        assert_eq!(d.linger, 25);
        assert_eq!(d.categories, ["City", "Battle"]);
        assert_eq!(d.points.len(), 6);
        let rome = &d.points[0];
        assert_eq!(rome.name, "Rome");
        assert_eq!((rome.from, rome.to), (-753, 476));
        assert!((rome.lat.to_degrees() - 41.9).abs() < 1e-9);
        assert_eq!((rome.category, rome.size), (0, 4));
        assert_eq!(rome.info, "Capital");
        // The seam and the poles survive.
        assert!(d.points.iter().any(|p| p.lon.to_degrees() == 180.0));
        assert!(d.points.iter().any(|p| p.lon.to_degrees() == -180.0));
        assert!(d.points.iter().any(|p| p.lat.to_degrees() == -90.0));
    }

    #[test]
    fn rejects_bad_headers() {
        assert!(parse("").is_err());
        assert!(parse("MAPSDATED2\nT\tx\t0\nC\ta\n").is_err());
        assert!(parse("MAPSDATED1\nC\ta\n").is_err(), "no T line");
        assert!(parse("MAPSDATED1\nT\tx\t0\n").is_err(), "no categories");
        assert!(parse("MAPSDATED1\nT\tx\t-1\nC\ta\n").is_err(), "bad linger");
        assert!(parse("MAPSDATED1\nT\tx\tNaN\nC\ta\n").is_err());
        assert!(parse("MAPSDATED1\nT\tx\t0\nC\ta\n").is_ok());
    }

    #[test]
    fn skips_malformed_points() {
        let head = "MAPSDATED1\nT\tx\t0\nC\ta\n";
        for bad in [
            "P\t\t1\t2\t10\t20\t0\t0\t",             // no name
            "P\tn\t91\t2\t10\t20\t0\t0\t",           // latitude out of range
            "P\tn\t1\t180.5\t10\t20\t0\t0\t",        // longitude out of range
            "P\tn\tNaN\t2\t10\t20\t0\t0\t",          // NaN
            "P\tn\tinf\t2\t10\t20\t0\t0\t",          // infinity
            "P\tn\t1\t2\t0\t20\t0\t0\t",             // year 0
            "P\tn\t1\t2\t30\t20\t0\t0\t",            // from after to
            "P\tn\t1\t2\t-200000\t20\t0\t0\t",       // year out of range
            "P\tn\t1\t2\t10\t20\t1\t0\t",            // unknown category
            "P\tn\t1\t2\t10\t20\t0\t5\t",            // size too big
            "P\tn\t1\t2\t10\t20\t0\t0",              // missing info field
            "P\tn\t1\t2\t10\t20\t0\t0\tinfo\textra", // too many fields
        ] {
            let d = parse(&format!("{head}{bad}\n")).unwrap();
            assert!(d.points.is_empty(), "{bad:?}");
        }
        let d = parse(&format!("{head}P\tn\t1\t2\t10\t20\t0\t0\t\n")).unwrap();
        assert_eq!(d.points.len(), 1);
    }

    #[test]
    fn categories_come_before_points() {
        let d = parse("MAPSDATED1\nT\tx\t0\nC\ta\nP\tn\t1\t2\t10\t20\t0\t0\t\nC\tb\n").unwrap();
        assert_eq!(d.categories, ["a"]);
    }

    #[test]
    fn spans_and_lingering_events() {
        let d = tiny();
        let names = |t| -> Vec<&str> {
            d.active(t)
                .iter()
                .map(|&i| d.points[i].name.as_str())
                .collect()
        };
        // Rome spans 753 BCE to 476, plus the linger.
        assert!(names(-753).contains(&"Rome"));
        assert!(!names(-754).contains(&"Rome"));
        assert!(names(500).contains(&"Rome"));
        assert!(!names(502).contains(&"Rome"));
        // A battle in 10 BCE lingers 25 years, across the missing year 0:
        // 10 BCE + 25 years is 16 CE.
        assert!(names(-10).contains(&"Battle"));
        assert!(names(16).contains(&"Battle"));
        assert!(!names(17).contains(&"Battle"));
        assert!(!names(-11).contains(&"Battle"));
    }

    #[test]
    fn active_points_are_biggest_first() {
        let d = tiny();
        let sizes: Vec<u8> = d.active(1).iter().map(|&i| d.points[i].size).collect();
        assert!(sizes.len() > 2);
        assert!(sizes.windows(2).all(|w| w[0] >= w[1]), "{sizes:?}");
    }

    #[test]
    fn describes_and_legends() {
        let d = tiny();
        assert_eq!(d.describe(0), "Rome · City · Capital · 753 BCE – 476");
        let battle = d.points.iter().position(|p| p.name == "Battle").unwrap();
        assert_eq!(d.describe(battle), "Battle · Battle · 10 BCE");
        let one = parse("MAPSDATED1\nT\tx\t0\nC\tOnly\nP\tn\t1\t2\t10\t10\t0\t0\t\n").unwrap();
        assert_eq!(
            one.describe(0),
            "n · 10",
            "a single category is not repeated"
        );
        let colors = ["#111111", "#222222"];
        assert_eq!(
            d.legend(&colors),
            vec![("#111111", "City".into()), ("#222222", "Battle".into())]
        );
        assert_eq!(d.color(&colors, battle), "#222222");
        assert_eq!(d.color(&colors[..1], battle), "#111111", "colors repeat");
        assert_eq!(d.color(&[], battle), "#ffffff");
    }

    fn cam() -> Camera {
        let mut c = Camera::new(40.0, 11.5, 2.0);
        c.width = 800.0;
        c.height = 600.0;
        c
    }

    #[test]
    fn marks_are_on_the_near_side_biggest_first_and_capped() {
        let d = tiny();
        let active = d.active(1);
        let marks = screen_marks(&cam(), &[(&d, &active)]);
        let names: Vec<&str> = marks
            .iter()
            .map(|m| d.points[m.dot.index].name.as_str())
            .collect();
        assert!(names.contains(&"Rome"), "{names:?}");
        // The South Pole and the far side of the seam face away.
        assert!(!names.contains(&"Pole"), "{names:?}");
        assert!(!names.contains(&"East seam"), "{names:?}");
        assert!(marks.windows(2).all(|w| w[0].size >= w[1].size));

        let many = Dataset {
            points: vec![d.points[0].clone(); MAX_DOTS + 10],
            ..d.clone()
        };
        let all: Vec<usize> = (0..many.points.len()).collect();
        assert_eq!(screen_marks(&cam(), &[(&many, &all)]).len(), MAX_DOTS);
    }

    #[test]
    fn marks_merge_datasets_by_size() {
        let d = tiny();
        let small = Dataset {
            points: vec![Point {
                size: 0,
                ..d.points[0].clone()
            }],
            ..d.clone()
        };
        let big = Dataset {
            points: vec![Point {
                size: 4,
                ..d.points[0].clone()
            }],
            ..d.clone()
        };
        let marks = screen_marks(&cam(), &[(&small, &[0]), (&big, &[0])]);
        assert_eq!(marks.iter().map(|m| m.set).collect::<Vec<_>>(), [1, 0]);
    }

    #[test]
    fn a_pole_point_shows_when_facing_it() {
        let d = tiny();
        let pole = d.points.iter().position(|p| p.name == "Pole").unwrap();
        let mut c = cam();
        c.lat = -FRAC_PI_2 + 0.01;
        let marks = screen_marks(&c, &[(&d, &[pole])]);
        assert_eq!(marks.len(), 1);
    }

    #[test]
    fn names_by_size_and_altitude() {
        let d = tiny();
        let active = d.active(1);
        let mut c = cam();
        let marks = screen_marks(&c, &[(&d, &active)]);
        let name = |m: &Mark| d.points[m.dot.index].name.clone();
        let far = place_names(&c, &marks, name, &[]);
        assert!(!far.is_empty());
        assert!(far.iter().all(|(k, _, _)| marks[*k].size >= NAMED_SIZE));
        c.alt = NAMES_BELOW_ALT;
        let marks = screen_marks(&c, &[(&d, &active)]);
        let near = place_names(&c, &marks, name, &[]);
        assert!(near.iter().any(|(k, _, _)| marks[*k].size < NAMED_SIZE));
        // Names keep clear of what they must avoid.
        let everything = (0.0, 0.0, c.width, c.height);
        assert!(place_names(&c, &marks, name, &[everything]).is_empty());
    }

    #[test]
    fn hits_grow_with_the_dot() {
        let small = Mark {
            set: 0,
            dot: Dot {
                index: 0,
                x: 100.0,
                y: 100.0,
            },
            r: radius(0),
            size: 0,
        };
        let big = Mark {
            set: 0,
            dot: Dot {
                index: 1,
                x: 200.0,
                y: 100.0,
            },
            r: radius(MAX_SIZE),
            size: MAX_SIZE,
        };
        let marks = [big, small];
        assert_eq!(nearest(&marks, 100.0 + HIT_PX, 100.0), Some(&small));
        assert_eq!(nearest(&marks, 100.0 + HIT_PX + 1.0, 100.0), None);
        let reach = radius(MAX_SIZE) + 3.0;
        assert!(reach > HIT_PX);
        assert_eq!(nearest(&marks, 200.0 + reach - 0.01, 100.0), Some(&big));
        assert_eq!(nearest(&marks, 200.0 + reach + 0.01, 100.0), None);
        assert_eq!(nearest(&[], 0.0, 0.0), None);
    }

    #[test]
    fn hash_round_trip() {
        assert_eq!(
            parse_ids("#1,2,3&year=1500&points=cities,quakes", "points"),
            ["cities", "quakes"]
        );
        assert_eq!(parse_ids("#1,2,3&points=a,,a,<x>,b", "points"), ["a", "b"]);
        assert!(parse_ids("#1,2,3", "points").is_empty());
        assert_eq!(parse_ids("#1,2,3&lines=roads&points=x", "lines"), ["roads"]);
        assert!(parse_ids("#1,2,3&points=", "points").is_empty());
        assert!(
            parse_ids("#points=a", "points").is_empty(),
            "the view comes first"
        );
        assert_eq!(format_ids("points", &["a", "b"]), "&points=a,b");
        assert_eq!(format_ids("lines", &[]), "");
        assert_eq!(
            parse_ids(
                &format!("#0,0,1{}", format_ids("points", &["x1"])),
                "points"
            ),
            ["x1"]
        );
    }

    #[test]
    fn search_entries_are_unique_names() {
        let d = tiny();
        let p = places(&d);
        let romes = p.iter().filter(|p| p.name == "Rome").count();
        assert_eq!(romes, 1, "Rome has two records but one entry");
        let rome = p.iter().find(|p| p.name == "Rome").unwrap();
        assert_eq!(rome.country, "Tiny places · 753 BCE – 476");
        assert_eq!(rome.kind, crate::search::Kind::Dated);
    }

    #[test]
    fn catalog_files_parse_with_a_color_per_category() {
        for e in CATALOG {
            let path = format!("{}/assets/data/{}", env!("CARGO_MANIFEST_DIR"), e.file);
            let text = std::fs::read_to_string(&path).expect("catalog file in assets/data");
            let d = parse(&text).unwrap();
            assert_eq!(d.categories.len(), e.colors.len(), "{}", e.id);
            let lines = text.lines().filter(|l| l.starts_with("P\t")).count();
            assert_eq!(d.points.len(), lines, "{}: no point skipped", e.id);
            assert!(!d.points.is_empty());
        }
    }

    #[test]
    fn catalog_ids_are_unique_and_hash_safe() {
        for (i, e) in CATALOG.iter().enumerate() {
            assert_eq!(
                parse_ids(&format!("#0,0,1&points={}", e.id), "points"),
                [e.id]
            );
            assert!(CATALOG[..i].iter().all(|o| o.id != e.id));
            assert!(!e.colors.is_empty());
        }
    }
}
