//! Preset tambahan yang ditulis sebagai data. Satu baris = beberapa langkah dipisah `;`:
//! - `in 0.8 expo x=-80% s=0 r=90 o=0`  dari simpangan ini menuju keadaan diam; `out` sebaliknya, berakhir di ujung layer
//! - `fx glow threshold=20 radius=60`    efek dengan nilai tetap; `done:100>0@0.8` beranimasi, `~` di depan waktu = menjelang akhir
//! - `tx 1.2 over based=2 o=0 y=80 s=20` animator teks yang menyapu masuk; `txo` menyapu keluar
//! - `ex rotation value + time * 6`       ekspresi; `3d`, `mb`, `blend Screen`
use crate::anim::Prop;
use crate::model::*;
use crate::ops::{apply_ease, EaseKind};
use crate::registry::{new_group, prop_spec, PKind};
use crate::value::Value;

/// id, nama, khusus teks, langkah
pub const MORE: &[(&str, &str, bool, &str)] = &[
    // Masuk
    ("i_rise", "Rise Softly", false, "in 1.1 easy y=8% o=0"),
    ("i_fall", "Fall Softly", false, "in 1.1 easy y=-8% o=0"),
    ("i_elastic", "Elastic Slide", false, "in 0.9 over x=-90%; mb"),
    ("i_whipl", "Whip From Left", false, "in 0.35 expo x=-130%; mb; fx directional angle=90 length:220>0@0.4"),
    ("i_whipr", "Whip From Right", false, "in 0.35 expo x=130%; mb; fx directional angle=90 length:220>0@0.4"),
    ("i_stretchx", "Stretch In Wide", false, "in 0.6 over sx=0"),
    ("i_stretchy", "Stretch In Tall", false, "in 0.6 over sy=0"),
    ("i_diag", "Diagonal In", false, "in 0.8 expo x=-60% y=60% r=-25 o=0; mb"),
    ("i_roll", "Roll In", false, "in 1 expo x=-90% r=-360; mb"),
    ("i_through", "Fly Through (3D)", false, "3d; in 0.9 expo z=-1400 o=0; mb"),
    ("i_back", "Fall Back (3D)", false, "3d; in 1 expo z=2600 rx=-60 o=0"),
    ("i_tilt", "Tilt In (3D)", false, "3d; in 1 easy rx=70 y=20% o=0"),
    ("i_door", "Door Open (3D)", false, "3d; in 1.1 over ry=-110 x=-20% o=0"),
    ("i_cube", "Cube Turn (3D)", false, "3d; in 0.9 expo ry=90 x=50% z=600; mb"),
    ("i_flash", "Flash In", false, "in 0.25 easy o=0; fx exposure exposure:5>0@0.6"),
    ("i_zoomblur", "Zoom Blur In", false, "in 0.6 expo s=160 o=0; fx radial type=1 amount:90>0@0.6"),
    ("i_twirl", "Twirl In", false, "in 1 easy s=20 o=0; fx twirl angle:360>0@1"),
    ("i_wave", "Wave Settle", false, "in 0.5 easy o=0; fx wave height:60>0@1.4 width=220"),
    ("i_mosaic", "Mosaic In", false, "in 0.4 easy o=0; fx mosaic h:6>300@1.1 v:4>200@1.1"),
    ("i_rgb", "Color Split In", false, "in 0.3 easy o=0; fx rgbsplit amount:120>0@0.8"),
    ("i_radial", "Clock Wipe In", false, "fx radwipe done:100>0@1"),
    ("i_ink", "Ink Reveal", false, "in 0.3 easy o=0; fx roughen border:110>0@1.4 scale=60 complexity=4"),
    ("i_cards", "Cards In", false, "fx cards done:100>0@1.4 rows=5 cols=8 order=4"),
    ("i_bulge", "Lens Pop In", false, "in 0.5 over s=40 o=0; fx optics amount:80>0@0.8"),
    // Keluar
    ("o_up", "Slide Out Up", false, "out 0.7 expo y=-70% o=0; mb"),
    ("o_down", "Slide Out Down", false, "out 0.7 expo y=70% o=0; mb"),
    ("o_left", "Slide Out Left", false, "out 0.7 expo x=-90% o=0; mb"),
    ("o_right", "Slide Out Right", false, "out 0.7 expo x=90% o=0; mb"),
    ("o_pop", "Pop Out", false, "out 0.4 over s=0"),
    ("o_spin", "Spin Out", false, "out 0.8 expo s=0 r=220; mb"),
    ("o_zoom", "Zoom Out Blur", false, "out 0.6 expo s=180 o=0; fx radial type=1 amount:0>90@~0.6"),
    ("o_roll", "Roll Out", false, "out 0.9 expo x=100% r=360; mb"),
    ("o_away", "Fly Away (3D)", false, "3d; out 0.9 expo z=3000 o=0"),
    ("o_wipe", "Wipe Out", false, "fx linwipe angle=90 feather=30 done:0>100@~0.8"),
    ("o_iris", "Iris Out", false, "fx iris feather=10 done:0>100@~0.9"),
    ("o_blinds", "Blinds Out", false, "fx blinds angle=30 done:0>100@~0.8"),
    ("o_glass", "Shatter Glass Out", false, "fx shatter pattern=0 start=~1.4 reps=16; out 0.4 easy o=0"),
    ("o_bricks", "Crumble Out", false, "fx shatter pattern=1 start=~1.6 reps=18 force=0.6 gravity=9 depth=15 wave=700; out 0.3 easy o=0"),
    ("o_burn", "Burn Out", false, "fx roughen type=1 border:0>420@~1.4 scale=60 complexity=4; out 0.35 easy o=0"),
    ("o_cards", "Cards Out", false, "fx cards done:0>100@~1.4 rows=5 cols=8 order=6"),
    ("o_glitch", "Glitch Out", false, "fx glitch amount:0>100@~0.6; out 0.12 easy o=0"),
    // Gerak terus-menerus
    ("l_breathe", "Breathe (Expression)", false, "ex scale mul(value, 1 + 0.03 * Math.sin(time * 1.8))"),
    ("l_orbit", "Orbit (Expression)", false, "ex position value + [Math.cos(time * 1.6) * 60, Math.sin(time * 1.6) * 36]"),
    ("l_jelly", "Jelly (Expression)", false, "ex scale var a = 0.07 * Math.sin(time * 9); [value[0] * (1 + a), value[1] * (1 - a)]"),
    ("l_blink", "Blink (Expression)", false, "ex opacity time % 1 < 0.5 ? value : 0"),
    ("l_quake", "Earthquake (Expression)", false, "ex position wiggle(14, 40); ex rotation wiggle(12, 3)"),
    ("l_drift", "Slow Drift (Expression)", false, "ex position wiggle(0.35, 60); ex rotation wiggle(0.3, 4)"),
    ("l_hop", "Hop (Expression)", false, "ex position value - [0, Math.abs(Math.sin(time * 4)) * 70]"),
    ("l_hue", "Hue Cycle (Expression)", false, "fx hue hue==time*90"),
    ("l_water", "Underwater", false, "fx turbulent amount=26 size=140 evolution==time*70; fx grade temp=-35 tint=-10"),
    ("l_electric", "Electric Edges", false, "fx turbulent amount=22 size=26 complexity=3 evolution==time*500; fx glow threshold=10 radius=26 intensity=1.2"),
    ("l_swing3d", "Pendulum (3D)", false, "3d; ex rotation_y value + Math.sin(time * 2) * 35"),
    // Tampilan
    ("look_cyber", "Look: Night City", false, "fx grade contrast=30 temp=-18 vibrance=45 w_shadow=2a3f8c w_high=d673b0; fx glow threshold=55 radius=40 intensity=0.6"),
    ("look_70s", "Look: Seventies", false, "fx grade temp=34 tint=-6 faded=55 sat=-12 contrast=8 w_shadow=7a6a88; fx grain amount=16; fx vignette amount=40"),
    ("look_bleach", "Look: Bleach Bypass", false, "fx grade sat=-55 contrast=48 whites=12"),
    ("look_golden", "Look: Golden Hour", false, "fx grade temp=42 exposure=0.15 highlights=-15 shadows=18 w_high=a88a60 vibrance=20; fx glow threshold=70 radius=70 intensity=0.35"),
    ("look_moon", "Look: Moonlight", false, "fx grade temp=-55 exposure=-0.7 sat=-35 contrast=18 w_shadow=66769a vignette=45"),
    ("look_duo1", "Look: Duotone Sunset", false, "fx tint black=2b0b4f white=ffb25e"),
    ("look_duo2", "Look: Duotone Teal", false, "fx tint black=062a36 white=c9ffe4"),
    ("look_sepia", "Look: Sepia", false, "fx tint black=1d1208 white=f3e0bd amount=88; fx vignette amount=35"),
    ("look_heat", "Look: Thermal", false, "fx colorama palette=1"),
    ("look_pop", "Look: Acid Pop", false, "fx colorama palette=3 cycles=2; fx halftone mode=1 size=7"),
    ("look_faded", "Look: Faded Film", false, "fx grade faded=70 sat=-22 contrast=-8 temp=8; fx grain amount=10"),
    ("look_forest", "Look: Moody Forest", false, "fx grade sat=-20 contrast=20 shadows=-14 w_shadow=66786e w_mid=788074 temp=-6 vignette=35"),
    ("look_pastel", "Look: Pastel", false, "fx grade exposure=0.35 contrast=-28 sat=-18 blacks=35 temp=6"),
    ("look_night", "Look: Night Vision", false, "fx tint black=001a06 white=9bff8f; fx noise amount=16; fx scan strength=24; fx vignette amount=75"),
    ("look_cctv", "Look: Security Camera", false, "fx grade sat=-85 contrast=22; fx noise amount=10; fx scan strength=22; fx postime fps=8"),
    ("look_paper", "Look: Newspaper", false, "fx halftone mode=0 size=6; fx roughen border=5 scale=8"),
    ("look_clean", "Look: Clean and Sharp", false, "fx degrain amount=70; fx grade contrast=12 vibrance=14 sharpen=35"),
    // Rangkaian film: warna, lensa, dan bahan film sekaligus
    ("look_f7", "Look: Blockbuster", false, "fx film look=7 strength=100 halation=30 streak=25"),
    ("look_f8", "Look: Thriller", false, "fx film look=8 strength=100 vignette=55 grain=30"),
    ("look_f9", "Look: Desert", false, "fx film look=9 strength=100 leak=20 edge=15"),
    ("look_f10", "Look: Arctic", false, "fx film look=10 strength=100 diffusion=12"),
    ("look_f11", "Look: Romance", false, "fx film look=11 strength=100 diffusion=60 halation=45 vignette=15"),
    ("look_f12", "Look: Horror", false, "fx film look=12 strength=100 vignette=70 grain=45 chroma=20"),
    ("look_f13", "Look: Sixties", false, "fx film look=13 strength=100 grain=45 grain_size=2.4 halation=40 leak=25"),
    ("look_f14", "Look: Eighties", false, "fx film look=14 strength=100 halation=55 diffusion=25 chroma=15"),
    ("look_f15", "Look: Battlefield", false, "fx film look=15 strength=100 grain=50 vignette=40 contrast=10"),
    ("look_f16", "Look: Sunrise", false, "fx film look=16 strength=100 leak=55 diffusion=25"),
    ("look_f17", "Look: Green Terminal", false, "fx film look=17 strength=100 diffusion=20 grain=20 chroma=10"),
    ("look_f18", "Look: Autumn", false, "fx film look=18 strength=100 leak=15 halation=25"),
    ("look_f19", "Look: Deep Ocean", false, "fx film look=19 strength=100 vignette=45 diffusion=30"),
    ("look_f20", "Look: Cross Process", false, "fx film look=20 strength=100 contrast=8 grain=25"),
    ("look_f21", "Look: Clean Commercial", false, "fx film look=21 strength=100 grain=0 vignette=0 halation=0"),
    ("look_f22", "Look: Sepia Print", false, "fx film look=22 strength=100 grain=35 grain_size=2.2 vignette=50"),
    ("look_f23", "Look: Hard Mono", false, "fx film look=23 strength=100 grain=35 vignette=35"),
    ("look_leak", "Look: Super 8", false, "fx film look=13 strength=100 leak=70 grain=60 grain_size=3 edge=60 vignette=55; fx postime fps=16"),
    // Partikel 3D
    ("pt_sparks", "Particles: Sparks", false, "fx emitter rate=260 life=1.4 dir=1 spread=70 speed=1300 gravity=1500 drag=0.6 turb=80 size=7 trail=0.12 c1=fff6d8 c2=ffab3d c3=c22a08"),
    ("pt_smoke", "Particles: Smoke", false, "fx emitter shape=5 blend=1 rate=45 life=4 warm=4 spread=30 speed=260 gravity=-60 turb=260 size=420 size_life=2 op_life=4 opacity=55 c1=e8e6e4 c2=a5a3a6 c3=5b5a60"),
    ("pt_fire", "Particles: Fire", false, "fx emitter shape=5 emitter=1 area=260,10,60 rate=130 life=1.3 warm=2 spread=20 speed=520 gravity=-500 turb=420 size=240 size_life=1 op_life=3 opacity=70 c1=ffe08a c2=ff7a1f c3=8e1206"),
    ("pt_works", "Particles: Firework Fountain", false, "fx emitter dir=0 rate=110 life=2 speed=1000 gravity=900 drag=0.9 turb=60 size=9 trail=0.5 color_mode=1 c1=ffd76a c2=ff5f8a c3=62c6ff"),
    ("pt_dust", "Particles: Magic Dust", false, "fx emitter emitter=1 area=1900,1000,900 dir=0 rate=220 life=5 warm=5 speed=30 gravity=-10 turb=70 size=9 op_life=3 c1=fff2c4 c2=ffd27a c3=ffb0d8"),
    ("pt_snow", "Particles: Snowfall 3D", false, "fx emitter emitter=1 pos=50%,-10% area=2600,40,1800 dir=1 pitch=0 yaw=180 spread=20 rate=260 life=9 warm=9 speed=190 drag=0 gravity=6 turb=25 size=16 blend=1 c1=ffffff c2=ffffff c3=dfe9ff"),
    ("pt_rain", "Particles: Rain 3D", false, "fx emitter emitter=1 pos=50%,-20% area=2600,40,1600 yaw=174 spread=2 rate=900 life=1.4 warm=1.5 speed=1900 speed_r=20 gravity=600 drag=0 turb=0 shape=4 size=5 op_life=0 opacity=45 c1=cfe2ff c2=cfe2ff c3=cfe2ff"),
    ("pt_burst", "Particles: Confetti Bounce", false, "fx emitter shape=2 blend=1 rate=130 life=5 spread=70 speed=1700 gravity=1500 drag=0.7 floor=1 floor_y=1020 bounce=45 size=26 spin=300 color_mode=1 op_life=0 c1=ff5a6e c2=ffc83d c3=34c3b0"),
    // Flare
    ("fl_sun", "Flare: Sunrise", false, "fx flares style=0 dirt=35"),
    ("fl_anam", "Flare: Blue Anamorphic", false, "fx flares style=1 streak=150"),
    ("fl_star", "Flare: Cinema Star", false, "fx flares style=2"),
    ("fl_prism", "Flare: Prism", false, "fx flares style=6 dirt=25"),
    ("fl_pass", "Flare: Passing Light", false, "fx flares style=1 center==[width*(-0.1+(time-inPoint)*0.6),height*0.35] edge=80"),
    // Objek 3D
    ("d3_grid", "3D: Grid of Copies", false, "3d; fx replicate mode=0 nx=5 ny=4 spacing=520,520,520 done:0>100@2"),
    ("d3_ring", "3D: Ring of Copies", false, "3d; fx replicate mode=1 count=14 radius=1100"),
    ("d3_scatter", "3D: Scattered Field", false, "3d; fx replicate mode=4 count=60 rand_pos=3600,2000,3600 rand_rot=100 rand_scale=70"),
    ("d3_boom", "3D: Explode", false, "3d; fx deform explode:0>250@1.4 fall=40"),
    ("d3_twist", "3D: Twist In", false, "3d; fx deform twist:540>0@1.4"),
    // Latar untuk Solid
    ("bg_plasma", "Background: Plasma", false, "fx fractal size=420 complexity=3 contrast=150 evolution==time*60; fx colorama palette=3"),
    ("bg_clouds", "Background: Clouds", false, "fx fractal size=520 complexity=8 contrast=130 offset==[time*60,0] evolution==time*14; fx tint black=3f7fc4 white=ffffff"),
    ("bg_lava", "Background: Lava", false, "fx fractal type=2 size=340 complexity=4 contrast=150 bright=-60 evolution==time*40; fx colorama palette=1"),
    ("bg_aurora", "Background: Aurora", false, "fx fractal size=500 stretch=60,420 complexity=3 contrast=190 bright=-25 evolution==time*30; fx colorama palette=2"),
    ("bg_stars", "Background: Starfield", false, "fx fill color=05060f; fx particles rate=70 life=8 warm=8 area=1300,900 speed=12 gravity=0 spread=360 size1=8 size2=8 c1=ffffff c2=9fb8ff turb=0"),
    ("bg_fireflies", "Background: Fireflies", false, "fx fill color=071410; fx particles rate=9 life=6 warm=6 area=1000,600 speed=30 gravity=-6 spread=360 turb=70 size1=26 size2=16 c1=f6ff8a c2=7dff6a fade=50"),
    ("bg_storm", "Background: Lightning Storm", false, "fx fractal size=460 complexity=6 contrast=90 bright=-50 evolution==time*20; fx tint black=070a18 white=39466b; fx lightning state==Math.floor(time*7)*3 glow=70 fork=55"),
    ("bg_rain", "Background: Rain", false, "fx ramp c1=0d1420 c2=2b3a4d; fx snow type=1 amount=500 wind=60"),
    ("bg_snow", "Background: Snowfall", false, "fx ramp c1=1b2a49 c2=6f8fb8; fx snow amount=420 size=9"),
    ("bg_confetti", "Background: Confetti", false, "fx fill color=fff3e0; fx particles rate=70 life=5 warm=4 pos=50%,-6% area=1100,20 dir=180 spread=30 speed=160 gravity=160 shape=2 size1=26 size2=24 c1=ff5a5f c2=2ec4b6 add=0 spin=420 turb=60"),
    ("bg_flow", "Background: Gradient Flow", false, "fx four c1=ff9a5a c2=e4446b c3=2f8f9d c4=3b2a6b; fx tile ow=180 oh=180 mirror=1; fx turbulent amount=420 size=600 evolution==time*30"),
    ("bg_cells", "Background: Cells", false, "fx cells type=1 size=140 evolution==time*40; fx tint black=101b2d white=4fd1c5"),
    ("bg_rays", "Background: Sun Rays", false, "fx fractal size=60 stretch=100,900 complexity=2 contrast=220 bright=-20 evolution==time*40; fx polar type=0; fx transform scale=230,230; fx tint black=ff8a3c white=ffe2a0"),
    // Teks masuk
    ("tx_elastic", "Elastic Letters", true, "tx 1.4 over y=140 s=40 o=0"),
    ("tx_zoom", "Zoom Letters", true, "tx 1.1 easy s=400 o=0 b=18"),
    ("tx_right", "Letters From Right", true, "tx 1.1 easy x=220 o=0"),
    ("tx_fallrnd", "Random Fall", true, "tx 1.5 over rand=1 y=-240 r=40 o=0"),
    ("tx_spinrnd", "Random Spin", true, "tx 1.4 easy rand=1 r=270 s=0 o=0"),
    ("tx_words3", "Words Zoom Down", true, "tx 1.6 easy based=2 s=260 o=0 b=14"),
    ("tx_wordup", "Words Overshoot", true, "tx 1.6 over based=2 y=120 o=0"),
    ("tx_linesl", "Lines Slide In", true, "tx 1.4 easy based=3 x=-260 o=0"),
    ("tx_focus", "Focus by Word", true, "tx 1.8 easy based=2 b=40 o=0"),
    ("tx_tight", "Tracking Collapse", true, "tx 1.2 easy t=140 o=0"),
    ("tx_lean", "Lean In", true, "tx 1.2 over r=-70 x=-60 o=0"),
    ("tx_karaoke", "Karaoke Words", true, "tx 3 linear based=2 shape=0 c=ffb347"),
    // Teks keluar dan berulang
    ("tx_outup", "Letters Rise Out", true, "txo 1 easy y=-90 o=0"),
    ("tx_outdrop", "Letters Drop Out", true, "txo 1.2 easy rand=1 y=260 r=60 o=0"),
    ("tx_outblur", "Blur Out", true, "txo 1 easy b=30 s=140 o=0"),
    ("tx_outtype", "Backspace Out", true, "txo 1 linear shape=0 o=0"),
    ("tx_ripple", "Scale Ripple", true, "txl s=135"),
    ("tx_glint", "Color Glint", true, "txl c=ffffff y=-8"),
    ("tx_flick", "Random Flicker", true, "txw 14 o=25"),
    ("tx_type2", "Type On with Cursor", true, "tp cursor=1 reveal:0>100@1.6"),
    ("tx_term", "Terminal", true, "tp cursor=3 reveal:0>100@2 scramble=2 scr_set=3"),
    ("tx_hack", "Decode", true, "tp scramble=10 scr_set=4 scr_rate=18 reveal:0>100@1.8"),
    ("tx_binary", "Binary Decode", true, "tp scramble=16 scr_set=2 scr_rate=24 reveal:0>100@2.2"),
    ("tx_noise", "Endless Scramble", true, "tp scramble=200 reveal=0 scr_rate=12"),
    ("tx_flipx", "Flip Up (3D Letters)", true, "tx 1.2 over rotation_x=95 o=0"),
    ("tx_flipy", "Door Letters (3D)", true, "tx 1.2 expo rotation_y=-95 o=0"),
    ("tx_coin", "Coin Spin (3D Letters)", true, "tx 1.6 easy rotation_y=360 y=-30 o=0"),
    ("txo_flip", "Flip Away (3D Letters)", true, "txo 1 expo rotation_x=-95 o=0"),
    ("tx_sway", "3D Sway", true, "txw 1.2 rotation_y=45 rotation_x=20"),
    ("tx_dance", "Dancing Letters", true, "txw 3 y=22 r=10"),
    // Audio
    ("a_phone", "Audio: Telephone", false, "fx a_eq lowcut=380 highcut=3200 mid=7 f_mid=1500"),
    ("a_hall", "Audio: Concert Hall", false, "fx a_reverb decay=3.4 size=90 predelay=32 mix=36"),
    ("a_room", "Audio: Small Room", false, "fx a_reverb decay=0.6 size=15 predelay=4 mix=26"),
    ("a_voice", "Audio: Clear Voice", false, "fx a_eq lowcut=90 low=-3 mid=3 f_mid=3000 high=2"),
    ("a_echo", "Audio: Canyon Echo", false, "fx a_delay time=420 feedback=48 damp=45 pingpong=1 mix=45"),
];
fn hex(s: &str) -> Option<Value> {
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten().map(|h| Value::Color([(h >> 16 & 255) as f64 / 255., (h >> 8 & 255) as f64 / 255., (h & 255) as f64 / 255., 1.]))
}
fn ease(s: &str) -> EaseKind {
    match s { "expo" => EaseKind::Expo, "over" => EaseKind::Overshoot, "linear" => EaseKind::Linear, _ => EaseKind::Easy }
}
fn anim(p: &mut Prop, k: &[(f64, Value)], e: EaseKind) {
    p.join();
    k.iter().for_each(|(t, v)| { p.set_key(*t, v.clone()); });
    let ix: Vec<usize> = k.iter().filter_map(|k| p.key_at(k.0)).collect();
    apply_ease(p, &ix, e);
}
/// Nilai literal sesuai jenis properti.
pub(crate) fn literal(kind: &str, key: &str, s: &str, size: [f64; 2]) -> Option<Value> {
    let n = |s: &str, d: f64| s.strip_suffix('%').map_or(s.parse().ok(), |p| p.parse::<f64>().ok().map(|v| v / 100. * d));
    match prop_spec(kind, key)?.kind {
        PKind::Color | PKind::Wheel => hex(s),
        // Gradasi dan kurva ditulis `pos:hex_pos:hex` dan `x:y_x:y`.
        PKind::File(_) | PKind::Text => Some(Value::Text(s.into())),
        PKind::Gradient => Some(Value::Text(s.replace('_', " "))),
        PKind::Curve => Some(Value::Curve(s.split('_').filter_map(|p| { let (x, y) = p.split_once(':')?; Some([x.parse().ok()?, y.parse().ok()?]) }).collect())),
        PKind::Point | PKind::Size | PKind::Scale => { let (x, y) = s.split_once(',')?; Some(Value::V2([n(x, size[0])?, n(y, size[1])?])) }
        PKind::Point3 => { let mut q = s.split(',').map(|v| n(v, 100.)); Some(Value::V3([q.next()??, q.next()??, q.next()??])) }
        _ => n(s, 100.).map(Value::Num),
    }
}
/// Terapkan preset `id` mulai waktu komposisi `t`; `None` bila bukan preset di tabel ini.
pub fn apply(l: &mut Layer, id: &str, t: f64, size: [f64; 2]) -> Option<bool> {
    let (_, name, text, steps) = MORE.iter().find(|p| p.0 == id)?;
    if *text && l.kind != LayerKind::Text { return Some(false) }
    let (s, e) = (l.local(t), l.local(l.tout));
    for st in split(steps) { step(l, st.trim(), name, s, e, size); }
    Some(true)
}
/// Pisah per `;`, kecuali di dalam ekspresi yang memang memakainya.
fn split(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = vec![];
    let mut from = 0;
    for (i, _) in s.match_indices(';') {
        let rest = s[i + 1..].trim_start();
        if ["in ", "out ", "fx ", "tp ", "tx", "ex ", "3d", "mb", "blend "].iter().any(|k| rest.starts_with(k)) { v.push(&s[from..i]); from = i + 1 }
    }
    v.push(&s[from..]);
    v
}
fn step(l: &mut Layer, st: &str, name: &str, s: f64, e: f64, size: [f64; 2]) -> Option<()> {
    let (cmd, rest) = st.split_once(' ').unwrap_or((st, ""));
    let args = || rest.split_whitespace().filter_map(|a| a.split_once('='));
    match cmd {
        "3d" => l.three_d = true,
        "mb" => l.motion_blur = true,
        "ex" => { let (k, x) = rest.split_once(' ')?; l.tr_mut(k).expr = Some(x.into()) }
        "in" | "out" => {
            let mut w = rest.split_whitespace();
            let (d, ez) = (w.next()?.parse::<f64>().ok()?, ease(w.next()?));
            let (a, b) = if cmd == "in" { (s, s + d) } else { ((e - d).max(s), e) };
            let rest_at = if cmd == "in" { b } else { a };
            let mut mv: [Option<f64>; 3] = [None; 3];
            let mut sc: [Option<f64>; 2] = [None; 2];
            for (k, v) in args() {
                let n = |d: f64| v.strip_suffix('%').map_or(v.parse().unwrap_or(0.), |p| p.parse::<f64>().unwrap_or(0.) / 100. * d);
                match k {
                    "x" => mv[0] = Some(n(size[0])),
                    "y" => mv[1] = Some(n(size[1])),
                    "z" => mv[2] = Some(n(1.)),
                    "s" => sc = [Some(n(1.)); 2],
                    "sx" => sc[0] = Some(n(1.)),
                    "sy" => sc[1] = Some(n(1.)),
                    _ => {
                        let key = match k { "r" => "rotation", "rx" => "rotation_x", "ry" => "rotation_y", _ => "opacity" };
                        let p = l.tr_mut(key);
                        let v0 = p.at(rest_at).num();
                        let far = if key == "opacity" { n(1.) } else { v0 + n(1.) };
                        // Opasitas selesai lebih cepat supaya gerakannya sempat terlihat.
                        let (a, b) = if key == "opacity" { if cmd == "in" { (a, a + d * 0.55) } else { (b - d * 0.55, b) } } else { (a, b) };
                        let (f, g) = if cmd == "in" { (far, v0) } else { (v0, far) };
                        anim(p, &[(a, Value::Num(f)), (b, Value::Num(g))], if key == "opacity" { EaseKind::Easy } else { ez });
                    }
                }
            }
            if mv.iter().any(|m| m.is_some()) {
                let p = l.tr_mut("position");
                let v = p.at(rest_at).v3();
                let far = std::array::from_fn(|i| v[i] + mv[i].unwrap_or(0.));
                let (f, g) = if cmd == "in" { (far, v) } else { (v, far) };
                anim(p, &[(a, Value::V3(f)), (b, Value::V3(g))], ez);
            }
            if sc.iter().any(|m| m.is_some()) {
                let p = l.tr_mut("scale");
                let v = p.at(rest_at).v3();
                let far = [v[0] * sc[0].unwrap_or(100.) / 100., v[1] * sc[1].unwrap_or(100.) / 100., v[2]];
                let (f, g) = if cmd == "in" { (far, v) } else { (v, far) };
                anim(p, &[(a, Value::V3(f)), (b, Value::V3(g))], ez);
            }
        }
        "fx" | "tp" => {
            // `tp` menyetel properti teksnya sendiri, `fx` memasang efek baru.
            let (k, _) = rest.split_once(' ').unwrap_or((rest, ""));
            let kind = if cmd == "tp" { "text".into() } else { format!("fx.{k}") };
            let mut g = if cmd == "tp" { l.root.child("text")?.clone() } else { new_group(&kind, size) };
            for a in rest.split_whitespace().skip((cmd == "fx") as usize) {
                if let Some((key, x)) = a.split_once("==") {
                    g.prop_mut(key)?.expr = Some(x.into());
                } else if let Some((key, v)) = a.split_once('=') {
                    // `~` = sekian detik sebelum layer berakhir, dihitung dari awal layer.
                    let v = if let Some(d) = v.strip_prefix('~') { Value::Num((e - l.local(l.tin) - d.parse::<f64>().ok()?).max(0.)) } else { literal(&kind, key, v, size)? };
                    g.prop_mut(key)?.value = v;
                } else if let Some((key, v)) = a.split_once(':') {
                    let (r, d) = v.split_once('@')?;
                    let (x, y) = r.split_once('>')?;
                    let (from, to) = if let Some(d) = d.strip_prefix('~') { ((e - d.parse::<f64>().ok()?).max(s), e) } else { (s, s + d.parse::<f64>().ok()?) };
                    anim(g.prop_mut(key)?, &[(from, Value::Num(x.parse().ok()?)), (to, Value::Num(y.parse().ok()?))], EaseKind::Easy);
                }
            }
            if cmd == "tp" { *l.root.child_mut("text")? = g } else { l.root.child_mut("effects")?.items.push(Node::Group(g)) }
        }
        "tx" | "txo" | "txl" | "txw" => {
            let mut g = new_group("animator", size);
            g.name = name.into();
            let mut w = rest.split_whitespace();
            let timed = cmd == "tx" || cmd == "txo";
            let d: f64 = if cmd == "txl" { 0. } else { w.next()?.parse().ok()? };
            let ez = if timed { ease(w.next()?) } else { EaseKind::Easy };
            let mut shape = if timed { 1. } else { 5. };
            let mut pos = [0.; 2];
            for (k, v) in args() {
                let n: f64 = v.parse().unwrap_or(0.);
                let (key, val) = match k {
                    "x" => { pos[0] = n; continue }
                    "y" => { pos[1] = n; continue }
                    "shape" => { shape = n; continue }
                    "o" => ("opacity", Value::Num(n)),
                    "s" => ("scale", Value::V2([n, n])),
                    "r" => ("rotation", Value::Num(n)),
                    "t" => ("tracking", Value::Num(n)),
                    "b" => ("blur", Value::Num(n)),
                    "rand" => ("random", Value::Num(n)),
                    "c" => { g.prop_mut("color_on")?.value = Value::Num(1.); ("color", hex(v)?) }
                    k => (k, Value::Num(n)),
                };
                g.prop_mut(key)?.value = val;
            }
            g.prop_mut("position")?.value = Value::V2(pos);
            let n = Value::Num;
            if cmd == "txw" {
                // Tiap huruf bergerak acak sendiri-sendiri.
                g.prop_mut("wiggle")?.value = n(d);
                shape = 0.;
            } else if cmd == "txl" {
                g.prop_mut("end")?.value = n(30.);
                g.prop_mut("offset")?.expr = Some("(time * 60) % 160 - 30".into());
            } else if shape == 0. {
                // Batas tegas: huruf berganti satu per satu.
                let (k, a, b, x, y) = if cmd == "tx" { ("end", s, s + d, 0., 100.) } else { ("start", (e - d).max(s), e, 100., 0.) };
                anim(g.prop_mut(k)?, &[(a, n(x)), (b, n(y))], ez);
            } else if cmd == "tx" {
                anim(g.prop_mut("offset")?, &[(s, n(-100.)), (s + d, n(100.))], ez);
            } else {
                shape = 2.;
                anim(g.prop_mut("offset")?, &[((e - d).max(s), n(-100.)), (e, n(100.))], ez);
            }
            g.prop_mut("shape")?.value = n(shape);
            l.root.child_mut("animators")?.items.push(Node::Group(g));
        }
        _ => return None,
    }
    Some(())
}
/// Seluruh preset bawaan: id, nama, khusus teks.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str, bool)> {
    crate::ops::PRESETS.iter().map(|p| (p.0, p.1, p.2)).chain(MORE.iter().map(|p| (p.0, p.1, p.2)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_effect_is_listed_in_a_category() {
        let c = crate::registry::categories();
        for e in crate::registry::effects() { assert!(c.contains(&e.cat), "{} di {}", e.kind, e.cat) }
    }
    #[test]
    fn every_step_is_understood() {
        let s = [1920., 1080.];
        let mut ids: Vec<_> = all().map(|p| p.0).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n, "id preset harus unik");
        assert!(n >= 150, "{n}");
        for (id, name, text, steps) in MORE {
            for st in split(steps) {
                let mut l = Layer::new("x", if *text { LayerKind::Text } else { LayerKind::Solid }, 5., s);
                assert!(step(&mut l, st.trim(), name, 0., 5., s).is_some(), "{id}: {st}");
            }
            let mut l = Layer::new("x", if *text { LayerKind::Text } else { LayerKind::Solid }, 5., s);
            let before = l.clone();
            assert_eq!(apply(&mut l, id, 1., s), Some(true));
            assert_ne!(l, before, "{id}");
            // Semua ekspresi harus bisa dievaluasi.
            let mut c = Comp::new(1920, 1080, 30., 5.);
            c.layers.push(l);
            let mut p = Project::default();
            let cid = p.add("c", ItemKind::Comp(c), None);
            let c = p.comp(cid).unwrap();
            let mut bad = vec![];
            c.layers[0].root.visit(&mut |_, q| if q.expr.is_some() { if let Err(e) = crate::eval::eval_prop_result(&p, c, &c.layers[0], q, 1.3) { bad.push(format!("{}: {e:?}", q.key)) } });
            assert!(bad.is_empty(), "{id}: {bad:?}");
        }
    }
}
