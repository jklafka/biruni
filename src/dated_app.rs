//! The dated points' part of the app (`&points=`): the year panel's Points
//! menu, loading each dataset of `dated::CATALOG` when it is first switched
//! on, the dots and names for the year, the legend, hovering, search
//! entries and credits. The points show only with the historical borders;
//! the datasets switched on are kept when the borders close, and come back
//! with them. The data and the per-year work are in `dated.rs`
//! (browser-free).

use crate::dated::{self, Dataset, Mark, CATALOG};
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

/// What the dated points keep: one slot per `CATALOG` entry.
pub struct DatedState {
    slots: Vec<Slot>,
    /// The points on screen last frame (`Mark::set` is the catalog index).
    marks: Vec<Mark>,
    button: HtmlElement,
    menu: HtmlElement,
    /// The menu's toggles, by catalog index.
    toggles: Vec<HtmlElement>,
}

impl DatedState {
    /// Build the menu's toggles from the catalog. With an empty catalog the
    /// Points button stays hidden.
    pub fn new(doc: &Document) -> Result<DatedState, JsValue> {
        let button: HtmlElement = element(doc, "year-points")?;
        let menu: HtmlElement = element(doc, "points-menu")?;
        let mut toggles = Vec::new();
        for e in CATALOG {
            let b: HtmlElement = doc.create_element("button")?.dyn_into()?;
            b.set_text_content(Some(e.title));
            b.set_attribute("aria-pressed", "false")?;
            b.set_attribute("data-points", e.id)?;
            menu.append_child(&b)?;
            toggles.push(b);
        }
        button.set_hidden(CATALOG.is_empty());
        Ok(DatedState {
            slots: CATALOG.iter().map(|_| Slot::default()).collect(),
            marks: Vec::new(),
            button,
            menu,
            toggles,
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

    fn any_on(&self) -> bool {
        self.slots.iter().any(|s| s.on)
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
        let any = self.dated.any_on();
        let _ = self
            .dated
            .button
            .set_attribute("aria-pressed", if any { "true" } else { "false" });
        if on {
            self.load_dated(k);
        }
        self.sync_legend();
        self.credits_for_layer();
        self.redraw.mark_render();
        self.redraw.mark_hud();
        self.hash_stale = true;
    }

    /// Switch on exactly the catalog datasets named in a URL hash.
    pub(crate) fn set_dated_from_hash(&mut self, hash: &str) {
        let wanted = dated::parse_hash(hash);
        for (k, e) in CATALOG.iter().enumerate() {
            let on = wanted.iter().any(|w| w == e.id);
            if on != self.dated.slots[k].on {
                self.set_dated(k, on);
            }
        }
    }

    /// `&points=…` while the historical borders show.
    pub(crate) fn dated_hash(&self) -> String {
        if !self.history.on {
            return String::new();
        }
        dated::format_hash(&self.dated.on_ids())
    }

    /// The credits of the datasets on screen.
    pub(crate) fn dated_credits(&self) -> Vec<&'static crate::credits::Credit> {
        if !self.history.on {
            return Vec::new();
        }
        CATALOG
            .iter()
            .zip(&self.dated.slots)
            .filter(|(_, s)| s.on)
            .map(|(e, _)| e.credit)
            .collect()
    }

    /// The legend of the loaded datasets on screen: their categories, each
    /// named "Dataset: category" when more than one dataset is on.
    pub(crate) fn dated_legend(&self) -> Option<(String, Vec<(&'static str, String)>)> {
        if !self.history.on {
            return None;
        }
        let shown: Vec<(&dated::Entry, Rc<Dataset>)> = CATALOG
            .iter()
            .zip(&self.dated.slots)
            .filter(|(_, s)| s.on)
            .filter_map(|(e, s)| Some((e, s.data.clone()?)))
            .collect();
        match shown.as_slice() {
            [] => None,
            [(e, d)] => Some((d.title.clone(), d.legend(e.colors))),
            _ => Some((
                "Points".to_string(),
                shown
                    .iter()
                    .flat_map(|(e, d)| {
                        d.legend(e.colors)
                            .into_iter()
                            .map(|(c, label)| (c, format!("{}: {label}", d.title)))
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
    let (button, menu, toggles) = {
        let a = app.borrow();
        (
            a.dated.button.clone(),
            a.dated.menu.clone(),
            a.dated.toggles.clone(),
        )
    };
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
