use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke, TextStyle, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x14, 0x17);
pub const PANEL: Color32 = Color32::from_rgb(0x1b, 0x1e, 0x22);
pub const RAISED: Color32 = Color32::from_rgb(0x27, 0x2b, 0x31);
pub const HOVER: Color32 = Color32::from_rgb(0x33, 0x38, 0x40);
pub const LINE: Color32 = Color32::from_rgb(0x2e, 0x33, 0x3a);
pub const TEXT: Color32 = Color32::from_rgb(0xdd, 0xdf, 0xe2);
pub const MUTED: Color32 = Color32::from_rgb(0x93, 0x99, 0xa3);
/// Sakelar yang mati: masih terbaca, tetapi jelas tidak aktif.
pub const OFF: Color32 = Color32::from_rgb(0x6b, 0x73, 0x80);
/// Warna khas: bara. Dipakai hanya untuk pilihan, playhead, dan tindakan utama.
pub const EMBER: Color32 = Color32::from_rgb(0xff, 0x8a, 0x4c);
pub const EMBER_DIM: Color32 = Color32::from_rgb(0x5c, 0x38, 0x26);
/// Nilai yang beranimasi.
pub const MINT: Color32 = Color32::from_rgb(0x5f, 0xd3, 0xb3);
/// Frame yang tersimpan di disk (hijau = sudah di memori).
pub const SKY: Color32 = Color32::from_rgb(0x4f, 0x86, 0xd6);
pub const ROSE: Color32 = Color32::from_rgb(0xf0, 0x6a, 0x7a);
pub const LABELS: [Color32; 16] = [
    Color32::from_rgb(0x6b, 0x72, 0x7d), Color32::from_rgb(0x4f, 0x8f, 0xa8), Color32::from_rgb(0xb8, 0x5c, 0x5c), Color32::from_rgb(0xc7, 0x8a, 0x3f), Color32::from_rgb(0xa8, 0x68, 0x8f),
    Color32::from_rgb(0x8d, 0x84, 0x76), Color32::from_rgb(0x5b, 0x9a, 0x6d), Color32::from_rgb(0xc4, 0xb0, 0x4a), Color32::from_rgb(0x70, 0x86, 0xc4), Color32::from_rgb(0x4d, 0xa3, 0x9a),
    Color32::from_rgb(0xc9, 0x86, 0xa6), Color32::from_rgb(0x8f, 0x84, 0xc4), Color32::from_rgb(0xc9, 0x9f, 0x84), Color32::from_rgb(0x86, 0x6a, 0x54), Color32::from_rgb(0x3f, 0xb0, 0xc9), Color32::from_rgb(0x3f, 0x6e, 0x50),
];

pub fn mono(s: f32) -> FontId {
    FontId::new(s, FontFamily::Monospace)
}
pub fn sans(s: f32) -> FontId {
    FontId::new(s, FontFamily::Proportional)
}
pub fn setup(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    f.font_data.insert("dm".into(), FontData::from_static(include_bytes!("../../../assets/fonts/DMSans.ttf")));
    f.families.entry(FontFamily::Proportional).or_default().insert(0, "dm".into());
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    ctx.set_fonts(f);
    let mut v = Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = BG;
    v.faint_bg_color = RAISED;
    v.window_stroke = Stroke::new(1f32, LINE);
    v.selection.bg_fill = EMBER_DIM;
    v.selection.stroke = Stroke::new(1f32, EMBER);
    v.hyperlink_color = EMBER;
    v.window_rounding = Rounding::same(8.);
    v.menu_rounding = Rounding::same(6.);
    let r = Rounding::same(4.);
    let w = |bg: Color32, fg: Color32| egui::style::WidgetVisuals { bg_fill: bg, weak_bg_fill: bg, bg_stroke: Stroke::NONE, rounding: r, fg_stroke: Stroke::new(1f32, fg), expansion: 0. };
    v.widgets.noninteractive = egui::style::WidgetVisuals { bg_stroke: Stroke::new(1f32, LINE), ..w(PANEL, TEXT) };
    v.widgets.inactive = w(RAISED, TEXT);
    v.widgets.hovered = w(HOVER, Color32::WHITE);
    v.widgets.active = w(EMBER_DIM, Color32::WHITE);
    v.widgets.open = w(HOVER, Color32::WHITE);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|s| {
        s.visuals = v;
        s.spacing.item_spacing = egui::vec2(6., 5.);
        s.spacing.button_padding = egui::vec2(8., 3.);
        s.spacing.interact_size = egui::vec2(30., 20.);
        s.interaction.selectable_labels = false;
        s.text_styles = [(TextStyle::Heading, sans(17.)), (TextStyle::Body, sans(13.)), (TextStyle::Button, sans(13.)), (TextStyle::Small, sans(11.)), (TextStyle::Monospace, mono(12.))].into();
    });
}
