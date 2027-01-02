//! Uji mandiri GUI: `bernka-motion --uji-mandiri <folder>`.
//! Menjalankan alur pengguna sungguhan di jendela asli, menyimpan tangkapan layar, lalu keluar.
use crate::cmds::Cmd;
use crate::state::*;
use bm_core::*;
use eframe::egui;
use std::path::PathBuf;

pub struct SelfTest {
    pub dir: PathBuf,
    step: usize,
    frames: u32,
    shot: Option<&'static str>,
    log: Vec<String>,
}
impl SelfTest {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        // Penjaga: jendela yang macet dianggap gagal.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(240));
            eprintln!("uji mandiri melewati batas waktu");
            std::process::exit(3);
        });
        SelfTest { dir, step: 0, frames: 0, shot: None, log: vec![] }
    }
}
impl App {
    pub fn self_test(&mut self, ctx: &egui::Context) {
        let Some(mut t) = self.test.take() else { return };
        ctx.request_repaint();
        t.frames += 1;
        if let Some(name) = t.shot {
            let img = ctx.input(|i| i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(i) = img {
                let d: Vec<u8> = i.pixels.iter().flat_map(|p| p.to_array()).collect();
                let flat = i.pixels.iter().all(|p| *p == i.pixels[0]);
                let ok = image::save_buffer(t.dir.join(format!("{name}.png")), &d, i.size[0] as u32, i.size[1] as u32, image::ColorType::Rgba8).is_ok() && !flat;
                t.log.push(format!("{} {name} {}x{}", if ok { "OK" } else { "GAGAL" }, i.size[0], i.size[1]));
                t.shot = None;
                t.step += 1;
                t.frames = 0;
            }
            self.test = Some(t);
            return;
        }
        let ready = self.frame_key().is_some_and(|k| self.engine.get(&k).is_some());
        let mut snap = |n| { ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot); t.shot = Some(n) };
        let mut next = false;
        match t.step {
            0 if t.frames > 20 => snap("1-awal"),
            1 => { self.open_sample(); self.set_time(2.9); next = true }
            2 if ready && t.frames > 5 => { if let Some(id) = self.cur().and_then(|c| c.layers.get(1)).map(|l| l.id) { self.select(id, false) } self.run(Cmd::ShowU, ctx); next = true }
            3 if ready && t.frames > 5 => snap("2-proyek"),
            4 => { self.add_effect("fx.glow", ctx); self.run(Cmd::NewText, ctx); self.run(Cmd::Graph, ctx); next = true }
            5 if ready && t.frames > 5 => { let n = self.cur().map_or(0, |c| c.layers.len()); t.log.push(format!("{} tambah layer: {n}", if n == 9 { "OK" } else { "GAGAL" })); self.run(Cmd::Undo, ctx); let m = self.cur().map_or(0, |c| c.layers.len()); t.log.push(format!("{} urungkan: {m}", if m == 8 { "OK" } else { "GAGAL" })); next = true }
            6 => {
                // Alat pelacakan: memakai komposisi bersarang sebagai pengganti video.
                let l = self.cur().and_then(|c| c.layers.iter().find(|l| matches!(l.kind, LayerKind::Item(_)))).map(|l| l.id);
                if let Some(id) = l {
                    self.edit_layers("uji", false, &[id], |l| (l.tin, l.tout) = (2., 2.3));
                    self.set_time(2.1);
                    self.select(id, false);
                    let m = [self.size()[0] / 2., self.size()[1] / 2.];
                    self.start_roto();
                    self.roto_paint(true, &[[m[0] - 20., m[1]], [m[0] + 20., m[1]]]);
                }
                next = true;
            }
            7 if self.task.is_none() && self.pending == 0 => { self.roto_spread(); next = true }
            8 if self.task.is_none() && self.pending == 0 => {
                let r = self.sel.first().and_then(|i| self.layer(*i)).and_then(|l| l.effects().find(|g| g.kind == "fx.roto")).and_then(|g| g.prop("data")).and_then(|p| p.value.data()).and_then(|b| b.roto()).map(|r| (r.frames.len(), r.frames.values().all(|s| s.len() > 40)));
                t.log.push(format!("{} seleksi kuas: {r:?}", if r == Some((9, true)) { "OK" } else { "GAGAL" }));
                let c = self.cur().and_then(|c| c.layers.iter().find(|l| l.kind == LayerKind::Text)).map(|l| l.id);
                if let Some(id) = c {
                    self.select(id, false);
                    self.set_time(2.9);
                    self.start_puppet();
                    let q = self.layer(id).map_or([0.; 2], |l| l.tr("position").at(l.local(self.time)).v2());
                    let n0 = self.hist.undo_label().map(|s| s.to_string());
                    self.add_pin(q);
                    let pin = self.group.and_then(|g| Some((g, self.layer(id)?.root.find_group(g)?.prop("position")?.uid)));
                    if let Some((g, u)) = pin { self.drag_pin(id, g, u, [q[0] + 60., q[1] - 40.]) }
                    let moved = pin.and_then(|(g, _)| { let g = self.layer(id)?.root.find_group(g)?; Some(g.prop("position")?.keys[0].v.v2() != g.prop("rest")?.value.v2()) });
                    t.log.push(format!("{} boneka: pin bergerak {moved:?} (sebelumnya {n0:?})", if moved == Some(true) { "OK" } else { "GAGAL" }));
                }
                next = true;
            }
            9 if ready && t.frames > 5 => { self.open_sample(); self.set_tool(Tool::Select); next = true }
            10 => {
                // Alur cepat: caption, format lain, template, dan render massal.
                let cues = caption::parse("1\n00:00:00,500 --> 00:00:04,000\nIni caption otomatis per kata").unwrap_or_default();
                if let Some(l) = self.cur().map(|c| caption::layer(&cues, c, &Default::default())) { self.add_layer(l); }
                // Komposisi utama dan satu komposisi bersarang (Kartu 3D) sama-sama disalin.
                let n = self.proj.comps().count();
                self.make_formats(&[(1080, 1920, "Vertikal")]);
                let v = self.cur().map_or((0, 0), |c| (c.w, c.h));
                t.log.push(format!("{} format vertikal {}x{}", if v == (1080, 1920) && self.proj.comps().count() == n + 2 { "OK" } else { "GAGAL" }, v.0, v.1));
                self.set_time(2.9);
                next = true;
            }
            11 if ready && t.frames > 5 => { self.open_pane(crate::dock::Pane::Library); self.sel.clear(); next = true }
            12 if t.frames > 150 => snap("4-vertikal"),
            13 => {
                self.add_template("kutipan");
                let r = batch::parse_csv("berkas;Kutipan;Sumber\nsatu;Halo;Budi\ndua;Selamat pagi;Sari").and_then(|c| { let d = t.dir.clone(); self.queue_batch(&c, &d, "x") });
                t.log.push(match r { Ok(2) => "OK render massal: 2 versi".into(), r => format!("GAGAL render massal: {r:?}") });
                self.jobs.clear();
                self.show_queue = false;
                if let Some(c) = self.tabs.first().copied() { self.open_comp(c) }
                next = true;
            }
            14 => { self.edit_comp("uji", false, |c| c.work = (2., 2.5)); self.toggle_play(); next = true }
            15 if t.frames > 60 && self.engine.cached(self.frame_key().unwrap_or(crate::engine::FrameKey { rev: 0, comp: 0, frame: 0, res: 0 })).len() >= 15 => { t.log.push("OK putar pratinjau".into()); self.playing = false; next = true }
            16 => {
                self.queue();
                if let Some(j) = self.jobs.last_mut() { j.set.out = t.dir.join("hasil.mp4"); j.set.scale = 0.25 }
                self.start_jobs(ctx);
                next = true;
            }
            17 => match self.jobs.last().map(|j| j.state.lock().unwrap().clone()) {
                Some(JobState::Done(_)) => {
                    let r = bm_media::probe(&t.dir.join("hasil.mp4"));
                    t.log.push(match r { Ok(f) if (f.w, f.h) == (480, 270) => format!("OK render MP4 {:.2} dtk", f.dur), r => format!("GAGAL render MP4: {r:?}") });
                    next = true;
                }
                Some(JobState::Failed(e)) => { t.log.push(format!("GAGAL render: {e}")); next = true }
                _ => {}
            },
            18 if t.frames > 5 => snap("3-render"),
            19 => {
                t.log.push(match bm_ofx::host_ok() { Ok(()) => "OK program plugin menjawab".into(), Err(e) => format!("GAGAL program plugin: {e}") });
                // Plugin buatan sendiri: tulis ke berkas, pasang, lalu pakai.
                t.log.push(match (|| -> Result<usize, String> {
                    use bm_core::plugin::*;
                    let g = bm_core::new_group("fx.formula", [480., 270.]);
                    let u = g.prop("s1").map_or(0, |p| p.uid);
                    let e = make("uji-mandiri", "Uji", "", [480., 270.], &[g], &[(u, "Lebar".into())], 0.)?;
                    let d = t.dir.join("plugin");
                    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                    std::fs::write(d.join("Uji.bmplugin"), Pack { format: FORMAT, name: "Uji".into(), author: String::new(), about: String::new(), effects: vec![e] }.to_json()).map_err(|e| e.to_string())?;
                    for (_, r) in load(&d) { r?; }
                    let n = bm_core::group_spec("fx.my:uji-mandiri").ok_or("tidak terdaftar")?.props.len();
                    Ok(n)
                })() { Ok(n) => format!("OK plugin buatan sendiri ({n} kendali)"), Err(e) => format!("GAGAL plugin buatan sendiri: {e}") });
                self.load_mine();
                self.show_queue = false;
                self.open_sample();
                self.run(Cmd::New3dText, ctx);
                self.run(Cmd::NewTorus, ctx);
                self.set_time(2.9);
                next = true;
            }
            20 if ready && t.frames > 5 => snap("5-3d"),
            21 => {
                // Simpan sebagai template lalu pakai lagi dengan teks lain.
                if let Some(c) = self.comp { let f = bm_media::template::fields(&self.proj, c); self.save_template(c, "Uji Mandiri", "", f) }
                next = true;
            }
            22 if self.pending == 0 && t.frames > 5 => {
                let f = self.lib.templates.iter().find(|x| x.1.starts_with("Uji Mandiri")).map(|x| x.0.clone());
                let n = self.proj.comps().count();
                if let Some(f) = f {
                    self.open_template(&f);
                    if let Some(Dialog::UseTemplate { meta, .. }) = self.dialog.take() {
                        let mut v = meta.fields;
                        if let Some(x) = v.first_mut() { x.value = "Teks Pengganti".into() }
                        self.place_template(&f, &v, false);
                    }
                }
                t.log.push(format!("{} simpan template ({n} komposisi)", if self.pending > 0 { "OK" } else { "GAGAL" }));
                next = true;
            }
            23 if self.pending == 0 && ready && t.frames > 5 => {
                // Baru dihapus setelah selesai dibongkar.
                for f in self.lib.templates.iter().filter(|x| x.1.starts_with("Uji Mandiri")) { let _ = std::fs::remove_file(&f.0); }
                let ok = self.proj.comps().any(|(_, _, c)| c.layers.iter().filter_map(|l| l.root.child("text")?.prop("text")).any(|p| p.value.text() == "Teks Pengganti"));
                t.log.push(format!("{} pakai template", if ok { "OK" } else { "GAGAL" }));
                next = true;
            }
            24 => {
                let bad = t.log.iter().any(|l| l.starts_with("GAGAL"));
                let s = format!("Bernka Motion {}\ngrafis: {}\nrender: {}\n{}\n", env!("CARGO_PKG_VERSION"), self.title_gfx(), bm_render::gpu::status(), t.log.join("\n"));
                let _ = std::fs::write(t.dir.join("hasil.txt"), &s);
                println!("{s}");
                std::process::exit(bad as i32);
            }
            _ => {}
        }
        if next { t.step += 1; t.frames = 0 }
        self.test = Some(t);
    }
    fn title_gfx(&self) -> &'static str {
        crate::GFX.get().map_or("?", |s| s.as_str())
    }
}
