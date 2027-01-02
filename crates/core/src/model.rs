use crate::anim::Prop;
use crate::registry::{migrate, new_group};
use crate::value::Value;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT: AtomicU64 = AtomicU64::new(1);
/// Id unik untuk item, layer, grup, dan properti.
pub fn next_id() -> u64 {
    NEXT.fetch_add(1, Ordering::Relaxed)
}
fn reserve(id: u64) {
    NEXT.fetch_max(id + 1, Ordering::Relaxed);
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub uid: u64,
    pub kind: String,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub items: Vec<Node>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    Group(Group),
    Prop(Prop),
}
fn yes() -> bool {
    true
}

impl Group {
    pub fn prop(&self, key: &str) -> Option<&Prop> {
        self.items.iter().find_map(|n| match n {
            Node::Prop(p) if p.key == key => Some(p),
            _ => None,
        })
    }
    pub fn prop_mut(&mut self, key: &str) -> Option<&mut Prop> {
        self.items.iter_mut().find_map(|n| match n {
            Node::Prop(p) if p.key == key => Some(p),
            _ => None,
        })
    }
    pub fn groups(&self) -> impl Iterator<Item = &Group> {
        self.items.iter().filter_map(|n| if let Node::Group(g) = n { Some(g) } else { None })
    }
    pub fn child(&self, kind: &str) -> Option<&Group> {
        self.groups().find(|g| g.kind == kind)
    }
    pub fn child_mut(&mut self, kind: &str) -> Option<&mut Group> {
        self.items.iter_mut().find_map(|n| match n {
            Node::Group(g) if g.kind == kind => Some(g),
            _ => None,
        })
    }
    /// Setel nilai statis; panik hanya bila kunci salah ketik (kesalahan program).
    pub fn with(mut self, key: &str, v: Value) -> Self {
        self.prop_mut(key).unwrap_or_else(|| panic!("properti tidak ada: {key}")).value = v;
        self
    }
    pub fn push(mut self, g: Group) -> Self {
        self.items.push(Node::Group(g));
        self
    }
    /// Kunjungi semua properti beserta kind grup pemiliknya.
    pub fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Group, &'a Prop)) {
        for n in &self.items {
            match n {
                Node::Prop(p) => match &p.split {
                    Some(s) => s.iter().for_each(|p| f(self, p)),
                    None => f(self, p),
                },
                Node::Group(g) => g.visit(f),
            }
        }
    }
    pub fn visit_mut(&mut self, f: &mut dyn FnMut(&mut Prop)) {
        for n in &mut self.items {
            match n {
                Node::Prop(p) => p.parts_mut().into_iter().for_each(&mut *f),
                Node::Group(g) => g.visit_mut(f),
            }
        }
    }
    pub fn find_prop(&self, uid: u64) -> Option<(&Group, &Prop)> {
        for n in &self.items {
            match n {
                Node::Prop(p) if p.uid == uid => return Some((self, p)),
                Node::Prop(Prop { split: Some(s), .. }) => {
                    if let Some(p) = s.iter().find(|p| p.uid == uid) {
                        return Some((self, p));
                    }
                }
                Node::Group(g) => {
                    if let Some(r) = g.find_prop(uid) {
                        return Some(r);
                    }
                }
                _ => {}
            }
        }
        None
    }
    pub fn find_prop_mut(&mut self, uid: u64) -> Option<&mut Prop> {
        for n in &mut self.items {
            match n {
                Node::Prop(p) => {
                    if p.uid == uid {
                        return Some(p);
                    }
                    if let Some(p) = p.split.iter_mut().flat_map(|s| s.iter_mut()).find(|p| p.uid == uid) {
                        return Some(p);
                    }
                }
                Node::Group(g) => {
                    if let Some(r) = g.find_prop_mut(uid) {
                        return Some(r);
                    }
                }
            }
        }
        None
    }
    pub fn find_group(&self, uid: u64) -> Option<&Group> {
        if self.uid == uid {
            return Some(self);
        }
        self.groups().find_map(|g| g.find_group(uid))
    }
    pub fn find_group_mut(&mut self, uid: u64) -> Option<&mut Group> {
        if self.uid == uid {
            return Some(self);
        }
        self.items.iter_mut().find_map(|n| if let Node::Group(g) = n { g.find_group_mut(uid) } else { None })
    }
    /// Hapus subgrup di mana pun dalam pohon.
    pub fn remove_group(&mut self, uid: u64) -> bool {
        let n = self.items.len();
        self.items.retain(|i| !matches!(i, Node::Group(g) if g.uid == uid));
        self.items.len() != n || self.items.iter_mut().any(|i| if let Node::Group(g) = i { g.remove_group(uid) } else { false })
    }
    /// Pindahkan subgrup sebanyak `d` langkah di antara saudaranya.
    pub fn move_group(&mut self, uid: u64, d: i32) -> bool {
        if let Some(i) = self.items.iter().position(|n| matches!(n, Node::Group(g) if g.uid == uid)) {
            let j = i as i32 + d;
            if j >= 0 && (j as usize) < self.items.len() && matches!(self.items[j as usize], Node::Group(_)) {
                self.items.swap(i, j as usize);
            }
            return true;
        }
        self.items.iter_mut().any(|i| if let Node::Group(g) = i { g.move_group(uid, d) } else { false })
    }
    /// Beri id baru untuk seluruh pohon (dipakai saat menduplikasi).
    pub fn renew(&mut self) {
        self.uid = next_id();
        for n in &mut self.items {
            match n {
                Node::Prop(p) => {
                    p.uid = next_id();
                    p.split.iter_mut().flat_map(|s| s.iter_mut()).for_each(|p| p.uid = next_id());
                }
                Node::Group(g) => g.renew(),
            }
        }
    }
    fn max_id(&self) -> u64 {
        self.items.iter().map(|n| match n { Node::Prop(p) => p.split.iter().flat_map(|s| s.iter()).map(|p| p.uid).fold(p.uid, u64::max), Node::Group(g) => g.max_id() }).max().unwrap_or(0).max(self.uid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blend {
    Normal, Dissolve, Darken, Multiply, ColorBurn, LinearBurn, DarkerColor, Add, Lighten, Screen, ColorDodge, LighterColor,
    Overlay, SoftLight, HardLight, LinearLight, VividLight, PinLight, HardMix, Difference, Exclusion, Subtract, Divide,
    Hue, Saturation, Color, Luminosity, StencilAlpha, StencilLuma, SilhouetteAlpha, SilhouetteLuma,
}
impl Blend {
    pub const ALL: &'static [(Blend, &'static str)] = &[
        (Blend::Normal, "Normal"), (Blend::Dissolve, "Dissolve"), (Blend::Darken, "Darken"), (Blend::Multiply, "Multiply"),
        (Blend::ColorBurn, "Color Burn"), (Blend::LinearBurn, "Linear Burn"), (Blend::DarkerColor, "Darker Color"), (Blend::Add, "Add"),
        (Blend::Lighten, "Lighten"), (Blend::Screen, "Screen"), (Blend::ColorDodge, "Color Dodge"), (Blend::LighterColor, "Lighter Color"),
        (Blend::Overlay, "Overlay"), (Blend::SoftLight, "Soft Light"), (Blend::HardLight, "Hard Light"), (Blend::LinearLight, "Linear Light"),
        (Blend::VividLight, "Vivid Light"), (Blend::PinLight, "Pin Light"), (Blend::HardMix, "Hard Mix"), (Blend::Difference, "Difference"),
        (Blend::Exclusion, "Exclusion"), (Blend::Subtract, "Subtract"), (Blend::Divide, "Divide"), (Blend::Hue, "Hue"),
        (Blend::Saturation, "Saturation"), (Blend::Color, "Color"), (Blend::Luminosity, "Luminosity"), (Blend::StencilAlpha, "Stencil Alpha"),
        (Blend::StencilLuma, "Stencil Luma"), (Blend::SilhouetteAlpha, "Silhouette Alpha"), (Blend::SilhouetteLuma, "Silhouette Luma"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|b| b.0 == self).map_or("", |b| b.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatteMode {
    Alpha,
    AlphaInv,
    Luma,
    LumaInv,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matte {
    pub layer: u64,
    pub mode: MatteMode,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LayerKind {
    /// Footage atau komposisi di panel Project.
    Item(u64),
    Solid,
    Shape,
    Text,
    Null,
    Camera,
    Light,
    /// Bentuk dasar 3D.
    Mesh,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrameBlend {
    #[default]
    Off,
    /// Campuran frame terdekat.
    Mix,
    /// Gerak antara dari aliran optik.
    Motion,
}
impl FrameBlend {
    fn is_off(&self) -> bool {
        *self == FrameBlend::Off
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub t: f64,
    pub text: String,
    /// Panjang marker dalam detik; 0 = satu titik.
    #[serde(default, skip_serializing_if = "zero")]
    pub dur: f64,
    /// Warna label; 0 = abu-abu.
    #[serde(default, skip_serializing_if = "none")]
    pub color: u8,
}
fn zero(v: &f64) -> bool { *v == 0. }
fn none(v: &u8) -> bool { *v == 0 }
impl Marker {
    pub fn at(t: f64, text: impl Into<String>) -> Marker { Marker { t, text: text.into(), dur: 0., color: 0 } }
}
/// Garis bantu di viewer, dalam piksel komposisi.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub vertical: bool,
    pub at: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub kind: LayerKind,
    /// Posisi waktu lokal nol pada komposisi.
    pub start: f64,
    pub tin: f64,
    pub tout: f64,
    /// Persen; 200 = dua kali lebih lambat, negatif = mundur.
    pub stretch: f64,
    pub visible: bool,
    pub audio: bool,
    pub solo: bool,
    pub lock: bool,
    pub shy: bool,
    pub fx_on: bool,
    pub motion_blur: bool,
    pub three_d: bool,
    pub adjustment: bool,
    #[serde(default)]
    pub remap: bool,
    /// Collapse Transformations: isi komposisi digambar langsung di komposisi ini.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapse: bool,
    /// Guide Layer: hanya tampak di pratinjau komposisinya sendiri.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guide: bool,
    /// Auto-Orient: 0 mati, 1 searah lintasan, 2 menghadap kamera.
    #[serde(default, skip_serializing_if = "none")]
    pub orient: u8,
    /// Quality: 0 Best, 1 Draft, 2 Wireframe.
    #[serde(default, skip_serializing_if = "none")]
    pub quality: u8,
    /// Sampling Bicubic: lebih halus saat diperbesar.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bicubic: bool,
    /// Preserve Underlying Transparency: hanya tampak di atas layer di bawahnya.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep: bool,
    /// Frame di antara frame saat video diperlambat, dipercepat, atau beda fps.
    #[serde(default, skip_serializing_if = "FrameBlend::is_off")]
    pub frame_blend: FrameBlend,
    pub blend: Blend,
    pub matte: Option<Matte>,
    pub parent: Option<u64>,
    pub color: u8,
    #[serde(default)]
    pub markers: Vec<Marker>,
    /// Komentar di kolom Comment.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub root: Group,
}

impl Layer {
    pub fn new(name: &str, kind: LayerKind, dur: f64, size: [f64; 2]) -> Layer {
        let c = [size[0] / 2., size[1] / 2.];
        let mut root = new_group("root", size);
        let mut add = |k: &str| root.items.push(Node::Group(new_group(k, size)));
        match kind {
            LayerKind::Item(_) => { add("remap"); add("audio"); }
            LayerKind::Solid => add("source"),
            LayerKind::Shape => { add("contents"); add("geometry"); }
            LayerKind::Text => { add("text"); add("animators"); add("geometry"); }
            LayerKind::Mesh => add("mesh"),
            LayerKind::Camera => add("camera"),
            LayerKind::Light => add("light"),
            LayerKind::Null => {}
        }
        if !matches!(kind, LayerKind::Camera | LayerKind::Light) {
            add("masks");
            add("effects");
        }
        add("transform");
        if !matches!(kind, LayerKind::Camera | LayerKind::Light | LayerKind::Null) {
            add("material");
        }
        let color = match kind { LayerKind::Item(_) => 1, LayerKind::Solid => 2, LayerKind::Shape => 3, LayerKind::Text => 4, LayerKind::Null => 5, LayerKind::Camera => 6, LayerKind::Light => 7, LayerKind::Mesh => 3 };
        let mut l = Layer {
            id: next_id(), name: name.into(), kind, start: 0., tin: 0., tout: dur, stretch: 100., visible: true, audio: true, solo: false, collapse: false, guide: false, orient: 0, quality: 0, bicubic: false, keep: false,
            lock: false, shy: false, fx_on: true, motion_blur: false, three_d: false, adjustment: false, remap: false, frame_blend: FrameBlend::Off, blend: Blend::Normal,
            matte: None, parent: None, color, markers: vec![], note: String::new(), root,
        };
        l.tr_mut("position").value = Value::V3([c[0], c[1], 0.]);
        l.three_d = l.kind == LayerKind::Mesh;
        l
    }
    pub fn transform(&self) -> &Group {
        self.root.child("transform").expect("layer selalu punya transform")
    }
    pub fn tr(&self, key: &str) -> &Prop {
        self.transform().prop(key).expect("properti transform")
    }
    pub fn tr_mut(&mut self, key: &str) -> &mut Prop {
        self.root.child_mut("transform").and_then(|t| t.prop_mut(key)).expect("properti transform")
    }
    pub fn effects(&self) -> impl Iterator<Item = &Group> {
        self.root.child("effects").into_iter().flat_map(|g| g.groups())
    }
    pub fn masks(&self) -> impl Iterator<Item = &Group> {
        self.root.child("masks").into_iter().flat_map(|g| g.groups())
    }
    /// Waktu komposisi → waktu lokal layer.
    pub fn local(&self, t: f64) -> f64 {
        (t - self.start) * 100. / if self.stretch.abs() < 1e-6 { 100. } else { self.stretch }
    }
    pub fn to_comp(&self, local: f64) -> f64 {
        self.start + local * self.stretch / 100.
    }
    pub fn active(&self, t: f64) -> bool {
        t >= self.tin - 1e-6 && t < self.tout - 1e-6
    }
    pub fn is_visual(&self) -> bool {
        !matches!(self.kind, LayerKind::Null | LayerKind::Camera | LayerKind::Light)
    }
    pub fn is_3d(&self) -> bool {
        self.three_d || matches!(self.kind, LayerKind::Camera | LayerKind::Light)
    }
    /// Geser layer tanpa mengubah isinya.
    pub fn shift(&mut self, d: f64) {
        self.start += d;
        self.tin += d;
        self.tout += d;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comp {
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub dur: f64,
    pub bg: [f64; 3],
    /// Indeks 0 = paling atas.
    pub layers: Vec<Layer>,
    pub work: (f64, f64),
    pub motion_blur: bool,
    /// Derajat (180 = setengah frame).
    pub shutter: f64,
    pub mb_samples: u32,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<Guide>,
    /// Nomor frame pertama pada tampilan waktu (Start Timecode).
    #[serde(default, skip_serializing_if = "no_i")]
    pub start: i64,
    /// Drop-frame timecode untuk 29,97 dan 59,94 fps.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drop: bool,
    /// Derajat; 0 = rana terbuka tepat di sekitar waktu frame.
    #[serde(default, skip_serializing_if = "no_f")]
    pub phase: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_fps: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_res: bool,
    /// Berkas pengganti saat komposisi ini dipakai di komposisi lain: (jalur, dipakai, detik awal berkas).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<(String, bool, f64)>,
    /// Properti yang bisa diisi ulang di tiap pemakaian komposisi ini (panel Essential Graphics).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub essential: Vec<crate::essential::Essential>,
    /// Tampilan selain kamera aktif; hanya untuk pratinjau dan tidak pernah disimpan.
    #[serde(skip)]
    pub eye: Option<EyeView>,
}
/// Pengamat di luar kamera komposisi: sumbu (kanan, bawah, depan), letak, dan zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeView {
    pub axes: [[f64; 3]; 3],
    pub pos: [f64; 3],
    pub zoom: f64,
}
impl Comp {
    pub fn new(w: u32, h: u32, fps: f64, dur: f64) -> Self {
        Comp { w, h, fps, dur, essential: vec![], bg: [0.; 3], layers: vec![], work: (0., dur), motion_blur: true, shutter: 180., mb_samples: 12, markers: vec![], guides: vec![], start: 0, drop: false, phase: 0., keep_fps: false, keep_res: false, proxy: None, eye: None }
    }
    pub fn layer(&self, id: u64) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }
    pub fn layer_mut(&mut self, id: u64) -> Option<&mut Layer> {
        self.layers.iter_mut().find(|l| l.id == id)
    }
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }
    pub fn frames(&self) -> i64 {
        (self.dur * self.fps).round().max(1.) as i64
    }
    pub fn frame_of(&self, t: f64) -> i64 {
        (t * self.fps + 1e-4).floor() as i64
    }
    pub fn time_of(&self, f: i64) -> f64 {
        f as f64 / self.fps
    }
    pub fn snap(&self, t: f64) -> f64 {
        (t * self.fps).round() / self.fps
    }
    /// Apakah `parent` boleh menjadi induk `child` tanpa membuat siklus.
    pub fn can_parent(&self, child: u64, parent: u64) -> bool {
        let mut p = Some(parent);
        while let Some(x) = p {
            if x == child {
                return false;
            }
            p = self.layer(x).and_then(|l| l.parent);
        }
        true
    }
    pub fn timecode(&self, t: f64) -> String {
        let base = self.fps.round().max(1.) as i64;
        self.code(self.frame_of(t.max(0.)) + self.start, base)
    }
    /// Panjang waktu, tanpa Start Timecode.
    pub fn length(&self, t: f64) -> String { self.code(self.frame_of(t.max(0.)), self.fps.round().max(1.) as i64) }
    fn code(&self, mut f: i64, base: i64) -> String {
        let s = if f < 0 { f = -f; "-" } else { "" };
        let drop = self.drop && (base == 30 || base == 60) && (self.fps - base as f64).abs() > 1e-3;
        if drop {
            // Dua (atau empat) nomor pertama tiap menit dilompati, kecuali menit kelipatan sepuluh.
            let (d, m) = (base / 15, base * 60 - base / 15);
            let (a, b) = (f / (m * 10 + d), f % (m * 10 + d));
            f += d * 9 * a + if b > d { d * ((b - d) / m) } else { 0 };
        }
        format!("{s}{:02}{c}{:02}{c}{:02}{c}{:02}", f / base / 3600, f / base / 60 % 60, f / base % 60, f % base, c = if drop { ';' } else { ':' })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FootageKind {
    Image,
    /// Folder berisi frame berurutan; `path` = berkas pertama.
    Sequence { files: Vec<String> },
    Video,
    Audio,
    /// Satu layer dari berkas PSD; `None` = gambar gabungannya.
    Psd { layer: Option<u32> },
    /// Model 3D glTF atau GLB.
    Model,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Footage {
    pub path: String,
    pub kind: FootageKind,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub dur: f64,
    pub has_audio: bool,
    /// Interpret Footage: kecepatan dibanding berkas aslinya. `fps` dan `dur` sudah memperhitungkannya.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub rate: f64,
    /// Berapa kali diulang; `dur` sudah memuat seluruh ulangan.
    #[serde(default = "single", skip_serializing_if = "is_single")]
    pub loops: u32,
    /// Berkas ringan pengganti selama bekerja: (jalur, sedang dipakai). Render akhir selalu memakai berkas aslinya.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<(String, bool)>,
    #[serde(default, skip_serializing_if = "Interp2::plain")]
    pub interp: Interp2,
}
/// Interpret Footage: alpha, field, dan bentuk piksel berkas sumber. Bawaannya membaca berkas apa adanya.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Interp2 {
    /// 0 straight, 1 premultiplied, 2 diabaikan.
    pub alpha: u8,
    pub invert: bool,
    /// Warna latar saat alpha premultiplied dibuat.
    pub matte: [f64; 3],
    /// Lebar piksel dibanding tingginya.
    pub par: f64,
    /// 0 tidak ada, 1 upper field first, 2 lower field first.
    pub field: u8,
}
impl Default for Interp2 { fn default() -> Self { Interp2 { alpha: 0, invert: false, matte: [0.; 3], par: 1., field: 0 } } }
impl Interp2 {
    pub fn plain(&self) -> bool { *self == Self::default() }
}
impl Footage {
    /// Ukuran setelah bentuk piksel diluruskan.
    pub fn size(&self) -> (u32, u32) { (((self.w as f64 * self.interp.par).round().max(self.w.min(1) as f64)) as u32, self.h) }
}
fn one() -> f64 { 1. }
fn is_one(v: &f64) -> bool { *v == 1. }
fn single() -> u32 { 1 }
fn is_single(v: &u32) -> bool { *v == 1 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ItemKind {
    Folder,
    Footage(Footage),
    Comp(Comp),
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub name: String,
    pub folder: Option<u64>,
    pub kind: ItemKind,
    /// Warna label di panel Project; 0 = bawaan menurut jenisnya.
    #[serde(default, skip_serializing_if = "no_label")]
    pub label: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}
fn no_label(v: &u8) -> bool { *v == 0 }
fn no_i(v: &i64) -> bool { *v == 0 }
fn no_f(v: &f64) -> bool { *v == 0. }

/// 2 = hasil pelacakan dan seleksi. 3 = tangen manual, roving, dimensi terpisah, dan model 3D. 4 = bentuk dan teks 3D.
/// Versi susunan berkas proyek. Sejak 1.0 susunannya dibekukan: seluruh seri 1.x membuka berkas format 1 sampai 5,
/// dan hanya boleh menambah properti yang punya nilai bawaan. Lihat docs/10-FORMAT-PROYEK.md.
pub const FORMAT: u32 = 5;

/// Cara warna digabung dan ditampilkan. Bawaannya sama dengan proyek sebelum 0.19.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorSettings {
    /// Layer digabung sebagai cahaya linear.
    pub linear: bool,
    /// Nilai di atas putih dipertahankan saat layer digabung.
    pub hdr: bool,
    /// 0 = apa adanya, 1 = ACES Filmic, 2 = Soft Highlights, 3 = ACES 1.3, 4 = ACES 2.0, 5 = konfigurasi OpenColorIO.
    pub view: u32,
    /// Pencahayaan tampilan dalam stop, sebelum view transform.
    pub exposure: f64,
    /// Berkas `.ocio` beserta display dan view yang dipakai saat `view` = 5.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ocio: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ocio_display: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ocio_view: String,
}
impl Default for ColorSettings {
    fn default() -> Self {
        ColorSettings { linear: false, hdr: false, view: 0, exposure: 0., ocio: String::new(), ocio_display: String::new(), ocio_view: String::new() }
    }
}
impl ColorSettings {
    pub const VIEWS: [&'static str; 6] = ["None (sRGB / Rec.709)", "ACES Filmic", "Soft Highlights", "ACES 1.3 SDR", "ACES 2.0 SDR", "OpenColorIO Config"];
    pub fn plain(&self) -> bool {
        *self == Self::default()
    }
    pub fn has_view(&self) -> bool {
        self.view > 0 || self.exposure != 0.
    }
}

/// Proyek. Item dibungkus `Arc` sehingga snapshot undo dan thread render murah.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format: u32,
    pub items: Vec<Arc<Item>>,
    #[serde(default, skip_serializing_if = "ColorSettings::plain")]
    pub color: ColorSettings,
}
impl Default for Project {
    fn default() -> Self {
        Project { format: FORMAT, items: vec![], color: ColorSettings::default() }
    }
}

impl Project {
    pub fn item(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id).map(|i| &**i)
    }
    pub fn item_mut(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id).map(Arc::make_mut)
    }
    pub fn comp(&self, id: u64) -> Option<&Comp> {
        match &self.item(id)?.kind { ItemKind::Comp(c) => Some(c), _ => None }
    }
    pub fn comp_mut(&mut self, id: u64) -> Option<&mut Comp> {
        match &mut self.item_mut(id)?.kind { ItemKind::Comp(c) => Some(c), _ => None }
    }
    pub fn footage(&self, id: u64) -> Option<&Footage> {
        match &self.item(id)?.kind { ItemKind::Footage(f) => Some(f), _ => None }
    }
    pub fn add(&mut self, name: &str, kind: ItemKind, folder: Option<u64>) -> u64 {
        let id = next_id();
        self.items.push(Arc::new(Item { id, name: name.into(), folder, kind, label: 0, note: String::new() }));
        id
    }
    pub fn comps(&self) -> impl Iterator<Item = (u64, &str, &Comp)> {
        self.items.iter().filter_map(|i| if let ItemKind::Comp(c) = &i.kind { Some((i.id, i.name.as_str(), c)) } else { None })
    }
    pub fn item_size(&self, id: u64) -> Option<([f64; 2], f64)> {
        match &self.item(id)?.kind {
            ItemKind::Comp(c) => Some(([c.w as f64, c.h as f64], c.dur)),
            ItemKind::Footage(f) => { let z = f.size(); Some(([z.0 as f64, z.1 as f64], f.dur)) }
            ItemKind::Folder => None,
        }
    }
    /// Ukuran sumber layer dalam piksel; shape/teks memakai origin (0,0) tanpa ukuran tetap.
    pub fn layer_size(&self, comp: &Comp, l: &Layer) -> [f64; 2] {
        match &l.kind {
            LayerKind::Item(i) => self.item_size(*i).map_or([100.; 2], |s| s.0),
            LayerKind::Solid => l.root.child("source").and_then(|g| g.prop("size")).map_or([100.; 2], |p| p.value.v2().map(|v| v.max(1.).min(crate::registry::MAX_SIZE))),
            LayerKind::Null => [100.; 2],
            LayerKind::Mesh => l.root.child("mesh").and_then(|g| g.prop("size")).map_or([100.; 2], |p| { let v = p.value.v3(); [v[0], v[1]] }),
            _ => [comp.w as f64, comp.h as f64],
        }
    }
    /// Apakah comp `a` (langsung atau tidak) memuat item `b`.
    pub fn contains(&self, a: u64, b: u64) -> bool {
        a == b || self.comp(a).is_some_and(|c| c.layers.iter().any(|l| matches!(l.kind, LayerKind::Item(i) if self.contains(i, b))))
    }
    /// Apakah comp `a` memuat `b` lewat paling sedikit satu layer.
    pub fn contains_strict(&self, a: u64, b: u64) -> bool {
        self.comp(a).is_some_and(|c| c.layers.iter().any(|l| matches!(l.kind, LayerKind::Item(i) if self.contains(i, b))))
    }
    /// Betulkan isi yang tidak mungkin dibuat dari aplikasi (berkas rusak atau disunting tangan):
    /// ukuran dan durasi di luar batas, comp yang memuat dirinya sendiri, induk yang melingkar.
    fn sane(&mut self) {
        let num = |v: f64, a: f64, b: f64, d: f64| if v.is_finite() { v.clamp(a, b) } else { d };
        for it in &mut self.items {
            let ItemKind::Comp(c) = &mut Arc::make_mut(it).kind else { continue };
            c.w = c.w.clamp(1, 30000);
            c.h = c.h.clamp(1, 30000);
            c.fps = num(c.fps, 1., 999., 25.);
            c.dur = num(c.dur, 0.001, 86400., 10.);
            for i in 0..c.layers.len() {
                let l = &mut c.layers[i];
                (l.start, l.tin, l.tout) = (num(l.start, -1e6, 1e6, 0.), num(l.tin, -1e6, 1e6, 0.), num(l.tout, -1e6, 1e6, 0.));
                l.stretch = num(l.stretch, -9900., 9900., 100.);
                if l.stretch == 0. { l.stretch = 100. }
                let (id, mut up) = (l.id, l.parent);
                for _ in 0..=c.layers.len() {
                    let Some(u) = up else { break };
                    if u == id { c.layers[i].parent = None; break }
                    up = c.layers.iter().find(|l| l.id == u).and_then(|l| l.parent);
                }
            }
        }
        // Telusuri comp bersarang; layer yang menutup lingkaran dibuang.
        fn visit(p: &Project, a: u64, path: &mut Vec<u64>, done: &mut Vec<u64>, cut: &mut Vec<(u64, u64)>) {
            if done.contains(&a) { return }
            path.push(a);
            for l in p.comp(a).map_or(&[][..], |c| &c.layers) {
                if let LayerKind::Item(i) = l.kind { if path.contains(&i) { cut.push((a, l.id)) } else { visit(p, i, path, done, cut) } }
            }
            path.pop();
            done.push(a);
        }
        let (mut done, mut cut) = (vec![], vec![]);
        for i in self.items.iter().map(|i| i.id).collect::<Vec<_>>() { visit(self, i, &mut vec![], &mut done, &mut cut) }
        for (a, l) in cut { if let Some(c) = self.comp_mut(a) { c.layers.retain(|x| x.id != l) } }
    }
    pub fn to_json(&self) -> String {
        // Tanpa indentasi: proyek besar menjadi seperlima ukurannya, isinya sama.
        serde_json::to_string(self).expect("model selalu bisa diserialisasi")
    }
    pub fn from_json(s: &str) -> Result<Project, String> {
        // Nomor format dibaca lebih dulu: isi dari versi mendatang bisa saja tidak dikenali.
        #[derive(Deserialize)]
        struct Head { #[serde(default)] format: u32 }
        if let Ok(h) = serde_json::from_str::<Head>(s) {
            if h.format > FORMAT {
                return Err(format!("Proyek dibuat dengan Bernka Motion yang lebih baru (format {}). Perbarui aplikasi untuk membukanya.", h.format));
            }
        }
        let mut p: Project = serde_json::from_str(s).map_err(|e| format!("Berkas proyek rusak: {e}"))?;
        p.sane();
        p.format = FORMAT;
        let sizes: Vec<(u64, [f64; 2])> = p.items.iter().filter_map(|i| p.item_size(i.id).map(|s| (i.id, s.0))).collect();
        for it in &mut p.items {
            let it = Arc::make_mut(it);
            reserve(it.id);
            if let ItemKind::Comp(c) = &mut it.kind {
                let cs = [c.w as f64, c.h as f64];
                for l in &mut c.layers {
                    reserve(l.id);
                    let s = match l.kind { LayerKind::Item(i) => sizes.iter().find(|s| s.0 == i).map_or(cs, |s| s.1), _ => cs };
                    if matches!(l.kind, LayerKind::Shape | LayerKind::Text) && l.root.child("geometry").is_none() { l.root.items.push(Node::Group(new_group("geometry", s))) }
                    migrate(&mut l.root, s);
                    crate::registry::repair(&mut l.root, s);
                    reserve(l.root.max_id());
                }
            }
        }
        Ok(p)
    }
}
#[cfg(test)]
mod code_tests {
    use super::*;
    #[test]
    fn timecode_awal_dan_drop_frame() {
        let mut c = Comp::new(10, 10, 25., 10.);
        c.start = 90_000;
        assert_eq!((c.timecode(1.), c.length(1.)), ("01:00:01:00".into(), "00:00:01:00".into()));
        let c = Comp { drop: true, ..Comp::new(10, 10, 30000. / 1001., 4000.) };
        let at = |f: i64| c.length(c.time_of(f));
        assert_eq!([at(1799), at(1800), at(17982), at(107892)], ["00;00;59;29", "00;01;00;02", "00;10;00;00", "01;00;00;00"].map(String::from));
    }
}
