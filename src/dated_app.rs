//! The dated points' and lines' part of the app (`&points=`, `&lines=`):
//! the year panel's Points menu, loading each dataset of `dated::CATALOG`
//! and `dated_lines::CATALOG` when it is first switched on, the dots and
//! names for the year, the overlay lines (the renderer's line classes), the
//! legend, hovering, search entries and credits. Both show only with the
//! historical borders; the datasets switched on are kept when the borders
//! close, and come back with them. The data and the per-year work are in
//! `dated.rs` and `dated_lines.rs` (browser-free).

use crate::dated::{self, Dataset, Mark, CATALOG};
use crate::dated_lines;
use crate::history::{self, Timeline};
use crate::stars::Rect;
use crate::{data, element, listen, App};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, HtmlElement, KeyboardEvent, MouseEvent};

/// One catalog dataset.
#[derive(Default)]
struct Slot {
    on: bool,
    data: Option<Rc<Dataset>>,
    requested: bool,
    /// The year of `active` and its points.
    active: Option<(i64, Rc<Vec<usize>>)>,
}

/// One dated lines dataset.
#[derive(Default)]
struct LineSlot {
    on: bool,
    data: Option<Rc<Timeline>>,
    requested: bool,
}

/// What the overlay lines were last built for: the year and the shown
/// datasets (catalog index, loaded), then their active records.
#[derive(Clone, Default, PartialEq)]
struct LinesKey {
    year: i64,
    shown: Vec<usize>,
}

/// What the dated points and lines keep: one slot per catalog entry.
pub struct DatedState {
    slots: Vec<Slot>,
    lines: Vec<LineSlot>,
    lines_key: Option<LinesKey>,
    /// The active records of each shown line dataset, as uploaded.
    lines_applied: Vec<(usize, Vec<usize>)>,
    /// The points on screen last frame (`Mark::set` is the catalog index).
    marks: Vec<Mark>,
    button: HtmlElement,
    menu: HtmlElement,
    /// The menu's toggles, by catalog index.
    toggles: Vec<HtmlElement>,
    /// The line datasets' toggles, by `dated_lines::CATALOG` index.
    line_toggles: Vec<HtmlElement>,
}

impl DatedState {
    /// Build the menu's toggles from the catalog. With an empty catalog the
    /// Points button stays hidden.
    pub fn new(doc: &Document) -> Result<DatedState, JsValue> {
        let button: HtmlElement = element(doc, "year-points")?;
        let menu: HtmlElement = element(doc, "points-menu")?;
        let toggle = |title: &str, attr: &str, id: &str| -> Result<HtmlElement, JsValue> {
            let b: HtmlElement = doc.create_element("button")?.dyn_into()?;
            b.set_text_content(Some(title));
            b.set_attribute("aria-pressed", "false")?;
            b.set_attribute(attr, id)?;
            menu.append_child(&b)?;
            Ok(b)
        };
        let toggles = CATALOG
            .iter()
            .map(|e| toggle(e.title, "data-points", e.id))
            .collect::<Result<Vec<_>, _>>()?;
        let line_toggles = dated_lines::CATALOG
            .iter()
            .map(|e| toggle(e.title, "data-lines", e.id))
            .collect::<Result<Vec<_>, _>>()?;
        button.set_hidden(CATALOG.is_empty() && dated_lines::CATALOG.is_empty());
        Ok(DatedState {
            slots: CATALOG.iter().map(|_| Slot::default()).collect(),
            lines: dated_lines::CATALOG
                .iter()
                .map(|_| LineSlot::default())
                .collect(),
            lines_key: None,
            lines_applied: Vec::new(),
            marks: Vec::new(),
            button,
            menu,
            toggles,
            line_toggles,
        })
    }

    /// The ids of the datasets switched on, in catalog order.
    pub fn on_ids(&self) -> Vec<&'static str> {
        CATALOG
            .iter()
            .zip(&self.slots)
            .filter(|(_, s)| s.on)
            .map(|(e, _)| e.id)
            .collect()
    }

    /// The ids of the line datasets switched on, in catalog order.
    pub fn line_ids(&self) -> Vec<&'static str> {
        dated_lines::CATALOG
            .iter()
            .zip(&self.lines)
            .filter(|(_, s)| s.on)
            .map(|(e, _)| e.id)
            .collect()
    }

    fn any_on(&self) -> bool {
        self.slots.iter().any(|s| s.on) || self.lines.iter().any(|s| s.on)
    }

    fn show_any_on(&self) {
        let any = self.any_on();
        let _ = self
            .button
            .set_attribute("aria-pressed", if any { "true" } else { "false" });
    }

    fn set_menu(&self, open: bool) {
        self.menu.set_hidden(!open);
        let _ = self
            .button
            .set_attribute("aria-expanded", if open { "true" } else { "false" });
        if open {
            if let Some(first) = self.toggles.first() {
                let _ = first.focus();
            }
        }
    }
}

impl App {
    /// Switch catalog dataset `k` on or off.
    pub(crate) fn set_dated(&mut self, k: usize, on: bool) {
        let Some(slot) = self.dated.slots.get_mut(k) else {
            return;
        };
        slot.on = on;
        if let Some(b) = self.dated.toggles.get(k) {
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
        self.dated.show_any_on();
        if on {
            self.load_dated(k);
        }
        self.sync_legend();
        self.credits_for_layer();
        self.redraw.mark_render();
        self.redraw.mark_hud();
        self.hash_stale = true;
    }

    /// Switch line dataset `k` on or off.
    pub(crate) fn set_dated_line(&mut self, k: usize, on: bool) {
        let Some(slot) = self.dated.lines.get_mut(k) else {
            return;
        };
        slot.on = on;
        if let Some(b) = self.dated.line_toggles.get(k) {
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
        self.dated.show_any_on();
        if on {
            self.load_dated_line(k);
        }
        self.sync_legend();
        self.credits_for_layer();
        self.redraw.mark_render();
        self.hash_stale = true;
    }

    /// Switch on exactly the catalog datasets named in a URL hash.
    pub(crate) fn set_dated_from_hash(&mut self, hash: &str) {
        let wanted = dated::parse_ids(hash, "points");
        for (k, e) in CATALOG.iter().enumerate() {
            let on = wanted.iter().any(|w| w == e.id);
            if on != self.dated.slots[k].on {
                self.set_dated(k, on);
            }
        }
        let wanted = dated::parse_ids(hash, "lines");
        for (k, e) in dated_lines::CATALOG.iter().enumerate() {
            let on = wanted.iter().any(|w| w == e.id);
            if on != self.dated.lines[k].on {
                self.set_dated_line(k, on);
            }
        }
    }

    /// `&points=…&lines=…` while the historical borders show.
    pub(crate) fn dated_hash(&self) -> String {
        if !self.history.on {
            return String::new();
        }
        dated::format_ids("points", &self.dated.on_ids())
            + &dated::format_ids("lines", &self.dated.line_ids())
    }

    /// The credits of the datasets on screen.
    pub(crate) fn dated_credits(&self) -> Vec<&'static crate::credits::Credit> {
        if !self.history.on {
            return Vec::new();
        }
        let points = CATALOG
            .iter()
            .zip(&self.dated.slots)
            .filter(|(_, s)| s.on)
            .map(|(e, _)| e.credit);
        let lines = dated_lines::CATALOG
            .iter()
            .zip(&self.dated.lines)
            .filter(|(_, s)| s.on)
            .map(|(e, _)| e.credit);
        let mut out: Vec<&'static crate::credits::Credit> = Vec::new();
        for c in points.chain(lines) {
            if !out.iter().any(|o| o.id == c.id) {
                out.push(c);
            }
        }
        out
    }

    /// The legend of the loaded datasets on screen: their categories, each
    /// named "Dataset: category" when more than one dataset is on.
    pub(crate) fn dated_legend(&self) -> Option<(String, Vec<(&'static str, String)>)> {
        if !self.history.on {
            return None;
        }
        // (title, rows) of each loaded dataset on screen.
        let points = CATALOG
            .iter()
            .zip(&self.dated.slots)
            .filter(|(_, s)| s.on)
            .filter_map(|(e, s)| {
                let d = s.data.as_ref()?;
                Some((d.title.clone(), d.legend(e.colors)))
            });
        let lines = dated_lines::CATALOG
            .iter()
            .zip(&self.dated.lines)
            .filter(|(_, s)| s.on && s.data.is_some())
            .map(|(e, _)| (e.title.to_string(), dated_lines::legend(e)));
        let shown: Vec<(String, Vec<(&'static str, String)>)> = points.chain(lines).collect();
        match shown.as_slice() {
            [] => None,
            [(title, rows)] => Some((title.clone(), rows.clone())),
            _ => Some((
                "Points and lines".to_string(),
                shown
                    .iter()
                    .flat_map(|(title, rows)| {
                        rows.iter()
                            .map(move |(c, label)| (*c, format!("{title}: {label}")))
                    })
                    .collect(),
            )),
        }
    }

    fn load_dated(&mut self, k: usize) {
        let (Some(e), Some(slot)) = (CATALOG.get(k), self.dated.slots.get_mut(k)) else {
            return;
        };
        if std::mem::replace(&mut slot.requested, true) {
            return;
        }
        let Some(app) = self.me.upgrade() else { return };
        wasm_bindgen_futures::spawn_local(async move {
            let parsed = match data::fetch(e.file).await {
                Ok(bytes) => String::from_utf8(bytes)
                    .map_err(|err| JsValue::from_str(&err.to_string()))
                    .and_then(|t| dated::parse(&t).map_err(JsValue::from)),
                Err(err) => Err(err),
            };
            let mut a = app.borrow_mut();
            match parsed {
                Ok(d) => {
                    if let Some(s) = &a.search {
                        s.add(dated::places(&d));
                    }
                    a.dated.slots[k].data = Some(Rc::new(d));
                    a.sync_legend();
                    a.redraw.mark_render();
                    a.set_globe_attr("data-points", e.id);
                }
                Err(err) => {
                    a.dated.slots[k].requested = false;
                    web_sys::console::error_1(&err);
                }
            }
        });
    }

    fn load_dated_line(&mut self, k: usize) {
        let (Some(e), Some(slot)) = (dated_lines::CATALOG.get(k), self.dated.lines.get_mut(k))
        else {
            return;
        };
        if std::mem::replace(&mut slot.requested, true) {
            return;
        }
        let Some(app) = self.me.upgrade() else { return };
        wasm_bindgen_futures::spawn_local(async move {
            let parsed = match data::fetch(e.file).await {
                Ok(bytes) => history::decode(&bytes)
                    .and_then(|t| match t.kind {
                        history::Kind::Lines => Ok(t),
                        history::Kind::Rings => Err(format!("{}: not a file of lines", e.file)),
                    })
                    .map_err(JsValue::from),
                Err(err) => Err(err),
            };
            let mut a = app.borrow_mut();
            match parsed {
                Ok(t) => {
                    a.dated.lines[k].data = Some(Rc::new(t));
                    a.sync_legend();
                    a.redraw.mark_render();
                    a.set_globe_attr("data-lines", e.id);
                }
                Err(err) => {
                    a.dated.lines[k].requested = false;
                    web_sys::console::error_1(&err);
                }
            }
        });
    }

    /// Bring the overlay lines up to date for the year and the datasets
    /// shown, before the frame draws. Rebuilds the line levels only when
    /// the shown records change.
    pub(crate) fn dated_lines_frame(&mut self) {
        let year = self.history.year;
        let shown: Vec<usize> = if self.history.on {
            (0..self.dated.lines.len())
                .filter(|&k| self.dated.lines[k].on && self.dated.lines[k].data.is_some())
                .collect()
        } else {
            Vec::new()
        };
        let key = LinesKey { year, shown };
        if self.dated.lines_key.as_ref() == Some(&key) {
            return;
        }
        let actives: Vec<(usize, Vec<usize>)> = key
            .shown
            .iter()
            .filter_map(|&k| {
                Some((
                    k,
                    dated_lines::shown(self.dated.lines[k].data.as_ref()?, year),
                ))
            })
            .collect();
        self.dated.lines_key = Some(key);
        if actives == self.dated.lines_applied {
            return;
        }
        let counts: Vec<usize> = actives
            .iter()
            .map(|(k, _)| dated_lines::CATALOG[*k].styles.len())
            .collect();
        let budget = dated_lines::class_budget(&counts);
        let mut classes = Vec::new();
        for ((k, active), take) in actives.iter().zip(budget) {
            let (Some(t), e) = (self.dated.lines[*k].data.clone(), &dated_lines::CATALOG[*k])
            else {
                continue;
            };
            let groups = dated_lines::by_style(&t, active, e.styles.len());
            for (style, shapes) in e.styles.iter().zip(groups).take(take) {
                classes.push(crate::render::LineClass {
                    levels: Rc::new(crate::lines::build_levels(&shapes)),
                    color: dated_lines::rgb(style.color),
                    width: style.width,
                });
            }
        }
        if let Err(err) = self.renderer.set_line_classes(&classes) {
            web_sys::console::error_1(&err);
        }
        self.dated.lines_applied = actives;
        self.redraw.mark_render();
    }

    /// The dots and names to draw this frame, clear of the names in
    /// `avoid`; remembers the dots for hovering.
    pub(crate) fn dated_marks(&mut self, avoid: &[Rect]) -> Option<crate::overlay::PointMarks> {
        self.dated.marks.clear();
        if !self.history.on {
            return None;
        }
        let year = self.history.year;
        // Each shown dataset with its points for the year (cached by year).
        let mut shown: Vec<(usize, Rc<Dataset>, Rc<Vec<usize>>)> = Vec::new();
        for (k, slot) in self.dated.slots.iter_mut().enumerate() {
            let (true, Some(d)) = (slot.on, slot.data.clone()) else {
                continue;
            };
            let active = match &slot.active {
                Some((y, a)) if *y == year => a.clone(),
                _ => {
                    let a = Rc::new(d.active(year));
                    slot.active = Some((year, a.clone()));
                    a
                }
            };
            shown.push((k, d, active));
        }
        if shown.is_empty() {
            return None;
        }
        let sets: Vec<(&Dataset, &[usize])> = shown
            .iter()
            .map(|(_, d, a)| (d.as_ref(), a.as_slice()))
            .collect();
        let mut marks = dated::screen_marks(&self.camera, &sets);
        let name = |m: &Mark| sets[m.set].0.points[m.dot.index].name.clone();
        let names = dated::place_names(&self.camera, &marks, name, avoid);
        let out = crate::overlay::PointMarks {
            // Biggest first, so draw in reverse: small dots on top.
            dots: marks
                .iter()
                .rev()
                .map(|m| {
                    let (k, d, _) = &shown[m.set];
                    let color = d.color(CATALOG[*k].colors, m.dot.index);
                    (m.dot.x, m.dot.y, m.r, color)
                })
                .collect(),
            names: names
                .into_iter()
                .map(|(i, x, y)| (x, y, name(&marks[i])))
                .collect(),
        };
        // Remember them by catalog index.
        for m in &mut marks {
            m.set = shown[m.set].0;
        }
        self.dated.marks = marks;
        Some(out)
    }

    /// HUD text for the dated point under the cursor, if any.
    pub(crate) fn dated_at(&self, x: f64, y: f64) -> Option<String> {
        if !self.history.on {
            return None;
        }
        let m = dated::nearest(&self.dated.marks, x, y)?;
        let d = self.dated.slots.get(m.set)?.data.as_ref()?;
        Some(d.describe(m.dot.index))
    }
}

/// The Points button and menu.
pub fn wire(app: &Rc<RefCell<App>>) -> Result<(), JsValue> {
    let (button, menu, toggles, line_toggles) = {
        let a = app.borrow();
        (
            a.dated.button.clone(),
            a.dated.menu.clone(),
            a.dated.toggles.clone(),
            a.dated.line_toggles.clone(),
        )
    };
    for (k, b) in line_toggles.into_iter().enumerate() {
        let app = app.clone();
        listen(b.as_ref(), "click", true, move |_: MouseEvent| {
            let mut a = app.borrow_mut();
            let on = !a.dated.lines[k].on;
            a.set_dated_line(k, on);
        })?;
    }
    {
        let app = app.clone();
        listen(button.as_ref(), "click", true, move |_: MouseEvent| {
            let a = app.borrow();
            let open = a.dated.menu.hidden();
            a.dated.set_menu(open);
        })?;
    }
    for (k, b) in toggles.into_iter().enumerate() {
        let app = app.clone();
        listen(b.as_ref(), "click", true, move |_: MouseEvent| {
            let mut a = app.borrow_mut();
            let on = !a.dated.slots[k].on;
            a.set_dated(k, on);
        })?;
    }
    // Escape closes the menu and gives the focus back to its button.
    let app = app.clone();
    listen(menu.as_ref(), "keydown", false, move |e: KeyboardEvent| {
        if e.key() == "Escape" {
            e.stop_propagation();
            let a = app.borrow();
            a.dated.set_menu(false);
            let _ = a.dated.button.focus();
        }
    })
}
