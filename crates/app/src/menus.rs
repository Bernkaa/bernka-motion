//! Perintah menu File, Edit, Layer, Animation, dan View yang tidak memerlukan alat khusus, beserta dialognya.
use crate::dock::Pane;
use crate::cmds::Cmd;
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use bm_core::ops::{self, EaseKind};
use bm_core::*;
use eframe::egui::{self, vec2, RichText, Sense, Stroke, Ui};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub enum Tool {
    Layer { id: u64, name: String, size: [f64; 2], color: [f64; 4], solid: bool },
    Stretch { factor: f64, hold: usize },
    Interp { time: usize, space: usize },
    Velocity { v_in: f64, x_in: f64, v_out: f64, x_out: f64 },
    Interpret { items: Vec<u64>, fps: f64, native: f64, loops: u32, look: bm_core::Interp2 },
    /// New Camera dan New Light; `light` berisi jenis, warna, intensitas, sudut, bayangan.
    Camera { id: Option<u64>, name: String, two: bool, focal: f64, film: f64, dof: bool, aperture: f64, focus: f64 },
    Light { id: Option<u64>, name: String, l: bm_core::Group },
    Time(String),
    Flow,
    Sketch { speed: f64, tol: f64 },
    Smooth { tol: f64 },
    Wiggle { freq: f64, mag: f64, jagged: bool, dims: usize },
    MaskTween { rate: f64, n: usize },
    Trace(crate::space::Trace),
    Space(String),
    Rename { item: bool, id: u64, s: String },
    More(crate::more::More),
}
const LABEL_NAMES: [&str; 16] = ["None", "Aqua", "Red", "Orange", "Fuchsia", "Sandstone", "Green", "Yellow", "Blue", "Sea Foam", "Pink", "Lavender", "Peach", "Brown", "Cyan", "Dark Green"];
/// Gaya layer dan efek yang mengerjakannya.
const STYLES: &[(&str, &str)] = &[
    ("Drop Shadow", "style.shadow"), ("Inner Shadow", "style.ishadow"), ("Outer Glow", "style.glow"), ("Inner Glow", "style.iglow"), ("Bevel and Emboss", "style.bevel"),
    ("Satin", "style.satin"), ("Color Overlay", "style.color"), ("Gradient Overlay", "style.gradient"), ("Stroke", "style.stroke"),
];

/// Susunan Layer Styles milik layer; dibuat bila belum ada dan selalu berada sesudah semua efek.
fn styles_of(l: &mut Layer, size: [f64; 2]) -> Option<&mut bm_core::Group> {
    let e = l.root.child_mut("effects")?;
    if !e.groups().any(|g| g.kind == "fx.styles") { e.items.push(Node::Group(new_group("fx.styles", size))) }
    e.items.iter_mut().find_map(|n| match n { Node::Group(g) if g.kind == "fx.styles" => Some(g), _ => None })
}
impl App {
    /// Berkas dan nomor layer PSD yang dipakai layer ini.
    fn psd_layer(&self, id: u64) -> Option<(String, usize)> {
        let LayerKind::Item(i) = self.layer(id)?.kind else { return None };
        let f = self.proj.footage(i)?;
        match f.kind { FootageKind::Psd { layer: Some(n) } => Some((f.path.clone(), n as usize)), _ => None }
    }
    /// Layer gambar dari PSD diganti layer teks; nama, waktu, efek, mask, dan induknya tetap.
    fn text_editable(&mut self, id: u64) {
        let Some((path, n)) = self.psd_layer(id) else { return };
        let (t, at) = match bm_media::psd::editable(std::path::Path::new(&path), n) { Ok(v) => v, Err(e) => return self.err(&e) };
        self.edit_layers("Convert to Editable Text", false, &[id], |l| {
            let (now, scale) = (l.tr("position").value.v3(), l.tr("scale").value.v2());
            let (p, r) = (t.tr("position").value.v3(), t.tr("rotation").value.num());
            // Bila layernya sudah dipindah atau diskalakan, teksnya mengikuti.
            let d = [(p[0] - at[0]) * scale[0] / 100., (p[1] - at[1]) * scale[1] / 100.];
            l.kind = LayerKind::Text;
            for k in ["geometry", "animators", "text"] { if let (None, Some(g)) = (l.root.child(k), t.root.child(k)) { l.root.items.insert(0, Node::Group(g.clone())) } }
            l.tr_mut("anchor").value = Value::V3([0.; 3]);
            let q = l.tr_mut("position");
            if q.keys.is_empty() { q.value = Value::V3([now[0] + d[0], now[1] + d[1], now[2]]) } else { for k in &mut q.keys { let v = k.v.v3(); k.v = Value::V3([v[0] + d[0], v[1] + d[1], v[2]]) } }
            let q = l.tr_mut("rotation");
            if q.keys.is_empty() { q.value = Value::Num(q.value.num() + r) }
        });
        self.say("Teks sekarang bisa disunting. Bila font aslinya belum terpasang, teks memakai font bawaan.");
    }
    fn style_add(&mut self, kind: &str) {
        let (ids, s) = (self.sel.clone(), self.size());
        let (mut last, mut open) = (None, vec![]);
        self.edit_layers("Layer Styles", false, &ids, |l| {
            let id = l.id;
            let Some(g) = styles_of(l, s) else { return };
            g.enabled = true;
            open.extend([id, g.uid]);
            let at = match g.items.iter_mut().position(|n| matches!(n, Node::Group(x) if x.kind == kind)) { Some(i) => i, None => { g.items.push(Node::Group(new_group(kind, s))); g.items.len() - 1 } };
            if let Node::Group(x) = &mut g.items[at] { x.enabled = true; last = Some(x.uid) }
        });
        if last.is_none() { return self.err("Pilih layer gambar, solid, shape, atau teks dulu") }
        self.tl.open.extend(open);
        self.group = last;
        self.open_pane(crate::dock::Pane::Effects);
    }
    fn style_all(&mut self) {
        let (ids, s) = (self.sel.clone(), self.size());
        self.edit_layers("Show All Layer Styles", false, &ids, |l| if let Some(g) = styles_of(l, s) {
            for (_, k) in STYLES { if !g.groups().any(|x| x.kind == *k) { let mut x = new_group(k, s); x.enabled = false; g.items.push(Node::Group(x)) } }
            g.items.sort_by_key(|n| match n { Node::Group(x) => 1 + STYLES.iter().position(|s| s.1 == x.kind).unwrap_or(99), _ => 0 });
        });
    }
    fn style_none(&mut self) {
        let ids = self.sel.clone();
        self.edit_layers("Remove All Layer Styles", false, &ids, |l| if let Some(e) = l.root.child_mut("effects") { e.items.retain(|n| !matches!(n, Node::Group(g) if g.kind == "fx.styles")) });
        self.group = None;
    }
}

fn fast_no(c: Cmd) -> usize {
    match c { Cmd::Fast1 => 1, Cmd::Fast2 => 2, Cmd::Fast3 => 3, _ => 0 }
}
fn view_no(c: Cmd) -> Option<usize> {
    use Cmd::*;
    [View0, View1, View2, View3, View4, View5, View6, View7, View8, View9].iter().position(|x| *x == c)
}
fn lay_no(c: Cmd) -> Option<usize> {
    [Cmd::Lay0, Cmd::Lay1, Cmd::Lay2, Cmd::Lay3].iter().position(|x| *x == c)
}
/// Efek terakhir yang dipasang: (jenis, nama).
pub fn last_fx(a: &App) -> Option<(String, String)> {
    let k = a.last_fx.as_ref()?;
    Some((k.clone(), group_spec(k)?.label.to_string()))
}
/// Kecepatan (satuan per detik) pada ujung `i` segmen a..b.
pub fn step(a: &Key, b: &Key) -> f64 {
    let (x, y) = (a.v.comps(), b.v.comps());
    let d = if x.len() == 1 { y[0] - x[0] } else { x.iter().zip(&y).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt() };
    d / (b.t - a.t).max(1e-9)
}
/// "1:02", "102" (1 detik 2 frame), "+15", atau "-10" menjadi waktu.
pub fn parse_time(s: &str, now: f64, c: &Comp) -> Option<f64> {
    let s = s.trim();
    let base = c.fps.round().max(1.) as i64;
    let frames = |s: &str| -> Option<i64> {
        let v: Vec<i64> = if s.contains([':', ';']) { s.split([':', ';']).map(|x| if x.is_empty() { Some(0) } else { x.parse().ok() }).collect::<Option<_>>()? } else {
            let n: i64 = s.parse().ok().filter(|n| (0..100_000_000).contains(n))?;
            vec![n / 1_000_000, n / 10_000 % 100, n / 100 % 100, n % 100]
        };
        if v.len() > 4 || v.iter().any(|x| *x < 0) { return None }
        let mut p = [0i64; 4];
        for (i, x) in v.iter().rev().enumerate() { p[3 - i] = *x }
        Some(((p[0] * 60 + p[1]) * 60 + p[2]) * base + p[3])
    };
    let f = if let Some(r) = s.strip_prefix('+') { c.frame_of(now) + frames(r)? } else if let Some(r) = s.strip_prefix('-') { c.frame_of(now) - frames(r)? } else { frames(s)? - c.start };
    Some(c.time_of(f.clamp(0, c.frames() - 1)))
}
/// Nama proyek berikutnya: "film 2.bmotion" sesudah "film.bmotion", "film 10" sesudah "film 9".
pub fn next_name(p: &Path) -> PathBuf {
    let stem = p.file_stem().map_or("Proyek".into(), |s| s.to_string_lossy().into_owned());
    let cut = stem.len() - stem.bytes().rev().take_while(u8::is_ascii_digit).count();
    let (base, num) = stem.split_at(cut);
    let (base, mut n, w) = match num.parse::<u64>() { Ok(n) if num.len() < 9 && !base.is_empty() => (base.to_string(), n, num.len()), _ => (format!("{stem} "), 1, 1) };
    loop {
        n += 1;
        let q = p.with_file_name(format!("{base}{n:0w$}.bmotion"));
        if !q.exists() { return q }
    }
}
/// Salin semua berkas yang dipakai proyek ke `dir` dan arahkan proyeknya ke sana.
pub fn collect(p: &Project, dir: &Path, name: &str, tick: &dyn Fn(usize, usize) -> bool) -> Result<(PathBuf, usize, Vec<String>), String> {
    let mut p = p.clone();
    let foot = dir.join("(Footage)");
    std::fs::create_dir_all(&foot).map_err(|e| e.to_string())?;
    let mut done: Vec<(String, String)> = vec![];
    let mut missing = vec![];
    let mut copy = |s: &str, sub: Option<&str>| -> Result<Option<String>, String> {
        if let Some(d) = done.iter().find(|d| d.0 == s) { return Ok(Some(d.1.clone())) }
        let src = Path::new(s);
        if !src.is_file() { if !missing.contains(&s.to_string()) { missing.push(s.to_string()) } return Ok(None) }
        let d = sub.map_or(foot.clone(), |n| foot.join(n));
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let n = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (mut q, mut k) = (d.join(&n), 1);
        while q.exists() { k += 1; q = d.join(format!("{k} {n}")) }
        std::fs::copy(src, &q).map_err(|e| format!("{n}: {e}"))?;
        done.push((s.into(), q.to_string_lossy().into_owned()));
        Ok(Some(done[done.len() - 1].1.clone()))
    };
    let ids: Vec<u64> = p.items.iter().map(|i| i.id).collect();
    for (k, id) in ids.iter().enumerate() {
        if !tick(k, ids.len()) { return Err("Dibatalkan".into()) }
        if let Some(mut f) = p.footage(*id).cloned() {
            if let FootageKind::Sequence { files } = &mut f.kind {
                let sub = format!("Urutan {id}");
                for s in files.iter_mut() { if let Some(q) = copy(s, Some(&sub))? { *s = q } }
                if let Some(s) = files.first() { f.path = s.clone() }
            } else if let Some(q) = copy(&f.path, None)? { f.path = q }
            if let Some(i) = p.item_mut(*id) { i.kind = ItemKind::Footage(f) }
        } else if let Some(c) = p.comp_mut(*id) {
            let mut bad = None;
            for l in &mut c.layers {
                l.root.visit_mut(&mut |q| if let (Value::Text(t), "file" | "lut" | "config") = (&mut q.value, q.key.as_str()) { if !t.is_empty() && Path::new(t.as_str()).is_file() { match copy(t, None) { Ok(Some(n)) => *t = n, Err(e) => bad = Some(e), _ => {} } } });
            }
            if let Some(e) = bad { return Err(e) }
        }
    }
    let n = done.len();
    let out = dir.join(format!("{name}.bmotion"));
    std::fs::write(&out, p.to_json()).map_err(|e| e.to_string())?;
    Ok((out, n, missing))
}

impl App {
    /// Tombol yang sama ditekan dua kali dalam waktu singkat.
    pub fn twice(&mut self, c: Cmd, ctx: &egui::Context) -> bool {
        let t = ctx.input(|i| i.time);
        let hit = self.last_cmd.is_some_and(|(k, p)| k == c && t - p < 0.45);
        self.last_cmd = (!hit).then_some((c, t));
        hit
    }
    fn on(&self, f: impl Fn(&Layer) -> bool) -> bool {
        self.sel.first().and_then(|i| self.layer(*i)).is_some_and(f)
    }
    pub fn checked(&self, c: Cmd) -> bool {
        use Cmd::*;
        match c {
            Loop => self.looping,
            EveryFrame => self.every_frame,
            IdleCache => self.prefs.play.idle,
            CacheFirst => self.prefs.play.cache_first,
            WinPreview | WinPrev => self.pane_open(Pane::Preview),
            TlWave => self.prefs.play.wave,
            FullView => self.full,
            ChR | ChG | ChB | ChA => self.view.channel == match c { ChR => 1, ChG => 2, ChB => 3, _ => 4 },
            MarkersLock => self.tl.lock_marks,
            VRulers => self.view.rulers,
            Roi => self.view.roi.is_some(),
            Fast0 | Fast1 | Fast2 | Fast3 => fast_no(c) == self.view.fast,
            ProxyUse => self.proxy_on(),
            SwKeep => self.on(|l| l.keep),
            QBest => self.on(|l| l.quality == 0),
            QDraft => self.on(|l| l.quality == 1),
            QWire => self.on(|l| l.quality == 2),
            QLinear => self.on(|l| !l.bicubic),
            QCubic => self.on(|l| l.bicubic),
            _ if view_no(c).is_some() => view_no(c) == Some(self.view.eye),
            _ if lay_no(c).is_some() => lay_no(c) == Some(self.view.layout),
            AxLocal => self.view.axis == 0,
            AxWorld => self.view.axis == 1,
            AxView => self.view.axis == 2,
            VGuides => self.view.lines,
            VSnapGuides => self.view.snap_lines,
            VLockGuides => self.view.lock_lines,
            VGrid => self.view.grid,
            VSnapGrid => self.view.snap_grid,
            VSafe => self.view.guides,
            VControls => self.view.overlay,
            VChecker => self.view.checker,
            Graph => self.tl.graph,
            WinInfo => self.pane_open(Pane::Info),
            WinAlign => self.pane_open(Pane::Align),
            WinChar => self.pane_open(Pane::Character),
            WinPara => self.pane_open(Pane::Paragraph),
            WinTrack => self.pane_open(Pane::Tracker),
            WinAudio => self.pane_open(Pane::Audio),
            WinPaint => self.pane_open(Pane::Paint),
            WinBrush => self.pane_open(Pane::Brushes),
            WinScope => self.pane_open(Pane::Scopes),
            WinView => self.pane_open(Pane::Viewer),
            WinProject => self.pane_open(Pane::Project),
            WinFx => self.pane_open(Pane::Effects),
            WinProps => self.pane_open(Pane::Props),
            WinLib => self.pane_open(Pane::Library),
            WinEss => self.pane_open(Pane::Essential),
            WinTime => self.pane_open(Pane::Timeline),
            ResAuto => self.view.res == 0,
            ResFull => self.view.res == 1,
            ResHalf => self.view.res == 2,
            ResThird => self.view.res == 3,
            ResQuarter => self.view.res == 4,
            GuideLayer => self.on(|l| l.guide),
            Toggle3d => self.on(|l| l.three_d),
            Collapse => self.on(|l| l.collapse),
            Remap => self.on(|l| l.remap),
            SwLock => self.on(|l| l.lock),
            SwShy => self.on(|l| l.shy),
            SwVideo => self.on(|l| l.visible),
            SwAudio => self.on(|l| l.audio),
            SwSolo => self.on(|l| l.solo),
            SwFx => self.on(|l| l.fx_on),
            SwBlur => self.on(|l| l.motion_blur),
            SwAdj => self.on(|l| l.adjustment),
            OrientOff => self.on(|l| l.orient == 0),
            OrientPath => self.on(|l| l.orient == 1),
            OrientCam => self.on(|l| l.orient == 2),
            BlendOff => self.on(|l| l.frame_blend == FrameBlend::Off),
            BlendMix => self.on(|l| l.frame_blend == FrameBlend::Mix),
            BlendMotion => self.on(|l| l.frame_blend == FrameBlend::Motion),
            _ => false,
        }
    }
    pub fn extra_enabled(&self, c: Cmd) -> Option<bool> {
        use Cmd::*;
        let foot = || self.items.iter().any(|i| self.proj.footage(*i).is_some());
        let some = !self.sel.is_empty();
        let text = || self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| l.kind == LayerKind::Text);
        let mask = || self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| l.masks().next().is_some());
        let timed = || self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| matches!(l.kind, LayerKind::Item(i) if self.proj.item_size(i).is_some_and(|s| s.1 > 0.)));
        Some(match c {
            OpenLast => !self.prefs.recent.is_empty(),
            PasteAt | PasteRev => self.comp.is_some(),
            Rename => self.sel.len() == 1 || self.items.len() == 1,
            MoveStart | MoveEnd | Later | Earlier | Later10 | Earlier10 | WorkSel => some,
            KeysLeft10 | KeysRight10 => !self.keys.is_empty(),
            IdleCache | CacheFirst | WinPreview | WinPrev | TlWave | FullView | Zoom100 | ChR | ChG | ChB | ChA => true,
            CloseProj | SaveCopy | IncSave | Merge | Unused | PurgeAll | WinReset | WinInfo | WinAlign | WinAudio | WinChar | WinPara | WinTrack | WinScope | WinView | WinPaint | WinBrush | VRulers | VGuides | VSnapGuides | VLockGuides | VGrid | VSnapGrid | VSafe | VControls | VChecker => true,
            Revert => self.path.is_some() && self.dirty(),
            Collect => !self.proj.items.is_empty() && self.task.is_none(),
            FromSel => self.items.iter().any(|i| self.proj.item_size(*i).is_some()),
            AddToComp => self.comp.is_some() && self.items.iter().any(|i| self.proj.item_size(*i).is_some()),
            Reduce => self.comp.is_some(),
            Interpret => self.items.iter().any(|i| self.proj.footage(*i).is_some_and(|f| f.w > 0 || f.dur > 0.)),
            Replace | ShowFile => foot() || self.layer_footage().is_some(),
            Reload => foot() || self.comp.is_some(),
            Roi | LookAll => self.comp.is_some(),
            Fast0 | Fast1 | Fast2 | Fast3 | SpaceNew | SpaceSave => true,
            PlayB => self.comp.is_some(),
            ProxyMake | ProxyFile => self.proxy_ready(false),
            ProxyUse | ProxyDel => self.proxy_ready(true),
            SwKeep | QBest | QDraft | QWire | QLinear | QCubic => some,
            AutoTrace => self.sel.len() == 1,
            MarkersSrc => self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| matches!(l.kind, LayerKind::Item(i) if self.proj.comp(i).is_some())),
            LookSel => some,
            _ if view_no(c).is_some() || lay_no(c).is_some() => self.comp.is_some(),
            AxLocal | AxWorld | AxView => true,
            CropRoi => self.view.roi.is_some() && self.comp.is_some(),
            Sketch | OpenLayer => self.sel.len() == 1,
            Smooth => self.keys.len() > 2,
            Wiggle | MaskTween => self.keys.len() > 1,
            PurgeUndo => self.hist.undo_label().is_some(),
            CopyLinks => self.picked().is_some(),
            CopyExpr => self.picked().is_some_and(|(_, _, p)| p.expr.is_some()),
            LabelGroup | LayerSet | NewMask | SwLock | SwShy | SwVideo | SwHide | SwAudio | SwSolo | SwFx | SwBlur | SwAdj | ResetTr | FitW | FitH | OrientOff | OrientPath | OrientCam | Stretch | GuideLayer | NextBlend | PrevBlend | Front | Back => some,
            FxNone => self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| l.effects().next().is_some()),
            MaskReset | MaskInv | MaskDel | MaskNone | LockMasks | UnlockMasks => mask(),
            ImportMany | ColSwitch | ColParent | Space1 | Space2 | Space3 => true,
            ReplaceSrc => some && self.items.iter().any(|i| self.proj.item_size(*i).is_some()),
            EditOrig => foot() || self.layer_footage().is_some(),
            StretchIn | StretchOut | TlOpen | TlTop | CastShadow => some,
            KeysPrev | KeysNext | KeysEqual => !self.keys.is_empty(),
            MaskLock => mask() && self.group.is_some(),
            RotoBez | PathClosed | FirstVertex | ReversePath | ConvertVert | FreePath => self.has_act(),
            ToBezier | GroupShapes => self.on(|l| l.kind == LayerKind::Shape),
            UngroupShapes => self.on(|l| l.kind == LayerKind::Shape) && self.group.is_some(),
            PointNulls | NullPoints | NullTrace => some,
            Freeze | FreezeEnd => timed(),
            TextShapes | TextMasks | TextClear => text(),
            TextEditable => self.sel.iter().any(|i| self.psd_layer(*i).is_some()),
            OrbitNull => self.cur().is_some_and(|c| c.layers.iter().any(|l| l.kind == LayerKind::Camera)),
            PreRender => self.comp.is_some(),
            CamView => self.comp.is_some() && self.view.eye >= 7,
            FocusPoi => self.camera().is_some(),
            Scenes => self.one().is_some_and(|l| matches!(l.kind, LayerKind::Item(i) if self.proj.footage(i).is_some_and(|f| f.kind == FootageKind::Video))),
            FocusLayer | FocusLink => some && self.cur().is_some_and(|c| c.layers.iter().any(|l| l.kind == LayerKind::Camera)),
            ShowSource => self.on(|l| matches!(l.kind, LayerKind::Item(_))),
            FxLast => some && self.last_fx.is_some(),
            KeyInterp | KeyVel | KeysRev | KeysExp => !self.keys.is_empty(),
            AddExpr => self.picked().is_some(),
            _ => return None,
        })
    }
    /// Footage yang dipakai layer terpilih.
    fn layer_footage(&self) -> Option<u64> {
        self.sel.iter().filter_map(|i| self.layer(*i)).find_map(|l| match l.kind { LayerKind::Item(i) if self.proj.footage(i).is_some() => Some(i), _ => None })
    }
    pub fn target_footage(&self) -> Vec<u64> {
        let v: Vec<u64> = self.items.iter().copied().filter(|i| self.proj.footage(*i).is_some()).collect();
        if v.is_empty() { self.layer_footage().into_iter().collect() } else { v }
    }
    /// Properti yang sedang dipilih di timeline.
    fn picked(&self) -> Option<(&Layer, &Group, &Prop)> {
        let (l, u) = self.prop.or_else(|| self.keys.first().map(|k| (k.layer, k.prop)))?;
        let l = self.layer(l)?;
        let (g, p) = l.root.find_prop(u)?;
        Some((l, g, p))
    }
    pub fn camera(&self) -> Option<&Layer> {
        let c = self.cur()?;
        c.layers.iter().find(|l| l.kind == LayerKind::Camera && self.sel.contains(&l.id)).or_else(|| c.layers.iter().find(|l| l.kind == LayerKind::Camera && l.active(self.time)))
    }
    fn toggle(&mut self, label: &str, get: fn(&mut Layer) -> &mut bool) {
        let ids = self.sel.clone();
        let Some(v) = ids.first().and_then(|i| self.layer(*i)).map(|l| !*get(&mut l.clone())) else { return };
        self.edit_layers(label, false, &ids, |l| *get(l) = v);
    }
    fn fit_axis(&mut self, ax: usize) {
        let (size, t) = (self.size(), self.time);
        for id in self.sel.clone() {
            let Some(b) = self.layer_bounds(id) else { continue };
            let k = size[ax] / (b[ax + 2] - b[ax]).max(1.) * 100.;
            let a = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2., 0.];
            self.edit_layers("Fit to Comp", true, &[id], |l| { let lt = l.local(t); let z = l.tr("position").at(lt).v3()[2]; l.tr_mut("anchor").set(lt, Value::V3(a)); l.tr_mut("scale").set(lt, Value::V3([k, k, 100.])); l.tr_mut("position").set(lt, Value::V3([size[0] / 2., size[1] / 2., z])) });
        }
        self.gesture += 1;
    }
    /// Buang cache supaya berkas dibaca ulang dari disk.
    fn reread(&mut self) {
        self.engine.clear();
        self.stale();
    }
    pub fn extra(&mut self, c: Cmd, ctx: &egui::Context) {
        use Cmd::*;
        let (t, ids) = (self.time, self.sel.clone());
        let fd = self.cur().map_or(0.04, |c| 1. / c.fps);
        match c {
            // ---------- File ----------
            OpenLast => if let Some(p) = self.prefs.recent.first().cloned() { self.guard(After::Open(Some(p)), ctx) },
            PasteAt | PasteRev => { self.paste_how = if c == PasteAt { 1 } else { 2 }; ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste) }
            Rename => {
                let t = if let [i] = self.sel[..] { self.layer(i).map(|l| (false, i, l.name.clone())) } else { self.items.first().and_then(|i| self.proj.item(*i)).map(|i| (true, i.id, i.name.clone())) };
                if let Some((item, id, s)) = t { self.dialog = Some(Dialog::Tool(Tool::Rename { item, id, s })) }
            }
            Find => self.tl.find = true,
            Roi => if self.view.roi.take().is_none() { self.set_tool(crate::state::Tool::Roi) },
            CropRoi => self.crop_to_roi(),
            Fast0 | Fast1 | Fast2 | Fast3 => { self.view.fast = fast_no(c); if c == Fast2 { self.say("Draft: tanpa motion blur, cahaya 3D, dan depth of field. Hanya untuk pratinjau.") } }
            ProxyMake => self.proxy_make(),
            ProxyFile => self.proxy_file(),
            ProxyUse => self.proxy_toggle(false),
            ProxyDel => self.proxy_toggle(true),
            SwKeep => self.toggle("Preserve Underlying Transparency", |l| &mut l.keep),
            QBest | QDraft | QWire => { let q = match c { QBest => 0, QDraft => 1, _ => 2 }; self.edit_layers("Quality", false, &ids, |l| l.quality = q) }
            QLinear | QCubic => self.edit_layers("Sampling", false, &ids, |l| l.bicubic = c == QCubic),
            AutoTrace => self.dialog = Some(Dialog::Tool(Tool::Trace(Default::default()))),
            MarkersSrc => self.markers_from_source(),
            SpaceNew => self.dialog = Some(Dialog::Tool(Tool::Space(String::new()))),
            SpaceSave => { let n = self.prefs.space.clone(); self.space_save(&n) }
            OpenLayer => if let [i] = ids[..] { self.open_layer(i) },
            _ if view_no(c).is_some() => self.set_eye(view_no(c).unwrap_or(0)),
            _ if lay_no(c).is_some() => self.set_layout(lay_no(c).unwrap_or(0)),
            AxLocal | AxWorld | AxView => self.view.axis = match c { AxLocal => 0, AxWorld => 1, _ => 2 },
            LookSel => self.look_at(&ids, self.view.eye),
            LookAll => self.look_at(&[], self.view.eye),
            Sketch => self.dialog = Some(Dialog::Tool(Tool::Sketch { speed: 100., tol: 2. })),
            Smooth => self.dialog = Some(Dialog::Tool(Tool::Smooth { tol: 1. })),
            Wiggle => self.dialog = Some(Dialog::Tool(Tool::Wiggle { freq: 5., mag: 10., jagged: false, dims: 3 })),
            MaskTween => { let r = self.cur().map_or(30., |c| c.fps); self.dialog = Some(Dialog::Tool(Tool::MaskTween { rate: r, n: 100 })) }
            KeysAll => if let Some(c) = self.cur() {
                let mut v = vec![];
                for l in c.layers.iter().filter(|l| (ids.is_empty() || ids.contains(&l.id)) && !l.lock) { l.root.visit(&mut |_, p| v.extend(p.keys.iter().map(|k| KeySel { layer: l.id, prop: p.uid, t: us(k.t) }))) }
                self.keys = v;
            },
            KeysNone => self.keys.clear(),
            PlayAudio => if self.playing { self.stop() } else { self.start(true) },
            IdleCache => { self.prefs.play.idle = !self.prefs.play.idle; self.prefs.save() }
            CacheFirst => { self.prefs.play.cache_first = !self.prefs.play.cache_first; self.prefs.save() }
            WinPreview | WinPrev => self.toggle_pane(Pane::Preview),
            TlWave => { self.prefs.play.wave = !self.prefs.play.wave; self.prefs.save() }
            FullView => self.maximize(ctx),
            ChR | ChG | ChB | ChA => { let n = match c { ChR => 1, ChG => 2, ChB => 3, _ => 4 }; self.view.channel = if self.view.channel == n { 0 } else { n } }
            Zoom100 => { (self.view.zoom, self.view.fit, self.view.pan) = (1., false, egui::Vec2::ZERO) }
            MoveStart => self.edit_layers("Move to Start", false, &ids, |l| l.shift(-l.tin)),
            MoveEnd => { let d = self.cur().map_or(0., |c| c.dur); self.edit_layers("Move to End", false, &ids, |l| l.shift(d - l.tout)) }
            Later | Earlier | Later10 | Earlier10 => { let d = fd * match c { Later => 1., Earlier => -1., Later10 => 10., _ => -10. }; self.edit_layers("Move Layer", true, &ids, |l| l.shift(d)) }
            KeysLeft10 => self.nudge_keys(-10),
            KeysRight10 => self.nudge_keys(10),
            WorkStart => if let Some(t) = self.cur().map(|c| c.work.0) { self.seek(t) },
            WorkEnd => if let Some(t) = self.cur().map(|c| c.work.1 - fd) { self.seek(t) },
            WorkAll => self.edit_comp("Work area", false, |c| c.work = (0., c.dur)),
            WorkSel => self.edit_comp("Work area", false, |c| { let v: Vec<(f64, f64)> = c.layers.iter().filter(|l| ids.contains(&l.id)).map(|l| (l.tin, l.tout)).collect(); let (a, z) = v.iter().fold((f64::MAX, f64::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1))); let (a, z) = (a.clamp(0., c.dur - 1. / c.fps), z.clamp(0., c.dur)); if z > a { c.work = (a, z) } }),
            TlIn | TlOut => { let k = if c == TlIn { 1.5 } else { 1. / 1.5 }; let x = ((t - self.tl.off) as f32) * self.tl.pps; self.tl.pps = (self.tl.pps * k).clamp(0.5, 4000.); self.tl.off = (t - (x / self.tl.pps) as f64).max(0.); self.tl.fit = false }
            TlFrame => { self.tl.pps = (14. / fd as f32).clamp(0.5, 4000.); self.tl.off = (t - 15. * fd).max(0.); self.tl.fit = false }
            TlNow => { self.tl.off = (t - 300. / self.tl.pps as f64).max(0.); self.tl.fit = false }
            ShowL => self.show(crate::timeline::Reveal::In(&[("audio", "*")])),
            ShowLL => self.show(crate::timeline::Reveal::Wave),
            ShowF => self.show(crate::timeline::Reveal::In(&[("mask", "feather")])),
            ShowTT => self.show(crate::timeline::Reveal::In(&[("mask", "opacity")])),
            ShowMM => self.show(crate::timeline::Reveal::In(&[("mask", "*")])),
            ShowRR => self.show(crate::timeline::Reveal::In(&[("remap", "time")])),
            ShowAA => self.show(crate::timeline::Reveal::In(&[("material", "*"), ("geometry", "*")])),
            ShowSS => { let mut v: Vec<u64> = self.keys.iter().map(|k| k.prop).chain(self.prop.map(|p| p.1)).collect(); v.sort_unstable(); v.dedup(); if v.is_empty() { self.err("Pilih properti atau keyframe dulu") } else { self.show(crate::timeline::Reveal::Only(v)) } }
            CloseProj => self.guard(After::New, ctx),
            SaveCopy => if let Some(f) = rfd::FileDialog::new().add_filter("Proyek Bernka Motion", &["bmotion"]).set_file_name("Salinan.bmotion").save_file() {
                match std::fs::write(&f, self.proj.to_json()) { Ok(()) => self.say("Salinan disimpan. Yang terbuka tetap proyek aslinya."), Err(e) => self.err(format!("Salinan tidak bisa disimpan: {e}")) }
            },
            IncSave => match self.path.clone() {
                None => { self.save(true); }
                Some(p) => { let n = next_name(&p); self.path = Some(n.clone()); if self.save(false) { self.say(format!("Disimpan sebagai {}", n.file_name().unwrap_or_default().to_string_lossy())) } else { self.path = Some(p) } }
            },
            Revert => if let Some(p) = self.path.clone() {
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| Project::from_json(&s)) {
                    Ok(mut n) => { if let Some(d) = p.parent() { bm_media::relink(&mut n, d); } self.edit("Revert", false, |p| *p = n); self.saved = self.proj.clone(); self.reread(); self.say_undo("Kembali ke versi terakhir yang disimpan") }
                    Err(e) => self.err(format!("Proyek tidak bisa dibaca ulang: {e}")),
                }
            },
            FromSel => { let v: Vec<u64> = self.items.iter().copied().filter(|i| self.proj.item_size(*i).is_some()).collect(); if v.len() > 1 { self.dialog = Some(Dialog::Tool(Tool::More(crate::more::More::FromSel { single: true, still: if self.prefs.more.still_len > 0. { self.prefs.more.still_len } else { 5. }, seq: false, overlap: false, dur: 1., fade: 0 }))) } else { self.comp_from(&v) } }
            AddToComp => for i in self.items.clone().into_iter().filter(|i| self.proj.item_size(*i).is_some()).collect::<Vec<_>>() { self.insert_item(i) },
            Collect => self.collect_files(),
            Merge => { let mut n = 0; self.edit("Consolidate All Footage", false, |p| n = ops::consolidate(p)); self.say(if n > 0 { format!("{n} footage kembar disatukan") } else { "Tidak ada footage kembar".into() }) }
            Unused | Reduce => {
                let keep: Vec<u64> = if c == Reduce { let v: Vec<u64> = self.items.iter().copied().filter(|i| self.proj.comp(*i).is_some()).collect(); if v.is_empty() { self.comp.into_iter().collect() } else { v } } else { vec![] };
                let gone = ops::unused(&self.proj, &keep);
                if gone.is_empty() { return self.say("Semua item masih dipakai") }
                self.edit(if c == Reduce { "Reduce Project" } else { "Remove Unused Footage" }, false, |p| ops::delete_items(p, &gone));
                self.items.clear();
                self.say_undo(format!("{} item yang tidak dipakai dibuang dari proyek. Berkasnya di disk tetap ada.", gone.len()));
            }
            Interpret => {
                let items: Vec<u64> = self.items.iter().copied().filter(|i| self.proj.footage(*i).is_some_and(|f| f.w > 0 || f.dur > 0.)).collect();
                if let Some(f) = items.first().and_then(|i| self.proj.footage(*i)) { self.dialog = Some(Dialog::Tool(Tool::Interpret { fps: f.fps, native: f.fps / f.rate.max(1e-9), loops: f.loops, look: f.interp.clone(), items })) }
            }
            Replace => if let Some(id) = self.target_footage().first().copied() {
                let all: Vec<&str> = [bm_media::IMAGE_EXT, bm_media::VIDEO_EXT, bm_media::AUDIO_EXT, bm_media::MODEL_EXT].concat();
                if let Some(f) = rfd::FileDialog::new().add_filter("Media", &all).pick_file() {
                    match bm_media::probe(&f) {
                        Ok(n) => {
                            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            self.edit("Replace Footage", false, |p| if let Some(i) = p.item_mut(id) { i.name = name; i.kind = ItemKind::Footage(n) });
                            self.reread();
                            self.say("Footage diganti. Semua layer yang memakainya ikut berubah.");
                        }
                        Err(e) => self.err(e),
                    }
                }
            },
            Reload => { self.reread(); self.say("Berkas dibaca ulang dari disk") }
            ShowFile => if let Some(f) = self.target_footage().first().and_then(|i| self.proj.footage(*i)) { reveal(Path::new(&f.path)) },
            // ---------- Edit ----------
            CopyLinks => if let Some(s) = self.picked().map(|(l, g, p)| crate::timeline::link(l, g, p)) { ctx.copy_text(s); self.say("Tautan properti disalin. Tempel di ekspresi properti lain.") },
            CopyExpr => if let Some(s) = self.picked().and_then(|x| x.2.expr.clone()) { ctx.copy_text(s); self.say("Ekspresi disalin") },
            Lift | Extract => { self.edit_comp(if c == Lift { "Lift Work Area" } else { "Extract Work Area" }, false, |k| ops::cut_range(k, &ids, c == Extract)); self.fix_selection() }
            LabelGroup => if let Some(k) = ids.first().and_then(|i| self.layer(*i)).map(|l| l.color) { self.sel = self.cur().map_or(vec![], |c| c.layers.iter().filter(|l| l.color == k).map(|l| l.id).collect()) },
            PurgeAll => { self.engine.disk.clear(); self.reread(); self.say("Cache memori dan disk dikosongkan") }
            PurgeUndo => { self.hist = Default::default(); self.say("Riwayat Undo dikosongkan") }
            // ---------- Composition ----------
            Flow => self.dialog = Some(Dialog::Tool(Tool::Flow)),
            GoTime => if let Some(s) = self.cur().map(|c| c.timecode(t)) { self.dialog = Some(Dialog::Tool(Tool::Time(s))) },
            // ---------- Layer ----------
            LayerSet => if let Some(l) = ids.first().and_then(|i| self.layer(*i)) {
                if let Some(d) = self.cam_form(Some(l.id)) { self.dialog = Some(Dialog::Tool(d)); return }
                let g = (l.kind == LayerKind::Solid).then(|| l.root.child("source")).flatten();
                let (size, color) = g.map_or(([0.; 2], [1.; 4]), |g| (g.prop("size").map_or([0.; 2], |p| p.value.v2()), g.prop("color").map_or([1.; 4], |p| p.value.color())));
                self.dialog = Some(Dialog::Tool(Tool::Layer { id: l.id, name: l.name.clone(), size, color, solid: g.is_some() }));
            },
            NewMask => for id in ids {
                let Some(b) = self.layer_bounds(id) else { continue };
                if self.layer(id).is_some_and(|l| l.root.child("masks").is_some()) { self.add_mask(id, BPath::rect(b[0], b[1], b[2] - b[0], b[3] - b[1])) }
            },
            MaskReset | MaskInv | MaskDel => {
                let g = self.group;
                let pick: Vec<u64> = ids.iter().filter_map(|i| self.layer(*i)).flat_map(|l| l.masks().map(|m| m.uid).collect::<Vec<_>>()).collect();
                let pick = match g.filter(|g| pick.contains(g)) { Some(g) => vec![g], None => pick };
                let b: Vec<(u64, [f64; 4])> = ids.iter().filter_map(|i| Some((*i, self.layer_bounds(*i)?))).collect();
                self.edit_layers(match c { MaskReset => "Reset Mask", MaskInv => "Invert Mask", _ => "Remove Mask" }, false, &ids, |l| for m in &pick {
                    if c == MaskDel { l.root.remove_group(*m); continue }
                    let b = b.iter().find(|x| x.0 == l.id).map(|x| x.1);
                    let Some(m) = l.root.find_group_mut(*m) else { continue };
                    if c == MaskInv { if let Some(p) = m.prop_mut("invert") { p.value = Value::Num((p.value.num() < 0.5) as u8 as f64) } } else if let (Some(p), Some(b)) = (m.prop_mut("path"), b) { p.keys.clear(); p.value = Value::Path(BPath::rect(b[0], b[1], b[2] - b[0], b[3] - b[1])) }
                });
                if c == MaskDel { self.group = None }
            }
            ImportMany => self.run(Import, ctx),
            ReplaceSrc | EditOrig | MiniFlow | LastComp | StretchIn | StretchOut | SelNext | SelPrev | KeysPrev | KeysNext | KeysEqual | ColSwitch | ColParent | TlOpen | TlTop | PrevEdge | NextEdge | Space1 | Space2 | Space3 | CloseTab | CastShadow => self.tl_cmd(c, ctx),
            MaskLock | LockMasks | UnlockMasks | RotoBez | PathClosed | FirstVertex | ReversePath | ConvertVert | FreePath | ToBezier => self.path_cmd(c),
            MaskNone => { self.edit_layers("Remove All Masks", false, &ids, |l| if let Some(m) = l.root.child_mut("masks") { m.items.clear() }); self.group = None }
            SwLock => self.toggle("Lock Layer", |l| &mut l.lock),
            SwUnlock => self.edit_comp("Unlock All Layers", false, |c| c.layers.iter_mut().for_each(|l| l.lock = false)),
            SwShy => self.toggle("Shy", |l| &mut l.shy),
            SwVideo => self.toggle("Toggle Video", |l| &mut l.visible),
            SwAudio => self.toggle("Toggle Audio", |l| &mut l.audio),
            SwSolo => self.toggle("Solo", |l| &mut l.solo),
            SwFx => self.toggle("Toggle Effects", |l| &mut l.fx_on),
            SwBlur => self.toggle("Motion Blur", |l| &mut l.motion_blur),
            SwAdj => self.toggle("Adjustment Layer", |l| &mut l.adjustment),
            SwHide => self.edit_comp("Hide Other Video", false, |c| c.layers.iter_mut().filter(|l| l.is_visual()).for_each(|l| l.visible = ids.contains(&l.id))),
            SwShow => self.edit_comp("Show All Video", false, |c| c.layers.iter_mut().filter(|l| l.is_visual()).for_each(|l| l.visible = true)),
            GuideLayer => { self.toggle("Guide Layer", |l| &mut l.guide); if self.on(|l| l.guide) { self.say("Layer ini hanya tampak saat mengedit, tidak ikut dirender") } }
            OrientOff | OrientPath | OrientCam => {
                let v = match c { OrientOff => 0, OrientPath => 1, _ => 2 };
                self.edit_layers("Auto-Orient", false, &ids, |l| { l.orient = v; if v == 2 && l.is_visual() { l.three_d = true } });
                if v == 1 && !self.on(|l| l.tr("position").animated() || l.tr("position").expr.is_some()) { self.say("Layer akan berputar mengikuti arah geraknya begitu Position punya keyframe") }
            }
            ResetTr => {
                let (cs, b) = (self.size(), ids.iter().filter_map(|i| Some((*i, self.layer(*i)?.kind.clone(), self.layer_bounds(*i)))).collect::<Vec<_>>());
                self.edit_layers("Reset Transform", false, &ids, |l| {
                    let lt = l.local(t);
                    let Some((_, k, b)) = b.iter().find(|x| x.0 == l.id) else { return };
                    let a = match (k, b) { (LayerKind::Text | LayerKind::Shape | LayerKind::Camera | LayerKind::Light, _) | (_, None) => [0.; 3], (_, Some(b)) => [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2., 0.] };
                    let cam = matches!(k, LayerKind::Camera);
                    for (n, v) in [("anchor", Value::V3(a)), ("position", Value::V3([cs[0] / 2., cs[1] / 2., if cam { -cs[0] * 50. / 36. } else { 0. }])), ("scale", Value::V3([100.; 3])), ("rotation", Value::Num(0.)), ("rotation_x", Value::Num(0.)), ("rotation_y", Value::Num(0.)), ("orientation", Value::V3([0.; 3])), ("opacity", Value::Num(100.))] {
                        if l.transform().prop(n).is_none() { continue }
                        let p = l.tr_mut(n);
                        if p.split.is_some() { let q = v.v3(); for (p, x) in p.parts_mut().into_iter().zip(q) { p.set(lt, Value::Num(x)) } } else { p.set(lt, v) }
                    }
                });
            }
            FitW => self.fit_axis(0),
            FitH => self.fit_axis(1),
            Stretch => if let Some(f) = ids.first().and_then(|i| self.layer(*i)).map(|l| l.stretch) { self.dialog = Some(Dialog::Tool(Tool::Stretch { factor: f, hold: 0 })) },
            Freeze | FreezeEnd => {
                let (p, end) = (self.proj.clone(), self.cur().map_or(10., |c| c.dur));
                self.edit_layers(if c == Freeze { "Freeze Frame" } else { "Freeze On Last Frame" }, false, &ids, |l| {
                    let LayerKind::Item(i) = l.kind else { return };
                    let Some(d) = p.item_size(i).map(|s| s.1).filter(|d| *d > 0.) else { return };
                    if c == Freeze {
                        let lt = l.local(t);
                        let s = if l.remap { l.root.child("remap").and_then(|g| g.prop("time")).map_or(lt, |p| p.at(lt).num()) } else { lt };
                        ops::freeze(l, s.clamp(0., (d - 1e-3).max(0.)), d);
                    } else {
                        ops::enable_remap(l, d, true);
                        l.tout = l.tout.max(end);
                    }
                });
            }
            NextBlend | PrevBlend => {
                let n = Blend::ALL.len();
                self.edit_layers("Blending Mode", false, &ids, |l| { let i = Blend::ALL.iter().position(|b| b.0 == l.blend).unwrap_or(0); l.blend = Blend::ALL[(i + if c == NextBlend { 1 } else { n - 1 }) % n].0 });
                if let Some(b) = ids.first().and_then(|i| self.layer(*i)).map(|l| l.blend.label()) { self.say(b) }
            }
            Front | Back => self.edit_comp("Layer Order", false, |k| { let n = k.layers.len() as i32; ops::reorder(k, &ids, if c == Front { -n } else { n }) }),
            TextEditable => for id in ids { self.text_editable(id) },
            TextShapes | TextMasks => for id in ids { self.text_outline(id, c == TextMasks) },
            PointNulls | NullPoints | NullTrace => self.null_cmd(c),
            GroupShapes | UngroupShapes => self.shape_group(c),
            OrbitNull => if let Some((cam, tgt)) = self.camera().map(|l| (l.id, l.root.child("camera").and_then(|g| g.prop("target")).map(|p| p.at(l.local(t)).v3()))) {
                let (s, d) = (self.size(), self.cur().map_or(10., |c| c.dur));
                let mut l = Layer::new("Orbit Null", LayerKind::Null, d, s);
                l.three_d = true;
                l.tr_mut("position").value = Value::V3(tgt.unwrap_or([s[0] / 2., s[1] / 2., 0.]));
                let Some(n) = self.add_layer(l) else { return };
                let cid = self.comp.unwrap_or(0);
                self.edit("Create Orbit Null", false, |p| { ops::set_parent(p, cid, cam, Some(n), t); });
                self.say("Putar Y Rotation pada Orbit Null untuk mengitari adegan");
            },
            FocusLayer => if let (Some(cam), Some(id)) = (self.camera().map(|l| l.id), ids.iter().copied().find(|i| self.layer(*i).is_some_and(|l| l.kind != LayerKind::Camera))) {
                let p = self.proj.clone();
                let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
                let Some(l) = c.layer(id) else { return };
                let d = eval::camera_view(&p, c, t).view.transform_point3(eval::layer_matrix(&p, c, l, t).transform_point3(Default::default())).z;
                self.edit_layers("Set Focus Distance", false, &[cam], |l| { let lt = l.local(t); if let Some(q) = l.root.child_mut("camera").and_then(|g| g.prop_mut("focus")) { q.set(lt, Value::Num(d.max(1.))) } });
                self.say(format!("Jarak fokus kamera: {d:.0} px"));
            },
            ShowSource => if let Some(LayerKind::Item(i)) = ids.first().and_then(|i| self.layer(*i)).map(|l| l.kind.clone()) { self.open_pane(crate::dock::Pane::Project); self.item_search.clear(); self.items = vec![i] },
            // ---------- Effect dan Animation ----------
            FxLast => if let Some((k, _)) = last_fx(self) { self.add_effect(&k, ctx) },
            FxNone => { self.edit_layers("Remove All Effects", false, &ids, |l| if let Some(g) = l.root.child_mut("effects") { g.items.retain(|n| matches!(n, Node::Group(g) if g.kind == "fx.styles")) }); self.group = None }
            TextClear => self.edit_layers("Remove All Text Animators", false, &ids, |l| if let Some(g) = l.root.child_mut("animators") { g.items.clear() }),
            AddExpr => if let Some((l, p)) = self.picked().map(|(l, _, p)| (l.clone(), p.clone())) { self.open_expr(&l, &p) },
            KeyInterp => if let Some(k) = self.keys.first().cloned().and_then(|k| self.layer(k.layer)?.root.find_prop(k.prop)?.1.keys.iter().find(|x| us(x.t) == k.t).cloned()) {
                self.dialog = Some(Dialog::Tool(Tool::Interp { time: match k.interp { Interp::Linear => 0, Interp::Bezier => 1, Interp::Hold => 2 }, space: k.smooth as usize }));
            },
            KeyVel => if let Some(k) = self.keys.first().cloned() {
                let Some((_, p)) = self.layer(k.layer).and_then(|l| l.root.find_prop(k.prop)) else { return };
                let Some(i) = p.keys.iter().position(|x| us(x.t) == k.t) else { return };
                let side = |a: usize, out: bool| -> (f64, f64) {
                    let (Some(x), Some(y)) = (p.keys.get(a), p.keys.get(a + 1)) else { return (0., 100. / 6.) };
                    let h = if out { x.hout } else { y.hin };
                    match x.interp { Interp::Hold => (0., h.x * 100.), Interp::Linear => (step(x, y), 100. / 6.), Interp::Bezier => (step(x, y) * h.y / h.x.max(1e-4), h.x * 100.) }
                };
                let (a, b) = (if i > 0 { side(i - 1, false) } else { (0., 100. / 6.) }, side(i, true));
                self.dialog = Some(Dialog::Tool(Tool::Velocity { v_in: a.0, x_in: a.1, v_out: b.0, x_out: b.1 }));
            },
            KeysRev => {
                if self.keys.len() < 2 { return self.err("Pilih minimal dua keyframe") }
                self.on_keys("Time-Reverse Keyframes", |p, i| ops::reverse_keys(p, i));
                self.keys.clear();
            }
            KeysExp => {
                let fps = self.cur().map_or(30., |c| c.fps);
                let mut ok = false;
                self.on_keys("Exponential Scale", |p, i| if p.key == "scale" && i.len() > 1 { let n = p.keys.len(); ops::exponential(p, i, fps); ok |= p.keys.len() > n });
                if !ok { self.err("Pilih dua keyframe Scale yang nilainya di atas 0 dan berjarak lebih dari satu frame") }
            }
            ShowUU => self.show(crate::timeline::Reveal::Modified),
            ShowEE => self.show(crate::timeline::Reveal::Exprs),
            // ---------- View dan Window ----------
            ZoomIn | ZoomOut => {
                let z = self.view.zoom as f64;
                const Z: [f64; 15] = [0.015, 0.03, 0.0625, 0.125, 0.25, 1. / 3., 0.5, 1., 2., 4., 8., 16., 32., 64., 128.];
                let n = if c == ZoomIn { Z.iter().copied().find(|k| *k > z * 1.01) } else { Z.iter().rev().copied().find(|k| *k < z * 0.99) };
                let n = (n.unwrap_or(z) as f32).clamp(0.02, 32.);
                self.view.pan *= n / self.view.zoom;
                self.view.zoom = n;
                self.view.fit = false;
            }
            ResAuto => self.view.res = 0,
            ResFull => self.view.res = 1,
            ResHalf => self.view.res = 2,
            ResThird => self.view.res = 3,
            ResQuarter => self.view.res = 4,
            VRulers => { self.view.rulers = !self.view.rulers; if self.view.rulers { self.view.lines = true; self.say("Tarik dari penggaris untuk membuat garis bantu") } }
            VGuides => self.view.lines = !self.view.lines,
            VSnapGuides => self.view.snap_lines = !self.view.snap_lines,
            VLockGuides => self.view.lock_lines = !self.view.lock_lines,
            VClearGuides => self.edit_comp("Clear Guides", false, |c| c.guides.clear()),
            VGrid => self.view.grid = !self.view.grid,
            VSnapGrid => self.view.snap_grid = !self.view.snap_grid,
            VSafe => self.view.guides = !self.view.guides,
            VControls => self.view.overlay = !self.view.overlay,
            VChecker => self.view.checker = !self.view.checker,
            WinInfo => self.toggle_pane(Pane::Info),
            WinAlign => self.toggle_pane(Pane::Align),
            WinChar => self.toggle_pane(Pane::Character),
            WinPara => self.toggle_pane(Pane::Paragraph),
            WinTrack => self.toggle_pane(Pane::Tracker),
            WinAudio => self.toggle_pane(Pane::Audio),
            WinPaint => self.toggle_pane(Pane::Paint),
            WinBrush => self.toggle_pane(Pane::Brushes),
            CamView => self.camera_from_view(),
            PreRender => self.prerender(),
            FocusLink | FocusPoi => self.focus_link(c == FocusPoi),
            Scenes => self.dialog = Some(Dialog::Tool(Tool::More(crate::more::More::Scenes { sens: 50., how: 1 }))),
            WinScope => self.toggle_pane(Pane::Scopes),
            WinView => self.open_pane(Pane::Viewer),
            WinReset => self.space_reset(),
            _ => debug_assert!(false, "perintah {c:?} belum dilayani, {fd}"),
        }
    }
    fn collect_files(&mut self) {
        let Some(d) = rfd::FileDialog::new().set_title("Pilih tempat folder hasil").pick_folder() else { return };
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or("Proyek".into(), |s| s.to_string_lossy().into_owned());
        let (mut dir, mut k) = (d.join(format!("{name} folder")), 1);
        while dir.exists() { k += 1; dir = d.join(format!("{name} folder {k}")) }
        self.work("Collect Files", move |p, _, t| collect(p, &dir, &name, &|a, b| t(a, b)), |a, (f, n, miss)| {
            reveal(&f);
            if miss.is_empty() { a.say(format!("{n} berkas disalin bersama proyeknya")) } else { a.err(format!("{n} berkas disalin. {} berkas tidak ditemukan, misalnya {}", miss.len(), miss[0])) }
        });
    }
    /// Garis luar teks menjadi shape layer, atau solid dengan mask.
    fn text_outline(&mut self, id: u64, masks: bool) {
        let p = self.proj.clone();
        let (size, t) = (self.size(), self.time);
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(id)?))) else { return };
        if l.kind != LayerKind::Text { return }
        let Some(g) = l.root.child("text") else { return };
        let fill = g.prop("fill").map_or([1.; 4], |f| f.at(l.local(t)).color());
        let v = bm_render::text::outlines(&eval::Params { proj: &p, comp: c, layer: l, group: g, t }, l.root.child("animators"));
        if v.is_empty() { return self.err("Teks ini tidak punya huruf untuk digambar") }
        let mut n = if masks { Layer::new(&format!("{} Outlines", l.name), LayerKind::Solid, c.dur, size) } else { Layer::new(&format!("{} Outlines", l.name), LayerKind::Shape, c.dur, size) };
        (n.start, n.tin, n.tout, n.stretch, n.three_d, n.parent, n.blend, n.motion_blur) = (l.start, l.tin, l.tout, l.stretch, l.three_d, l.parent, l.blend, l.motion_blur);
        if masks {
            // Solid seukuran komposisi: garis luar dipindah ke ruang komposisi pada waktu sekarang.
            (n.parent, n.three_d) = (None, false);
            n.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
            if let Some(s) = n.root.child_mut("source") { for (k, v) in [("size", Value::V2(size)), ("color", Value::Color(fill))] { if let Some(p) = s.prop_mut(k) { p.value = v } } }
            let pl = crate::viewer::Plane::new(&p, c, l, t);
            let f = |q: [f64; 2]| pl.fwd(q).unwrap_or(q);
            let Some(m) = n.root.child_mut("masks") else { return };
            for (i, mut b) in v.into_iter().flatten().enumerate() {
                for q in &mut b.pts { let (a, i, o) = (f(q.p), f([q.p[0] + q.i[0], q.p[1] + q.i[1]]), f([q.p[0] + q.o[0], q.p[1] + q.o[1]])); *q = BPt { p: a, i: [i[0] - a[0], i[1] - a[1]], o: [o[0] - a[0], o[1] - a[1]] } }
                // Difference: lubang huruf seperti "o" tetap berlubang.
                let mut g = new_group("mask", size).with("path", Value::Path(b)).with("mode", Value::Num(3.));
                g.name = format!("Mask {}", i + 1);
                m.items.push(Node::Group(g));
            }
        } else {
            if let (Some(a), Some(b)) = (n.root.child_mut("transform"), l.root.child("transform")) { let mut b = b.clone(); b.renew(); *a = b }
            let Some(m) = n.root.child_mut("contents") else { return };
            for (i, b) in v.into_iter().enumerate() {
                let mut g = new_group("shape.group", [1., 1.]);
                g.name = format!("Glyph {}", i + 1);
                for q in b { g.items.push(Node::Group(new_group("shape.path", [1., 1.]).with("path", Value::Path(q)))) }
                m.items.push(Node::Group(g.push(new_group("shape.fill", [1., 1.]).with("color", Value::Color(fill))).push(new_group("shape.transform", [1., 1.]))));
            }
        }
        let nid = n.id;
        self.edit_comp(if masks { "Create Masks from Text" } else { "Create Shapes from Text" }, false, |c| { let at = c.index_of(id).unwrap_or(0); c.layers.insert(at, n); if let Some(l) = c.layer_mut(id) { l.visible = false } });
        self.select(nid, false);
    }

    // ---------- Submenu yang isinya mengikuti data ----------
    pub fn extra_sub(&mut self, ui: &mut Ui, path: &str) {
        if path == "Window>Workspace" { return self.space_menu(ui) }
        if path == "File>Scripts" { return self.script_menu(ui) }
        if path != "Edit>Label" { return }
        ui.separator();
        for (i, (k, n)) in LABELS.iter().zip(LABEL_NAMES).enumerate() {
            ui.horizontal(|ui| {
                let (b, _) = ui.allocate_exact_size(vec2(12., 12.), Sense::hover());
                ui.painter().rect_filled(b, 2., *k);
                if ui.add_enabled(!self.sel.is_empty(), egui::Button::new(n)).clicked() { let ids = self.sel.clone(); self.edit_layers("Label", false, &ids, |l| l.color = i as u8); ui.close_menu() }
            });
        }
    }
    pub fn extra_menu(&mut self, ui: &mut Ui, c: Cmd) {
        let some = !self.sel.is_empty();
        match c {
            Cmd::Redo => {
                let v = self.hist.steps();
                ui.add_enabled_ui(!v.is_empty(), |ui| ui.menu_button("History", |ui| egui::ScrollArea::vertical().max_height(360.).min_scrolled_height(360.).show(ui, |ui| for (i, n) in v.iter().enumerate() {
                    if ui.button(n).on_hover_text("Urungkan sampai sebelum langkah ini").clicked() { for _ in 0..=i { self.run(Cmd::Undo, ui.ctx()) } ui.close_menu() }
                })));
            }
            Cmd::GuideLayer => {
                let now = self.sel.first().and_then(|i| self.layer(*i)).map(|l| l.blend);
                ui.add_enabled_ui(some, |ui| ui.menu_button("Blending Mode", |ui| egui::ScrollArea::vertical().max_height(420.).min_scrolled_height(420.).show(ui, |ui| for (b, n) in Blend::ALL {
                    if matches!(n, &"Darken" | &"Add" | &"Lighten" | &"Overlay" | &"Difference" | &"Hue" | &"Stencil Alpha") { ui.separator(); }
                    if ui.selectable_label(now == Some(*b), *n).clicked() { let ids = self.sel.clone(); self.edit_layers("Blending Mode", false, &ids, |l| l.blend = *b); ui.close_menu() }
                })));
            }
            Cmd::PrevBlend => {
                let above = self.sel.first().and_then(|i| self.cur()?.index_of(*i)).filter(|i| *i > 0).and_then(|i| Some(self.cur()?.layers.get(i - 1)?.id));
                ui.add_enabled_ui(some, |ui| ui.menu_button("Track Matte", |ui| {
                    let me = self.sel.first().copied().unwrap_or(0);
                    if ui.button("No Track Matte").clicked() { self.edit_layers("Track Matte", false, &[me], |l| l.matte = None); ui.close_menu() }
                    let name = above.and_then(|a| self.layer(a)).map_or("(tidak ada layer di atasnya)".to_string(), |l| l.name.clone());
                    for (n, m) in [("Alpha Matte", MatteMode::Alpha), ("Alpha Inverted Matte", MatteMode::AlphaInv), ("Luma Matte", MatteMode::Luma), ("Luma Inverted Matte", MatteMode::LumaInv)] {
                        if ui.add_enabled(above.is_some(), egui::Button::new(format!("{n} \"{name}\""))).clicked() {
                            if let Some(a) = above { self.edit_comp("Track Matte", false, |c| { if let Some(l) = c.layer_mut(me) { l.matte = Some(Matte { layer: a, mode: m }) } if let Some(l) = c.layer_mut(a) { l.visible = false } }) }
                            ui.close_menu();
                        }
                    }
                }));
                ui.add_enabled_ui(some, |ui| ui.menu_button("Layer Styles", |ui| {
                    let has = self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| l.effects().any(|g| g.kind == "fx.styles"));
                    if ui.add_enabled(has, egui::Button::new("Show All")).on_hover_text("Tampilkan semua gaya pada layer, yang belum dipakai dalam keadaan mati").clicked() { self.style_all(); ui.close_menu() }
                    if ui.add_enabled(has, egui::Button::new("Remove All")).clicked() { self.style_none(); ui.close_menu() }
                    ui.separator();
                    for (n, k) in STYLES { if ui.button(*n).clicked() { self.style_add(k); ui.close_menu() } }
                }));
            }
            Cmd::KeyVel => {
                let text = self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| l.kind == LayerKind::Text);
                ui.add_enabled_ui(text, |ui| ui.menu_button("Animate Text", |ui| for (n, k, v) in [("Position", "position", Some(Value::V2([0., 60.]))), ("Scale", "scale", Some(Value::V3([0., 0., 100.]))), ("Rotation", "rotation", Some(Value::Num(45.))), ("Opacity", "opacity", Some(Value::Num(0.))), ("Fill Color", "color_on", Some(Value::Num(1.))), ("Tracking", "tracking", Some(Value::Num(50.))), ("Blur", "blur", Some(Value::Num(10.))), ("X Rotation (3D)", "rotation_x", Some(Value::Num(90.))), ("Y Rotation (3D)", "rotation_y", Some(Value::Num(90.))), ("Anchor Point", "anchor", Some(Value::V2([0., -20.]))), ("Z Position", "z", Some(Value::Num(200.))), ("Skew", "skew", Some(Value::Num(20.))), ("Fill Opacity", "f_op", Some(Value::Num(0.))), ("Fill Hue", "f_hue", Some(Value::Num(90.))), ("Stroke Color", "st_on", Some(Value::Num(1.))), ("Stroke Width", "st_width", Some(Value::Num(4.))), ("Line Spacing", "line", Some(Value::V2([0., 20.]))), ("Character Offset", "chr_off", Some(Value::Num(1.))), ("Font Weight", "wght", Some(Value::Num(200.)))] {
                    if ui.button(n).clicked() {
                        let ids = self.sel.clone();
                        let (mut open, v) = (vec![], v.clone());
                        self.edit_layers("Animate Text", false, &ids, |l| if let Some(a) = l.root.child_mut("animators") {
                            let mut g = new_group("animator", [1., 1.]);
                            g.name = format!("Animator {}", a.items.len() + 1);
                            if let (Some(p), Some(v)) = (g.prop_mut(k), &v) { let n = p.value.comps().len(); p.value = p.value.with_comps(&v.comps()[..n.min(v.comps().len())]) }
                            open.extend([a.uid, g.uid]);
                            a.items.push(Node::Group(g));
                        });
                        self.tl.reveal = None;
                        self.tl.open.extend(ids);
                        self.tl.open.extend(open);
                        self.say("Animator ditambahkan. Beri keyframe pada Start atau Offset untuk menggerakkannya huruf demi huruf.");
                        ui.close_menu();
                    }
                }));
            }
            _ => {}
        }
    }

    /// Formulir Camera Settings atau Light Settings; `None` bila layernya bukan keduanya.
    pub fn cam_form(&self, id: Option<u64>) -> Option<Tool> {
        let l = id.and_then(|i| self.layer(i));
        let z = self.size()[0] * 50. / 36.;
        match l.map(|l| &l.kind) {
            Some(LayerKind::Light) => Some(Tool::Light { id, name: l?.name.clone(), l: l?.root.child("light")?.clone() }),
            Some(LayerKind::Camera) | None => {
                let g = l.and_then(|l| l.root.child("camera"));
                let n = |k: &str, d: f64| g.and_then(|g| g.prop(k)).map_or(d, |p| p.at(self.time).num());
                let film = 36.;
                Some(Tool::Camera { id, name: l.map_or("Camera".into(), |l| l.name.clone()), two: g.and_then(|g| g.prop("two_node")).is_none_or(|p| p.value.num() > 0.5), focal: n("zoom", z) * film / self.size()[0], film, dof: g.and_then(|g| g.prop("dof")).is_some_and(|p| p.value.num() > 0.5), aperture: n("aperture", 25.), focus: n("focus", z) })
            }
            _ => None,
        }
    }
    // ---------- Dialog ----------
    pub fn tool_dialog(&mut self, ctx: &egui::Context, d: &mut Tool, enter: bool) -> bool {
        let mut ok = enter;
        let grid = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| { egui::Grid::new("tool").num_columns(2).spacing([14., 10.]).show(ui, |ui| f(ui)); ui.add_space(8.); };
        if let Tool::More(m) = d { return self.more_dialog(ctx, m, enter) }
        let keep = match d {
            Tool::More(_) => false,
            Tool::Layer { id, name, size, color, solid } => {
                let (id, cs) = (*id, self.size());
                let keep = window(ctx, if *solid { "Solid Settings" } else { "Layer Settings" }, 360., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Name");
                        let r = ui.add(egui::TextEdit::singleline(name).desired_width(230.));
                        if ui.memory(|m| m.focused().is_none()) { r.request_focus() }
                        ui.end_row();
                        if *solid {
                            ui.label("Size");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut size[0]).range(1. ..=30000.).max_decimals(0).suffix(" px"));
                                ui.label("x");
                                ui.add(egui::DragValue::new(&mut size[1]).range(1. ..=30000.).max_decimals(0).suffix(" px"));
                                if ui.button("Make Comp Size").clicked() { *size = cs }
                            });
                            ui.end_row();
                            ui.label("Color");
                            if let Some(c) = crate::widgets::color_edit(ui, *color) { *color = c }
                            ui.end_row();
                        }
                    });
                    ok |= ui.add_enabled(!name.trim().is_empty(), primary("OK")).clicked();
                });
                if ok && !name.trim().is_empty() {
                    let (n, s, c, solid) = (name.trim().to_string(), *size, *color, *solid);
                    self.edit_layers("Layer Settings", false, &[id], |l| {
                        l.name = n.clone();
                        if !solid { return }
                        let old = l.root.child("source").and_then(|g| g.prop("size")).map_or(s, |p| p.value.v2());
                        if let Some(g) = l.root.child_mut("source") { if let Some(p) = g.prop_mut("size") { p.value = Value::V2(s) } if let Some(p) = g.prop_mut("color") { p.value = Value::Color(c) } }
                        // Titik jangkar di tengah ikut pindah ke tengah ukuran baru.
                        let a = l.tr_mut("anchor");
                        let v = a.value.v3();
                        if !a.animated() && (v[0] - old[0] / 2.).abs() < 0.6 && (v[1] - old[1] / 2.).abs() < 0.6 { a.value = Value::V3([s[0] / 2., s[1] / 2., v[2]]) }
                    });
                }
                keep
            }
            Tool::Stretch { factor, hold } => {
                let Some(l) = self.sel.first().and_then(|i| self.layer(*i)).cloned() else { return false };
                let keep = window(ctx, "Time Stretch", 340., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Stretch Factor");
                        ui.add(egui::DragValue::new(factor).range(-10000. ..=10000.).speed(1.).suffix(" %")).on_hover_text("200% = dua kali lebih lambat, negatif = diputar mundur");
                        ui.end_row();
                        ui.label("New Duration");
                        let base = (l.tout - l.tin) / l.stretch.abs().max(1e-3) * 100.;
                        let mut n = base * factor.abs() / 100.;
                        if ui.add(egui::DragValue::new(&mut n).range(0.01..=86400.).speed(0.05).max_decimals(3).suffix(" dtk")).changed() { *factor = n / base.max(1e-6) * 100. * factor.signum() }
                        ui.end_row();
                        ui.label("Hold in Place");
                        ui.vertical(|ui| for (i, n) in ["Layer In-point", "Current Frame", "Layer Out-point"].iter().enumerate() { ui.radio_value(hold, i, *n); });
                        ui.end_row();
                    });
                    ok |= ui.add_enabled(factor.abs() >= 1., primary("OK")).clicked();
                });
                if ok && factor.abs() >= 1. {
                    let (ids, t, f, h) = (self.sel.clone(), self.time, *factor, *hold);
                    self.edit_layers("Time Stretch", false, &ids, |l| stretch(l, f, match h { 0 => l.tin, 1 => t, _ => l.tout }));
                }
                keep
            }
            Tool::Interp { time, space } => {
                let spatial = self.picked_spatial();
                let keep = window(ctx, "Keyframe Interpolation", 320., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Temporal Interpolation");
                        ui.vertical(|ui| for (i, n) in ["Linear", "Bezier", "Hold"].iter().enumerate() { ui.radio_value(time, i, *n); });
                        ui.end_row();
                        if spatial {
                            ui.label("Spatial Interpolation");
                            ui.vertical(|ui| for (i, n) in ["Linear", "Auto Bezier"].iter().enumerate() { ui.radio_value(space, i, *n); });
                            ui.end_row();
                        }
                    });
                    ok |= ui.add(primary("OK")).clicked();
                });
                if ok {
                    let (e, s) = ([EaseKind::Linear, EaseKind::Easy, EaseKind::Hold][*time], *space == 1);
                    self.on_keys("Keyframe Interpolation", |p, i| {
                        // Bezier yang sudah diatur tangannya tidak ditimpa.
                        let todo: Vec<usize> = i.iter().copied().filter(|i| !(e == EaseKind::Easy && p.keys[*i].interp == Interp::Bezier)).collect();
                        ops::apply_ease(p, &todo, e);
                        if p.spatial() { for i in i { let k = &mut p.keys[*i]; if k.smooth != s || !s { (k.smooth, k.ti, k.to) = (s, None, None) } } }
                    });
                }
                keep
            }
            Tool::Velocity { v_in, x_in, v_out, x_out } => {
                let keep = window(ctx, "Keyframe Velocity", 340., |ui| {
                    for (n, v, x) in [("Incoming Velocity", &mut *v_in, &mut *x_in), ("Outgoing Velocity", &mut *v_out, &mut *x_out)] {
                        ui.label(RichText::new(n).strong());
                        egui::Grid::new(n).num_columns(2).spacing([14., 6.]).show(ui, |ui| {
                            ui.label("Speed");
                            ui.add(egui::DragValue::new(v).speed(1.).max_decimals(2).suffix(" /dtk"));
                            ui.end_row();
                            ui.label("Influence");
                            ui.add(egui::DragValue::new(x).range(0.1..=100.).max_decimals(2).suffix(" %"));
                            ui.end_row();
                        });
                        ui.add_space(6.);
                    }
                    ui.label(RichText::new("Nilai awalnya dari keyframe pertama yang dipilih; OK menerapkannya ke semua yang dipilih.").small().color(MUTED));
                    ui.add_space(8.);
                    ok |= ui.add(primary("OK")).clicked();
                });
                if ok { let v = [(*v_in, *x_in), (*v_out, *x_out)]; self.on_keys("Keyframe Velocity", |p, i| velocity(p, i, v)) }
                keep
            }
            Tool::Camera { id, name, two, focal, film, dof, aperture, focus } => {
                let size = self.size();
                let keep = window(ctx, "Camera Settings", 420., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Type");
                        ui.horizontal(|ui| { ui.radio_value(two, false, "One-Node Camera").on_hover_text("Diarahkan lewat Orientation dan Rotation"); ui.radio_value(two, true, "Two-Node Camera").on_hover_text("Selalu memandang Point of Interest"); });
                        ui.end_row();
                        ui.label("Name"); ui.text_edit_singleline(name); ui.end_row();
                        ui.label("Preset");
                        ui.horizontal(|ui| for f in [15., 20., 24., 28., 35., 50., 80., 135., 200.] { if ui.selectable_label((*focal - f).abs() < 0.05, format!("{f:.0}")).clicked() { *focal = f } });
                        ui.end_row();
                        ui.label("Focal Length"); ui.add(egui::DragValue::new(focal).range(1. ..=5000.).speed(0.2).suffix(" mm")); ui.end_row();
                        ui.label("Film Size"); ui.add(egui::DragValue::new(film).range(1. ..=500.).speed(0.1).suffix(" mm")); ui.end_row();
                        ui.label("Angle of View");
                        let mut a = 2. * (*film / 2. / *focal).atan().to_degrees();
                        if ui.add(egui::DragValue::new(&mut a).range(1. ..=170.).speed(0.1).suffix("°")).changed() { *focal = *film / 2. / (a / 2.).to_radians().tan() }
                        ui.end_row();
                        ui.label("Zoom");
                        let mut z = size[0] * *focal / *film;
                        if ui.add(egui::DragValue::new(&mut z).range(1. ..=100_000.).suffix(" px")).changed() { *focal = z * *film / size[0] }
                        ui.end_row();
                        ui.label("Depth of Field"); ui.checkbox(dof, "Enable Depth of Field"); ui.end_row();
                        if *dof {
                            ui.label("Focus Distance"); ui.add(egui::DragValue::new(focus).range(1. ..=100_000.).suffix(" px")); ui.end_row();
                            ui.label("F-Stop");
                            // Aperture disimpan dalam piksel; f-stop = panjang fokus dibagi lebar bukaan.
                            let mut f = z / aperture.max(0.01);
                            if ui.add(egui::DragValue::new(&mut f).range(0.5..=1000.).speed(0.05).max_decimals(2)).changed() { *aperture = z / f }
                            ui.end_row();
                        }
                    });
                    ok |= ui.add_enabled(!name.trim().is_empty(), primary("OK")).clicked();
                });
                if ok {
                    let z = size[0] * *focal / *film;
                    let (n, two, dof, aperture, focus) = (name.trim().to_string(), *two, *dof, *aperture, *focus);
                    let put = move |l: &mut Layer| {
                        l.name = n.clone();
                        if let Some(g) = l.root.child_mut("camera") { for (k, v) in [("zoom", Value::Num(z)), ("two_node", Value::Num(two as u8 as f64)), ("dof", Value::Num(dof as u8 as f64)), ("aperture", Value::Num(aperture)), ("focus", Value::Num(focus))] { if let Some(p) = g.prop_mut(k).filter(|p| !p.animated()) { p.value = v } } }
                    };
                    if let Some(id) = *id { self.edit_layers("Camera Settings", false, &[id], |l| put(l)) } else {
                        let mut l = Layer::new("Camera", LayerKind::Camera, self.cur().map_or(10., |c| c.dur), size);
                        l.tr_mut("position").value = Value::V3([size[0] / 2., size[1] / 2., -z]);
                        if let Some(p) = l.root.child_mut("camera").and_then(|g| g.prop_mut("target")) { p.value = Value::V3([size[0] / 2., size[1] / 2., 0.]) }
                        put(&mut l);
                        if let Some(p) = l.root.child_mut("camera").and_then(|g| g.prop_mut("focus")).filter(|_| !dof) { p.value = Value::Num(z) }
                        self.add_layer(l);
                        if !self.cur().is_some_and(|c| c.layers.iter().any(|l| l.three_d)) { self.say("Kamera hanya memengaruhi layer yang sakelar 3D-nya menyala") }
                    }
                }
                keep
            }
            Tool::Light { id, name, l } => {
                let size = self.size();
                let keep = window(ctx, "Light Settings", 400., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Name"); ui.text_edit_singleline(name); ui.end_row();
                        let ty = l.prop("type").map_or(1., |p| p.value.num());
                        for q in bm_core::group_spec("light").map_or(&[][..], |s| s.props) {
                            if q.key == "target" || (q.key == "cone" || q.key == "feather") && ty != 2. || ty == 0. && !matches!(q.key, "type" | "intensity" | "color") { continue }
                            let Some(p) = l.prop_mut(q.key) else { continue };
                            ui.label(q.label);
                            match (&mut p.value, &q.kind) {
                                (Value::Num(v), bm_core::PKind::Check) => { let mut b = *v > 0.5; if ui.checkbox(&mut b, "").changed() { *v = b as u8 as f64 } }
                                (Value::Color(c), _) => if let Some(n) = crate::widgets::color_edit(ui, *c) { *c = n },
                                (Value::Num(v), bm_core::PKind::Choice(o)) => { let i = (*v as usize).min(o.len() - 1); egui::ComboBox::from_id_salt(q.key).selected_text(o[i]).show_ui(ui, |ui| for (k, n) in o.iter().enumerate() { ui.selectable_value(v, k as f64, *n); }); }
                                (Value::Num(v), _) => { ui.add(egui::DragValue::new(v).speed(0.5)); }
                                _ => {}
                            }
                            ui.end_row();
                        }
                    });
                    ok |= ui.add_enabled(!name.trim().is_empty(), primary("OK")).clicked();
                });
                if ok {
                    let (n, g) = (name.trim().to_string(), l.clone());
                    let put = move |l: &mut Layer| {
                        l.name = n.clone();
                        if let Some(o) = l.root.child_mut("light") { for p in &mut o.items { if let bm_core::Node::Prop(p) = p { if !p.animated() { if let Some(q) = g.prop(&p.key) { p.value = q.value.clone() } } } } }
                    };
                    if let Some(id) = *id { self.edit_layers("Light Settings", false, &[id], |l| put(l)) } else {
                        let mut l = Layer::new("Light", LayerKind::Light, self.cur().map_or(10., |c| c.dur), size);
                        l.tr_mut("position").value = Value::V3([size[0] * 0.65, size[1] * 0.2, -size[0] * 0.4]);
                        put(&mut l);
                        if let Some(p) = l.root.child_mut("light").and_then(|g| g.prop_mut("target")) { p.value = Value::V3([size[0] / 2., size[1] / 2., 0.]) }
                        self.add_layer(l);
                    }
                }
                keep
            }
            Tool::Interpret { items, fps, native, loops, look } => {
                let image = items.first().and_then(|i| self.proj.footage(*i)).is_some_and(|f| f.w > 0 && f.kind != FootageKind::Model);
                let keep = window(ctx, "Interpret Footage", 460., |ui| {
                    grid(ui, &mut |ui| {
                        if image {
                            ui.label("Alpha");
                            ui.vertical(|ui| {
                                ui.radio_value(&mut look.alpha, 2, "Ignore");
                                ui.radio_value(&mut look.alpha, 0, "Straight - Unmatted");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut look.alpha, 1, "Premultiplied - Matted With Color:");
                                    if let Some(c) = crate::widgets::color_edit(ui, [look.matte[0], look.matte[1], look.matte[2], 1.]) { look.matte = [c[0], c[1], c[2]] }
                                });
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut look.invert, "Invert Alpha");
                                    if ui.button("Guess").on_hover_text("Tebak dari warna di tepi yang setengah tembus pandang").clicked() {
                                        let f = items.first().and_then(|i| self.proj.footage(*i)).map(|f| Footage { interp: Default::default(), ..f.clone() });
                                        if let Some(b) = f.and_then(|f| bm_render::Media::frame(&self.engine.media, &f, f.dur / 2.)) { (look.alpha, look.matte) = guess_alpha(&b) }
                                    }
                                });
                            });
                            ui.end_row();
                        }
                        if *fps > 0. {
                            ui.label("Frame Rate");
                            ui.vertical(|ui| {
                                let mut own = (*fps - *native).abs() > 1e-6;
                                if ui.radio_value(&mut own, false, format!("Use frame rate from file: {native:.3} fps")).clicked() { *fps = *native }
                                ui.horizontal(|ui| { ui.label("Conform to frame rate:"); ui.add(egui::DragValue::new(fps).range(1. ..=240.).speed(0.1).max_decimals(3).suffix(" fps")); });
                            });
                            ui.end_row();
                        }
                        if *fps > 0. && image {
                            ui.label("Separate Fields");
                            let l = ["Off", "Upper Field First", "Lower Field First"];
                            egui::ComboBox::from_id_salt("fl").selected_text(l[(look.field as usize).min(2)]).show_ui(ui, |ui| for (i, n) in l.iter().enumerate() { ui.selectable_value(&mut look.field, i as u8, *n); });
                            ui.end_row();
                        }
                        if image {
                            ui.label("Pixel Aspect Ratio");
                            ui.horizontal(|ui| {
                                let l = [("Square Pixels", 1.), ("D1/DV NTSC (0.91)", 10. / 11.), ("D1/DV NTSC Widescreen (1.21)", 40. / 33.), ("D1/DV PAL (1.09)", 12. / 11.), ("D1/DV PAL Widescreen (1.46)", 16. / 11.), ("HDV 1080 / DVCPRO HD 720 (1.33)", 4. / 3.), ("DVCPRO HD 1080 (1.5)", 1.5), ("Anamorphic 2:1 (2)", 2.)];
                                egui::ComboBox::from_id_salt("par").selected_text(l.iter().find(|p| (p.1 - look.par).abs() < 1e-3).map_or("Custom", |p| p.0)).width(210.).show_ui(ui, |ui| for (n, v) in l { ui.selectable_value(&mut look.par, v, n); });
                                ui.add(egui::DragValue::new(&mut look.par).range(0.1..=10.).speed(0.01).max_decimals(4));
                            });
                            ui.end_row();
                        }
                        if *fps > 0. || !image {
                            ui.label("Loop");
                            ui.add(egui::DragValue::new(loops).range(1..=9999).suffix(" kali"));
                            ui.end_row();
                        }
                    });
                    if *fps > 0. { ui.label(RichText::new("Mengubah frame rate ikut mengubah kecepatan gambar dan suaranya.").small().color(MUTED)); }
                    ui.add_space(8.);
                    ok |= ui.add(primary("OK")).clicked();
                });
                if ok {
                    let (ids, f, k, q) = (items.clone(), *fps, *loops, look.clone());
                    self.edit("Interpret Footage", false, |p| for i in ids { if let Some(mut x) = p.footage(i).cloned() { if x.dur > 0. { interpret(&mut x, f, k) } x.interp = q.clone(); if let Some(i) = p.item_mut(i) { i.kind = ItemKind::Footage(x) } } });
                    self.reread();
                }
                keep
            }
            Tool::Time(s) => {
                let Some(c) = self.cur().cloned() else { return false };
                let hit = parse_time(s, self.time, &c);
                let keep = window(ctx, "Go to Time", 300., |ui| {
                    let r = ui.add(egui::TextEdit::singleline(s).font(mono(18.)).desired_width(f32::INFINITY));
                    if ui.memory(|m| m.focused().is_none()) {
                        r.request_focus();
                        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) { st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(s.chars().count())))); st.store(ui.ctx(), r.id) }
                    }
                    ui.label(RichText::new("Contoh: 1:15, 115 (1 detik 15 frame), +10 atau -10 (frame dari sini)").small().color(MUTED));
                    ui.add_space(8.);
                    ok |= ui.add_enabled(hit.is_some(), primary("OK")).clicked();
                });
                // Dihitung ulang: Enter bisa tiba di frame yang sama dengan angka terakhir.
                if ok { if let Some(t) = parse_time(s, self.time, &c) { self.seek(t) } else { ok = false } }
                keep
            }
            Tool::Rename { item, id, s } => {
                let keep = window(ctx, "Rename", 300., |ui| {
                    let r = ui.add(egui::TextEdit::singleline(s).desired_width(f32::INFINITY));
                    if ui.memory(|m| m.focused().is_none()) { r.request_focus() }
                    ui.add_space(8.);
                    ok |= ui.add_enabled(!s.trim().is_empty(), primary("OK")).clicked();
                });
                if ok && !s.trim().is_empty() {
                    let (n, id) = (s.trim().to_string(), *id);
                    if *item { self.edit("Rename", false, |p| if let Some(i) = p.item_mut(id) { i.name = n }) } else { self.edit_layers("Rename Layer", false, &[id], |l| l.name = n.clone()) }
                }
                keep
            }
            Tool::Space(s) => {
                let keep = window(ctx, "New Workspace", 300., |ui| {
                    let r = ui.add(egui::TextEdit::singleline(s).hint_text("Nama ruang kerja").desired_width(f32::INFINITY));
                    if ui.memory(|m| m.focused().is_none()) { r.request_focus() }
                    ui.add_space(8.);
                    ok |= ui.add_enabled(!s.trim().is_empty(), primary("OK")).clicked();
                });
                if ok && !s.trim().is_empty() { let n = s.trim().to_string(); self.space_save(&n) } else { ok = false }
                keep
            }
            Tool::Trace(o) => {
                let keep = window(ctx, "Auto-trace", 360., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Time Span");
                        ui.horizontal(|ui| { ui.radio_value(&mut o.work, false, "Current Frame"); ui.radio_value(&mut o.work, true, "Work Area"); });
                        ui.end_row();
                        ui.label("Channel");
                        let n = ["Alpha", "Luminance", "Red", "Green", "Blue"];
                        egui::ComboBox::from_id_salt("trch").selected_text(n[o.channel]).show_ui(ui, |ui| for (i, n) in n.iter().enumerate() { ui.selectable_value(&mut o.channel, i, *n); });
                        ui.end_row();
                        ui.label("Invert");
                        ui.checkbox(&mut o.invert, "");
                        ui.end_row();
                        for (t, v, lo, hi, u) in [("Blur", &mut o.blur, 0., 100., " px"), ("Threshold", &mut o.thresh, 1., 99., "%"), ("Tolerance", &mut o.tol, 0.1, 50., " px"), ("Minimum Area", &mut o.area, 0., 1e6, " px")] { ui.label(t); ui.add(egui::DragValue::new(v).range(lo..=hi).speed(0.2).max_decimals(1).suffix(u)); ui.end_row(); }
                    });
                    ok |= ui.add(primary("OK")).clicked();
                });
                if ok { self.auto_trace(o.clone()) }
                keep
            }
            Tool::Sketch { speed, tol } => {
                let keep = window(ctx, "Motion Sketch", 360., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Capture speed at");
                        ui.add(egui::DragValue::new(speed).range(5. ..=800.).max_decimals(0).suffix("%")).on_hover_text("50%: waktu berjalan setengah kecepatan saat Anda menggambar");
                        ui.end_row();
                        ui.label("Smoothing");
                        ui.add(egui::DragValue::new(tol).range(0. ..=100.).speed(0.1).max_decimals(1).suffix(" px")).on_hover_text("Semakin besar, semakin sedikit keyframe");
                        ui.end_row();
                    });
                    ui.label(RichText::new("Perekaman dimulai dari awal work area saat Anda menekan tombol mouse di viewer.").small().color(MUTED));
                    ui.add_space(8.);
                    ok |= ui.add(primary("Start Capture")).clicked();
                });
                if ok { self.arm_sketch(*speed, *tol) }
                keep
            }
            Tool::Smooth { tol } => {
                let keep = window(ctx, "Smoother", 340., |ui| {
                    grid(ui, &mut |ui| { ui.label("Tolerance"); ui.add(egui::DragValue::new(tol).range(0.01..=10000.).speed(0.1).max_decimals(2)).on_hover_text("Selisih terbesar yang boleh terjadi, dalam satuan propertinya"); ui.end_row(); });
                    ok |= ui.add(primary("Apply")).clicked();
                });
                if ok {
                    let (mut n, t) = (0, *tol);
                    self.on_keys("Smoother", |p, i| n += assist::smoother(p, i, t));
                    self.live_keys();
                    self.say_undo(if n > 0 { format!("{n} keyframe yang tidak perlu dibuang") } else { "Tidak ada keyframe yang bisa dibuang. Coba Tolerance lebih besar.".into() });
                }
                keep
            }
            Tool::Wiggle { freq, mag, jagged, dims } => {
                let keep = window(ctx, "Wiggler", 360., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Noise Type");
                        ui.horizontal(|ui| { ui.radio_value(jagged, false, "Smooth"); ui.radio_value(jagged, true, "Jagged"); });
                        ui.end_row();
                        ui.label("Dimensions");
                        let n = ["X only", "Y only", "All the same", "All independently"];
                        egui::ComboBox::from_id_salt("wigdim").selected_text(n[*dims]).show_ui(ui, |ui| for (i, n) in n.iter().enumerate() { ui.selectable_value(dims, i, *n); });
                        ui.end_row();
                        ui.label("Frequency");
                        ui.add(egui::DragValue::new(freq).range(0.1..=60.).speed(0.1).suffix(" per dtk"));
                        ui.end_row();
                        ui.label("Magnitude");
                        ui.add(egui::DragValue::new(mag).range(0. ..=100000.).speed(0.5));
                        ui.end_row();
                    });
                    ok |= ui.add(primary("Apply")).clicked();
                });
                if ok {
                    let (f, m, j, d, seed, mut n) = (*freq, *mag, *jagged, *dims, self.gesture ^ self.hist.steps().len() as u64, 0);
                    self.on_keys("Wiggler", |p, i| n += assist::wiggler(p, i, f, m, j, d, seed));
                    if n > 0 { self.say_undo(format!("{n} keyframe acak ditambahkan")) } else { self.err("Pilih dua keyframe angka yang jaraknya cukup jauh pada satu properti") }
                }
                keep
            }
            Tool::MaskTween { rate, n } => {
                let keep = window(ctx, "Mask Interpolation", 360., |ui| {
                    grid(ui, &mut |ui| {
                        ui.label("Keyframe Rate");
                        ui.add(egui::DragValue::new(rate).range(1. ..=120.).speed(0.1).max_decimals(2).suffix(" per dtk"));
                        ui.end_row();
                        ui.label("Shape Vertices");
                        ui.add(egui::DragValue::new(n).range(8..=400)).on_hover_text("Lebih banyak titik membuat sudut lebih tajam");
                        ui.end_row();
                    });
                    ui.label(RichText::new("Pilih dua keyframe Mask Path atau lebih. Jumlah titiknya boleh berbeda.").small().color(MUTED));
                    ui.add_space(8.);
                    ok |= ui.add(primary("Apply")).clicked();
                });
                if ok {
                    let (r, v, mut k) = (*rate, *n, 0);
                    self.on_keys("Mask Interpolation", |p, i| k += assist::tween(p, i, r, v));
                    if k > 0 { self.say_undo(format!("{k} keyframe peralihan dibuat")) } else { self.err("Pilih dua keyframe Mask Path atau lebih pada satu mask") }
                }
                keep
            }
            Tool::Flow => {
                let p = self.proj.clone();
                let (root, mut go) = (self.comp, None);
                let keep = window(ctx, "Composition Flowchart", 460., |ui| {
                    egui::ScrollArea::both().max_height(420.).auto_shrink([false, true]).show(ui, |ui| if let Some(r) = root {
                        let up: Vec<&str> = p.comps().filter(|x| x.2.layers.iter().any(|l| l.kind == LayerKind::Item(r))).map(|x| x.1).collect();
                        if !up.is_empty() { ui.label(RichText::new(format!("Dipakai di: {}", up.join(", "))).color(MUTED)); ui.add_space(4.); }
                        flow(ui, &p, r, 0, root, &mut go);
                    });
                    ui.add_space(8.);
                    ui.label(RichText::new("Klik komposisi untuk membukanya.").small().color(MUTED));
                });
                if let Some(c) = go { self.open_comp(c); return false }
                keep
            }
        };
        keep && !ok
    }
    fn picked_spatial(&self) -> bool {
        self.keys.iter().any(|k| self.layer(k.layer).and_then(|l| l.root.find_prop(k.prop)).is_some_and(|(_, p)| p.spatial()))
    }
    /// Panel Info: koordinat dan warna di bawah kursor.
    pub fn info_panel(&mut self, ui: &mut Ui) {
        let Some(c) = self.cur() else { ui.label(RichText::new("Belum ada komposisi.").color(MUTED)); return };
        let (w, h, img, z) = (c.w, c.h, self.view.img, self.view.zoom);
        let m = ui.input(|i| i.pointer.hover_pos()).filter(|m| self.view.area.contains(*m));
        let at = m.map(|m| [((m.x - img.left()) / z).floor() as i64, ((m.y - img.top()) / z).floor() as i64]);
        let px = at.filter(|a| a[0] >= 0 && a[1] >= 0 && a[0] < w as i64 && a[1] < h as i64).and_then(|a| {
            let i: Arc<egui::ColorImage> = self.engine.near(&self.frame_key()?, 2)?.1;
            let (x, y) = (a[0] as usize * i.size[0] / w as usize, a[1] as usize * i.size[1] / h as usize);
            i.pixels.get(y * i.size[0] + x).copied()
        });
            ui.horizontal(|ui| {
                let (b, _) = ui.allocate_exact_size(vec2(34., 34.), Sense::hover());
                ui.painter().rect(b, 3., px.unwrap_or(BG), Stroke::new(1f32, LINE));
                ui.vertical(|ui| {
                    let v = px.map(|p| p.to_srgba_unmultiplied());
                    ui.label(RichText::new(v.map_or("R -  G -  B -  A -".into(), |v| format!("R {}  G {}  B {}  A {}", v[0], v[1], v[2], v[3]))).font(mono(11.)));
                    ui.label(RichText::new(at.map_or("X -  Y -".into(), |a| format!("X {}  Y {}", a[0], a[1]))).font(mono(11.)).color(MUTED));
                });
            });
            if let Some(l) = self.sel.first().and_then(|i| self.layer(*i)) { ui.label(RichText::new(format!("{}   {:.2} dtk", l.name, l.tout - l.tin)).small().color(MUTED)); }
    }
}
fn flow(ui: &mut Ui, p: &Project, id: u64, d: usize, cur: Option<u64>, go: &mut Option<u64>) {
    let Some(it) = p.item(id) else { return };
    let (icon, n) = match &it.kind { ItemKind::Comp(c) => (egui_phosphor::regular::FILM_STRIP, format!("{}   {} layer", it.name, c.layers.len())), _ => (egui_phosphor::regular::IMAGE, it.name.clone()) };
    ui.horizontal(|ui| {
        ui.add_space(d as f32 * 22.);
        if d > 0 { ui.label(RichText::new(egui_phosphor::regular::ARROW_ELBOW_DOWN_RIGHT).color(MUTED)); }
        let comp = matches!(it.kind, ItemKind::Comp(_));
        if ui.selectable_label(cur == Some(id), RichText::new(format!("{icon}  {n}")).color(if comp { TEXT } else { MUTED })).clicked() && comp { *go = Some(id) }
    });
    if d > 12 { return }
    if let ItemKind::Comp(c) = &it.kind {
        let mut seen = vec![];
        for l in &c.layers { if let LayerKind::Item(i) = l.kind { if !seen.contains(&i) { seen.push(i); flow(ui, p, i, d + 1, cur, go) } } }
    }
}
/// Ubah kecepatan layer menjadi `f` persen dengan waktu komposisi `h` tetap di tempat.
pub fn stretch(l: &mut Layer, f: f64, h: f64) {
    let old = if l.stretch.abs() < 1e-3 { 100. } else { l.stretch };
    let (k, flip) = (f.abs() / old.abs(), (f < 0.) != (old < 0.));
    let to = |t: f64| h + (t - h) * k;
    (l.start, l.tin, l.tout) = (to(l.start), to(l.tin), to(l.tout));
    // Arah terbalik: isi yang sama dipantulkan di dalam rentang layer.
    if flip { l.start = l.tin + l.tout - l.start }
    l.stretch = f;
}
/// Atur kecepatan dan pengaruh keyframe `sel`: [masuk, keluar] = (satuan per detik, persen).
pub fn velocity(p: &mut Prop, sel: &[usize], v: [(f64, f64); 2]) {
    for &i in sel {
        for out in [false, true] {
            let a = if out { i } else { match i.checked_sub(1) { Some(a) => a, None => continue } };
            if a + 1 >= p.keys.len() { continue }
            let (sp, x) = v[out as usize];
            velocity_side(p, a, out, sp, x);
        }
    }
}
/// Satu ujung segmen a..a+1.
pub fn velocity_side(p: &mut Prop, a: usize, out: bool, sp: f64, x: f64) {
    let s = step(&p.keys[a], &p.keys[a + 1]);
    let x = (x / 100.).clamp(0.001, 1.);
    let h = Handle { x, y: if s.abs() < 1e-9 { 0. } else { sp / s * x } };
    if p.keys[a].interp != Interp::Bezier {
        // Ujung lain segmen ini tetap seperti semula.
        let third = Handle { x: 1. / 3., y: 1. / 3. };
        if p.keys[a].interp == Interp::Linear { p.keys[a].hout = third; p.keys[a + 1].hin = third }
        p.keys[a].interp = Interp::Bezier;
    }
    if out { p.keys[a].hout = h } else { p.keys[a + 1].hin = h }
}
/// Tebak cara alpha dibuat: warna di tepi setengah tembus pandang yang menggelap atau memutih menandakan premultiplied.
fn guess_alpha(b: &bm_render::Buf) -> (u8, [f64; 3]) {
    if b.px.iter().all(|p| p[3] > 0.999) { return (2, [0.; 3]) }
    let e: Vec<&[f32; 4]> = b.px.iter().filter(|p| p[3] > 0.05 && p[3] < 0.95).collect();
    if e.len() < 8 { return (0, [0.; 3]) }
    // Nilai warna apa adanya tidak pernah melebihi alpha bila latarnya hitam, dan tidak pernah kurang dari 1 - alpha bila putih.
    let frac = |f: &dyn Fn(f32, f32) -> bool| e.iter().filter(|p| (0..3).all(|c| f(p[c] / p[3], p[3]))).count() as f32 / e.len() as f32;
    if frac(&|v, a| v <= a + 0.03) > 0.98 { return (1, [0.; 3]) }
    if frac(&|v, a| v >= 1. - a - 0.03) > 0.98 { return (1, [1.; 3]) }
    (0, [0.; 3])
}
/// Interpret Footage: paksa frame rate dan jumlah ulangan.
pub fn interpret(f: &mut Footage, fps: f64, loops: u32) {
    let pass = f.dur * f.rate / f.loops.max(1) as f64;
    let native = f.fps / f.rate;
    if native > 0. && fps > 0. { f.rate = if (fps - native).abs() < 1e-6 { 1. } else { fps / native }; f.fps = native * f.rate }
    f.loops = loops.max(1);
    f.dur = pass / f.rate * f.loops as f64;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waktu_diketik() {
        let c = Comp::new(100, 100, 30., 10.);
        let f = |s: &str| parse_time(s, 1., &c).map(|t| c.frame_of(t));
        assert_eq!([f("115"), f("1:15"), f("+10"), f("-10"), f("0:00:02:00")], [Some(45), Some(45), Some(40), Some(20), Some(60)]);
        assert_eq!([f("abc"), f(""), f("1:2:3:4:5")], [None; 3]);
        assert_eq!(f("99999"), Some(299), "di luar durasi berhenti di frame terakhir");
    }
    #[test]
    fn interpretasi_bisa_dikembalikan() {
        let o = Footage { path: "v".into(), kind: FootageKind::Video, w: 1, h: 1, fps: 25., dur: 4., has_audio: true, rate: 1., loops: 1, proxy: None, interp: Default::default() };
        let mut f = o.clone();
        interpret(&mut f, 50., 3);
        assert_eq!((f.fps, f.dur, f.rate), (50., 6., 2.));
        interpret(&mut f, 25., 1);
        assert_eq!(f, o);
    }
    #[test]
    fn kecepatan_keyframe() {
        let mut p = Prop::new(1, "x", Value::Num(0.));
        p.set_key(0., Value::Num(0.));
        p.set_key(2., Value::Num(100.));
        velocity(&mut p, &[0], [(0., 33.), (0., 50.)]);
        assert!(p.at(0.2).num() < 2., "berangkat dari diam");
        velocity(&mut p, &[0], [(0., 33.), (200., 20.)]);
        let v = (p.at(0.002).num() - p.at(0.).num()) / 0.002;
        assert!((v - 200.).abs() < 6., "kecepatan awal {v}");
    }
    #[test]
    fn perlambatan_menahan_titiknya() {
        let mut l = Layer::new("a", LayerKind::Solid, 4., [10., 10.]);
        l.shift(2.);
        let at = l.local(3.);
        stretch(&mut l, 200., 3.);
        assert!((l.local(3.) - at).abs() < 1e-9);
        assert_eq!((l.tin, l.tout), (1., 9.));
        stretch(&mut l, 100., 3.);
        assert_eq!((l.start, l.tin, l.tout), (2., 2., 6.));
    }
    #[test]
    fn nama_berikutnya() {
        let d = std::env::temp_dir().join(format!("bm-inc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("film 2.bmotion"), "").unwrap();
        assert_eq!(next_name(&d.join("film.bmotion")), d.join("film 3.bmotion"));
        assert_eq!(next_name(&d.join("v009.bmotion")), d.join("v010.bmotion"));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn pintasan_tidak_bentrok() {
        let v: Vec<_> = crate::cmds::ALL.iter().filter_map(|c| Some((c.3?, c.2))).chain(crate::cmds::ALIAS.iter().map(|a| (a.1, crate::cmds::name(a.0)))).collect();
        for (i, a) in v.iter().enumerate() { for b in &v[..i] { assert!(a.0 != b.0, "{} dan {} memakai pintasan yang sama", a.1, b.1) } }
    }
    #[test]
    fn kumpulkan_berkas() {
        let d = std::env::temp_dir().join(format!("bm-col-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        std::fs::write(d.join("a/x.png"), "1").unwrap();
        std::fs::write(d.join("b/x.png"), "2").unwrap();
        let mut p = Project::default();
        for s in ["a/x.png", "b/x.png", "hilang.png"] { p.add(s, ItemKind::Footage(Footage { path: d.join(s).to_string_lossy().into(), kind: FootageKind::Image, w: 1, h: 1, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None); }
        let (f, n, miss) = collect(&p, &d.join("hasil"), "uji", &|_, _| true).unwrap();
        assert_eq!((n, miss.len()), (2, 1));
        let q = Project::from_json(&std::fs::read_to_string(f).unwrap()).unwrap();
        let isi: Vec<String> = q.items.iter().filter_map(|i| if let ItemKind::Footage(f) = &i.kind { std::fs::read_to_string(&f.path).ok() } else { None }).collect();
        assert_eq!(isi, ["1", "2"], "nama kembar tidak saling menimpa");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
