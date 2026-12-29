//! Deskripsi dan instance efek beserta parameter dan clip-nya.
use crate::props::*;
use bm_ofx_host::*;
use std::sync::{atomic::AtomicBool, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Int(usize),
    Double(usize),
    Str,
    Curve,
    /// Group, Page, PushButton.
    None,
}
pub fn kind(ty: &str) -> Option<Kind> {
    Some(match ty {
        "OfxParamTypeInteger" | "OfxParamTypeBoolean" | "OfxParamTypeChoice" => Kind::Int(1),
        "OfxParamTypeInteger2D" => Kind::Int(2),
        "OfxParamTypeInteger3D" => Kind::Int(3),
        "OfxParamTypeDouble" => Kind::Double(1),
        "OfxParamTypeDouble2D" => Kind::Double(2),
        "OfxParamTypeDouble3D" | "OfxParamTypeRGB" => Kind::Double(3),
        "OfxParamTypeRGBA" => Kind::Double(4),
        "OfxParamTypeString" | "OfxParamTypeCustom" | "OfxParamTypeStrChoice" => Kind::Str,
        "OfxParamTypeParametric" => Kind::Curve,
        "OfxParamTypeGroup" | "OfxParamTypePage" | "OfxParamTypePushButton" => Kind::None,
        _ => return None,
    })
}
pub struct Param {
    pub name: String,
    pub ty: String,
    pub kind: Kind,
    pub props: Box<Props>,
    pub val: Mutex<Val>,
    /// String C yang terakhir diberikan ke plugin.
    pub held: Mutex<Vec<std::ffi::CString>>,
    pub effect: *const Effect,
}
impl Param {
    pub fn new(ty: &str, name: &str, kind: Kind, effect: *const Effect) -> Param {
        let p = Props::default();
        let q = |k: &str, v: V| p.put(k, v);
        q("OfxPropType", V::S(vec![cs("OfxTypeParameter")]));
        for k in ["OfxPropName", "OfxPropLabel", "OfxPropShortLabel", "OfxPropLongLabel", "OfxParamPropScriptName"] { q(k, V::S(vec![cs(name)])) }
        q("OfxParamPropType", V::S(vec![cs(ty)]));
        q("OfxPropIcon", V::S(vec![cs(""), cs("")]));
        for k in ["OfxParamPropHint", "OfxParamPropParent"] { q(k, V::S(vec![cs("")])) }
        q("OfxParamPropSecret", V::I(vec![0]));
        q("OfxParamPropEnabled", V::I(vec![1]));
        q("OfxParamPropDataPtr", V::P(vec![0]));
        q("OfxParamPropInteractV1", V::P(vec![0]));
        q("OfxParamPropInteractSize", V::D(vec![0., 0.]));
        q("OfxParamPropInteractSizeAspect", V::D(vec![1.]));
        q("OfxParamPropInteractMinimumSize", V::D(vec![10., 10.]));
        q("OfxParamPropInteractPreferedSize", V::I(vec![10, 10]));
        if kind != Kind::None {
            for (k, v) in [("OfxParamPropIsAnimating", 0), ("OfxParamPropIsAutoKeying", 0), ("OfxParamPropPersistant", 1), ("OfxParamPropEvaluateOnChange", 1), ("OfxParamPropPluginMayWrite", 0), ("OfxParamPropCanUndo", 1)] { q(k, V::I(vec![v])) }
            q("OfxParamPropCacheInvalidation", V::S(vec![cs("OfxParamInvalidateValueChange")]));
            q("OfxParamPropAnimates", V::I(vec![!matches!(ty, "OfxParamTypeCustom" | "OfxParamTypeString" | "OfxParamTypeBoolean" | "OfxParamTypeChoice") as i32]));
        }
        let col = ty.contains("RGB");
        match kind {
            Kind::Int(n) => {
                q("OfxParamPropDefault", V::I(vec![0; n]));
                if ty.contains("Integer") {
                    for k in ["OfxParamPropMin", "OfxParamPropDisplayMin"] { q(k, V::I(vec![i32::MIN; n])) }
                    for k in ["OfxParamPropMax", "OfxParamPropDisplayMax"] { q(k, V::I(vec![i32::MAX; n])) }
                }
            }
            Kind::Double(n) => {
                q("OfxParamPropDefault", V::D(vec![0.; n]));
                for (k, c, v) in [("OfxParamPropMin", f64::MIN, f64::MIN), ("OfxParamPropDisplayMin", 0., f64::MIN), ("OfxParamPropMax", f64::MAX, f64::MAX), ("OfxParamPropDisplayMax", 1., f64::MAX)] { q(k, V::D(vec![if col { c } else { v }; n])) }
                q("OfxParamPropIncrement", V::D(vec![1.; n]));
                q("OfxParamPropDigits", V::I(vec![2]));
                q("OfxParamPropDoubleType", V::S(vec![cs("OfxParamDoubleTypePlain")]));
                q("OfxParamPropDefaultCoordinateSystem", V::S(vec![cs("OfxParamCoordinatesCanonical")]));
                q("OfxParamPropShowTimeMarker", V::I(vec![0]));
                q("OfxParamPropHasHostOverlayHandle", V::I(vec![0]));
                q("kOfxParamPropUseHostOverlayHandle", V::I(vec![0]));
            }
            Kind::Str => {
                q("OfxParamPropDefault", V::S(vec![cs("")]));
                q("OfxParamPropStringMode", V::S(vec![cs("OfxParamStringIsSingleLine")]));
                q("OfxParamPropStringFilePathExists", V::I(vec![1]));
                q("OfxParamPropCustomCallbackV1", V::P(vec![0]));
            }
            Kind::Curve => {
                q("OfxParamPropParametricDimension", V::I(vec![1]));
                q("OfxParamPropParametricUIColour", V::D(vec![]));
                q("OfxParamPropParametricInteractBackground", V::P(vec![0]));
                q("OfxParamPropParametricRange", V::D(vec![0., 1.]));
            }
            Kind::None => {
                q("OfxParamPropGroupOpen", V::I(vec![1]));
                q("OfxParamPropPageChild", V::S(vec![]));
            }
        }
        if col { q("OfxParamPropDimensionLabel", V::S(["r", "g", "b", "a"].map(cs).to_vec())) } else { q("OfxParamPropDimensionLabel", V::S(["x", "y", "z"].map(cs).to_vec())) }
        if ty == "OfxParamTypeChoice" { q("OfxParamPropChoiceOption", V::S(vec![])); q("OfxParamPropChoiceOrder", V::I(vec![])) }
        let val = match kind { Kind::Int(n) | Kind::Double(n) => Val::N(vec![0.; n]), Kind::Curve => Val::C(vec![]), _ => Val::S(String::new()) };
        Param { name: name.into(), ty: ty.into(), kind, props: Box::new(p), val: Mutex::new(val), held: Mutex::default(), effect }
    }
    /// Nilai bawaan menurut deskripsi; pecahan ukuran proyek diubah menjadi piksel.
    pub fn default(&self, size: [f64; 2]) -> Val {
        match self.kind {
            Kind::Int(n) | Kind::Double(n) => {
                let mut v = self.props.nums("OfxParamPropDefault");
                v.resize(n, 0.);
                if self.normalised() {
                    let ty = self.props.str("OfxParamPropDoubleType");
                    for (i, x) in v.iter_mut().enumerate() { *x *= if n == 1 && ty.contains('Y') || i == 1 { size[1] } else { size[0] } }
                }
                Val::N(v)
            }
            Kind::Str => Val::S(self.props.str("OfxParamPropDefault")),
            Kind::Curve => {
                let mut c = match &*self.val.lock().unwrap() { Val::C(c) => c.clone(), _ => vec![] };
                let r = self.props.nums("OfxParamPropParametricRange");
                let r = [r.first().copied().unwrap_or(0.), r.get(1).copied().unwrap_or(1.)];
                c.resize((self.props.num("OfxParamPropParametricDimension") as usize).clamp(1, 64), vec![]);
                for c in c.iter_mut().filter(|c| c.is_empty()) { *c = vec![[r[0], r[0]], [r[1], r[1]]] }
                Val::C(c)
            }
            Kind::None => Val::S(String::new()),
        }
    }
    pub fn normalised(&self) -> bool {
        self.props.str("OfxParamPropDefaultCoordinateSystem") == "OfxParamCoordinatesNormalised"
    }
    pub fn describe(&self) -> ParamDesc {
        let p = &self.props;
        let cut = |k: &str, pre: &str| p.str(k).trim_start_matches(pre).to_string();
        let r = p.nums("OfxParamPropParametricRange");
        ParamDesc {
            name: self.name.clone(), label: p.str("OfxPropLabel"), ty: self.ty.trim_start_matches("OfxParamType").into(),
            sub: if self.kind == Kind::Str { cut("OfxParamPropStringMode", "OfxParamStringIs") } else { cut("OfxParamPropDoubleType", "OfxParamDoubleType") },
            hint: p.str("OfxParamPropHint"), parent: p.str("OfxParamPropParent"), def: p.nums("OfxParamPropDefault"), text: if self.kind == Kind::Str { p.str("OfxParamPropDefault") } else { String::new() },
            min: p.nums("OfxParamPropMin"), max: p.nums("OfxParamPropMax"), dmin: p.nums("OfxParamPropDisplayMin"), dmax: p.nums("OfxParamPropDisplayMax"),
            choices: p.strs("OfxParamPropChoiceOption"), curves: if let Val::C(c) = self.default([1.; 2]) { c } else { vec![] },
            range: if r.len() == 2 { [r[0], r[1]] } else { [0., 1.] }, normalised: self.normalised(), secret: p.num("OfxParamPropSecret") != 0.,
        }
    }
}
pub struct Clip {
    pub name: String,
    pub props: Box<Props>,
    pub effect: *const Effect,
}
impl Clip {
    pub fn new(name: &str, effect: *const Effect) -> Clip {
        let p = Props::default();
        p.s("OfxPropType", "OfxTypeClip");
        for k in ["OfxPropName", "OfxPropLabel", "OfxPropShortLabel", "OfxPropLongLabel"] { p.s(k, name) }
        p.ss("OfxImageEffectPropSupportedComponents", &[]);
        for k in ["OfxImageEffectPropTemporalClipAccess", "OfxImageClipPropOptional", "OfxImageClipPropIsMask"] { p.i(k, 0) }
        p.s("OfxImageClipPropFieldExtraction", "OfxFieldDoubled");
        p.i("OfxImageEffectPropSupportsTiles", 1);
        Clip { name: name.into(), props: Box::new(p), effect }
    }
}
/// Deskripsi atau instance; keduanya dipegang plugin lewat pointer yang sama jenisnya.
pub struct Effect {
    pub props: Box<Props>,
    /// Properti kumpulan parameter.
    pub set: Box<Props>,
    pub params: Mutex<Vec<Box<Param>>>,
    pub clips: Mutex<Vec<Box<Clip>>>,
    pub job: Mutex<Job>,
    /// Nilai parameter pada waktu lain yang sudah ditanyakan.
    pub times: Mutex<Vec<(u64, Vals)>>,
    pub images: Mutex<Vec<(String, u64, Option<std::sync::Arc<crate::host::Pixels>>)>>,
    pub output: Mutex<Option<std::sync::Arc<crate::host::Pixels>>>,
    pub stop: AtomicBool,
}
impl Effect {
    pub fn descriptor(file: &str) -> Box<Effect> {
        let p = Props::default();
        p.s("OfxPropType", "OfxTypeImageEffect");
        for k in ["OfxPropLabel", "OfxPropShortLabel", "OfxPropLongLabel", "OfxPropVersionLabel", "OfxPropPluginDescription", "OfxImageEffectPluginPropGrouping"] { p.s(k, "") }
        p.is("OfxPropVersion", &[0]);
        p.ss("OfxPropIcon", &["", ""]);
        for k in ["OfxImageEffectPropSupportedContexts", "OfxPluginPropParamPageOrder", "OfxImageEffectPropSupportedPixelDepths", "OfxImageEffectPropClipPreferencesSlaveParam", "OfxImageEffectPropColourManagementAvailableConfigs", "OfxOpenGLPropPixelDepth"] { p.ss(k, &[]) }
        for (k, v) in [("OfxImageEffectPluginPropObsolete", 0), ("OfxImageEffectPluginPropSingleInstance", 0), ("OfxImageEffectPluginPropHostFrameThreading", 1), ("OfxImageEffectPropSupportsMultiResolution", 1), ("OfxImageEffectPropSupportsTiles", 1), ("OfxImageEffectPropTemporalClipAccess", 0), ("OfxImageEffectPluginPropFieldRenderTwiceAlways", 1), ("OfxImageEffectPropMultipleClipDepths", 0), ("OfxImageEffectPropSupportsMultipleClipPARs", 0), ("OfxImageEffectInstancePropSequentialRender", 0), ("OfxImageEffectPropRenderQualityDraft", 0)] { p.i(k, v) }
        p.s("OfxImageEffectPluginRenderThreadSafety", "OfxImageEffectRenderInstanceSafe");
        p.p("OfxImageEffectPluginPropOverlayInteractV1", std::ptr::null());
        p.p("OfxImageEffectPluginPropOverlayInteractV2", std::ptr::null());
        p.s("OfxImageEffectPropNoSpatialAwareness", "false");
        p.s("OfxImageEffectPropColourManagementStyle", "OfxImageEffectColourManagementNone");
        p.s("OfxPluginPropFilePath", file);
        for k in ["OfxImageEffectPropOpenGLRenderSupported", "OfxImageEffectPropCudaRenderSupported", "OfxImageEffectPropCudaStreamSupported", "OfxImageEffectPropMetalRenderSupported", "OfxImageEffectPropMetalTextureSupported", "OfxImageEffectPropOpenCLRenderSupported", "OfxImageEffectPropOpenCLSupported"] { p.s(k, "false") }
        p.s("OfxImageEffectPropCPURenderSupported", "true");
        Effect::with(p)
    }
    fn with(p: Props) -> Box<Effect> {
        let set = Props::default();
        set.ss("OfxPluginPropParamPageOrder", &[]);
        set.i("OfxPropParamSetNeedsSyncing", 0);
        Box::new(Effect { props: Box::new(p), set: Box::new(set), params: Mutex::default(), clips: Mutex::default(), job: Mutex::default(), times: Mutex::default(), images: Mutex::default(), output: Mutex::default(), stop: AtomicBool::new(false) })
    }
    /// Instance baru dari deskripsi dalam satu konteks.
    pub fn instance(&self, context: &str, plugin: *const std::ffi::c_void) -> Box<Effect> {
        let p = (*self.props).clone();
        p.s("OfxPropType", "OfxTypeImageEffectInstance");
        p.s("OfxImageEffectPropContext", context);
        p.p("OfxPropInstanceData", std::ptr::null());
        p.p("OfxImageEffectPropPluginHandle", plugin);
        p.i("OfxPropIsInteractive", 0);
        p.d("OfxImageEffectPropPixelAspectRatio", 1.);
        p.ds("OfxImageEffectPropProjectOffset", &[0., 0.]);
        let e = Effect::with(p);
        let ptr: *const Effect = &*e;
        *e.params.lock().unwrap() = self.params.lock().unwrap().iter().map(|q| {
            q.props.s("OfxPropType", "OfxTypeParameterInstance");
            Box::new(Param { name: q.name.clone(), ty: q.ty.clone(), kind: q.kind, props: Box::new((*q.props).clone()), val: Mutex::new(q.val.lock().unwrap().clone()), held: Mutex::default(), effect: ptr })
        }).collect();
        *e.clips.lock().unwrap() = self.clips.lock().unwrap().iter().map(|c| Box::new(Clip { name: c.name.clone(), props: Box::new((*c.props).clone()), effect: ptr })).collect();
        e
    }
    pub fn param(&self, n: &str) -> *const Param {
        self.params.lock().unwrap().iter().find(|p| p.name == n).map_or(std::ptr::null(), |p| &**p)
    }
    pub fn clip(&self, n: &str) -> *const Clip {
        self.clips.lock().unwrap().iter().find(|p| p.name == n).map_or(std::ptr::null(), |p| &**p)
    }
}
