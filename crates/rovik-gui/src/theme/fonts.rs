//! Bundled Inter and JetBrains Mono font registration and family helpers.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};

const INTER_REGULAR: &str = "Inter Regular";
const INTER_MEDIUM: &str = "Inter Medium";
const INTER_SEMIBOLD: &str = "Inter SemiBold";
const JETBRAINS_MONO_REGULAR: &str = "JetBrains Mono Regular";
const JETBRAINS_MONO_BOLD: &str = "JetBrains Mono Bold";
const FAMILY_INTER_MEDIUM: &str = "Inter Medium";
const FAMILY_INTER_SEMIBOLD: &str = "Inter SemiBold";
const FAMILY_JETBRAINS_MONO_BOLD: &str = "JetBrains Mono Bold";

/// Named font family for 500-weight UI labels.
pub(crate) fn font_family_medium() -> FontFamily {
    FontFamily::Name(FAMILY_INTER_MEDIUM.into())
}

/// Named font family for 600-weight titles.
pub(crate) fn font_family_semibold() -> FontFamily {
    FontFamily::Name(FAMILY_INTER_SEMIBOLD.into())
}

/// Named font family for bold terminal cells.
pub(crate) fn font_family_mono_bold() -> FontFamily {
    FontFamily::Name(FAMILY_JETBRAINS_MONO_BOLD.into())
}

/// Font for 500-weight UI labels at `size` pixels.
pub(crate) fn font_medium(size: f32) -> FontId {
    FontId::new(size, font_family_medium())
}

/// Font for 600-weight titles at `size` pixels.
pub(crate) fn font_semibold(size: f32) -> FontId {
    FontId::new(size, font_family_semibold())
}

/// Install the bundled Inter and JetBrains Mono faces into the egui context.
///
/// Call once before the first frame. Egui's bundled emoji fallback stays at
/// the end of every family so symbols outside the Latin faces still resolve.
pub(crate) fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let font = |bytes: &'static [u8]| Arc::new(FontData::from_static(bytes));
    fonts.font_data.insert(
        INTER_REGULAR.to_owned(),
        font(include_bytes!("../../assets/fonts/Inter-Regular.ttf")),
    );
    fonts.font_data.insert(
        INTER_MEDIUM.to_owned(),
        font(include_bytes!("../../assets/fonts/Inter-Medium.ttf")),
    );
    fonts.font_data.insert(
        INTER_SEMIBOLD.to_owned(),
        font(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")),
    );
    fonts.font_data.insert(
        JETBRAINS_MONO_REGULAR.to_owned(),
        font(include_bytes!(
            "../../assets/fonts/JetBrainsMono-Regular.ttf"
        )),
    );
    fonts.font_data.insert(
        JETBRAINS_MONO_BOLD.to_owned(),
        font(include_bytes!("../../assets/fonts/JetBrainsMono-Bold.ttf")),
    );

    let default_proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut proportional = vec![INTER_REGULAR.to_owned()];
    proportional.extend(default_proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);

    let mut medium = vec![INTER_MEDIUM.to_owned(), INTER_REGULAR.to_owned()];
    medium.extend(default_proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_INTER_MEDIUM.into()), medium);

    let mut semibold = vec![INTER_SEMIBOLD.to_owned(), INTER_REGULAR.to_owned()];
    semibold.extend(default_proportional.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(FAMILY_INTER_SEMIBOLD.into()), semibold);

    let mut monospace = vec![JETBRAINS_MONO_REGULAR.to_owned()];
    monospace.extend(default_monospace.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, monospace);

    let mut mono_bold = vec![
        JETBRAINS_MONO_BOLD.to_owned(),
        JETBRAINS_MONO_REGULAR.to_owned(),
    ];
    mono_bold.extend(default_monospace);
    fonts.families.insert(
        FontFamily::Name(FAMILY_JETBRAINS_MONO_BOLD.into()),
        mono_bold,
    );

    ctx.set_fonts(fonts);
}
