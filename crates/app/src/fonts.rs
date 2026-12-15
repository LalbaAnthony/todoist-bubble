//! System UI font loading through fontique: the regular and semibold faces of the desktop's UI family.

use std::sync::Arc;
use std::time::Instant;

use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::{FontData, FontDefinitions, FontFamily, FontTweak};
use fontique::{
    Attributes, Collection, CollectionOptions, FontStyle, FontWeight, FontWidth, GenericFamily,
    QueryFamily, QueryFont, QueryStatus, SourceCache, SourceCacheOptions, SourceKind,
};

/// Named egui family holding the semibold face, then the proportional fallbacks.
pub const SEMIBOLD: &str = "semibold";

const REGULAR_KEY: &str = "system-ui-regular";
const SEMIBOLD_KEY: &str = "system-ui-semibold";

/// Families looked up by name, to see what each desktop offers besides its generic UI family.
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
    pub report: Vec<String>,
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

    let generic_ids: Vec<_> = collection
        .generic_families(GenericFamily::SystemUi)
        .collect();
    let generic_names: Vec<String> = generic_ids
        .into_iter()
        .map(|id| {
            collection
                .family_name(id)
                .unwrap_or("unnamed family")
                .to_owned()
        })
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
    let fallbacks = definitions
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let regular = query(&mut collection, &mut source_cache, FontWeight::NORMAL);
    let semibold = query(&mut collection, &mut source_cache, FontWeight::SEMI_BOLD);

    match regular {
        Some(font) => {
            report.push(format!("regular: {}", describe(&mut collection, &font)));
            definitions
                .font_data
                .insert(REGULAR_KEY.to_owned(), Arc::new(font_data(&font)));
            definitions
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, REGULAR_KEY.to_owned());
        }
        None => report.push("regular: no match, egui's default font is used".to_owned()),
    }

    let mut semibold_family = Vec::new();
    match semibold {
        Some(font) => {
            report.push(format!("semibold: {}", describe(&mut collection, &font)));
            definitions
                .font_data
                .insert(SEMIBOLD_KEY.to_owned(), Arc::new(font_data(&font)));
            semibold_family.push(SEMIBOLD_KEY.to_owned());
        }
        None => report.push("semibold: no match, the regular face is used".to_owned()),
    }
    semibold_family.extend(
        definitions
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or(fallbacks),
    );
    definitions
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold_family);

    report.push(format!("total {} ms", started.elapsed().as_millis()));
    SystemFonts {
        definitions,
        report,
    }
}

fn query(
    collection: &mut Collection,
    source_cache: &mut SourceCache,
    weight: FontWeight,
) -> Option<QueryFont> {
    let mut query = collection.query(source_cache);
    query.set_families([QueryFamily::Generic(GenericFamily::SystemUi)]);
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

/// The face, with the variation coordinates fontique asks for (a `wght` value for a variable font).
fn font_data(font: &QueryFont) -> FontData {
    let (blob, _id) = font.blob.clone().into_raw_parts();
    let coords = VariationCoords::new(font.synthesis.variation_settings().iter().copied());
    FontData::from_blob(blob, font.index).tweak(FontTweak {
        coords,
        ..FontTweak::default()
    })
}

fn describe(collection: &mut Collection, font: &QueryFont) -> String {
    let (family_id, face) = font.family;
    let family = collection
        .family_name(family_id)
        .unwrap_or("unnamed family")
        .to_owned();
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
    let variations: Vec<String> = font
        .synthesis
        .variation_settings()
        .iter()
        .map(|(tag, value)| format!("{tag}={value}"))
        .collect();
    format!(
        "{family}, {source} (face {}), weight {weight}, variations [{}], faux bold needed: {}",
        font.index,
        variations.join(" "),
        font.synthesis.embolden()
    )
}
