//! Data credits: the datasets behind what is on screen, with their license.
//!
//! Browser-free. `DATA_LICENSES.md` is the full record; this table holds the
//! part the app shows. A test checks that every dataset in that file's "In
//! use" table has an entry here.

use crate::view::Layer;

pub struct Credit {
    pub id: &'static str,
    pub name: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    pub source_url: &'static str,
    /// What the data is used for, and the credit line it asks for.
    pub text: &'static str,
}

pub const NATURAL_EARTH: Credit = Credit {
    id: "natural-earth",
    name: "Natural Earth",
    license: "Public domain",
    license_url: "https://www.naturalearthdata.com/about/terms-of-use/",
    source_url: "https://www.naturalearthdata.com/",
    text: "Coastlines, borders, countries, places, labels, country statistics and the terrain relief. Made with Natural Earth.",
};

pub const BLUE_MARBLE: Credit = Credit {
    id: "nasa-bmng",
    name: "NASA Blue Marble: Next Generation",
    license: "US government work (NASA media guidelines)",
    license_url: "https://www.nasa.gov/nasa-brand-center/images-and-media/",
    source_url: "https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/base-topography-bathymetry",
    text: "Satellite imagery, with GEBCO bathymetry. NASA Earth Observatory.",
};

pub const BLACK_MARBLE: Credit = Credit {
    id: "nasa-black-marble",
    name: "NASA Earth at Night (Black Marble)",
    license: "US government work (NASA media guidelines)",
    license_url: "https://www.nasa.gov/nasa-brand-center/images-and-media/",
    source_url: "https://science.nasa.gov/earth/earth-observatory/earth-at-night/maps/",
    text: "Night lights, 2016. NASA Earth Observatory images by Joshua Stevens, using Suomi NPP VIIRS data from Miguel Román, NASA's Goddard Space Flight Center.",
};

pub const GHS_POP: Credit = Credit {
    id: "ghs-pop",
    name: "GHS-POP R2023A (Global Human Settlement Layer)",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://human-settlement.emergency.copernicus.eu/ghs_pop2023.php",
    text: "Population density, 2020, from the GHS population grid (30 arc-seconds), summed onto a 10 km grid. Schiavina, M., Freire, S., Carioli, A., MacManus, K. (2023): GHS-POP R2023A, European Commission, Joint Research Centre.",
};

pub const HYG: Credit = Credit {
    id: "hyg",
    name: "HYG star database",
    license: "CC BY-SA 4.0",
    license_url: "https://creativecommons.org/licenses/by-sa/4.0/",
    source_url: "https://codeberg.org/astronexus/hyg",
    text: "Stars of the sky view (positions, brightness, colors, names), v4.4 by David Nash (astronexus). Our converted star file is offered under the same license.",
};

pub const STELLARIUM: Credit = Credit {
    id: "stellarium-skycultures",
    name: "Stellarium sky cultures (western)",
    license: "CC BY-SA",
    license_url: "https://creativecommons.org/licenses/by-sa/4.0/",
    source_url: "https://github.com/Stellarium/stellarium-skycultures",
    text: "Constellation figures and names of the sky view. Our converted figure file (with HYG positions) is offered under CC BY-SA 4.0.",
};

/// Every dataset the app can show.
pub const DEEP_STAR_MAPS: Credit = Credit {
    id: "nasa-svs-deep-star-maps",
    name: "NASA SVS Deep Star Maps 2020",
    license: "US government work (NASA media guidelines)",
    license_url: "https://www.nasa.gov/nasa-brand-center/images-and-media/",
    source_url: "https://svs.gsfc.nasa.gov/4851",
    text: "The Milky Way of the sky view. NASA/Goddard Space Flight Center Scientific Visualization Studio. Gaia DR2: ESA/Gaia/DPAC.",
};

pub const DSS: Credit = Credit {
    id: "dss",
    name: "Digitized Sky Survey (DSS2, color)",
    license: "CC BY-NC-SA (non-commercial)",
    license_url: "https://archive.stsci.edu/dss/copyright.html",
    source_url: "https://archive.stsci.edu/dss/",
    text: "The deep-sky survey of the sky view. Digitized Sky Survey - STScI/NASA; colored and HiPS by CDS (CNRS/Unistra); tiles served by ESA ESASky and NASA/IPAC IRSA. Plates: POSS-II (Caltech), UK Schmidt (UK SERC/PPARC, Anglo-Australian Observatory).",
};

pub const JPL_HORIZONS: Credit = Credit {
    id: "jpl-horizons",
    name: "NASA/JPL Horizons and Small-Body Database",
    license: "US government service (no license published)",
    license_url: "https://ssd.jpl.nasa.gov/horizons/manual.html",
    source_url: "https://ssd-api.jpl.nasa.gov/doc/horizons.html",
    text: "Spacecraft positions and the orbits of dwarf planets, asteroids and comets in the solar system view, refreshed weekly. NASA/JPL Solar System Dynamics.",
};

pub const PLANET_MAPS: Credit = Credit {
    id: "nasa-planetary-maps",
    name: "NASA and USGS planetary maps",
    license: "US government works (NASA media guidelines, USGS public domain)",
    license_url: "https://www.nasa.gov/nasa-brand-center/images-and-media/",
    source_url: "https://svs.gsfc.nasa.gov/4720",
    text: "Surfaces of the Moon, Mars, Mercury and Jupiter in the solar system view. Moon: NASA/GSFC Scientific Visualization Studio, CGI Moon Kit (LRO). Mars: USGS Astrogeology and NASA, Viking MDIM 2.1. Mercury: NASA/JHUAPL/Carnegie Institution of Washington (MESSENGER). Jupiter: NASA/JPL/Space Science Institute (Cassini).",
};

pub const CLIOPATRIA: Credit = Credit {
    id: "cliopatria",
    name: "Cliopatria (Seshat Global History Databank)",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://github.com/Seshat-Global-History-Databank/cliopatria",
    text: "Historical borders, 3400 BCE to 2024: polities from Cliopatria v0.2.1 (Bennett et al. 2025, Scientific Data), simplified and recolored. These maps are one version of the territory past polities held; borders, names and dates are often uncertain.",
};

pub const SESHAT: Credit = Credit {
    id: "seshat",
    name: "Seshat Global History Databank (Polaris 2026)",
    license: "CC BY-NC-SA 4.0 (non-commercial, share-alike)",
    license_url: "https://creativecommons.org/licenses/by-nc-sa/4.0/",
    source_url: "https://github.com/Seshat-Global-History-Databank/build_polaris_dataset",
    text: "The languages and language families of past polities, for the historical borders colored by language family. Seshat Global History Databank (Turchin et al.), Polaris 2026 release, joined to Cliopatria polities. Seshat codes the main languages of a polity's government and elite, not every language spoken there, and has no values for most polities after about 1900.",
};

pub const WIKIDATA: Credit = Credit {
    id: "wikidata",
    name: "Wikidata",
    license: "CC0 1.0 (public domain)",
    license_url: "https://creativecommons.org/publicdomain/zero/1.0/",
    source_url: "https://www.wikidata.org",
    text: "Official languages of past and present polities (property P37, or P2936 when there is none), for the historical borders colored by language family where Seshat has no data; matched through the Wikidata items Cliopatria names. Snapshot of 2026-11-22.",
};

pub const CLIWOC: Credit = Credit {
    id: "cliwoc",
    name: "CLIWOC ship logbooks",
    license: "CC BY 3.0 (CLIWOC 2.1), CC BY 4.0 (CLIWOC Slim)",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://doi.org/10.6084/m9.figshare.11941224.v1",
    text: "Ship tracks on the historical map: daily noon positions from Dutch, British, Spanish, French and other logbooks, 1662 to 1855, of the Climatological Database for the World's Oceans (CLIWOC 2.1, García-Herrera et al., doi:10.1594/PANGAEA.743343, CC BY 3.0), as packed in CLIWOC Slim and Routes (figshare, CC BY 4.0). Split into voyages, simplified; each stays up four years after it ends.",
};

pub const AWMC: Credit = Credit {
    id: "awmc",
    name: "Ancient World Mapping Center",
    license: "ODbL 1.0",
    license_url: "https://opendatacommons.org/licenses/odbl/1-0/",
    source_url: "https://github.com/AWMC/geodata",
    text: "Aqueducts, canals and walls, and the borders of Roman provinces in 200 CE and after Diocletian, on the historical map: Ancient World Mapping Center, University of North Carolina at Chapel Hill, geodata (2024). Dated by the Barrington Atlas periods AWMC marks; simplified to about 450 m. Kept in their own files under the database's share-alike license.",
};

pub const ITINERE: Credit = Credit {
    id: "itinere",
    name: "Itiner-e",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://doi.org/10.5281/zenodo.17122148",
    text: "Roman roads on the historical map: Itiner-e, the digital atlas of ancient roads (static version 2024; de Soto, Pažout, Brughmans et al. 2025, Scientific Data 12:1731). Simplified to about 450 m; undated roads are shown from 50 to 400 CE.",
};

pub const REBA_CITIES: Credit = Credit {
    id: "reba2016",
    name: "Historical urban populations (Reba, Reitsma and Seto 2016)",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://doi.org/10.1038/sdata.2016.34",
    text: "Cities and their populations on the historical map: Reba, M., Reitsma, F. and Seto, K. C., Spatializing 6,000 years of global urbanization from 3700 BC to AD 2000, Scientific Data 3:160034 (2016), geocoding the estimates of Tertius Chandler (Four Thousand Years of Urban Growth, 1987) and George Modelski (World Cities: -3000 to 2000, 2003). A city is shown from each estimate until its next one (at most 300 years later) or for 50 years.",
};

pub const PLEIADES: Credit = Credit {
    id: "pleiades",
    name: "Pleiades",
    license: "CC BY 3.0",
    license_url: "https://creativecommons.org/licenses/by/3.0/",
    source_url: "https://pleiades.stoa.org",
    text: "Ancient places on the historical map: Pleiades, a gazetteer of past places, by the Institute for the Study of the Ancient World (NYU) and its contributors (GIS data, release 4.1, 2025). Places, their types and the years of their locations and names; modern names and regions left out.",
};

pub const P3K14C: Credit = Credit {
    id: "p3k14c",
    name: "p3k14c radiocarbon dates",
    license: "CC0 1.0",
    license_url: "https://creativecommons.org/publicdomain/zero/1.0/",
    source_url: "https://doi.org/10.1038/s41597-022-01118-7",
    text: "Radiocarbon-dated sites on the historical map: p3k14c, a synthetic global database of archaeological radiocarbon dates (Bird et al. 2022, Scientific Data 9:27; R package release 2025.07, public data with North American locations blurred). Calibrated with IntCal20 (Reimer et al. 2020, Radiocarbon 62) at 2 sigma.",
};

pub const LAOUENAN_PEOPLE: Credit = Credit {
    id: "laouenan2022",
    name: "A Brief History of Human Time (notable people)",
    license: "CC BY-NC-SA 4.0",
    license_url: "https://creativecommons.org/licenses/by-nc-sa/4.0/",
    source_url: "https://doi.org/10.21410/7E4/RDAG3O",
    text: "Notable people at their birthplaces on the historical map: Laouenan, M., Bhargava, P., Eyméoud, J.-B., Gergaud, O., Plique, G. and Wasmer, E., A cross-verified database of notable people, 3500BC-2018AD, Scientific Data 9:290 (2022), cross-verified dataset v2. The most visible people of each century of birth; birthplaces are unverified. Kept in its own file under its share-alike license.",
};

pub const DARMC_SHIPWRECKS: Credit = Credit {
    id: "darmc-shipwrecks",
    name: "DARMC shipwrecks",
    license: "CC0 1.0 (public domain)",
    license_url: "https://creativecommons.org/publicdomain/zero/1.0/",
    source_url: "https://doi.org/10.7910/DVN/WG4E6Y",
    text: "Ancient and medieval shipwrecks on the historical map: McCormick, M. et al., Summary Geodatabase of Shipwrecks AD 1-1500, Status 2013, Digital Atlas of Roman and Medieval Civilizations (DARMC), Harvard University; after A. J. Parker 1992 and later publications. Each wreck shows across its date range; undated wrecks are left out.",
};

pub const WIKIDATA_EVENTS: Credit = Credit {
    id: "wikidata-events",
    name: "Wikidata: battles, sieges and treaties",
    license: "CC0 1.0 (public domain)",
    license_url: "https://creativecommons.org/publicdomain/zero/1.0/",
    source_url: "https://www.wikidata.org/wiki/Q178561",
    text: "Battles, sieges and treaties on the historical map: Wikidata items of those classes with a date to the year or better (P585, P580, P582) and coordinates of their own or of their location (P625, P276), fetched through QLever's copy of Wikidata. Snapshot of 2026-12-02.",
};

pub const NOAA_HAZARDS: Credit = Credit {
    id: "noaa-ncei-hazards",
    name: "NOAA NCEI natural hazards databases",
    license: "US government work (public domain)",
    license_url: "https://www.usa.gov/government-copyright",
    source_url: "https://www.ncei.noaa.gov/products/natural-hazards/tsunamis-earthquakes-volcanoes",
    text: "Earthquakes, volcanic eruptions and tsunamis on the historical map, from the NCEI/WDS Global Significant Earthquake Database (doi:10.7289/V5TD9V7K), Significant Volcanic Eruptions Database (doi:10.7289/V5JW8BSH) and Global Historical Tsunami Database (doi:10.7289/V5PN93H7), NOAA National Centers for Environmental Information. Snapshot of 2026-12-01.",
};

pub const GLOTTOLOG: Credit = Credit {
    id: "glottolog",
    name: "Glottolog 5.4",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://github.com/glottolog/glottolog-cldf",
    text: "Languages, their locations and families. Hammarström, Harald, Robert Forkel, Martin Haspelmath and Sebastian Bank, Glottolog 5.4, Leipzig: Max Planck Institute for Evolutionary Anthropology.",
};

pub const GRAMBANK: Credit = Credit {
    id: "grambank",
    name: "Grambank 1.0.3",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://github.com/grambank/grambank",
    text: "Grammar features of the languages layer's \"Color by\" menu. Skirgård, Hedvig, et al. (2023), Grambank reveals the importance of genealogical constraints on linguistic diversity and highlights the impact of language loss, Science Advances 9(16).",
};

pub const DPLACE: Credit = Credit {
    id: "dplace",
    name: "D-PLACE 3.3 (Ethnographic Atlas)",
    license: "CC BY-NC 4.0 (non-commercial)",
    license_url: "https://creativecommons.org/licenses/by-nc/4.0/",
    source_url: "https://github.com/D-PLACE/dplace-cldf",
    text: "Societies and their coded practices (subsistence, descent, residence, settlement, political levels, class). D-PLACE (Kirby et al. 2016), from the Ethnographic Atlas (Murdock et al.). Each society is coded for one time and place; the dots mark where it was studied.",
};

pub const MERDITH: Credit = Credit {
    id: "merdith2021",
    name: "Merdith et al. (2021) plate model",
    license: "CC BY 4.0",
    license_url: "https://creativecommons.org/licenses/by/4.0/",
    source_url: "https://doi.org/10.5281/zenodo.13635864",
    text: "Deep time: present-day coastlines moved with their plates back to 1000 million years ago. Merdith, A. S., et al. (2021), Extending full-plate tectonic models into deep time, Earth-Science Reviews 214, model v1.2.4 (EarthByte). The shapes are today's coastlines, not past shorelines, and longitudes before about 320 Ma are not constrained.",
};

pub const ALL: [&Credit; 27] = [
    &NATURAL_EARTH,
    &BLUE_MARBLE,
    &BLACK_MARBLE,
    &GHS_POP,
    &HYG,
    &STELLARIUM,
    &DEEP_STAR_MAPS,
    &DSS,
    &JPL_HORIZONS,
    &PLANET_MAPS,
    &CLIOPATRIA,
    &SESHAT,
    &WIKIDATA,
    &GLOTTOLOG,
    &GRAMBANK,
    &DPLACE,
    &MERDITH,
    &ITINERE,
    &CLIWOC,
    &AWMC,
    &NOAA_HAZARDS,
    &REBA_CITIES,
    &PLEIADES,
    &P3K14C,
    &LAOUENAN_PEOPLE,
    &DARMC_SHIPWRECKS,
    &WIKIDATA_EVENTS,
];

/// The credits of the sky view; the survey's only while it is shown.
pub fn sky_credits(survey: bool) -> Vec<&'static Credit> {
    let mut v = vec![&HYG, &STELLARIUM, &DEEP_STAR_MAPS];
    if survey {
        v.push(&DSS);
    }
    v
}

/// The credits of the solar system view: JPL for the spacecraft and small
/// bodies, the stars and the Milky Way behind them (the planets are
/// computed from published elements, not a dataset).
pub fn solar_credits() -> Vec<&'static Credit> {
    vec![
        &JPL_HORIZONS,
        &PLANET_MAPS,
        &BLUE_MARBLE,
        &HYG,
        &DEEP_STAR_MAPS,
    ]
}

/// `base` plus the credits of the overlays that are on (languages,
/// societies).
pub fn with_overlays(
    mut base: Vec<&'static Credit>,
    languages: bool,
    societies: bool,
) -> Vec<&'static Credit> {
    if societies {
        base.insert(0, &DPLACE);
    }
    if languages {
        base.insert(0, &GRAMBANK);
        base.insert(0, &GLOTTOLOG);
    }
    base
}

/// The credits of the deep time view: the plate model (the modern data is
/// not shown).
pub fn paleo_credits() -> Vec<&'static Credit> {
    vec![&MERDITH]
}

/// The credits of the historical borders view: the modern base map and
/// Cliopatria, and Seshat while the polities are colored by language
/// family.
pub fn history_credits(language_families: bool) -> Vec<&'static Credit> {
    if language_families {
        vec![&CLIOPATRIA, &SESHAT, &WIKIDATA, &NATURAL_EARTH]
    } else {
        vec![&CLIOPATRIA, &NATURAL_EARTH]
    }
}

/// The credits that apply while `layer` is shown. Natural Earth is behind
/// every view (map shape, labels, search, statistics, the Terrain layer's
/// relief); each NASA image only shows on its own layer.
pub fn visible_credits(layer: Layer) -> Vec<&'static Credit> {
    ALL.into_iter()
        .filter(|c| c.id != BLUE_MARBLE.id || layer == Layer::Imagery)
        .filter(|c| c.id != BLACK_MARBLE.id || layer == Layer::NightLights)
        .filter(|c| c.id != GHS_POP.id || layer == Layer::Density)
        .filter(|c| !sky_credits(true).iter().any(|s| s.id == c.id))
        // The dated points of the historical map add their own.
        .filter(|c| !crate::dated::CATALOG.iter().any(|e| e.credit.id == c.id))
        .filter(|c| {
            !crate::dated_lines::CATALOG
                .iter()
                .any(|e| e.credit.id == c.id)
        })
        // The solar view's own data (it shares the Blue Marble with the Earth).
        // Optional overlays add their own (see `with_overlays`).
        .filter(|c| {
            ![
                JPL_HORIZONS.id,
                PLANET_MAPS.id,
                CLIOPATRIA.id,
                SESHAT.id,
                WIKIDATA.id,
                GLOTTOLOG.id,
                GRAMBANK.id,
                DPLACE.id,
                MERDITH.id,
            ]
            .contains(&c.id)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layer_credits_natural_earth() {
        for layer in Layer::ALL {
            let ids: Vec<_> = visible_credits(layer).iter().map(|c| c.id).collect();
            assert!(ids.contains(&"natural-earth"), "{layer:?}");
        }
    }

    #[test]
    fn imagery_adds_nasa_and_only_imagery() {
        for layer in Layer::ALL {
            let has = visible_credits(layer)
                .iter()
                .any(|c| c.id == BLUE_MARBLE.id);
            assert_eq!(has, layer == Layer::Imagery, "{layer:?}");
        }
    }

    #[test]
    fn night_lights_add_black_marble_and_only_there() {
        for layer in Layer::ALL {
            let ids: Vec<_> = visible_credits(layer).iter().map(|c| c.id).collect();
            assert_eq!(
                ids.contains(&BLACK_MARBLE.id),
                layer == Layer::NightLights,
                "{layer:?}"
            );
        }
    }

    #[test]
    fn the_sky_credits_its_stars_and_the_earth_does_not() {
        assert_eq!(
            sky_credits(false).iter().map(|c| c.id).collect::<Vec<_>>(),
            ["hyg", "stellarium-skycultures", "nasa-svs-deep-star-maps"]
        );
        assert_eq!(sky_credits(true).last().unwrap().id, "dss");
        assert_eq!(solar_credits()[0].id, "jpl-horizons");
        for layer in Layer::ALL {
            let ids: Vec<_> = visible_credits(layer).iter().map(|c| c.id).collect();
            assert!(!ids.contains(&JPL_HORIZONS.id));
        }
        for layer in Layer::ALL {
            let ids: Vec<_> = visible_credits(layer).iter().map(|c| c.id).collect();
            assert!(!ids.contains(&HYG.id) && !ids.contains(&STELLARIUM.id));
        }
    }

    #[test]
    fn no_duplicates_and_all_listed() {
        for layer in Layer::ALL {
            let v = visible_credits(layer);
            for (i, a) in v.iter().enumerate() {
                assert!(v[i + 1..].iter().all(|b| a.id != b.id), "{layer:?}");
                assert!(ALL.iter().any(|c| c.id == a.id));
            }
        }
        for (i, a) in ALL.iter().enumerate() {
            assert!(ALL[i + 1..].iter().all(|b| a.id != b.id));
        }
    }

    #[test]
    fn entries_are_complete_with_https_links() {
        for c in ALL {
            assert!(!c.name.is_empty() && !c.license.is_empty() && !c.text.is_empty());
            assert!(c.license_url.starts_with("https://"), "{}", c.id);
            assert!(c.source_url.starts_with("https://"), "{}", c.id);
        }
    }

    /// The "In use" table of DATA_LICENSES.md and `ALL` must agree.
    #[test]
    fn data_licenses_in_use_table_is_covered() {
        let doc = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/DATA_LICENSES.md"))
            .expect("read DATA_LICENSES.md");
        let section = doc
            .split("## In use")
            .nth(1)
            .expect("In use section")
            .split("\n## ")
            .next()
            .unwrap();
        let mut rows = 0;
        for line in section.lines().filter(|l| l.starts_with("| [")) {
            rows += 1;
            let url = line
                .split("](")
                .nth(1)
                .and_then(|s| s.split(')').next())
                .expect("link in first column");
            assert!(
                ALL.iter().any(|c| c.source_url == url),
                "no credits entry for {url}"
            );
            // The `[key: id]` tag (shared with data-sources.lock.json) is the credit id.
            let key = line
                .split("[key: ")
                .nth(1)
                .and_then(|s| s.split(']').next())
                .expect("[key: id] tag in first column");
            assert!(
                ALL.iter().any(|c| c.id == key && c.source_url == url),
                "credits entry for {url} should have id {key}"
            );
        }
        assert_eq!(
            rows,
            ALL.len(),
            "credits and DATA_LICENSES.md differ in size"
        );
    }
}
