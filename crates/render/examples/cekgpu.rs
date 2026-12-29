fn main() { bm_render::gpu::force(); println!("{}", bm_render::gpu::shared().is_some()); println!("{}", bm_render::gpu::status()); }
