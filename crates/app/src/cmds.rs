//! Satu tabel perintah untuk menu, pintasan, dan palet perintah.
use crate::state::*;
use bm_core::ops::{self, EaseKind};
use bm_core::*;
use eframe::egui::{self, Key, KeyboardShortcut as Sc, Modifiers as M};

macro_rules! cmds {
    ($($id:ident, $menu:literal, $name:literal, $key:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Cmd { $($id),* }
        pub const ALL: &[(Cmd, &str, &str, Option<Sc>)] = &[$((Cmd::$id, $menu, $name, $key)),*];
    };
}
const C: M = M::COMMAND;
const S: M = M::SHIFT;
const A: M = M::ALT;
const N: M = M::NONE;
const CS: M = M { alt: false, ctrl: false, shift: true, mac_cmd: false, command: true };
const CA: M = M { alt: true, ctrl: false, shift: false, mac_cmd: false, command: true };
const fn k(m: M, k: Key) -> Option<Sc> {
    Some(Sc::new(m, k))
}
cmds! {
    New, "Berkas", "Proyek baru", None;
    Open, "Berkas", "Buka proyek...", k(C, Key::O);
    Save, "Berkas", "Simpan", k(C, Key::S);
    SaveAs, "Berkas", "Simpan sebagai...", k(CS, Key::S);
    Import, "Berkas", "Impor berkas...", k(C, Key::I);
    ImportSeq, "Berkas", "Impor urutan gambar...", k(CS, Key::I);
    NewFolder, "Berkas", "Folder baru di Project", None;
    Subtitle, "Berkas", "Impor subtitle jadi caption...", k(CA, Key::I);
    Relink, "Berkas", "Cari media yang hilang...", None;
    Prefs, "Berkas", "Pengaturan...", k(C, Key::Comma);
    Quit, "Berkas", "Keluar", k(C, Key::Q);
    Undo, "Edit", "Urungkan", k(C, Key::Z);
    Redo, "Edit", "Ulangi", k(CS, Key::Z);
    SelectAll, "Edit", "Pilih semua layer", k(C, Key::A);
    Deselect, "Edit", "Batalkan pilihan", k(CS, Key::A);
    Duplicate, "Edit", "Gandakan", k(C, Key::D);
    Split, "Edit", "Belah layer di playhead", k(CS, Key::D);
    Delete, "Edit", "Hapus", k(N, Key::Delete);
    Palette, "Edit", "Palet perintah...", k(CS, Key::P);
    NewComp, "Komposisi", "Komposisi baru...", k(C, Key::N);
    CompSettings, "Komposisi", "Pengaturan komposisi...", k(C, Key::K);
    Formats, "Komposisi", "Buat format lain (TikTok, feed, lebar)...", k(CA, Key::K);
    BatchCsv, "Komposisi", "Render banyak versi dari CSV...", None;
    SampleCsv, "Komposisi", "Simpan contoh CSV...", None;
    TrimComp, "Komposisi", "Potong komposisi ke work area", None;
    CompMarker, "Komposisi", "Tambah marker komposisi", None;
    Queue, "Komposisi", "Tambahkan ke Render Queue", k(C, Key::M);
    SaveFrame, "Komposisi", "Simpan frame ini sebagai PNG...", None;
    NewText, "Layer", "Teks", k(CS, Key::T);
    NewSolid, "Layer", "Solid", k(C, Key::Y);
    NewShape, "Layer", "Shape kosong", None;
    NewNull, "Layer", "Null", k(CS, Key::Y);
    NewAdjust, "Layer", "Adjustment layer", k(CA, Key::Y);
    NewCamera, "Layer", "Kamera", k(CS, Key::K);
    NewLight, "Layer", "Cahaya", k(CS, Key::L);
    Precompose, "Layer", "Precompose...", k(CS, Key::C);
    Toggle3d, "Layer", "Layer 3D", None;
    Remap, "Layer", "Time Remap", k(CA, Key::T);
    Reverse, "Layer", "Putar mundur", k(CA, Key::R);
    Marker, "Layer", "Tambah marker layer", None;
    CenterAnchor, "Layer", "Anchor ke tengah isi", k(CA, Key::Home);
    CenterLayer, "Layer", "Layer ke tengah komposisi", k(C, Key::Home);
    FitComp, "Layer", "Paskan ke komposisi", k(CA, Key::F);
    FlipH, "Layer", "Balik horizontal", None;
    FlipV, "Layer", "Balik vertikal", None;
    TrimIn, "Layer", "Pangkas awal ke playhead", k(A, Key::OpenBracket);
    TrimOut, "Layer", "Pangkas akhir ke playhead", k(A, Key::CloseBracket);
    MoveIn, "Layer", "Geser awal ke playhead", k(N, Key::OpenBracket);
    MoveOut, "Layer", "Geser akhir ke playhead", k(N, Key::CloseBracket);
    Up, "Layer", "Naikkan dalam tumpukan", k(C, Key::CloseBracket);
    Down, "Layer", "Turunkan dalam tumpukan", k(C, Key::OpenBracket);
    Sequence, "Layer", "Susun berurutan", None;
    EasyEase, "Animasi", "Easy Ease", k(N, Key::F9);
    EaseIn, "Animasi", "Easy Ease In", k(S, Key::F9);
    EaseOut, "Animasi", "Easy Ease Out", k(CS, Key::F9);
    Hold, "Animasi", "Hold", k(CA, Key::H);
    LinearKeys, "Animasi", "Linear", None;
    KeysLeft, "Animasi", "Geser keyframe 1 frame ke kiri", k(A, Key::ArrowLeft);
    KeysRight, "Animasi", "Geser keyframe 1 frame ke kanan", k(A, Key::ArrowRight);
    TrackMotion, "Animasi", "Lacak gerak (klik titik)", None;
    TrackPlane, "Animasi", "Lacak bidang datar (dari mask)...", k(CA, Key::P);
    TrackCamera, "Animasi", "Lacak kamera 3D...", k(CA, Key::M);
    RotoSpread, "Animasi", "Teruskan Seleksi Kuas ke seluruh klip", None;
    Beats, "Animasi", "Tandai beat musik", k(CA, Key::B);
    BeatCut, "Animasi", "Susun klip mengikuti beat...", None;
    AudioKeys, "Animasi", "Ubah audio menjadi keyframe", None;
    KeyPos, "Animasi", "Keyframe posisi", k(A, Key::P);
    KeyScale, "Animasi", "Keyframe skala", k(A, Key::S);
    KeyRot, "Animasi", "Keyframe rotasi", k(A, Key::R);
    KeyOpacity, "Animasi", "Keyframe opacity", k(A, Key::T);
    Play, "Tampilan", "Putar / jeda", k(N, Key::Space);
    Loop, "Tampilan", "Ulangi pemutaran", None;
    PrevFrame, "Tampilan", "Frame sebelumnya", k(N, Key::PageUp);
    NextFrame, "Tampilan", "Frame berikutnya", k(N, Key::PageDown);
    Back10, "Tampilan", "Mundur 10 frame", k(S, Key::PageUp);
    Fwd10, "Tampilan", "Maju 10 frame", k(S, Key::PageDown);
    Home, "Tampilan", "Ke awal", k(N, Key::Home);
    End, "Tampilan", "Ke akhir", k(N, Key::End);
    PrevKey, "Tampilan", "Keyframe sebelumnya", k(N, Key::J);
    NextKey, "Tampilan", "Keyframe berikutnya", k(N, Key::K);
    GoIn, "Tampilan", "Ke awal layer", k(N, Key::I);
    GoOut, "Tampilan", "Ke akhir layer", k(N, Key::O);
    WorkIn, "Tampilan", "Mulai work area di sini", k(N, Key::B);
    WorkOut, "Tampilan", "Akhiri work area di sini", k(N, Key::N);
    ShowP, "Tampilan", "Buka Position", k(N, Key::P);
    ShowS, "Tampilan", "Buka Scale", k(N, Key::S);
    ShowR, "Tampilan", "Buka Rotation", k(N, Key::R);
    ShowT, "Tampilan", "Buka Opacity", k(N, Key::T);
    ShowA, "Tampilan", "Buka Anchor Point", k(N, Key::A);
    ShowU, "Tampilan", "Buka properti beranimasi", k(N, Key::U);
    ShowM, "Tampilan", "Buka mask", k(N, Key::M);
    ShowE, "Tampilan", "Buka efek", k(N, Key::E);
    Presets, "Animasi", "Pustaka efek dan preset", None;
    Graph, "Tampilan", "Graph editor", k(S, Key::F3);
    ZoomFit, "Tampilan", "Pas jendela", k(S, Key::Slash);
    TlFit, "Tampilan", "Timeline: seluruh durasi", None;
    ToolSelect, "Alat", "Pilih", k(N, Key::V);
    ToolHand, "Alat", "Geser tampilan", k(N, Key::H);
    ToolRotate, "Alat", "Putar", k(N, Key::W);
    ToolAnchor, "Alat", "Pindahkan anchor", k(N, Key::Y);
    ToolRect, "Alat", "Kotak", k(N, Key::Q);
    ToolEllipse, "Alat", "Elips", None;
    ToolStar, "Alat", "Bintang", None;
    ToolPen, "Alat", "Pena", k(N, Key::G);
    ToolText, "Alat", "Teks", k(C, Key::T);
    ToolRoto, "Alat", "Seleksi Kuas", k(A, Key::W);
    ToolPuppet, "Alat", "Boneka: pin untuk melenturkan gambar", k(C, Key::P);
    ToolPoints, "Alat", "Titik 3D dari pelacakan kamera", None;
    ToolOrbit, "Alat", "Orbit kamera", k(N, Key::C);
    ToolPanCam, "Alat", "Geser kamera", None;
    ToolDolly, "Alat", "Maju-mundur kamera", None;
    Keys, "Bantuan", "Daftar pintasan", k(N, Key::F1);
    Guide, "Bantuan", "Tampilkan langkah pertama", None;
    LogDir, "Bantuan", "Buka folder catatan galat", None;
    About, "Bantuan", "Tentang Bernka Motion", None;
}
pub const MENUS: &[&str] = &["Berkas", "Edit", "Komposisi", "Layer", "Animasi", "Tampilan", "Bantuan"];
/// Pemisah digambar sebelum perintah ini.
const SEP: &[Cmd] = &[Cmd::Import, Cmd::Prefs, Cmd::SelectAll, Cmd::Palette, Cmd::Queue, Cmd::Precompose, Cmd::Formats, Cmd::Beats, Cmd::CenterAnchor, Cmd::TrimIn, Cmd::Up, Cmd::KeysLeft, Cmd::TrackMotion, Cmd::KeyPos, Cmd::PrevFrame, Cmd::PrevKey, Cmd::WorkIn, Cmd::ShowP, Cmd::Graph];

pub fn shortcut(c: Cmd, ctx: &egui::Context) -> String {
    ALL.iter().find(|x| x.0 == c).and_then(|x| x.3).map(|s| ctx.format_shortcut(&s)).unwrap_or_default()
}

impl App {
    pub fn menu(&mut self, ui: &mut egui::Ui, m: &str) {
        for (c, g, n, _) in ALL.iter().filter(|x| x.1 == m) {
            let _ = g;
            if SEP.contains(c) {
                ui.separator();
            }
            let label = match c { Cmd::Undo => self.hist.undo_label().map_or("Urungkan".into(), |l| format!("Urungkan: {l}")), Cmd::Redo => self.hist.redo_label().map_or("Ulangi".into(), |l| format!("Ulangi: {l}")), _ => n.to_string() };
            if ui.add_enabled(self.enabled(*c), egui::Button::new(label).shortcut_text(shortcut(*c, ui.ctx()))).clicked() {
                ui.close_menu();
                self.run(*c, ui.ctx());
            }
        }
    }
    pub fn enabled(&self, c: Cmd) -> bool {
        use Cmd::*;
        match c {
            Undo => self.hist.undo_label().is_some(),
            Redo => self.hist.redo_label().is_some(),
            New | Open | Save | SaveAs | Import | ImportSeq | NewFolder | Relink | Prefs | Quit | Palette | NewComp | Keys | Guide | LogDir | About => true,
            Delete => !self.sel.is_empty() || !self.items.is_empty(),
            Precompose | BeatCut | Split | Toggle3d | Remap | Reverse | Marker | CenterAnchor | CenterLayer | FitComp | FlipH | FlipV | TrimIn | TrimOut | MoveIn | MoveOut | Up | Down | Sequence | GoIn | GoOut | AudioKeys | KeyPos | KeyScale | KeyRot | KeyOpacity => !self.sel.is_empty(),
            EasyEase | EaseIn | EaseOut | Hold | LinearKeys | KeysLeft | KeysRight => !self.keys.is_empty(),
            _ => self.comp.is_some(),
        }
    }
    /// Baca pintasan; dilewati saat pengguna mengetik.
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();
        if self.dialog.is_some() {
            return;
        }
        // Modifier diambil dari event tombol, bukan keadaan akhir frame, supaya ketukan cepat tetap terbaca.
        let mut hit = vec![];
        ctx.input_mut(|i| i.events.retain(|e| {
            let egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } = e else { return true };
            let c = ALL.iter().find(|x| x.3.is_some_and(|s| (*key == s.logical_key || *physical_key == Some(s.logical_key)) && modifiers.matches_exact(s.modifiers)));
            let Some((c, ..)) = c else { return true };
            if typing && !matches!(c, Cmd::Save | Cmd::SaveAs | Cmd::Open) { return true }
            if !*repeat || matches!(c, Cmd::PrevFrame | Cmd::NextFrame | Cmd::Back10 | Cmd::Fwd10 | Cmd::Undo | Cmd::Redo | Cmd::KeysLeft | Cmd::KeysRight) { hit.push(*c) }
            false
        }));
        for c in hit {
            if self.enabled(c) {
                self.run(c, ctx);
            }
        }
        if typing {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            self.run(Cmd::Delete, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)) {
            self.view.pen = None;
        }
        if let (Some(c), Some(d)) = (self.cur(), ctx.input_mut(|i| if i.consume_key(M::COMMAND, Key::ArrowUp) { Some(-1i64) } else if i.consume_key(M::COMMAND, Key::ArrowDown) { Some(1) } else { None })) {
            let i = self.sel.last().and_then(|s| c.index_of(*s)).map_or(0, |i| (i as i64 + d).clamp(0, c.layers.len() as i64 - 1) as usize);
            if let Some(id) = c.layers.get(i).map(|l| l.id) {
                self.select(id, false);
            }
        }
        // Panah menggeser layer terpilih per piksel.
        let mv = ctx.input(|i| {
            if i.modifiers.command || i.modifiers.alt { return [0.; 2] }
            let k = if i.modifiers.shift { 10. } else { 1. };
            let f = |a, b| (i.num_presses(b) as f64 - i.num_presses(a) as f64) * k;
            [f(Key::ArrowLeft, Key::ArrowRight), f(Key::ArrowUp, Key::ArrowDown)]
        });
        if mv != [0.; 2] {
            let (ids, t) = (self.sel.clone(), self.time);
            self.edit_layers("Geser dengan panah", true, &ids, |l| {
                let lt = l.local(t);
                let p = l.tr_mut("position");
                let v = p.at(lt).v3();
                p.set(lt, Value::V3([v[0] + mv[0], v[1] + mv[1], v[2]]));
            });
        }
        let ev: Vec<egui::Event> = ctx.input(|i| i.events.iter().filter(|e| matches!(e, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_))).cloned().collect());
        for e in ev {
            match e {
                egui::Event::Copy => self.copy(ctx),
                egui::Event::Cut => {
                    self.copy(ctx);
                    self.run(Cmd::Delete, ctx);
                }
                egui::Event::Paste(s) => self.paste(&s),
                _ => {}
            }
        }
    }
    fn copy(&mut self, ctx: &egui::Context) {
        let Some(c) = self.cur() else { return };
        let j = if !self.keys.is_empty() {
            let mut v: Vec<(String, String, Vec<Key_>)> = vec![];
            let mut seen = vec![];
            for k in &self.keys {
                if seen.contains(&k.prop) { continue }
                seen.push(k.prop);
                if let Some((g, p)) = c.layer(k.layer).and_then(|l| l.root.find_prop(k.prop)) {
                    v.push((g.kind.clone(), p.key.clone(), p.keys.iter().filter(|x| self.keys.iter().any(|s| s.prop == p.uid && s.t == us(x.t))).cloned().collect()));
                }
            }
            serde_json::json!({ "bernka_keys": v })
        } else if let Some(g) = self.group.and_then(|g| self.sel.iter().find_map(|l| c.layer(*l)?.root.find_group(g))) {
            serde_json::json!({ "bernka_group": g })
        } else if !self.sel.is_empty() {
            serde_json::json!({ "bernka_layers": c.layers.iter().filter(|l| self.sel.contains(&l.id)).collect::<Vec<_>>() })
        } else {
            return;
        };
        ctx.copy_text(j.to_string());
        self.say("Disalin");
    }
    fn paste(&mut self, s: &str) {
        let Ok(mut j) = serde_json::from_str::<serde_json::Value>(s) else { return };
        let (ids, t) = (self.sel.clone(), self.time);
        if let Ok(v) = serde_json::from_value::<Vec<(String, String, Vec<Key_>)>>(j["bernka_keys"].take()) {
            let t0 = v.iter().flat_map(|x| x.2.iter().map(|k| k.t)).fold(f64::MAX, f64::min);
            self.edit_layers("Tempel keyframe", false, &ids, |l| {
                let lt = l.local(t);
                for (g, k, ks) in &v {
                    let mut uid = None;
                    l.root.visit(&mut |x, p| if x.kind == *g && p.key == *k && uid.is_none() { uid = Some(p.uid) });
                    if let Some(p) = uid.and_then(|u| l.root.find_prop_mut(u)) {
                        for x in ks {
                            let i = p.set_key(x.t - t0 + lt, x.v.clone());
                            let nt = p.keys[i].t;
                            p.keys[i] = Key_ { t: nt, ..x.clone() };
                        }
                    }
                }
            });
        } else if let Ok(g) = serde_json::from_value::<Group>(j["bernka_group"].take()) {
            let par = if g.kind == "mask" { "masks" } else if g.kind == "animator" { "animators" } else if g.kind.starts_with("fx.") { "effects" } else { "contents" };
            if group_spec(&g.kind).is_none() { return }
            self.edit_layers("Tempel efek", false, &ids, |l| if let Some(p) = l.root.child_mut(par) { let mut g = g.clone(); g.renew(); p.items.push(Node::Group(g)) });
        } else if let Ok(v) = serde_json::from_value::<Vec<Layer>>(j["bernka_layers"].take()) {
            let (p, cid) = (self.proj.clone(), self.comp.unwrap_or(0));
            // Footage dari proyek lain tidak ada di sini, dan komposisi tidak boleh memuat dirinya.
            let v: Vec<Layer> = v.into_iter().filter(|l| match l.kind { LayerKind::Item(i) => p.item(i).is_some() && !p.contains(i, cid), _ => true }).collect();
            let mut n = ops::clone_layers(&v);
            let new: Vec<u64> = n.iter().map(|l| l.id).collect();
            self.edit_comp("Tempel layer", false, |c| {
                let all: Vec<u64> = c.layers.iter().map(|l| l.id).chain(new.iter().copied()).collect();
                n.iter_mut().for_each(|l| { l.parent = l.parent.filter(|p| all.contains(p)); l.matte = l.matte.filter(|m| all.contains(&m.layer)) });
                let at = ids.iter().filter_map(|i| c.index_of(*i)).min().unwrap_or(0);
                c.layers.splice(at..at, n);
            });
            self.sel = new;
        }
    }

    pub fn run(&mut self, c: Cmd, ctx: &egui::Context) {
        use Cmd::*;
        let (t, ids, size) = (self.time, self.sel.clone(), self.size());
        let dur = self.cur().map_or(10., |c| c.dur);
        let fd = self.cur().map_or(0.04, |c| 1. / c.fps);
        let mid = Value::V3([size[0] / 2., size[1] / 2., 0.]);
        match c {
            New => self.guard(After::New, ctx),
            Open => self.guard(After::Open(None), ctx),
            Quit => self.guard(After::Quit, ctx),
            Save => { self.save(false); }
            SaveAs => { self.save(true); }
            Import => {
                let all: Vec<&str> = [bm_media::IMAGE_EXT, bm_media::VIDEO_EXT, bm_media::AUDIO_EXT].concat();
                if let Some(f) = rfd::FileDialog::new().add_filter("Media", &all).pick_files() { self.import(f, false) }
            }
            ImportSeq => if let Some(f) = rfd::FileDialog::new().add_filter("Gambar", bm_media::IMAGE_EXT).set_title("Pilih satu gambar dari urutan").pick_file() { self.import(vec![f], true) },
            NewFolder => self.edit("Folder baru", false, |p| { p.add("Folder", ItemKind::Folder, None); }),
            Relink => if let Some(d) = rfd::FileDialog::new().pick_folder() {
                let mut n = 0;
                self.edit("Cari media", false, |p| n = bm_media::relink(p, &d));
                self.engine.clear();
                self.say(if n > 0 { format!("{n} media ditemukan kembali") } else { "Tidak ada media hilang yang cocok di folder itu".into() });
            },
            Subtitle => if self.comp.is_none() { self.err("Buat komposisi dulu (Ctrl+N)") } else if let Some(f) = rfd::FileDialog::new().add_filter("Subtitle", &["srt", "vtt", "ass", "ssa"]).pick_file() { self.load_subtitle(&f) },
            Formats => self.dialog = Some(Dialog::Reformat { pick: self.cur().map_or([true; 4], |c| FORMATS.map(|f| (f.0, f.1) != (c.w, c.h) && f.3)) }),
            Beats => self.find_beats(),
            BeatCut => if self.sel.len() < 2 { self.err("Pilih beberapa klip dulu, sesuai urutan tampilnya") } else if self.cur().is_some_and(|c| c.markers.len() < 2) { self.err("Tandai beat dulu lewat Animasi > Tandai beat musik") } else { self.dialog = Some(Dialog::BeatCut { every: 2 }) },
            BatchCsv => if let Some(f) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file() {
                match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| String::from_utf8(b).map_err(|_| "Simpan CSV sebagai UTF-8 dulu (di Excel: CSV UTF-8)".into())).and_then(|s| batch::parse_csv(&s)) {
                    Ok(t) => self.dialog = Some(Dialog::Batch { table: std::sync::Arc::new(t), dir: f.parent().map(|p| p.to_path_buf()).unwrap_or_default(), name: self.comp.and_then(|c| self.proj.item(c)).map_or("Video".into(), |i| i.name.clone()) }),
                    Err(e) => self.err(e),
                }
            },
            SampleCsv => if let Some(f) = rfd::FileDialog::new().set_file_name("data.csv").add_filter("CSV", &["csv"]).save_file() {
                let s = self.cur().map(|c| batch::sample_csv(&self.proj, c)).unwrap_or_default();
                match std::fs::write(&f, s) { Ok(()) => self.say("Contoh CSV disimpan. Isi satu baris untuk tiap versi video."), Err(e) => self.err(format!("CSV tidak bisa disimpan: {e}")) }
            },
            Prefs => self.dialog = Some(Dialog::Prefs),
            Undo | Redo => {
                let r = if c == Undo { self.hist.undo(&self.proj) } else { self.hist.redo(&self.proj) };
                if let Some((_, p)) = r { self.set_proj(p) }
            }
            SelectAll => { self.sel = self.cur().map_or(vec![], |c| c.layers.iter().filter(|l| !l.lock).map(|l| l.id).collect()); self.keys.clear() }
            Deselect => { self.sel.clear(); self.keys.clear(); self.group = None; self.prop = None }
            Duplicate => {
                if let (Some(g), [l]) = (self.group, &ids[..]) { return self.edit_layers("Gandakan grup", false, &[*l], |l| crate::timeline::dup_group(&mut l.root, g)) }
                let mut n = vec![];
                self.edit_comp("Gandakan layer", false, |c| n = ops::duplicate(c, &ids));
                if !n.is_empty() { self.sel = n }
            }
            Split => self.edit_comp("Belah layer", false, |c| for i in ids { ops::split(c, i, t); }),
            Delete => {
                if !self.keys.is_empty() {
                    self.on_keys("Hapus keyframe", |p, ix| {
                        if ix.len() == p.keys.len() { p.value = p.keys[0].v.clone() }
                        for i in ix.iter().rev() { p.keys.remove(*i); }
                    });
                    self.keys.clear();
                } else if let Some(g) = self.group.filter(|g| ids.iter().any(|l| self.layer(*l).is_some_and(|l| l.root.find_group(*g).is_some()))) {
                    self.edit_layers("Hapus grup", false, &ids, |l| { l.root.remove_group(g); });
                    self.group = None;
                } else if !ids.is_empty() {
                    let ids: Vec<u64> = ids.into_iter().filter(|i| self.layer(*i).is_some_and(|l| !l.lock)).collect();
                    let n = ids.len();
                    self.edit_comp("Hapus layer", false, |c| ops::delete_layers(c, &ids));
                    if n > 0 { self.say_undo(if n == 1 { "Layer dihapus".into() } else { format!("{n} layer dihapus") }) }
                } else if !self.items.is_empty() {
                    let it = std::mem::take(&mut self.items);
                    self.edit("Hapus item", false, |p| ops::delete_items(p, &it));
                    self.say_undo("Item dihapus dari proyek, beserta layer yang memakainya");
                }
            }
            Palette => self.dialog = Some(Dialog::Palette { q: String::new(), sel: 0 }),
            NewComp => self.dialog = Some(Dialog::Comp(self.comp_form(None))),
            CompSettings => if let (Some(id), Some(c)) = (self.comp, self.cur()) {
                self.dialog = Some(Dialog::Comp(CompForm { id: Some(id), name: self.proj.item(id).map_or(String::new(), |i| i.name.clone()), c: Comp { layers: vec![], ..c.clone() }, from: None }));
            },
            TrimComp => { self.edit_comp("Potong ke work area", false, |c| { let (a, z) = c.work; c.layers.iter_mut().for_each(|l| l.shift(-a)); c.markers.iter_mut().for_each(|m| m.t -= a); c.dur = z - a; c.work = (0., c.dur) }); self.tl.fit = true }
            CompMarker => self.edit_comp("Marker", false, |c| c.markers.push(bm_core::Marker { t, text: String::new() })),
            Marker => self.edit_layers("Marker layer", false, &ids, |l| { let t = l.local(t); l.markers.push(bm_core::Marker { t, text: String::new() }) }),
            Queue => self.queue(),
            SaveFrame => if let (Some(id), Some(f)) = (self.comp, rfd::FileDialog::new().set_file_name("frame.png").add_filter("PNG", &["png"]).save_file()) {
                let b = bm_render::Renderer::new(&self.proj, &self.engine.media, &self.engine.content).frame(id, t, 1., false);
                match image::save_buffer(&f, &b.to_rgba8(), b.w as u32, b.h as u32, image::ColorType::Rgba8) { Ok(()) => self.say("Frame disimpan"), Err(e) => self.err(format!("Frame tidak bisa disimpan: {e}")) }
            },
            NewText => { let mut l = Layer::new("Teks", LayerKind::Text, dur, size); l.tr_mut("position").value = mid; self.add_layer(l); self.right = RightTab::Props; self.focus_text = true }
            NewSolid | NewAdjust => {
                let adj = c == NewAdjust;
                let mut l = Layer::new(if adj { "Adjustment" } else { "Solid" }, LayerKind::Solid, dur, size);
                l.adjustment = adj;
                l.tr_mut("anchor").value = mid;
                if let Some(g) = l.root.child_mut("source") {
                    if let Some(p) = g.prop_mut("size") { p.value = Value::V2(size) }
                    if let Some(p) = g.prop_mut("color") { p.value = Value::Color(if adj { [1.; 4] } else { [0.93, 0.42, 0.29, 1.] }) }
                }
                self.add_layer(l);
            }
            NewShape => { let l = Layer::new("Shape", LayerKind::Shape, dur, size); let id = l.id; self.add_layer(l); self.tl.open.insert(id); }
            NewNull => { let mut l = Layer::new("Null", LayerKind::Null, dur, size); l.tr_mut("anchor").value = Value::V3([50., 50., 0.]); self.add_layer(l); }
            NewCamera => {
                let mut l = Layer::new("Kamera", LayerKind::Camera, dur, size);
                let z = size[0] * 50. / 36.;
                l.tr_mut("position").value = Value::V3([size[0] / 2., size[1] / 2., -z]);
                if let Some(g) = l.root.child_mut("camera") {
                    for (k, v) in [("target", mid), ("zoom", Value::Num(z)), ("focus", Value::Num(z))] { if let Some(p) = g.prop_mut(k) { p.value = v } }
                }
                self.add_layer(l);
                if !self.cur().is_some_and(|c| c.layers.iter().any(|l| l.three_d)) { self.say("Kamera hanya memengaruhi layer yang sakelar 3D-nya menyala") }
            }
            NewLight => {
                let mut l = Layer::new("Cahaya", LayerKind::Light, dur, size);
                l.tr_mut("position").value = Value::V3([size[0] * 0.65, size[1] * 0.2, -size[0] * 0.4]);
                if let Some(p) = l.root.child_mut("light").and_then(|g| g.prop_mut("target")) { p.value = mid }
                self.add_layer(l);
            }
            Precompose => self.dialog = Some(Dialog::Precomp { name: format!("Pre-comp {}", self.proj.comps().count()) }),
            Toggle3d => self.edit_layers("Layer 3D", false, &ids, |l| if l.is_visual() || l.kind == LayerKind::Null { l.three_d = !l.three_d }),
            Remap => {
                let p = self.proj.clone();
                self.edit_layers("Time Remap", false, &ids, |l| if let LayerKind::Item(i) = l.kind { if let Some((_, d)) = p.item_size(i).filter(|s| s.1 > 0.) { let on = !l.remap; ops::enable_remap(l, d, on) } });
                self.tl.open.extend(ids);
            }
            Reverse => {
                let p = self.proj.clone();
                self.edit_layers("Putar mundur", false, &ids, |l| if matches!(l.kind, LayerKind::Item(i) if p.item_size(i).is_some_and(|s| s.1 > 0.)) {
                    // Titik nol lokal pindah ke ujung lain supaya rentang yang tampil tetap.
                    let (a, z) = (l.tin, l.tout);
                    let LayerKind::Item(i) = l.kind else { return };
                    let d = p.item_size(i).map_or(0., |s| s.1) * l.stretch.abs() / 100.;
                    l.stretch = -l.stretch;
                    l.start = if l.stretch < 0. { a + z - (l.start + d) } else { a + z - l.start - d };
                });
            }
            CenterAnchor => for id in ids {
                if let Some(b) = self.layer_bounds(id) {
                    let a = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
                    let p = self.proj.clone();
                    let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(id)?))) else { continue };
                    let w = bm_core::eval::local_matrix(&p, c, l, t).transform_point3([a[0], a[1], 0.].into());
                    self.edit_layers("Anchor ke tengah", true, &[id], |l| { let lt = l.local(t); l.tr_mut("anchor").set(lt, Value::V3([a[0], a[1], 0.])); l.tr_mut("position").set(lt, Value::V3(w.to_array())) });
                }
            },
            CenterLayer => self.edit_layers("Layer ke tengah", false, &ids, |l| { let lt = l.local(t); let z = l.tr("position").at(lt).v3()[2]; l.tr_mut("position").set(lt, Value::V3([size[0] / 2., size[1] / 2., z])) }),
            FitComp => for id in ids {
                if let Some(b) = self.layer_bounds(id) {
                    let k = (size[0] / (b[2] - b[0]).max(1.)).min(size[1] / (b[3] - b[1]).max(1.)) * 100.;
                    let a = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2., 0.];
                    self.edit_layers("Paskan ke komposisi", true, &[id], |l| { let lt = l.local(t); l.tr_mut("anchor").set(lt, Value::V3(a)); l.tr_mut("scale").set(lt, Value::V3([k, k, 100.])); l.tr_mut("position").set(lt, Value::V3([size[0] / 2., size[1] / 2., 0.])) });
                }
            },
            FlipH | FlipV => { let i = (c == FlipV) as usize; self.edit_layers("Balik layer", false, &ids, |l| { let f = |v: &Value| { let mut s = v.v3(); s[i] = -s[i]; Value::V3(s) }; let p = l.tr_mut("scale"); p.value = f(&p.value); p.keys.iter_mut().for_each(|k| k.v = f(&k.v)) }) }
            TrimIn => self.edit_layers("Pangkas awal", false, &ids, |l| if t < l.tout - fd / 2. { l.tin = t }),
            TrimOut => self.edit_layers("Pangkas akhir", false, &ids, |l| if t + fd > l.tin + fd / 2. { l.tout = t + fd }),
            MoveIn => self.edit_layers("Geser awal", false, &ids, |l| l.shift(t - l.tin)),
            MoveOut => self.edit_layers("Geser akhir", false, &ids, |l| l.shift(t + fd - l.tout)),
            Up | Down => self.edit_comp("Ubah urutan layer", false, |k| ops::reorder(k, &ids, if c == Up { -1 } else { 1 })),
            Sequence => self.edit_comp("Susun berurutan", false, |c| { let mut at = None; for id in &ids { if let Some(l) = c.layer_mut(*id) { let s = at.unwrap_or(l.tin); l.shift(s - l.tin); at = Some(l.tout) } } }),
            EasyEase | EaseIn | EaseOut | Hold | LinearKeys => {
                let e = match c { EasyEase => EaseKind::Easy, EaseIn => EaseKind::In, EaseOut => EaseKind::Out, Hold => EaseKind::Hold, _ => EaseKind::Linear };
                self.on_keys("Ubah easing", |p, i| ops::apply_ease(p, i, e));
            }
            KeysLeft => self.nudge_keys(-1),
            KeysRight => self.nudge_keys(1),
            TrackMotion => { self.tool = Tool::Track; self.say("Klik detail yang kontras di viewer. Pelacakan berjalan sampai akhir work area.") }
            AudioKeys => self.audio_keys(),
            TrackPlane => self.ask_plane(),
            TrackCamera => self.ask_camera(),
            RotoSpread => self.roto_spread(),
            ToolRoto => self.start_roto(),
            ToolPuppet => self.start_puppet(),
            ToolPoints => { self.fxui.pts.clear(); self.set_tool(Tool::Points) }
            KeyPos | KeyScale | KeyRot | KeyOpacity => {
                let n = match c { KeyPos => "position", KeyScale => "scale", KeyRot => "rotation", _ => "opacity" };
                self.edit_layers("Keyframe", false, &ids, |l| { let lt = l.local(t); let p = l.tr_mut(n); match p.key_at(lt) { Some(i) => { if p.keys.len() == 1 { p.value = p.keys[0].v.clone() } p.keys.remove(i); } None => { let v = p.at(lt); p.set_key(lt, v); } } });
                self.reveal(match c { KeyPos => &["position"], KeyScale => &["scale"], KeyRot => &["rotation"], _ => &["opacity"] });
            }
            Play => self.toggle_play(),
            Loop => self.looping = !self.looping,
            PrevFrame => self.seek(t - fd),
            NextFrame => self.seek(t + fd),
            Back10 => self.seek(t - 10. * fd),
            Fwd10 => self.seek(t + 10. * fd),
            Home => self.seek(0.),
            End => self.seek(dur),
            PrevKey | NextKey => {
                let mut v = vec![];
                if let Some(c) = self.cur() {
                    for l in c.layers.iter().filter(|l| ids.is_empty() || ids.contains(&l.id)) {
                        l.root.visit(&mut |_, p| v.extend(p.keys.iter().map(|k| l.to_comp(k.t))));
                        v.extend([l.tin, l.tout - fd]);
                        v.extend(l.markers.iter().map(|m| l.to_comp(m.t)));
                    }
                    v.extend(c.markers.iter().map(|m| m.t));
                }
                let e = fd / 2.;
                let n = if c == PrevKey { v.into_iter().filter(|x| *x < t - e).fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.max(x)))) } else { v.into_iter().filter(|x| *x > t + e).fold(None, |a: Option<f64>, x| Some(a.map_or(x, |a| a.min(x)))) };
                if let Some(n) = n { self.seek(n) }
            }
            GoIn | GoOut => if let Some(l) = ids.first().and_then(|i| self.layer(*i)) { let x = if c == GoIn { l.tin } else { l.tout - fd }; self.seek(x) },
            WorkIn => self.edit_comp("Work area", false, |c| c.work.0 = t.min(c.work.1 - fd)),
            WorkOut => self.edit_comp("Work area", false, |c| c.work.1 = (t + fd).max(c.work.0 + fd)),
            ShowP => self.reveal(&["position"]),
            ShowS => self.reveal(&["scale"]),
            ShowR => self.reveal(&["rotation", "rotation_x", "rotation_y", "orientation"]),
            ShowT => self.reveal(&["opacity"]),
            ShowA => self.reveal(&["anchor"]),
            ShowM => self.reveal(&["mask"]),
            ShowU => self.show(crate::timeline::Reveal::Animated),
            ShowE => {
                self.tl.reveal = None;
                let g: Vec<u64> = ids.iter().filter_map(|i| self.layer(*i)).filter_map(|l| l.root.child("effects").map(|g| g.uid)).collect();
                self.tl.open.extend(ids);
                self.tl.open.extend(g);
            }
            Presets => { self.right = RightTab::Library; if self.sel.is_empty() { if let Some(i) = self.cur().and_then(|c| c.layers.first()).map(|l| l.id) { self.select(i, false) } } }
            Graph => self.tl.graph = !self.tl.graph,
            ZoomFit => self.view.fit = true,
            TlFit => self.tl.fit = true,
            ToolSelect => self.set_tool(Tool::Select),
            ToolHand => self.set_tool(Tool::Hand),
            ToolRotate => self.set_tool(Tool::Rotate),
            ToolAnchor => self.set_tool(Tool::Anchor),
            ToolRect => self.set_tool(match self.tool { Tool::Rect => Tool::Ellipse, Tool::Ellipse => Tool::Star, _ => Tool::Rect }),
            ToolEllipse => self.set_tool(Tool::Ellipse),
            ToolStar => self.set_tool(Tool::Star),
            ToolPen => self.set_tool(Tool::Pen),
            ToolText => self.set_tool(Tool::Text),
            ToolOrbit => self.set_tool(match self.tool { Tool::Orbit => Tool::PanCam, Tool::PanCam => Tool::Dolly, _ => Tool::Orbit }),
            ToolPanCam => self.set_tool(Tool::PanCam),
            ToolDolly => self.set_tool(Tool::Dolly),
            Keys => self.dialog = Some(Dialog::Keys),
            Guide => { self.prefs.seen_welcome = false; self.prefs.save(); self.sel.clear(); self.right = RightTab::Props }
            LogDir => { let _ = std::fs::create_dir_all(config_dir()); reveal(&crate::crash::log_path()) }
            About => self.dialog = Some(Dialog::About),
        }
    }
    pub fn load_subtitle(&mut self, f: &std::path::Path) {
        // Subtitle lama sering bukan UTF-8; huruf yang tidak dikenal diganti, bukan ditolak.
        match std::fs::read(f).map_err(|e| e.to_string()).and_then(|b| caption::parse(&String::from_utf8_lossy(&b))) {
            Ok(cues) => self.dialog = Some(Dialog::Caption { cues, opt: Default::default() }),
            Err(e) => self.err(e),
        }
    }
    pub fn set_tool(&mut self, t: Tool) {
        self.tool = t;
        self.view.pen = None;
    }
    fn reveal(&mut self, k: &'static [&'static str]) {
        self.show(crate::timeline::Reveal::Keys(k));
    }
    /// Tekan sekali membuka, tekan lagi menutup.
    fn show(&mut self, r: crate::timeline::Reveal) {
        let ids = if self.sel.is_empty() { self.cur().map_or(vec![], |c| c.layers.iter().map(|l| l.id).collect()) } else { self.sel.clone() };
        if self.tl.reveal.as_ref() == Some(&r) && ids.iter().all(|i| self.tl.open.contains(i)) {
            ids.iter().for_each(|i| { self.tl.open.remove(i); });
            self.tl.reveal = None;
            return;
        }
        self.tl.open.clear();
        self.tl.open.extend(ids);
        self.tl.reveal = Some(r);
    }
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        let (Some((work, fps, dur)), Some(id)) = (self.cur().map(|c| (c.work, c.fps, c.dur)), self.comp) else { return };
        if !self.playing { return }
        let (a, z) = work;
        if self.time < a || self.time >= z - 1.5 / fps { self.time = a }
        let k = (self.rev, id);
        if self.audio_key != Some(k) && bm_media::export::has_audio(&self.proj, id) {
            // Seluruh audio komposisi dicampur di latar belakang sekali per revisi.
            self.audio_key = Some(k);
            *self.audio.sh.data.lock().unwrap() = Default::default();
            let (p, e, tx, d, r) = (self.proj.clone(), self.engine.clone(), self.tx.clone(), dur, self.audio.rate);
            self.pending += 1;
            std::thread::spawn(move || {
                let data = bm_render::Renderer::new(&p, &e.media, &e.content).audio(id, 0., (d * r as f64) as usize, r);
                let _ = tx.send(Msg::Audio { rev: k.0, comp: id, data });
            });
        }
    }
    fn audio_keys(&mut self) {
        let (Some(cid), Some(c)) = (self.comp, self.cur()) else { return };
        let Some(l) = self.sel.first().and_then(|i| c.layer(*i)).filter(|l| crate::timeline::has_sound(&self.proj, l)) else { return self.err("Pilih layer yang punya suara") };
        let (p, e, tx, id, name) = (self.proj.clone(), self.engine.clone(), self.tx.clone(), l.id, format!("Amplitudo {}", l.name));
        self.pending += 1;
        std::thread::spawn(move || {
            let Some(c) = p.comp(cid) else { return };
            let Some(l) = c.layer(id) else { return };
            let r = bm_render::Renderer::new(&p, &e.media, &e.content);
            const R: u32 = 44_100;
            let n = (R as f64 / c.fps) as usize;
            let a = r.layer_audio(c, l, 0., (c.dur * R as f64) as usize, R, 0);
            let keys = a.chunks(n).enumerate().map(|(i, w)| (c.time_of(i as i64), ((w.iter().map(|s| (s[0] * s[0] + s[1] * s[1]) / 2.).sum::<f32>() / w.len() as f32).sqrt() * 1000.).round() as f64 / 10.)).take(c.frames() as usize).collect();
            let _ = tx.send(Msg::AudioKeys { comp: cid, name, keys });
        });
    }
}
use bm_core::Key as Key_;
/// lebar, tinggi, nama, dipilih dari awal
pub const FORMATS: [(u32, u32, &str, bool); 4] = [(1080, 1920, "Vertikal 9:16", true), (1080, 1350, "Feed 4:5", true), (1080, 1080, "Persegi 1:1", true), (1920, 1080, "Lebar 16:9", true)];
