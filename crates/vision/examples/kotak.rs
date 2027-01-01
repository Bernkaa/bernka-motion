//! Pilih benda dalam kotak: `kotak <rgb mentah> <w> <h> <x0> <y0> <x1> <y1>`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n: Vec<f32> = a[1..].iter().map(|v| v.parse().unwrap()).collect();
    let d = std::fs::read(&a[0]).unwrap().chunks(3).map(|c| [c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255.]).collect();
    let g = bm_vision::ai::boxed(&bm_vision::Rgb { w: n[0] as usize, h: n[1] as usize, d }, [n[2], n[3], n[4], n[5]]).expect("tidak ada");
    std::fs::write(format!("{}.kotak", a[0]), g.d.iter().map(|v| (v * 255.) as u8).collect::<Vec<_>>()).unwrap();
}
