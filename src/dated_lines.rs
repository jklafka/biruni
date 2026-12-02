//! Dated lines on the historical map: roads, rivers, aqueducts and routes,
//! each valid for a span of years, shown with the year panel (`&lines=`).
//! One HIST file of lines per dataset ([`crate::history::Kind::Lines`]),
//! listed in [`CATALOG`]. Each record's tag picks one of its dataset's
//! [`LineStyle`]s. Browser-free: `dated_app.rs` builds the line levels and
//! hands them to the renderer's overlay line classes.

use crate::credits::Credit;
use crate::geo::Shape;
use crate::history::Timeline;
use crate::render::MAX_LINE_CLASSES;

/// How one class of a dataset's lines looks.
pub struct LineStyle {
    pub label: &'static str,
    /// CSS color, `#rrggbb`.
    pub color: &'static str,
    /// CSS pixels.
    pub width: f32,
}

/// A dataset the app can show. Each dataset PR adds one entry.
pub struct Entry {
    /// The id in `&lines=` (ASCII letters and digits).
    pub id: &'static str,
    /// The HIST file of lines in `assets/data`.
    pub file: &'static str,
    /// The button text in the year panel's menu.
    pub title: &'static str,
    /// Record tag `n` (1-based) has style `n - 1`; other tags have the
    /// first.
    pub styles: &'static [LineStyle],
    pub credit: &'static Credit,
}

/// The datasets, in menu order.
pub const CATALOG: &[Entry] = &[
    Entry {
        id: "romanroads",
        file: "lines_roman_roads.bin",
        title: "Roman roads",
        // Tags from scripts/convert_itinere.py: 1 main, 2 secondary, 3 hypothetical.
        styles: &[
            LineStyle {
                label: "Main road",
                color: "#c8553d",
                width: 2.0,
            },
            LineStyle {
                label: "Secondary road",
                color: "#e0a458",
                width: 1.3,
            },
            LineStyle {
                label: "Hypothetical",
                color: "#a89a84",
                width: 1.0,
            },
        ],
        credit: &crate::credits::ITINERE,
    },
    Entry {
        id: "ships",
        file: "lines_ship_tracks.bin",
        title: "Ship tracks (logbooks)",
        styles: &[
            LineStyle {
                label: "Dutch",
                color: "#f58518",
                width: 1.2,
            },
            LineStyle {
                label: "British",
                color: "#e45756",
                width: 1.2,
            },
            LineStyle {
                label: "Spanish",
                color: "#eeca3b",
                width: 1.2,
            },
            LineStyle {
                label: "French",
                color: "#6fa8dc",
                width: 1.2,
            },
            LineStyle {
                label: "Other",
                color: "#bab0ac",
                width: 1.2,
            },
        ],
        credit: &crate::credits::CLIWOC,
    },
    Entry {
        id: "waterworks",
        file: "lines_awmc_works.bin",
        title: "Aqueducts, canals, walls",
        styles: &[
            LineStyle {
                label: "Aqueduct",
                color: "#4fc3f7",
                width: 1.6,
            },
            LineStyle {
                label: "Canal",
                color: "#3f88e8",
                width: 1.6,
            },
            LineStyle {
                label: "Wall",
                color: "#f472b6",
                width: 2.0,
            },
        ],
        credit: &crate::credits::AWMC,
    },
    Entry {
        id: "provinces",
        file: "lines_roman_provinces.bin",
        title: "Roman provinces",
        styles: &[
            LineStyle {
                label: "Provinces of 200 CE",
                color: "#f2e6c9",
                width: 1.2,
            },
            LineStyle {
                label: "Provinces after Diocletian",
                color: "#e8c9f2",
                width: 1.2,
            },
        ],
        credit: &crate::credits::AWMC,
    },
];

/// `#rrggbb` as bytes; white for anything else.
pub fn rgb(css: &str) -> [u8; 3] {
    let hex = css.strip_prefix('#').filter(|h| h.len() == 6);
    let Some(h) = hex else {
        return [255; 3];
    };
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    match (byte(0), byte(2), byte(4)) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => [255; 3],
    }
}

/// The style a record's tag picks among `n` styles.
pub fn style_of(tag: u32, n: usize) -> usize {
    match tag as usize {
        t if (1..=n).contains(&t) => t - 1,
        _ => 0,
    }
}

/// The records of a line file that hold in `year`: all of them, not the
/// 255 that [`Timeline::active`] keeps for the ID raster.
pub fn shown(t: &Timeline, year: i64) -> Vec<usize> {
    t.holding(year)
}

/// The lines of the active records grouped by style (`n` groups, some
/// maybe empty), each line once.
pub fn by_style(t: &Timeline, active: &[usize], n: usize) -> Vec<Vec<Shape>> {
    let mut out: Vec<Vec<Shape>> = (0..n.max(1)).map(|_| Vec::new()).collect();
    for (tag, line) in t.active_lines(active) {
        out[style_of(tag, n)].push(line);
    }
    out
}

/// How many styles of each dataset get an overlay class: in order, until
/// [`MAX_LINE_CLASSES`] are taken.
pub fn class_budget(style_counts: &[usize]) -> Vec<usize> {
    let mut left = MAX_LINE_CLASSES;
    style_counts
        .iter()
        .map(|&n| {
            let take = n.min(left);
            left -= take;
            take
        })
        .collect()
}

/// The legend rows of a dataset: (color, label) per style.
pub fn legend(e: &Entry) -> Vec<(&'static str, String)> {
    e.styles
        .iter()
        .map(|s| (s.color, s.label.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::decode;

    const LINES: &[u8] = include_bytes!("../scripts/testdata/tiny_lines.bin");

    #[test]
    fn colors_parse() {
        assert_eq!(rgb("#d6a35c"), [0xd6, 0xa3, 0x5c]);
        assert_eq!(rgb("#FFFFFF"), [255, 255, 255]);
        assert_eq!(rgb("d6a35c"), [255; 3]);
        assert_eq!(rgb("#d6a35"), [255; 3]);
        assert_eq!(rgb("#zzzzzz"), [255; 3]);
        assert_eq!(rgb("#ééé"), [255; 3]);
    }

    #[test]
    fn tags_pick_styles() {
        assert_eq!(style_of(1, 3), 0);
        assert_eq!(style_of(3, 3), 2);
        assert_eq!(style_of(0, 3), 0, "untagged");
        assert_eq!(style_of(4, 3), 0, "unknown");
        assert_eq!(style_of(u32::MAX, 3), 0);
        assert_eq!(style_of(1, 0), 0);
    }

    #[test]
    fn lines_group_by_style() {
        let t = decode(LINES).unwrap();
        // Year 1: the Via Appia (tag 1) and the seam road (tag 2, which
        // shares the Via Appia's line: that comes once, with tag 1).
        let groups = by_style(&t, &t.active(1), 2);
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1]);
        assert!(groups.iter().flatten().all(|s| !s.closed));
        // With one style everything is in it.
        let one = by_style(&t, &t.active(1), 1);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].len(), 2);
        // No active records, no lines; zero styles still give one group.
        assert!(by_style(&t, &[], 0).iter().all(Vec::is_empty));
        // The groups build segments, seam included.
        let levels = crate::lines::build_levels(&groups[1]);
        assert!(levels.segment_count(0) >= 2);
    }

    #[test]
    fn classes_run_out_in_catalog_order() {
        let styles: usize = CATALOG.iter().map(|e| e.styles.len()).sum();
        assert!(
            styles <= MAX_LINE_CLASSES,
            "every dataset can be on at once"
        );
        assert_eq!(class_budget(&[3, 2]), [3, 2]);
        assert_eq!(
            class_budget(&[5, MAX_LINE_CLASSES, 5]),
            [5, MAX_LINE_CLASSES - 5, 0],
            "the first datasets win"
        );
        assert!(class_budget(&[]).is_empty());
    }

    #[test]
    fn catalog_files_are_lines_with_a_style_per_tag() {
        for e in CATALOG {
            let path = format!("{}/assets/data/{}", env!("CARGO_MANIFEST_DIR"), e.file);
            let t = decode(&std::fs::read(&path).expect("catalog file in assets/data")).unwrap();
            assert_eq!(t.kind, crate::history::Kind::Lines, "{}", e.id);
            assert!(!t.records.is_empty());
            // Every segment of the year, past the ID raster's 255 (a bug
            // once drew only the first 255 roads).
            let year = t.records[0].from;
            let all = t
                .records
                .iter()
                .filter(|r| r.from <= year && year <= r.to)
                .count();
            assert_eq!(shown(&t, year).len(), all, "{}", e.id);
            let lines: usize = by_style(&t, &shown(&t, year), e.styles.len())
                .iter()
                .map(Vec::len)
                .sum();
            assert!(
                lines >= all.min(t.rings.len()) / 2,
                "{}: {lines} lines",
                e.id
            );
            for r in &t.records {
                assert!(
                    (1..=e.styles.len() as u32).contains(&r.tag),
                    "{}: tag {}",
                    e.id,
                    r.tag
                );
            }
        }
    }

    #[test]
    fn catalog_is_well_formed() {
        for (i, e) in CATALOG.iter().enumerate() {
            assert!(!e.styles.is_empty(), "{}", e.id);
            assert!(e.id.chars().all(|c| c.is_ascii_alphanumeric()));
            assert!(CATALOG[..i].iter().all(|o| o.id != e.id));
            for s in e.styles {
                assert_ne!(rgb(s.color), [255; 3], "{}: {}", e.id, s.color);
                assert!(s.width > 0.0 && s.width <= 6.0);
            }
        }
    }
}
