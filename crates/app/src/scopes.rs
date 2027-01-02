//! Lumetri Scopes (waveform, parade, vectorscope, histogram) dan panel Audio.
use crate::state::*;
use crate::theme::*;
use bm_core::Node;
use eframe::egui::{self, pos2, vec2, Align2, Color32, ColorImage, Pos2, Rect, RichText, Sense, Stroke, Ui};
use std::sync::{atomic::Ordering::Relaxed, Arc};

pub const KINDS: [&str; 4] = ["Waveform (Luma)", "Parade (RGB)", "Vectorscope (YUV)", "Histogram"];
#[derive(Default)]
pub struct Scopes { key: usize, tex: [Option<egui::TextureHandle>; 4], keep: Option<Arc<ColorImage>>, hold: [(f32, f64); 2] }
const N: usize = 256;
fn luma(c: [f32; 3]) -> f32 { 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] }
/// Gambar satu scope, 256 tingkat; baris 0 = paling terang.
pub fn plot(img: &ColorImage, kind: usize) -> ColorImage {
    let [w, h] = img.size;
    let wide = if kind == 1 { N * 2 } else { N };
    let mut a = vec![[0f32; 3]; wide * N];
    if w == 0 || h == 0 { return ColorImage::new([wide, N], Color32::TRANSPARENT) }
    // Cukup puluhan ribu titik: bentuk kurvanya sama dengan seluruh piksel.
    let (sx, sy) = ((w / 480).max(1), (h / 270).max(1));
    let mut n = 0f32;
    let at = |x: usize, v: f32| (255 - v.round().clamp(0., 255.) as usize) * wide + x.min(wide - 1);
    for y in (0..h).step_by(sy) { for x in (0..w).step_by(sx) {
        let p = img.pixels[y * w + x];
        let c = [p.r() as f32, p.g() as f32, p.b() as f32];
        n += 1.;
        match kind {
            0 => { let i = at(x * N / w, luma(c)); a[i].iter_mut().for_each(|v| *v += 1.) }
            1 => for k in 0..3 { a[at(k * wide / 3 + x * (wide / 3 - 4) / w, c[k])][k] += 1. },
            2 => { let l = luma(c); let (u, v) = ((c[2] - l) / 1.8556, (c[0] - l) / 1.5748); let i = at((128. + u).clamp(0., 255.) as usize, 127. + v); for k in 0..3 { a[i][k] += 0.35 + c[k] / 255. } }
            _ => for k in 0..3 { a[c[k] as usize][k] += 1. },
        }
    } }
    let mut o = ColorImage::new([wide, N], Color32::TRANSPARENT);
    if kind == 3 {
        // Puncak tunggal di hitam atau putih murni tidak boleh meratakan sisanya.
        let mut all: Vec<f32> = (0..N).flat_map(|i| a[i]).collect();
        all.sort_by(f32::total_cmp);
        let top = all[all.len() * 98 / 100].max(n / 2000.).max(1.) * 1.15;
        for x in 0..N { for y in 0..N { let c: [u8; 3] = std::array::from_fn(|k| if a[x][k] / top * 255. >= (255 - y) as f32 && a[x][k] > 0. { 190 } else { 0 }); if c != [0; 3] { o.pixels[y * N + x] = Color32::from_rgba_unmultiplied(c[0].max(25), c[1].max(25), c[2].max(25), 170) } } }
        return o;
    }
    let g = 1. / (n / (if kind == 2 { 12000. } else { N as f32 * 6. })).max(0.5);
    for (q, v) in o.pixels.iter_mut().zip(&a) { if v.iter().any(|v| *v > 0.) { let c = v.map(|v| (255. * (1. - (-v * g).exp()).powf(0.45)) as u8); *q = Color32::from_rgb_additive(c[0], c[1], c[2]) } }
    o
}
/// Tempat warna pada vectorscope, 0 sampai 1 dari kiri atas.
pub fn target(c: [f32; 3]) -> [f32; 2] { let l = luma(c); [0.5 + (c[2] - l) / 1.8556, 0.5 - (c[0] - l) / 1.5748] }

impl App {
    pub fn scopes_panel(&mut self, ui: &mut Ui) {
        let on = &mut self.prefs.more.scopes;
        let mut save = false;
        ui.horizontal(|ui| {
            ui.menu_button("Scopes", |ui| for (i, n) in KINDS.iter().enumerate() { save |= ui.checkbox(&mut on[i], *n).changed() });
            ui.label(RichText::new("8 bit, Rec. 709").small().color(MUTED));
        });
        let list: Vec<usize> = (0..4).filter(|i| on[*i]).collect();
        if save { self.prefs.save() }
        let img = self.frame_key().and_then(|k| self.engine.near(&k, 3)).map(|x| x.1).or_else(|| self.scopes.keep.clone());
        let Some(img) = img.filter(|_| self.comp.is_some()) else { ui.label(RichText::new("Tampil setelah gambar komposisi siap.").color(MUTED)); return };
        let key = Arc::as_ptr(&img) as usize;
        if self.scopes.key != key { self.scopes.key = key; self.scopes.keep = Some(img.clone()); self.scopes.tex.iter_mut().for_each(|t| *t = None) }
        let all = ui.available_rect_before_wrap();
        if list.is_empty() { ui.label(RichText::new("Pilih scope di tombol Scopes.").color(MUTED)); return }
        // Panel yang lebar menjajarkan, yang tinggi menumpuk.
        let row = all.width() > all.height() * 1.3;
        for (j, k) in list.iter().enumerate() {
            let n = list.len() as f32;
            let r = if row { Rect::from_min_size(all.min + vec2(all.width() / n * j as f32, 0.), vec2(all.width() / n - 6., all.height())) } else { Rect::from_min_size(all.min + vec2(0., all.height() / n * j as f32), vec2(all.width(), all.height() / n - 6.)) };
            if r.width() < 40. || r.height() < 40. { continue }
            let t = self.scopes.tex[*k].get_or_insert_with(|| ui.ctx().load_texture(format!("scope{k}"), plot(&img, *k), egui::TextureOptions::LINEAR)).id();
            draw(ui, r, *k, t);
        }
        ui.allocate_rect(all, Sense::hover());
    }
    pub fn audio_panel(&mut self, ui: &mut Ui) {
        let (on, now) = (self.audio.sh.play.load(Relaxed), ui.input(|i| i.time));
        let all = ui.available_rect_before_wrap();
        let meter = Rect::from_min_size(all.min, vec2(92., all.height().clamp(90., 320.)));
        let pt = ui.painter_at(meter.expand(2.));
        let bar = Rect::from_min_max(meter.min + vec2(30., 8.), meter.max - vec2(4., 22.));
        // 0 dB di atas, -48 dB di bawah.
        let y = |db: f32| bar.top() + bar.height() * (-db / 48.).clamp(0., 1.);
        for db in [0, -6, -12, -18, -24, -36, -48] { pt.text(pos2(bar.left() - 5., y(db as f32)), Align2::RIGHT_CENTER, db.to_string(), mono(9.), MUTED); pt.hline(bar.x_range(), y(db as f32), Stroke::new(1f32, LINE)); }
        for c in 0..2 {
            let v = if on { self.audio.sh.peak[c].load(Relaxed) as f32 / 1000. } else { 0. };
            let h = &mut self.scopes.hold[c];
            if v >= h.0 || now - h.1 > 1.5 { *h = (v, now) }
            let x = bar.left() + 2. + c as f32 * (bar.width() / 2.);
            let col = Rect::from_min_max(pos2(x, bar.top()), pos2(x + bar.width() / 2. - 4., bar.bottom()));
            pt.rect_filled(col, 2., RAISED);
            let db = |v: f32| 20. * v.max(1e-5).log10();
            for (a, b, k) in [(-48., -12., MINT), (-12., -3., EMBER), (-3., 0., ROSE)] { let t = db(v).min(b); if t > a { pt.rect_filled(Rect::from_min_max(pos2(col.left(), y(t)), pos2(col.right(), y(a))), 0., k); } }
            if h.0 > 0.004 { pt.hline(col.x_range(), y(db(h.0)), Stroke::new(2f32, if h.0 >= 0.98 { ROSE } else { TEXT })); }
            pt.text(pos2(col.center().x, bar.bottom() + 10.), Align2::CENTER_CENTER, ["L", "R"][c], mono(11.), MUTED);
        }
        let side = Rect::from_min_max(pos2(meter.right() + 12., all.top()), all.max);
        let mut s = ui.new_child(egui::UiBuilder::new().id_salt("audio-set").max_rect(side));
        let p = self.proj.clone();
        let l = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(*self.sel.last()?)?)));
        match l.filter(|(_, l)| crate::timeline::has_sound(&p, l)).and_then(|(c, l)| Some((c, l, l.root.child("audio")?))) {
            Some((c, l, g)) if g.items.iter().any(|n| matches!(n, Node::Prop(_))) => { s.label(RichText::new(&l.name).strong()); self.prop_list(&mut s, &p, c, l, g) }
            _ => { s.label(RichText::new("Pilih layer yang bersuara untuk mengatur levelnya.").color(MUTED)); }
        }
        ui.allocate_rect(all, Sense::hover());
        if on { ui.ctx().request_repaint() }
    }
}
fn draw(ui: &Ui, r: Rect, kind: usize, t: egui::TextureId) {
    let pt = ui.painter_at(r);
    pt.rect_filled(r, 3., BG);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    let line = Stroke::new(1f32, LINE);
    if kind == 2 {
        let q = Rect::from_center_size(r.center(), egui::Vec2::splat(r.width().min(r.height()) - 10.));
        pt.circle_stroke(q.center(), q.width() / 2., line);
        pt.line_segment([q.center_top(), q.center_bottom()], line);
        pt.line_segment([q.left_center(), q.right_center()], line);
        // Garis warna kulit.
        let a = (-33f32).to_radians();
        pt.line_segment([q.center(), q.center() + vec2(a.sin(), -a.cos()) * q.width() / 2.], Stroke::new(1f32, MUTED));
        for (c, n) in [([1., 0., 0.], "R"), ([1., 1., 0.], "Yl"), ([0., 1., 0.], "G"), ([0., 1., 1.], "Cy"), ([0., 0., 1.], "B"), ([1., 0., 1.], "Mg")] {
            let at = target([c[0] * 0.75, c[1] * 0.75, c[2] * 0.75]);
            let m = q.min + vec2(at[0], at[1]) * q.width();
            pt.rect_stroke(Rect::from_center_size(m, vec2(9., 9.)), 0., Stroke::new(1f32, MUTED));
            pt.text(m + (m - q.center()).normalized() * 13., Align2::CENTER_CENTER, n, mono(9.), MUTED);
        }
        pt.image(t, q, uv, Color32::WHITE);
        return;
    }
    let q = Rect::from_min_max(r.min + vec2(if kind == 3 { 6. } else { 28. }, 8.), r.max - vec2(6., if kind == 3 { 16. } else { 8. }));
    if kind == 3 { for v in [0, 64, 128, 192, 255] { let x = q.left() + q.width() * v as f32 / 255.; pt.vline(x, q.y_range(), line); pt.text(pos2(x.clamp(q.left() + 6., q.right() - 9.), q.bottom() + 8.), Align2::CENTER_CENTER, v.to_string(), mono(9.), MUTED); } }
    else { for v in [0, 25, 50, 75, 100] { let y = q.bottom() - q.height() * v as f32 / 100.; pt.hline(q.x_range(), y, line); pt.text(pos2(q.left() - 4., y), Align2::RIGHT_CENTER, v.to_string(), mono(9.), MUTED); } }
    pt.image(t, q, uv, Color32::WHITE);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn lit(o: &ColorImage) -> Vec<(usize, usize)> { o.pixels.iter().enumerate().filter(|p| p.1.r() as u32 + p.1.g() as u32 + p.1.b() as u32 > 60).map(|p| (p.0 % o.size[0], p.0 / o.size[0])).collect() }
    #[test]
    fn scope_menunjuk_nilai_yang_benar() {
        // Separuh kiri hitam, separuh kanan merah 75%.
        let mut i = ColorImage::new([200, 100], Color32::BLACK);
        for y in 0..100 { for x in 100..200 { i.pixels[y * 200 + x] = Color32::from_rgb(191, 0, 0) } }
        let w = lit(&plot(&i, 0));
        assert!(w.iter().all(|p| (p.0 < 128) == (p.1 == 255)) && w.iter().any(|p| p.0 > 128 && (p.1 as i32 - (255 - 41)).abs() <= 1), "{w:?}");
        let p = lit(&plot(&i, 1));
        assert!(p.iter().any(|p| p.0 < 170 && p.1 == 255 - 191) && p.iter().filter(|p| p.0 > 172).all(|p| p.1 == 255));
        let t = target([0.75, 0., 0.]);
        let v = lit(&plot(&i, 2));
        assert!(v.iter().any(|p| (p.0 as f32 - t[0] * 256.).abs() < 3. && (p.1 as f32 - t[1] * 256.).abs() < 3.), "{v:?} {t:?}");
        let h = plot(&i, 3);
        assert!(h.pixels[200 * 256 + 191].r() > 100 && h.pixels[200 * 256 + 100] == Color32::TRANSPARENT);
    }
}
