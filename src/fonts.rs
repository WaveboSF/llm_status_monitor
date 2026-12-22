// Resolve the two system roles once per process. Keep the built-in fonts
// behind them for unsupported glyphs and unavailable system faces.
use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};
use skrifa::{FontRef, MetadataProvider, string::StringId};
use std::sync::LazyLock;

fn face(mono: bool) -> Option<(FontData, String)> {
    let (bytes, index) = crate::platform::font(mono)?;
    let font = FontRef::from_index(&bytes, index).ok()?;
    let map = font.charmap();
    if !['M', '5', '%'].into_iter().all(|c| map.map(c).is_some()) {
        return None;
    }
    let name = font
        .localized_strings(StringId::FAMILY_NAME)
        .english_or_first()?
        .to_string();
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    Some((data, name))
}
static FONTS: LazyLock<(FontDefinitions, [String; 2])> = LazyLock::new(|| {
    let mut defs = FontDefinitions::default();
    let mut names = ["fallback".to_owned(), "fallback".to_owned()];
    for (i, (family, key)) in [
        (FontFamily::Proportional, "system-ui"),
        (FontFamily::Monospace, "system-mono"),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some((data, name)) = face(i == 1) {
            names[i] = name;
            defs.font_data.insert(key.into(), data.into());
            defs.families
                .entry(family)
                .or_default()
                .insert(0, key.into());
        }
    }
    (defs, names)
});
pub fn install(ctx: &Context) {
    ctx.set_fonts(FONTS.0.clone());
}
pub fn info() -> bool {
    println!("UI = {}\nMonospace = {}", FONTS.1[0], FONTS.1[1]);
    FONTS.1.iter().all(|f| f != "fallback")
}
