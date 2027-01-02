//! Inti Bernka Motion: model proyek, properti beranimasi, ekspresi, dan operasi edit.
//! Crate ini tidak menyentuh GUI, piksel, maupun codec sehingga bisa diuji sendiri.
pub mod assist;
pub mod edge;
pub mod rich;
pub mod anim;
pub mod batch;
pub mod caption;
pub mod data;
pub mod essential;
pub mod eval;
pub mod expr;
pub mod extra;
pub mod flat;
pub mod gallery;
pub mod history;
pub mod model;
pub mod noise;
pub mod pathop;
pub mod ops;
pub mod packs;
pub mod plugin;
pub mod preset;
pub mod presets;
pub mod reformat;
pub mod registry;
pub mod studio;
pub mod templates;
pub mod value;

pub use anim::{Handle, Interp, Key, Prop};
pub use eval::{camera_view, eval_prop, eval_prop_result, layer_matrix, CameraView};
pub use history::History;
pub use model::*;
pub use registry::{group_spec, new_group, prop_spec, PKind};
pub use value::{BPath, BPt, Value};
