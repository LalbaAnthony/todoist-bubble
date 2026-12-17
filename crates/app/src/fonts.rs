//! Fonts (docs/design.md, Typography and Icons): the regular and semibold faces of the system UI
//! family, found through fontique, then the fallbacks, and the Phosphor icons.
//!
//! On Windows the UI family is Segoe UI Variable at its Text optical size, or Segoe UI where it is
//! absent (Windows 10). On Linux it is the family fontconfig gives for `system-ui`, or Noto Sans;
//! Noto Sans also backs it up for the glyphs it lacks. egui's own fonts come last.

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{FontData, FontDefinitions, FontFamily, FontTweak};
use fontique::{
    Attributes, Collection, CollectionOptions, FamilyId, FontStyle, FontWeight, FontWidth,
    GenericFamily, QueryFamily, QueryFont, QueryStatus, SourceCache, SourceCacheOptions,
    SourceKind,
};

/// Named egui family holding the semibold face, then the regular fallbacks.
pub const SEMIBOLD: &str = "semibold";
/// Named egui family holding the Phosphor icons only. Phosphor maps `a` to `z` to blank glyphs,
/// so it never comes before a text font.
pub const ICONS: &str = "icons";
/// The same icons, filled: the same code points in Phosphor's fill weight.
pub const ICONS_FILL: &str = "icons-fill";

const ICONS_KEY: &str = "phosphor-regular";
const ICONS_FILL_KEY: &str = "phosphor-fill";

/// A family the UI font is looked up in, in order of preference.
struct UiFamily {
    query: QueryFamily<'static>,
    /// The `opsz` axis value to render at, for a variable font with an optical size axis.
    optical_size: Option<f32>,
}

/// Segoe UI Variable's Text instance sits at `opsz` 10.5, its axis default.
#[cfg(windows)]
const UI_FAMILIES: &[UiFamily] = &[
    UiFamily {
        query: QueryFamily::Named("Segoe UI Variable Text"),
        optical_size: Some(10.5),
    },
    UiFamily {
        query: QueryFamily::Generic(GenericFamily::SystemUi),
        optical_size: None,
    },
];
#[cfg(not(windows))]
const UI_FAMILIES: &[UiFamily] = &[
    UiFamily {
        query: QueryFamily::Generic(GenericFamily::SystemUi),
        optical_size: None,
    },
    UiFamily {
        query: QueryFamily::Named(FALLBACK_FAMILY),
        optical_size: None,
    },
];

/// Backs up the UI family for the glyphs it lacks, before egui's own fonts.
#[cfg(not(windows))]
const FALLBACK_FAMILY: &str = "Noto Sans";

/// Families looked up by name for the spike report, to see what each desktop offers.
const CANDIDATES: [&str; 7] = [
    "Segoe UI Variable Text",
    "Segoe UI Variable",
    "Segoe UI",
    "Cantarell",
    "Noto Sans",
    "Ubuntu",
    "DejaVu Sans",
];

pub struct SystemFonts {
    pub definitions: FontDefinitions,
    /// What was found and loaded, one line per fact, for the spike report and the log.
    pub report: Vec<String>,
}

/// A face found for one weight.
struct Found {
    font: QueryFont,
    optical_size: Option<f32>,
}

pub fn load() -> SystemFonts {
    let started = Instant::now();
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    let mut source_cache = SourceCache::new(SourceCacheOptions::default());
    let mut report = vec![format!(
        "enumeration took {} ms",
        started.elapsed().as_millis()
    )];

    let generic_names: Vec<String> = collection
        .generic_families(GenericFamily::SystemUi)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|id| family_name(&mut collection, id))
        .collect();
    report.push(format!(
        "system-ui resolves to [{}]",
        generic_names.join(", ")
    ));
    let present: Vec<&str> = CANDIDATES
        .into_iter()
        .filter(|name| collection.family_by_name(name).is_some())
        .collect();
    report.push(format!(
        "installed among candidates: [{}]",
        present.join(", ")
    ));

    let mut definitions = FontDefinitions::default();
    let egui_fonts = definitions
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut regular_keys = Vec::new();
    let mut semibold_keys = Vec::new();

    let regular = find_ui_face(&mut collection, &mut source_cache, FontWeight::NORMAL);
    let semibold = find_ui_face(&mut collection, &mut source_cache, FontWeight::SEMI_BOLD);
    #[cfg(not(windows))]
    let ui_family = regular.as_ref().map(|found| found.font.family.0);
    add_face(
        &mut definitions,
        &mut collection,
        &mut report,
        ("regular", "ui-regular"),
        regular,
        &mut regular_keys,
    );
    add_face(
        &mut definitions,
        &mut collection,
        &mut report,
        ("semibold", "ui-semibold"),
        semibold,
        &mut semibold_keys,
    );

    #[cfg(not(windows))]
    {
        let fallback = collection
            .family_by_name(FALLBACK_FAMILY)
            .map(|family| family.id());
        if fallback.is_some() && fallback != ui_family {
            for (weight, label, keys) in [
                (FontWeight::NORMAL, "fallback-regular", &mut regular_keys),
                (
                    FontWeight::SEMI_BOLD,
                    "fallback-semibold",
                    &mut semibold_keys,
                ),
            ] {
                let found = query(
                    &mut collection,
                    &mut source_cache,
                    QueryFamily::Named(FALLBACK_FAMILY),
                    weight,
                )
                .map(|font| Found {
                    font,
                    optical_size: None,
                });
                add_face(
                    &mut definitions,
                    &mut collection,
                    &mut report,
                    (label, label),
                    found,
                    keys,
                );
            }
        }
    }

    // The semibold family falls back on the regular faces, then on egui's fonts.
    semibold_keys.extend(regular_keys.iter().cloned());
    regular_keys.extend(egui_fonts.iter().cloned());
    semibold_keys.extend(egui_fonts);
    definitions
        .families
        .insert(FontFamily::Proportional, regular_keys);
    definitions
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold_keys);

    definitions.font_data.insert(
        ICONS_KEY.to_owned(),
        Arc::new(FontData::from_static(
            egui_phosphor::Variant::Regular.font_bytes(),
        )),
    );
    definitions
        .families
        .insert(FontFamily::Name(ICONS.into()), vec![ICONS_KEY.to_owned()]);
    definitions.font_data.insert(
        ICONS_FILL_KEY.to_owned(),
        Arc::new(FontData::from_static(
            egui_phosphor::Variant::Fill.font_bytes(),
        )),
    );
    definitions.families.insert(
        FontFamily::Name(ICONS_FILL.into()),
        vec![ICONS_FILL_KEY.to_owned()],
    );

    report.push(format!("total {} ms", started.elapsed().as_millis()));
    SystemFonts {
        definitions,
        report,
    }
}

/// The first UI family that has a face for `weight`.
fn find_ui_face(
    collection: &mut Collection,
    source_cache: &mut SourceCache,
    weight: FontWeight,
) -> Option<Found> {
    UI_FAMILIES.iter().find_map(|family| {
        query(collection, source_cache, family.query, weight).map(|font| Found {
            font,
            optical_size: family.optical_size,
        })
    })
}

/// Adds the face under `key` and appends it to `keys`, or reports that it is missing.
fn add_face(
    definitions: &mut FontDefinitions,
    collection: &mut Collection,
    report: &mut Vec<String>,
    (label, key): (&str, &str),
    found: Option<Found>,
    keys: &mut Vec<String>,
) {
    match found {
        Some(found) => {
            report.push(format!("{label}: {}", describe(collection, &found)));
            definitions
                .font_data
                .insert(key.to_owned(), Arc::new(font_data(&found)));
            keys.push(key.to_owned());
        }
        None => report.push(format!("{label}: no match")),
    }
}

fn query(
    collection: &mut Collection,
    source_cache: &mut SourceCache,
    family: QueryFamily<'_>,
    weight: FontWeight,
) -> Option<QueryFont> {
    let mut query = collection.query(source_cache);
    query.set_families([family]);
    query.set_attributes(Attributes::new(
        FontWidth::NORMAL,
        FontStyle::Normal,
        weight,
    ));
    let mut found = None;
    query.matches_with(|font| {
        found = Some(font.clone());
        QueryStatus::Stop
    });
    found
}

/// The face, with the variation coordinates fontique asks for (a `wght` value for a variable
/// font) and the optical size of its family.
fn font_data(found: &Found) -> FontData {
    let (blob, _id) = found.font.blob.clone().into_raw_parts();
    let mut coords =
        VariationCoords::new(found.font.synthesis.variation_settings().iter().copied());
    if let Some(optical_size) = found.optical_size {
        coords.push(b"opsz", optical_size);
    }
    FontData::from_blob(blob, found.font.index).tweak(FontTweak {
        coords,
        ..FontTweak::default()
    })
}

fn family_name(collection: &mut Collection, id: FamilyId) -> String {
    collection
        .family_name(id)
        .unwrap_or("unnamed family")
        .to_owned()
}

fn describe(collection: &mut Collection, found: &Found) -> String {
    let font = &found.font;
    let (family_id, face) = font.family;
    let family = family_name(collection, family_id);
    let (source, weight) = collection
        .family(family_id)
        .and_then(|info| {
            info.fonts().get(face).map(|face| {
                let source = match &face.source().kind {
                    SourceKind::Path(path) => path.display().to_string(),
                    SourceKind::Memory(_) => "in memory".to_owned(),
                };
                (source, format!("{:?}", face.weight()))
            })
        })
        .unwrap_or_else(|| ("unknown source".to_owned(), "unknown".to_owned()));
    let mut variations: Vec<String> = font
        .synthesis
        .variation_settings()
        .iter()
        .map(|(tag, value)| format!("{tag}={value}"))
        .collect();
    if let Some(optical_size) = found.optical_size {
        variations.push(format!("opsz={optical_size}"));
    }
    format!(
        "{family}, {source} (face {}), weight {weight}, variations [{}], faux bold needed: {}",
        font.index,
        variations.join(" "),
        font.synthesis.embolden()
    )
}
