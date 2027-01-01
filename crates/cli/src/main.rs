use bm_core::Project;
use bm_media::export::{render, Format, Progress, Settings};
use bm_media::MediaStore;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::Ordering::Relaxed;

#[global_allocator]
static ALLOC: bm_render::pool::Pool = bm_render::pool::Pool::new();

const HELP: &str = "bernka-render — render proyek Bernka Motion tanpa GUI

Pemakaian:
  bernka-render <proyek.bmp.json> [--comp NAMA] -o <keluaran>

Opsi:
  --comp NAMA        komposisi yang dirender (bawaan: komposisi pertama)
  -o, --out BERKAS   .mp4 .mov .webm .gif .png .exr (urutan) .wav
  --hevc             pakai H.265 untuk .mp4
  --deep             .mp4 menjadi H.265 10-bit, .png menjadi 16-bit
  --scale N          0.5 = setengah resolusi (bawaan 1)
  --quality N        CRF 0-51, makin kecil makin bagus (bawaan 18)
  --range A:B        rentang detik, mis. 0:2.5 (bawaan: seluruh durasi)
  --work-area        pakai work area komposisi
  --alpha            simpan transparansi (.mov .webm .png .exr)
  --no-audio         tanpa suara
  --cpu              jangan pakai GPU
  --csv BERKAS       render satu video per baris; judul kolom = nama layer,
                     -o menjadi folder tujuan (tambah --format mp4|mov|webm|gif)
  --ukur             ukur kecepatan komputer ini lalu selesai
  --list             tampilkan daftar komposisi lalu selesai";

fn go() -> Result<(), String> {
    let mut a = std::env::args().skip(1);
    let (mut file, mut comp, mut out, mut scale, mut q, mut range) = (None, None, None, 1f32, 18, None);
    let (mut csv, mut fmt): (Option<PathBuf>, String) = (None, "mp4".into());
    let mut ten = false;
    let (mut hevc, mut work, mut alpha, mut audio, mut list) = (false, false, false, true, false);
    while let Some(x) = a.next() {
        let mut v = |n: &str| a.next().ok_or(format!("{n} butuh nilai"));
        match x.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("bernka-render {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--comp" => comp = Some(v("--comp")?),
            "-o" | "--out" => out = Some(PathBuf::from(v("--out")?)),
            "--scale" => scale = v("--scale")?.parse().ok().filter(|s| (0.01..=4.).contains(s)).ok_or("--scale harus 0.01 sampai 4")?,
            "--quality" => q = v("--quality")?.parse().ok().filter(|q| *q <= 51).ok_or("--quality harus 0 sampai 51")?,
            "--range" => {
                let s = v("--range")?;
                range = Some(s.split_once(':').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))).filter(|r| r.1 > r.0).ok_or("--range harus berbentuk A:B")?);
            }
            "--csv" => csv = Some(PathBuf::from(v("--csv")?)),
            "--format" => fmt = v("--format")?.trim_start_matches('.').to_lowercase(),
            "--deep" => ten = true,
            "--hevc" => hevc = true,
            "--work-area" => work = true,
            "--alpha" => alpha = true,
            "--no-audio" => audio = false,
            "--cpu" => bm_render::gpu::set_enabled(false),
            "--list" => list = true,
            "--ukur" => { println!("{}", bm_render::speed::report(std::time::Duration::from_secs(2), &|_, _| true)?); return Ok(()) }
            s if s.starts_with('-') => return Err(format!("Opsi tidak dikenal: {s}")),
            _ => file = Some(PathBuf::from(x)),
        }
    }
    let file = file.ok_or(HELP)?;
    let mut p = Project::from_json(&std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?)?;
    if p.comps().flat_map(|(_, _, c)| &c.layers).flat_map(|l| l.effects()).any(|g| bm_core::registry::outside(&g.kind)) {
        // Pencarian plugin hanya dilakukan bila proyeknya memang memakai plugin.
        bm_core::plugin::load(&bm_ofx::own_folder());
        bm_ofx::init();
        let m = bm_ofx::missing(&p);
        if !m.is_empty() { eprintln!("Peringatan: plugin tidak terpasang, efeknya dilewati: {}", m.join(", ")) }
    }
    bm_media::relink(&mut p, file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new(".")));
    if list {
        for (_, n, c) in p.comps() {
            println!("{n}\t{}x{}\t{} fps\t{:.2} dtk", c.w, c.h, c.fps, c.dur);
        }
        return Ok(());
    }
    let (id, name, c) = match &comp {
        Some(n) => p.comps().find(|c| c.1 == n).ok_or(format!("Komposisi '{n}' tidak ada"))?,
        None => p.comps().next().ok_or("Proyek tidak punya komposisi")?,
    };
    let out = out.ok_or("Tujuan belum diberikan (-o)")?;
    let ext = if csv.is_some() { fmt } else { out.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase() };
    let format = match ext.as_str() {
        "mp4" if ten => Format::Mp4H265x10,
        "mp4" if hevc => Format::Mp4H265,
        "mp4" => Format::Mp4H264,
        "mov" => Format::MovProRes,
        "webm" => Format::WebmVp9,
        "gif" => Format::Gif,
        "png" if ten => Format::PngSeq16,
        "png" => Format::PngSeq,
        "exr" => Format::ExrSeq,
        "wav" => Format::Wav,
        e => return Err(format!("Ekstensi keluaran tidak didukung: .{e}")),
    };
    let range = range.unwrap_or(if work { c.work } else { (0., c.dur) });
    let s = Settings { format, out, scale, quality: q, range, alpha, audio, ..Default::default() };
    if let Some(f) = csv {
        let t = bm_core::batch::parse_csv(&std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?)?;
        let dir = f.parent().map(|d| d.to_path_buf()).unwrap_or_default();
        let find = |s: &str| bm_media::probe(&if std::path::Path::new(s).is_file() { PathBuf::from(s) } else { dir.join(s) });
        // Semua baris diperiksa dulu sebelum render pertama dimulai.
        let v = t.rows.iter().enumerate().map(|(i, r)| Ok((bm_core::batch::output_name(&t, i, name), bm_core::batch::apply(&p, &t.head, r, &find).map_err(|e| format!("Baris {}: {e}", i + 2))?))).collect::<Result<Vec<_>, String>>()?;
        let n = v.len();
        for (i, (o, p)) in v.into_iter().enumerate() {
            eprintln!("[{}/{n}] {o}.{ext}", i + 1);
            let s = Settings { out: s.out.join(format!("{o}.{ext}")), ..s.clone() };
            render(&p, &MediaStore::default(), id, &s, &Progress::default())?;
        }
        return Ok(());
    }
    let (pr, media, t) = (Progress::default(), MediaStore::default(), std::time::Instant::now());
    eprintln!("Merender '{name}' → {}", s.out.display());
    std::thread::scope(|sc| {
        let h = std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(sc, || render(&p, &media, id, &s, &pr)).map_err(|e| e.to_string())?;
        while !h.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(200));
            eprint!("\r{}/{} ", pr.done.load(Relaxed), pr.total.load(Relaxed));
        }
        h.join().map_err(|_| "Renderer berhenti mendadak".to_string())?
    })?;
    for (f, e) in media.errors.lock().unwrap().iter() {
        eprintln!("\nPeringatan: {f}: {e}");
    }
    for (n, e) in bm_ofx::take_errors() {
        eprintln!("\nPeringatan: plugin {n}: {e}");
    }
    eprintln!("\rSelesai dalam {:.1} dtk, mesin render: {}", t.elapsed().as_secs_f32(), bm_render::gpu::status());
    Ok(())
}
fn main() -> ExitCode {
    bm_media::enable_sampling();
    match go() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("\n{e}");
            ExitCode::FAILURE
        }
    }
}
