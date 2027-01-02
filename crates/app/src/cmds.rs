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
const CAS: M = M { alt: true, ctrl: false, shift: true, mac_cmd: false, command: true };
const AS: M = M { alt: true, ctrl: false, shift: true, mac_cmd: false, command: false };
const fn k(m: M, k: Key) -> Option<Sc> {
    Some(Sc::new(m, k))
}
cmds! {
    New, "File>New", "New Project", k(CA, Key::N);
    NewFolder, "File>New", "New Folder", k(CAS, Key::N);
    Open, "File", "Open Project...", k(C, Key::O);
    OpenLast, "File", "Open Most Recent Project", k(CAS, Key::P);
    CloseProj, "File", "Close Project", None;
    Save, "File", "Save", k(C, Key::S);
    SaveAs, "File>Save As", "Save As...", k(CS, Key::S);
    SaveCopy, "File>Save As", "Save a Copy...", None;
    IncSave, "File", "Increment and Save", k(CAS, Key::S);
    Revert, "File", "Revert", None;
    Import, "File>Import", "File...", k(C, Key::I);
    ImportSeq, "File>Import", "Image Sequence...", None;
    ImportAep, "File>Import", "After Effects Project...", None;
    ImportMany, "File>Import", "Multiple Files...", k(CA, Key::I);
    Subtitle, "File>Import", "Subtitles as Captions...", None;
    FromSel, "File", "New Comp from Selection", k(A, Key::Backslash);
    AddToComp, "File", "Add Footage to Comp", k(C, Key::Slash);
    Collect, "File>Dependencies", "Collect Files...", None;
    Merge, "File>Dependencies", "Consolidate All Footage", None;
    Unused, "File>Dependencies", "Remove Unused Footage", None;
    Reduce, "File>Dependencies", "Reduce Project", None;
    Relink, "File>Dependencies", "Find Missing Footage...", None;
    ProxyMake, "File>Proxy", "Create Proxy", None;
    ProxyFile, "File>Proxy", "Set Proxy File...", None;
    ProxyUse, "File>Proxy", "Use Proxy", None;
    ProxyDel, "File>Proxy", "Remove Proxy", None;
    Interpret, "File>Interpret Footage", "Main...", k(CA, Key::G);
    Replace, "File>Replace Footage", "File...", k(C, Key::H);
    ReplaceSrc, "File>Replace Footage", "Layer Source with Selected Item", k(CA, Key::Slash);
    Reload, "File", "Reload Footage", k(CA, Key::L);
    ShowFile, "File", "Reveal in Explorer", None;
    Versions, "File", "Previous Versions...", None;
    ColorSet, "File", "Project Settings (Color)...", k(CAS, Key::K);
    SaveTemplate, "File>Templates", "Save Composition as Template...", None;
    AddTemplate, "File>Templates", "Import Template or Preset...", None;
    ScriptRun, "File>Scripts", "Run Script File...", None;
    ScriptAdd, "File>Scripts", "Install Script File...", None;
    ScriptEdit, "File>Scripts", "Open Script Editor", k(CA, Key::F11);
    ScriptDir, "File>Scripts", "Open Scripts Folder", None;
    Quit, "File", "Exit", k(C, Key::Q);
    Undo, "Edit", "Undo", k(C, Key::Z);
    Redo, "Edit", "Redo", k(CS, Key::Z);
    Cut, "Edit", "Cut", None;
    Copy, "Edit", "Copy", None;
    Paste, "Edit", "Paste", None;
    Delete, "Edit", "Clear", k(N, Key::Delete);
    PasteAt, "Edit", "Paste at Current Time", k(CA, Key::V);
    PasteRev, "Edit", "Paste Reversed Keyframes", k(CS, Key::V);
    CopyLinks, "Edit", "Copy with Property Links", k(CA, Key::C);
    CopyExpr, "Edit", "Copy Expression Only", None;
    Duplicate, "Edit", "Duplicate", k(C, Key::D);
    Split, "Edit", "Split Layer", k(CS, Key::D);
    Lift, "Edit", "Lift Work Area", None;
    Extract, "Edit", "Extract Work Area", None;
    SelectAll, "Edit", "Select All", k(C, Key::A);
    Rename, "Edit", "Rename", k(N, Key::Enter);
    Find, "Edit", "Find in Timeline", k(C, Key::F);
    SelNext, "Edit", "Extend Selection to Next Layer", k(CS, Key::ArrowDown);
    SelPrev, "Edit", "Extend Selection to Previous Layer", k(CS, Key::ArrowUp);
    KeysAll, "Edit", "Select All Keyframes", k(CA, Key::A);
    KeysPrev, "Edit", "Select Previous Keyframes", None;
    KeysNext, "Edit", "Select Following Keyframes", None;
    KeysEqual, "Edit", "Select Equal Keyframes", None;
    KeysNone, "Edit", "Deselect All Keyframes", k(CAS, Key::A);
    Deselect, "Edit", "Deselect All", k(CS, Key::A);
    LabelGroup, "Edit>Label", "Select Label Group", None;
    PurgeAll, "Edit>Purge", "All Memory & Disk Cache", None;
    Purge, "Edit>Purge", "All Memory", None;
    PurgeUndo, "Edit>Purge", "Undo", None;
    EditOrig, "Edit", "Edit Original...", k(C, Key::E);
    Palette, "Edit", "Quick Search...", k(CS, Key::P);
    Prefs, "Edit", "Preferences...", k(C, Key::Comma);
    NewComp, "Composition", "New Composition...", k(C, Key::N);
    CompSettings, "Composition", "Composition Settings...", k(C, Key::K);
    CropRoi, "Composition", "Crop Comp to Region of Interest", None;
    CropLayer, "Composition", "Crop Comp to Layer(s)", None;
    TrimComp, "Composition", "Trim Comp to Work Area", k(CS, Key::X);
    WinPreview, "Composition>Preview", "Preview Settings...", k(C, Key::Num3);
    Play, "Composition>Preview", "Play/Stop", k(N, Key::Space);
    PlayB, "Composition>Preview", "Play With Shift+Spacebar Settings", k(S, Key::Space);
    PlayAudio, "Composition>Preview", "Audio Only", k(CA, Key::Space);
    IdleCache, "Composition>Preview", "Cache Frames When Idle", None;
    CacheFirst, "Composition>Preview", "Cache Before Playback", None;
    Loop, "Composition>Preview", "Loop", None;
    EveryFrame, "Composition>Preview", "Play Every Frame", None;
    Flow, "Composition", "Composition Flowchart", k(CS, Key::F11);
    MiniFlow, "Composition", "Composition Mini-Flowchart", k(N, Key::Tab);
    LastComp, "Composition", "Last Viewed Composition", k(S, Key::Escape);
    Queue, "Composition", "Add to Render Queue", k(C, Key::M);
    PreRender, "Composition", "Pre-render...", None;
    SaveFrame, "Composition>Save Frame As", "File...", k(CA, Key::S);
    CopyFrame, "Composition>Save Frame As", "Copy to Clipboard", None;
    Formats, "Composition", "Create Alternate Formats (TikTok, Feed, Wide)...", None;
    BatchCsv, "Composition>Batch Render", "Render Versions from CSV...", None;
    SampleCsv, "Composition>Batch Render", "Save Sample CSV...", None;
    NewText, "Layer>New", "Text", k(CAS, Key::T);
    NewSolid, "Layer>New", "Solid", k(C, Key::Y);
    NewLight, "Layer>New", "Light", k(CAS, Key::L);
    NewCamera, "Layer>New", "Camera", k(CAS, Key::C);
    NewNull, "Layer>New", "Null Object", k(CAS, Key::Y);
    NewShape, "Layer>New", "Shape Layer", None;
    NewAdjust, "Layer>New", "Adjustment Layer", k(CA, Key::Y);
    NewScene, "Layer>New 3D Shape", "3D Scene...", None;
    New3dText, "Layer>New 3D Shape", "3D Text", None;
    NewSphere, "Layer>New 3D Shape", "Sphere", None;
    NewCube, "Layer>New 3D Shape", "Cube", None;
    NewCylinder, "Layer>New 3D Shape", "Cylinder", None;
    NewCone, "Layer>New 3D Shape", "Cone", None;
    NewTorus, "Layer>New 3D Shape", "Torus", None;
    NewCapsule, "Layer>New 3D Shape", "Capsule", None;
    NewPlane, "Layer>New 3D Shape", "Plane", None;
    OpenLayer, "Layer", "Open Layer", None;
    LayerSet, "Layer", "Layer Settings...", k(CS, Key::Y);
    NewMask, "Layer>Mask", "New Mask", k(CS, Key::N);
    MaskReset, "Layer>Mask", "Reset Mask", None;
    MaskInv, "Layer>Mask", "Inverted", k(CS, Key::I);
    MaskDel, "Layer>Mask", "Remove Mask", None;
    MaskNone, "Layer>Mask", "Remove All Masks", None;
    MaskLock, "Layer>Mask", "Locked", None;
    LockMasks, "Layer>Mask", "Lock Other Masks", None;
    UnlockMasks, "Layer>Mask", "Unlock All Masks", None;
    RotoBez, "Layer>Mask and Shape Path", "RotoBezier", None;
    PathClosed, "Layer>Mask and Shape Path", "Closed", None;
    FirstVertex, "Layer>Mask and Shape Path", "Set First Vertex", None;
    ReversePath, "Layer>Mask and Shape Path", "Reverse Path Direction", None;
    ConvertVert, "Layer>Mask and Shape Path", "Convert Vertex (Corner/Smooth)", None;
    FreePath, "Layer>Mask and Shape Path", "Free Transform Points", None;
    ToBezier, "Layer>Mask and Shape Path", "Convert To Bezier Path", None;
    SwLock, "Layer>Switches", "Lock", k(C, Key::L);
    SwUnlock, "Layer>Switches", "Unlock All Layers", k(CS, Key::L);
    SwShy, "Layer>Switches", "Shy", None;
    SwVideo, "Layer>Switches", "Video", k(CAS, Key::V);
    SwHide, "Layer>Switches", "Hide Other Video", None;
    SwShow, "Layer>Switches", "Show All Video", None;
    SwAudio, "Layer>Switches", "Audio", None;
    SwSolo, "Layer>Switches", "Solo", None;
    SwFx, "Layer>Switches", "Effect", None;
    SwKeep, "Layer>Switches", "Preserve Underlying Transparency", None;
    CastShadow, "Layer>Switches", "Casts Shadows", k(AS, Key::C);
    SwBlur, "Layer>Switches", "Motion Blur", None;
    SwAdj, "Layer>Switches", "Adjustment Layer", None;
    ResetTr, "Layer>Transform", "Reset", None;
    CenterAnchor, "Layer>Transform", "Center Anchor Point in Layer Content", k(CA, Key::Home);
    CenterLayer, "Layer>Transform", "Center in View", k(C, Key::Home);
    FitComp, "Layer>Transform", "Fit to Comp", k(CA, Key::F);
    FitW, "Layer>Transform", "Fit to Comp Width", k(CAS, Key::H);
    FitH, "Layer>Transform", "Fit to Comp Height", k(CAS, Key::G);
    FlipH, "Layer>Transform", "Flip Horizontal", None;
    FlipV, "Layer>Transform", "Flip Vertical", None;
    OrientOff, "Layer>Auto-Orient", "Off", None;
    OrientPath, "Layer>Auto-Orient", "Orient Along Path", None;
    OrientCam, "Layer>Auto-Orient", "Orient Towards Camera", None;
    Remap, "Layer>Time", "Enable Time Remapping", k(CA, Key::T);
    Reverse, "Layer>Time", "Time-Reverse Layer", k(CA, Key::R);
    Stretch, "Layer>Time", "Time Stretch...", None;
    StretchIn, "Layer>Time", "Stretch In Point to Current Time", k(CS, Key::Comma);
    StretchOut, "Layer>Time", "Stretch Out Point to Current Time", k(CA, Key::Comma);
    Freeze, "Layer>Time", "Freeze Frame", None;
    FreezeEnd, "Layer>Time", "Freeze On Last Frame", None;
    TrimIn, "Layer>Time", "Trim In Point to Current Time", k(A, Key::OpenBracket);
    TrimOut, "Layer>Time", "Trim Out Point to Current Time", k(A, Key::CloseBracket);
    MoveStart, "Layer>Time", "Move In Point to Composition Start", k(A, Key::Home);
    MoveEnd, "Layer>Time", "Move Out Point to Composition End", k(A, Key::End);
    Later, "Layer>Time", "Move Layer 1 Frame Later", k(A, Key::PageDown);
    Earlier, "Layer>Time", "Move Layer 1 Frame Earlier", k(A, Key::PageUp);
    Later10, "Layer>Time", "Move Layer 10 Frames Later", k(AS, Key::PageDown);
    Earlier10, "Layer>Time", "Move Layer 10 Frames Earlier", k(AS, Key::PageUp);
    MoveIn, "Layer>Time", "Move In Point to Current Time", k(N, Key::OpenBracket);
    MoveOut, "Layer>Time", "Move Out Point to Current Time", k(N, Key::CloseBracket);
    SyncAudio, "Layer>Time", "Synchronize Layers by Audio", None;
    BlendOff, "Layer>Frame Blending", "Off", None;
    BlendMix, "Layer>Frame Blending", "Frame Mix", None;
    BlendMotion, "Layer>Frame Blending", "Pixel Motion", None;
    Toggle3d, "Layer", "3D Layer", None;
    QBest, "Layer>Quality", "Best", k(C, Key::U);
    QDraft, "Layer>Quality", "Draft", k(CS, Key::U);
    QWire, "Layer>Quality", "Wireframe", k(CAS, Key::U);
    QLinear, "Layer>Quality", "Bilinear", k(A, Key::B);
    QCubic, "Layer>Quality", "Bicubic", k(AS, Key::B);
    AutoTrace, "Layer", "Auto-trace...", None;
    Scenes, "Layer", "Scene Edit Detection...", None;
    GuideLayer, "Layer", "Guide Layer", None;
    Collapse, "Layer", "Collapse Transformations", None;
    NextBlend, "Layer", "Next Blending Mode", k(S, Key::Equals);
    PrevBlend, "Layer", "Previous Blending Mode", k(S, Key::Minus);
    Marker, "Layer>Markers", "Add Marker", k(C, Key::Num8);
    CompMarker, "Layer>Markers", "Add Composition Marker", None;
    MarkerSet, "Layer>Markers", "Marker Settings...", k(CA, Key::Num8);
    MarkersDel, "Layer>Markers", "Delete All Markers", None;
    MarkersSrc, "Layer>Markers", "Update Markers From Source", None;
    MarkersLock, "Layer>Markers", "Lock Markers", None;
    TextShapes, "Layer>Create", "Create Shapes from Text", None;
    TextMasks, "Layer>Create", "Create Masks from Text", None;
    TextEditable, "Layer>Create", "Convert to Editable Text", None;
    PointNulls, "Layer>Create Nulls From Paths", "Points Follow Nulls", None;
    NullPoints, "Layer>Create Nulls From Paths", "Nulls Follow Points", None;
    NullTrace, "Layer>Create Nulls From Paths", "Trace Path", None;
    GroupShapes, "Layer", "Group Shapes", k(C, Key::G);
    UngroupShapes, "Layer", "Ungroup Shapes", k(CS, Key::G);
    OrbitNull, "Layer>Camera", "Create Orbit Null", None;
    CamView, "Layer>Camera", "Create Camera from 3D View", None;
    FocusLink, "Layer>Camera", "Link Focus Distance to Layer", None;
    FocusPoi, "Layer>Camera", "Link Focus Distance to Point of Interest", None;
    FocusLayer, "Layer>Camera", "Set Focus Distance to Layer", None;
    ShowSource, "Layer", "Reveal Layer Source in Project", None;
    Front, "Layer>Arrange", "Bring Layer to Front", k(CS, Key::CloseBracket);
    Up, "Layer>Arrange", "Bring Layer Forward", k(C, Key::CloseBracket);
    Down, "Layer>Arrange", "Send Layer Backward", k(C, Key::OpenBracket);
    Back, "Layer>Arrange", "Send Layer to Back", k(CS, Key::OpenBracket);
    Precompose, "Layer", "Pre-compose...", k(CS, Key::C);
    FxLast, "Effect", "Last Effect", k(CAS, Key::E);
    FxNone, "Effect", "Remove All", k(CS, Key::E);
    ManageFx, "Effect", "Manage Plugins...", None;
    MakeFx, "Effect", "Create Plugin from Layer...", None;
    ExportLut, "Effect", "Export Look as LUT...", None;
    AiModel, "Effect", "Download Detailed AI Model (170 MB)", None;
    Presets, "Animation", "Browse Presets...", None;
    SavePreset, "Animation", "Save Animation Preset...", None;
    KeyPos, "Animation>Add Keyframe", "Position", k(A, Key::P);
    KeyScale, "Animation>Add Keyframe", "Scale", k(A, Key::S);
    KeyRot, "Animation>Add Keyframe", "Rotation", k(A, Key::R);
    KeyOpacity, "Animation>Add Keyframe", "Opacity", k(A, Key::T);
    KeyInterp, "Animation", "Keyframe Interpolation...", k(CA, Key::K);
    KeyVel, "Animation", "Keyframe Velocity...", k(CS, Key::K);
    TextClear, "Animation", "Remove All Text Animators", None;
    AddExpr, "Animation", "Add Expression", k(AS, Key::Equals);
    Hold, "Animation", "Toggle Hold Keyframe", k(CA, Key::H);
    LinearKeys, "Animation", "Linear Keyframe", None;
    Separate, "Animation", "Separate Dimensions", None;
    AudioKeys, "Animation>Keyframe Assistant", "Convert Audio to Keyframes", None;
    EasyEase, "Animation>Keyframe Assistant", "Easy Ease", k(N, Key::F9);
    EaseIn, "Animation>Keyframe Assistant", "Easy Ease In", k(S, Key::F9);
    EaseOut, "Animation>Keyframe Assistant", "Easy Ease Out", k(CS, Key::F9);
    KeysRev, "Animation>Keyframe Assistant", "Time-Reverse Keyframes", None;
    KeysExp, "Animation>Keyframe Assistant", "Exponential Scale", None;
    Sequence, "Animation>Keyframe Assistant", "Sequence Layers...", None;
    KeysLeft, "Animation>Keyframe Assistant", "Move Keyframes 1 Frame Earlier", k(A, Key::ArrowLeft);
    KeysRight, "Animation>Keyframe Assistant", "Move Keyframes 1 Frame Later", k(A, Key::ArrowRight);
    KeysLeft10, "Animation>Keyframe Assistant", "Move Keyframes 10 Frames Earlier", k(AS, Key::ArrowLeft);
    KeysRight10, "Animation>Keyframe Assistant", "Move Keyframes 10 Frames Later", k(AS, Key::ArrowRight);
    Beats, "Animation>Beat", "Mark Music Beats", k(CS, Key::B);
    BeatCut, "Animation>Beat", "Sequence Layers to Beat...", None;
    ShowU, "Animation", "Reveal Properties with Keyframes", k(N, Key::U);
    ShowUU, "Animation", "Reveal Modified Properties (UU)", None;
    ShowEE, "Animation", "Reveal Properties with Expressions (EE)", None;
    ShowA, "Animation>Reveal Property", "Anchor Point", k(N, Key::A);
    ShowP, "Animation>Reveal Property", "Position", k(N, Key::P);
    ShowS, "Animation>Reveal Property", "Scale", k(N, Key::S);
    ShowR, "Animation>Reveal Property", "Rotation", k(N, Key::R);
    ShowT, "Animation>Reveal Property", "Opacity", k(N, Key::T);
    ShowM, "Animation>Reveal Property", "Masks", k(N, Key::M);
    ShowE, "Animation>Reveal Property", "Effects", k(N, Key::E);
    ShowL, "Animation>Reveal Property", "Audio Levels", k(N, Key::L);
    ShowLL, "Animation>Reveal Property", "Audio Waveform (LL)", None;
    ShowF, "Animation>Reveal Property", "Mask Feather", k(N, Key::F);
    ShowTT, "Animation>Reveal Property", "Mask Opacity (TT)", None;
    ShowMM, "Animation>Reveal Property", "All Mask Properties (MM)", None;
    ShowRR, "Animation>Reveal Property", "Time Remap (RR)", None;
    ShowAA, "Animation>Reveal Property", "Material Options (AA)", None;
    ShowSS, "Animation>Reveal Property", "Selected Properties (SS)", None;
    Sketch, "Animation>Keyframe Assistant", "Motion Sketch...", None;
    Smooth, "Animation>Keyframe Assistant", "Smoother...", None;
    Wiggle, "Animation>Keyframe Assistant", "Wiggler...", None;
    MaskTween, "Animation>Keyframe Assistant", "Mask Interpolation...", None;
    TrackCamera, "Animation", "Track Camera...", k(CA, Key::M);
    TrackPlane, "Animation", "Track Mask (Planar)...", k(CA, Key::P);
    TrackMotion, "Animation", "Track Motion", None;
    Subject, "Animation", "Select Subject", None;
    AddEss, "Animation", "Add Property to Essential Graphics", None;
    RotoSpread, "Animation", "Propagate Roto Brush", None;
    ZoomIn, "View", "Zoom In", k(N, Key::Period);
    ZoomOut, "View", "Zoom Out", k(N, Key::Comma);
    ResAuto, "View>Resolution", "Auto", None;
    ResFull, "View>Resolution", "Full", k(C, Key::J);
    ResHalf, "View>Resolution", "Half", k(CS, Key::J);
    ResThird, "View>Resolution", "Third", None;
    ResQuarter, "View>Resolution", "Quarter", k(CAS, Key::J);
    Zoom100, "View", "Zoom to 100%", k(N, Key::Slash);
    FullView, "View", "Maximize Panel Under Pointer", k(N, Key::Backtick);
    ChR, "View>Show Channel", "Red", k(A, Key::Num1);
    ChG, "View>Show Channel", "Green", k(A, Key::Num2);
    ChB, "View>Show Channel", "Blue", k(A, Key::Num3);
    ChA, "View>Show Channel", "Alpha", k(A, Key::Num4);
    View0, "View>Switch 3D View", "Active Camera", k(N, Key::F12);
    View1, "View>Switch 3D View", "Front", k(N, Key::F10);
    View2, "View>Switch 3D View", "Left", None;
    View3, "View>Switch 3D View", "Top", None;
    View4, "View>Switch 3D View", "Back", None;
    View5, "View>Switch 3D View", "Right", None;
    View6, "View>Switch 3D View", "Bottom", None;
    View7, "View>Switch 3D View", "Custom View 1", k(N, Key::F11);
    View8, "View>Switch 3D View", "Custom View 2", None;
    View9, "View>Switch 3D View", "Custom View 3", None;
    Lay0, "View>View Layout", "1 View", None;
    Lay1, "View>View Layout", "2 Views - Horizontal", None;
    Lay2, "View>View Layout", "2 Views - Vertical", None;
    Lay3, "View>View Layout", "4 Views", None;
    AxLocal, "View>3D Axis", "Local Axis Mode", None;
    AxWorld, "View>3D Axis", "World Axis Mode", None;
    AxView, "View>3D Axis", "View Axis Mode", None;
    LookSel, "View", "Look at Selected Layers", k(CAS, Key::Backslash);
    LookAll, "View", "Look at All Layers", None;
    Fast0, "View>Fast Previews", "Off (Final Quality)", k(CA, Key::Num1);
    Fast1, "View>Fast Previews", "Adaptive Resolution", k(CA, Key::Num2);
    Fast2, "View>Fast Previews", "Draft", k(CA, Key::Num3);
    Fast3, "View>Fast Previews", "Wireframe", k(CA, Key::Num5);
    Roi, "View", "Region of Interest", None;
    VRulers, "View", "Show Rulers", k(C, Key::R);
    VGuides, "View", "Show Guides", k(C, Key::Semicolon);
    VSnapGuides, "View", "Snap to Guides", k(CS, Key::Semicolon);
    VLockGuides, "View", "Lock Guides", k(CAS, Key::Semicolon);
    VClearGuides, "View", "Clear Guides", None;
    VGrid, "View", "Show Grid", k(C, Key::Quote);
    VSnapGrid, "View", "Snap to Grid", k(CS, Key::Quote);
    VSafe, "View", "Title/Action Safe", k(N, Key::Quote);
    VControls, "View", "Show Layer Controls", k(CS, Key::H);
    VChecker, "View", "Transparency Grid", None;
    ZoomFit, "View", "Fit in Window", k(S, Key::Slash);
    TlFit, "View", "Zoom Timeline to Entire Duration", k(S, Key::Semicolon);
    ColSwitch, "View>Timeline", "Toggle Switches / Modes", k(N, Key::F4);
    ColParent, "View>Timeline", "Show/Hide Parent Column", k(S, Key::F4);
    TlOpen, "View>Timeline", "Expand/Collapse Selected Layers", k(C, Key::Backtick);
    TlTop, "View>Timeline", "Scroll Selected Layer to Top", k(N, Key::X);
    PrevEdge, "View>Timeline", "Previous In or Out Point", k(CAS, Key::ArrowLeft);
    NextEdge, "View>Timeline", "Next In or Out Point", k(CAS, Key::ArrowRight);
    TlIn, "View>Timeline", "Zoom In Time", k(N, Key::Equals);
    TlOut, "View>Timeline", "Zoom Out Time", k(N, Key::Minus);
    TlFrame, "View>Timeline", "Zoom to Single Frames", k(N, Key::Semicolon);
    TlNow, "View>Timeline", "Center on Current Time", k(N, Key::D);
    TlWave, "View>Timeline", "Show Waveforms in Layer Bars", None;
    Graph, "View", "Graph Editor", k(S, Key::F3);
    GoTime, "View>Go to", "Go to Time...", k(AS, Key::J);
    Home, "View>Go to", "Beginning", k(N, Key::Home);
    End, "View>Go to", "End", k(N, Key::End);
    WorkStart, "View>Go to", "Work Area Start", k(S, Key::Home);
    WorkEnd, "View>Go to", "Work Area End", k(S, Key::End);
    PrevFrame, "View>Go to", "Previous Frame", k(N, Key::PageUp);
    NextFrame, "View>Go to", "Next Frame", k(N, Key::PageDown);
    Back10, "View>Go to", "Back 10 Frames", k(S, Key::PageUp);
    Fwd10, "View>Go to", "Forward 10 Frames", k(S, Key::PageDown);
    PrevKey, "View>Go to", "Previous Keyframe or Marker", k(N, Key::J);
    NextKey, "View>Go to", "Next Keyframe or Marker", k(N, Key::K);
    GoIn, "View>Go to", "Layer In Point", k(N, Key::I);
    GoOut, "View>Go to", "Layer Out Point", k(N, Key::O);
    WorkIn, "View>Work Area", "Set Beginning to Current Time", k(N, Key::B);
    WorkSel, "View>Work Area", "Set to Selected Layers", k(CA, Key::B);
    WorkAll, "View>Work Area", "Set to Entire Duration", None;
    WorkOut, "View>Work Area", "Set End to Current Time", k(N, Key::N);
    WinProject, "Window", "Project", None;
    WinFx, "Window", "Effect Controls", k(N, Key::F3);
    WinProps, "Window", "Properties", None;
    WinLib, "Window", "Effects & Presets", k(C, Key::Num5);
    WinEss, "Window", "Essential Graphics", None;
    WinTime, "Window", "Timeline", None;
    WinQueue, "Window", "Render Queue", None;
    WinPrev, "Window", "Preview", None;
    WinInfo, "Window", "Info", k(C, Key::Num2);
    WinAlign, "Window", "Align", None;
    WinAudio, "Window", "Audio", k(C, Key::Num4);
    WinChar, "Window", "Character", k(C, Key::Num6);
    WinPara, "Window", "Paragraph", k(C, Key::Num7);
    WinTrack, "Window", "Tracker", None;
    WinPaint, "Window", "Paint", None;
    WinBrush, "Window", "Brushes", None;
    WinScope, "Window", "Lumetri Scopes", None;
    WinView, "Window", "Composition", None;
    SpaceNew, "Window>Workspace", "Save as New Workspace...", None;
    SpaceSave, "Window>Workspace", "Save Changes to This Workspace", None;
    Space1, "Window>Workspace", "Workspace 1", k(S, Key::F10);
    Space2, "Window>Workspace", "Workspace 2", k(S, Key::F11);
    Space3, "Window>Workspace", "Workspace 3", k(S, Key::F12);
    CloseTab, "Window", "Close Composition Tab", k(C, Key::W);
    WinReset, "Window>Workspace", "Reset Workspace to Saved Layout", None;
    Keys, "Help", "Keyboard Shortcuts...", k(N, Key::F1);
    Guide, "Help", "Show Getting Started", None;
    Measure, "Help", "Measure Performance...", None;
    LogDir, "Help", "Reveal Logging File", None;
    WhatsNew, "Help", "What's New...", None;
    CheckUpdate, "Help", "Check for Updates...", None;
    About, "Help", "About Bernka Motion...", None;
    ToolSelect, "Tools", "Selection Tool", k(N, Key::V);
    ToolHand, "Tools", "Hand Tool", k(N, Key::H);
    ToolRotate, "Tools", "Rotation Tool", k(N, Key::W);
    ToolAnchor, "Tools", "Pan Behind (Anchor Point) Tool", k(N, Key::Y);
    ToolRect, "Tools", "Rectangle Tool", k(N, Key::Q);
    ToolRound, "Tools", "Rounded Rectangle Tool", None;
    ToolEllipse, "Tools", "Ellipse Tool", None;
    ToolPoly, "Tools", "Polygon Tool", None;
    ToolStar, "Tools", "Star Tool", None;
    ToolPen, "Tools", "Pen Tool", k(N, Key::G);
    ToolFeather, "Tools", "Mask Feather Tool", None;
    ToolText, "Tools", "Horizontal Type Tool", k(C, Key::T);
    ToolRoto, "Tools", "Roto Brush Tool", k(A, Key::W);
    ToolRefine, "Tools", "Refine Edge Tool", None;
    ToolPaint, "Tools", "Brush, Clone Stamp, Eraser Tools", k(C, Key::B);
    ToolPuppet, "Tools", "Puppet Position Pin Tool", k(C, Key::P);
    ToolPoints, "Tools", "3D Camera Tracker Points", None;
    ToolOrbit, "Tools", "Orbit Around Scene Tool", k(N, Key::C);
    ToolPanCam, "Tools", "Pan Under Cursor Tool", None;
    ToolDolly, "Tools", "Dolly to Camera POI Tool", None;
}
/// Urutan bilah menu. "Effect" diisi dari daftar efek.
pub const MENUS: &[&str] = &["File", "Edit", "Composition", "Layer", "Effect", "Animation", "View", "Window", "Help"];
/// Pemisah digambar sebelum perintah ini.
/// Pintasan kedua untuk perintah yang sama, seperti di After Effects.
pub const ALIAS: &[(Cmd, Sc)] = &[
    (Cmd::Deselect, Sc::new(N, Key::F2)), (Cmd::NextFrame, Sc::new(C, Key::ArrowRight)), (Cmd::PrevFrame, Sc::new(C, Key::ArrowLeft)), (Cmd::Fwd10, Sc::new(CS, Key::ArrowRight)), (Cmd::Back10, Sc::new(CS, Key::ArrowLeft)),
    (Cmd::Home, Sc::new(CA, Key::ArrowLeft)), (Cmd::End, Sc::new(CA, Key::ArrowRight)), (Cmd::Up, Sc::new(CA, Key::ArrowUp)), (Cmd::Down, Sc::new(CA, Key::ArrowDown)), (Cmd::Front, Sc::new(CAS, Key::ArrowUp)), (Cmd::Back, Sc::new(CAS, Key::ArrowDown)),
    (Cmd::Queue, Sc::new(CS, Key::Slash)), (Cmd::Prefs, Sc::new(CA, Key::Semicolon)), (Cmd::KeyPos, Sc::new(AS, Key::P)), (Cmd::KeyScale, Sc::new(AS, Key::S)), (Cmd::KeyRot, Sc::new(AS, Key::R)), (Cmd::KeyOpacity, Sc::new(AS, Key::T)),
    (Cmd::WinFx, Sc::new(CS, Key::T)), (Cmd::WinProject, Sc::new(C, Key::Num0)), (Cmd::WinQueue, Sc::new(CA, Key::Num0)), (Cmd::Palette, Sc::new(C, Key::Space)),
];
const SEP: &[Cmd] = &[Cmd::Open, Cmd::CloseProj, Cmd::Import, Cmd::FromSel, Cmd::Collect, Cmd::ColorSet, Cmd::Quit, Cmd::Cut, Cmd::Duplicate, Cmd::Lift, Cmd::SelectAll, Cmd::LabelGroup, Cmd::Palette, Cmd::Flow, Cmd::LayerSet, Cmd::ResetTr, Cmd::NextBlend, Cmd::ShowSource, Cmd::KeyInterp, Cmd::TextClear, Cmd::Hold, Cmd::View0, Cmd::Roi, Cmd::VRulers, Cmd::VGrid, Cmd::VSafe, Cmd::ResFull, Cmd::WinInfo, Cmd::WinReset, Cmd::CropRoi, Cmd::Queue, Cmd::Formats, Cmd::CenterAnchor, Cmd::FitComp, Cmd::Stretch, Cmd::TrimIn, Cmd::Toggle3d, Cmd::Precompose, Cmd::KeyPos, Cmd::AudioKeys, Cmd::KeysLeft, Cmd::Beats, Cmd::ShowU, Cmd::TrackCamera, Cmd::Graph, Cmd::Play, Cmd::PrevFrame, Cmd::PrevKey, Cmd::WinTime];

pub fn shortcut(c: Cmd, ctx: &egui::Context) -> String {
    crate::space::sc_of(c).map(|s| {
        let t = ctx.format_shortcut(&s);
        [("Comma", ","), ("Backslash", "\\"), ("Equals", "="), ("Minus", "-"), ("Semicolon", ";"), ("Quote", "'"), ("Period", "."), ("Slash", "/"), ("OpenBracket", "["), ("CloseBracket", "]"), ("PageUp", "Page Up"), ("PageDown", "Page Down")].iter().fold(t, |t, (a, b)| t.replace(a, b))
    }).unwrap_or_default()
}

/// Nama perintah seperti di menu.
pub fn name(c: Cmd) -> &'static str {
    ALL.iter().find(|x| x.0 == c).map_or("", |x| x.2)
}

/// Taruh gambar di papan klip sistem.
fn copy_image(w: u32, h: u32, px: &[u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut v = std::io::Cursor::new(vec![]);
        let rgb: Vec<u8> = px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        image::codecs::bmp::BmpEncoder::new(&mut v).encode(&rgb, w, h, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())?;
        clipboard_win::set_clipboard(clipboard_win::formats::Bitmap, v.get_ref().as_slice()).map_err(|e| format!("Papan klip sedang dipakai aplikasi lain: {e}"))
    }
    #[cfg(not(windows))]
    { let _ = (w, h, px); Err("Menyalin gambar ke papan klip baru tersedia di Windows".into()) }
}
impl App {
    pub fn menu(&mut self, ui: &mut egui::Ui, m: &str) {
        if m == "Effect" { return self.effect_menu(ui) }
        let list: Vec<_> = ALL.iter().filter(|x| x.1.split('>').next() == Some(m)).collect();
        let mut done: Vec<&str> = vec![];
        for (c, path, ..) in &list {
            // Submenu digambar sekali, di tempat perintah pertamanya.
            if done.contains(path) { continue }
            if SEP.contains(c) { ui.separator(); }
            match path.split_once('>') {
                None => self.menu_item(ui, *c),
                Some((_, sub)) => {
                    done.push(path);
                    ui.menu_button(sub, |ui| {
                        ui.set_min_width(240.);
                        for (i, x) in list.iter().filter(|x| x.1 == *path).enumerate() {
                            if i > 0 && SEP.contains(&x.0) { ui.separator(); }
                            self.menu_item(ui, x.0);
                        }
                        self.extra_sub(ui, path);
                    });
                }
            }
            self.extra_menu(ui, *c);
            if *c == Cmd::Open && !self.prefs.recent.is_empty() {
                ui.menu_button("Open Recent", |ui| for p in self.prefs.recent.clone() {
                    if ui.button(p.display().to_string()).clicked() { self.guard(After::Open(Some(p)), ui.ctx()); ui.close_menu(); }
                });
            }
        }
    }
    fn menu_item(&mut self, ui: &mut egui::Ui, c: Cmd) {
        let label = match c { _ if self.checked(c) => format!("{}  {}", egui_phosphor::regular::CHECK, name(c)), Cmd::FxLast => crate::menus::last_fx(self).map_or(name(c).into(), |f| f.1), Cmd::Undo => self.hist.undo_label().map_or("Undo".into(), |l| format!("Undo {l}")), Cmd::Redo => self.hist.redo_label().map_or("Redo".into(), |l| format!("Redo {l}")), _ => name(c).to_string() };
        let keys = match c { Cmd::Cut => "Ctrl+X".into(), Cmd::Copy => "Ctrl+C".into(), Cmd::Paste => "Ctrl+V".into(), _ => shortcut(c, ui.ctx()) };
        if ui.add_enabled(self.enabled(c), egui::Button::new(label).shortcut_text(keys)).clicked() {
            ui.close_menu();
            self.run(c, ui.ctx());
        }
    }
    pub fn effect_menu(&mut self, ui: &mut egui::Ui) {
        self.menu_item(ui, Cmd::WinFx);
        self.menu_item(ui, Cmd::FxLast);
        self.menu_item(ui, Cmd::FxNone);
        ui.separator();
        let ok = self.sel.iter().any(|i| self.layer(*i).is_some_and(|l| l.root.child("effects").is_some()));
        self.menu_item(ui, Cmd::ManageFx);
        self.menu_item(ui, Cmd::MakeFx);
        ui.separator();
        for cat in bm_core::registry::categories() {
            ui.menu_button(cat, |ui| egui::ScrollArea::vertical().max_height(ui.ctx().screen_rect().height() - 80.).min_scrolled_height(ui.ctx().screen_rect().height() - 80.).show(ui, |ui| {
                ui.set_min_width(200.);
                let mut v: Vec<_> = bm_core::registry::effects().filter(|e| e.cat == cat && !bm_core::packs::hidden(&self.prefs.off_packs, e.kind)).collect();
                v.sort_by_key(|e| e.label);
                for e in v { if ui.add_enabled(ok, egui::Button::new(e.label)).clicked() { self.add_effect(e.kind, ui.ctx()); ui.close_menu() } }
            }));
        }
    }
    pub fn enabled(&self, c: Cmd) -> bool {
        use Cmd::*;
        if let Some(v) = self.extra_enabled(c) { return v }
        match c {
            Undo => self.hist.undo_label().is_some(),
            Redo => self.hist.redo_label().is_some(),
            New | Open | Save | SaveAs | AddTemplate | ManageFx | Import | ImportSeq | ImportAep | AiModel | Measure | NewFolder | Relink | Prefs | ColorSet | Quit | Palette | NewComp | Keys | Guide | LogDir | About | WhatsNew | CheckUpdate | Purge | WinProject | WinFx | WinProps | WinLib | WinTime | WinQueue => true,
            Versions => self.path.is_some(),
            ExportLut => self.sel.len() == 1,
            Cut | Copy => !self.sel.is_empty(),
            Delete => !self.sel.is_empty() || !self.items.is_empty(),
            Collapse => self.one().is_some_and(|l| matches!(l.kind, LayerKind::Item(i) if self.proj.comp(i).is_some())),
            Precompose | BeatCut | Split | Toggle3d | Remap | Reverse | CenterAnchor | CenterLayer | FitComp | FlipH | FlipV | TrimIn | TrimOut | MoveIn | MoveOut | Up | Down | Sequence | GoIn | GoOut | AudioKeys | KeyPos | KeyScale | KeyRot | KeyOpacity => !self.sel.is_empty(),
            BlendOff | BlendMix | BlendMotion => self.sel.iter().filter_map(|i| self.layer(*i)).any(|l| blendable(&self.proj, l)),
            Separate => !self.sel.is_empty(),
            EasyEase | EaseIn | EaseOut | Hold | LinearKeys | KeysLeft | KeysRight => !self.keys.is_empty(),
            Play | PrevFrame | NextFrame | Back10 | Fwd10 | Home | End => self.comp.is_some() || self.foot.is_some() || !self.items.is_empty(),
            _ => self.comp.is_some(),
        }
    }
    /// Baca pintasan; dilewati saat pengguna mengetik.
    /// Papan angka: 0 pratinjau, titik untuk suara saja, tambah dan kurang untuk putaran, skala, dan opasitas.
    fn keypad(&mut self, ctx: &egui::Context) {
        let list: Vec<(Key, M)> = ctx.input(|i| i.events.iter().filter_map(|e| match e { egui::Event::Key { key, pressed: true, modifiers, repeat, .. } if !*repeat || matches!(key, Key::F23 | Key::F24) => Some((*key, *modifiers)), _ => None }).collect());
        const PAD: [Key; 10] = [Key::F26, Key::F27, Key::F28, Key::F29, Key::F30, Key::F31, Key::F32, Key::F33, Key::F34, Key::F35];
        let now = ctx.input(|i| i.time);
        let id = egui::Id::new("nomor-layer");
        for (k, m) in list {
            // Nomor layer: angka yang diketik beruntun digabung, jadi 1 lalu 2 memilih layer 12.
            let (n, t) = ctx.data(|d| d.get_temp::<(usize, f64)>(id)).filter(|x| now - x.1 < 0.8).unwrap_or((0, 0.));
            if let Some(d) = PAD.iter().position(|p| *p == k).filter(|d| m.is_none() && (*d > 0 || n > 0)) {
                let n = (n * 10 + d) % 10_000;
                ctx.data_mut(|x| x.insert_temp(id, (n, now.max(t))));
                if let Some(l) = self.cur().and_then(|c| c.layers.get(n - 1)).map(|l| l.id) { self.select(l, false); if self.cur().is_some_and(|c| c.layers.len() > 8) { self.tl.top = Some(l) } }
                continue;
            }
            match k {
                Key::F26 if m.is_none() => self.run(Cmd::Play, ctx),
                // Shift+0 memakai pengaturan kedua di panel Preview.
                Key::F26 if m.shift && !m.command => self.run(Cmd::PlayB, ctx),
                Key::F21 if !m.command => if self.playing { self.stop() } else { self.start(true) },
                Key::F23 | Key::F24 => {
                    let d = if k == Key::F23 { 1. } else { -1. } * if m.shift { 10. } else { 1. };
                    let (key, n) = match (m.command, m.alt) { (true, true) => ("opacity", "Opacity"), (true, false) => ("scale", "Scale"), (false, false) => ("rotation", "Rotation"), _ => continue };
                    let (t, ids) = (self.time, self.sel.clone());
                    self.edit_layers(n, true, &ids, |l| {
                        if l.lock || !l.is_visual() { return }
                        let lt = l.local(t);
                        let p = l.tr_mut(key);
                        let v: Vec<f64> = p.at(lt).comps().iter().map(|v| if key == "opacity" { (v + d).clamp(0., 100.) } else { v + d * if key == "scale" && *v < 0. { -1. } else { 1. } }).collect();
                        let v = p.value.with_comps(&v);
                        p.set(lt, v);
                    });
                }
                _ => {}
            }
        }
    }
    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.wants_keyboard_input();
        if self.dialog.is_some() || self.script_busy() || self.drawing() {
            return;
        }
        if self.view.text.is_some() && !typing { return self.text_keys(ctx) }
        // Modifier diambil dari event tombol, bukan keadaan akhir frame, supaya ketukan cepat tetap terbaca.
        let (mut hit, mut more) = (vec![], false);
        ctx.input_mut(|i| i.events.retain(|e| {
            let egui::Event::Key { key, physical_key, pressed: true, repeat, modifiers } = e else { return true };
            let mut c = crate::space::find(*key, *physical_key, *modifiers);
            if c.is_none() && *modifiers == S { c = crate::space::find(*key, *physical_key, N).filter(|c| crate::tlx::is_reveal(*c)); more |= c.is_some() }
            let Some(c) = &c else { return true };
            // Enter menyelesaikan path yang sedang digambar.
            if *c == Cmd::Rename && self.view.pen.is_some() { return true }
            if typing && !matches!(c, Cmd::Save | Cmd::SaveAs | Cmd::Open) { return true }
            if !*repeat || matches!(c, Cmd::PrevFrame | Cmd::NextFrame | Cmd::Back10 | Cmd::Fwd10 | Cmd::Undo | Cmd::Redo | Cmd::Later | Cmd::Earlier | Cmd::TlIn | Cmd::TlOut | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::KeysLeft | Cmd::KeysRight) { hit.push(*c) }
            false
        }));
        for c in hit {
            self.tl.add = more;
            if self.enabled(c) {
                self.run(c, ctx);
            }
        }
        if typing {
            return;
        }
        self.marker_keys(ctx);
        self.keypad(ctx);
        if ctx.input(|i| i.key_pressed(Key::Escape)) { if self.paint.sketch.take().is_some() { self.say("Motion Sketch dibatalkan") } else if self.full { self.full = false } else { self.stop() } }
        if ctx.input(|i| i.key_pressed(Key::Backspace)) {
            self.run(Cmd::Delete, ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Escape)) {
            self.view.pen = None;
            self.view.verts.free = false;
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
        if mv != [0.; 2] && !self.verts_nudge(mv) {
            let (ids, t) = (self.sel.clone(), self.time);
            self.edit_layers("Nudge Layer", true, &ids, |l| {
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
            let z = v.iter().flat_map(|x| x.2.iter().map(|k| k.t)).fold(f64::MIN, f64::max);
            let back = std::mem::take(&mut self.paste_how) == 2;
            let v: Vec<_> = if back { v.into_iter().map(|(g, k, mut ks)| { let p: Vec<Interp> = ks.iter().map(|k| k.interp).collect(); for (i, k) in ks.iter_mut().enumerate() { k.t = t0 + z - k.t; std::mem::swap(&mut k.hin, &mut k.hout); std::mem::swap(&mut k.ti, &mut k.to); k.interp = if i > 0 { p[i - 1] } else { p[i] } } ks.reverse(); (g, k, ks) }).collect() } else { v };
            self.edit_layers("Paste Keyframes", false, &ids, |l| {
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
            self.edit_layers("Paste Effects", false, &ids, |l| if let Some(p) = l.root.child_mut(par) { let mut g = g.clone(); g.renew(); p.items.push(Node::Group(g)) });
        } else if let Ok(v) = serde_json::from_value::<Vec<Layer>>(j["bernka_layers"].take()) {
            let (p, cid) = (self.proj.clone(), self.comp.unwrap_or(0));
            // Footage dari proyek lain tidak ada di sini, dan komposisi tidak boleh memuat dirinya.
            let v: Vec<Layer> = v.into_iter().filter(|l| match l.kind { LayerKind::Item(i) => p.item(i).is_some() && !p.contains(i, cid), _ => true }).collect();
            let mut n = ops::clone_layers(&v);
            if std::mem::take(&mut self.paste_how) == 1 { let a = n.iter().map(|l| l.tin).fold(f64::MAX, f64::min); n.iter_mut().for_each(|l| l.shift(t - a)) }
            let new: Vec<u64> = n.iter().map(|l| l.id).collect();
            self.edit_comp("Paste Layers", false, |c| {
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
                let all: Vec<&str> = [bm_media::IMAGE_EXT, bm_media::VIDEO_EXT, bm_media::AUDIO_EXT, bm_media::SCENE_EXT, bm_media::MODEL_EXT, crate::library::EXTS].concat();
                if let Some(f) = rfd::FileDialog::new().add_filter("Media", &all).pick_files() {
                    let (lib, f): (Vec<_>, Vec<_>) = f.into_iter().partition(|f| crate::library::is_library(f));
                    lib.iter().for_each(|f| self.install(f));
                    self.import(f, false)
                }
            }
            ImportSeq => if let Some(f) = rfd::FileDialog::new().add_filter("Gambar", bm_media::IMAGE_EXT).set_title("Pilih satu gambar dari urutan").pick_file() { self.import(vec![f], true) },
            ImportAep => if let Some(f) = rfd::FileDialog::new().add_filter("After Effects", &["aep", "aepx"]).pick_file() { self.import(vec![f], false) },
            NewFolder => self.edit("New Folder", false, |p| { p.add("Folder", ItemKind::Folder, None); }),
            Relink => if let Some(d) = rfd::FileDialog::new().pick_folder() {
                let mut n = 0;
                self.edit("Find Missing Footage", false, |p| n = bm_media::relink(p, &d));
                self.engine.clear();
                self.say(if n > 0 { format!("{n} media ditemukan kembali") } else { "Tidak ada media hilang yang cocok di folder itu".into() });
            },
            Subtitle => if self.comp.is_none() { self.err("Buat komposisi dulu (Ctrl+N)") } else if let Some(f) = rfd::FileDialog::new().add_filter("Subtitle", &["srt", "vtt", "ass", "ssa"]).pick_file() { self.load_subtitle(&f) },
            Formats => self.dialog = Some(Dialog::Reformat { pick: self.cur().map_or([true; 4], |c| FORMATS.map(|f| (f.0, f.1) != (c.w, c.h) && f.3)) }),
            Beats => self.find_beats(),
            BeatCut => if self.sel.len() < 2 { self.err("Pilih beberapa klip dulu, sesuai urutan tampilnya") } else if self.cur().is_some_and(|c| c.markers.len() < 2) { self.err("Tandai beat dulu lewat Animation > Beat > Mark Music Beats") } else { self.dialog = Some(Dialog::BeatCut { every: 2 }) },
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
            ColorSet => self.dialog = Some(Dialog::Color),
            Versions => self.dialog = Some(Dialog::Versions),
            AiModel => self.get_model(),
            ExportLut => if let (Some(id), Some(l)) = (self.comp, self.sel.first().copied()) {
                let r = bm_render::Renderer::new(&self.proj, &self.engine.media, &self.engine.content).look_lut(id, l, t, 33);
                let name = self.layer(l).map_or(String::new(), |l| l.name.clone());
                match r {
                    Some(k) if self.layer(l).is_some_and(|l| l.effects().any(|e| e.enabled)) => if let Some(f) = rfd::FileDialog::new().set_file_name(format!("{name}.cube")).add_filter("LUT", &["cube"]).save_file() {
                        match std::fs::write(&f, k.text(&name)) {
                            Ok(()) if k.skipped.is_empty() => self.say("LUT disimpan"),
                            Ok(()) => self.say(format!("LUT disimpan. Tidak ikut karena bukan perubahan warna murni: {}", k.skipped.join(", "))),
                            Err(e) => self.err(format!("LUT tidak bisa disimpan: {e}")),
                        }
                    },
                    _ => self.err("Layer ini belum punya efek warna"),
                }
            },
            Undo | Redo => {
                let r = if c == Undo { self.hist.undo(&self.proj) } else { self.hist.redo(&self.proj) };
                if let Some((_, p)) = r { self.set_proj(p) }
            }
            SelectAll => { self.sel = self.cur().map_or(vec![], |c| c.layers.iter().filter(|l| !l.lock).map(|l| l.id).collect()); self.keys.clear() }
            Deselect => { self.sel.clear(); self.keys.clear(); self.group = None; self.prop = None }
            Duplicate => {
                if let (Some(g), [l]) = (self.group, &ids[..]) { return self.edit_layers("Duplicate Group", false, &[*l], |l| crate::timeline::dup_group(&mut l.root, g)) }
                let mut n = vec![];
                self.edit_comp("Duplicate Layers", false, |c| n = ops::duplicate(c, &ids));
                if !n.is_empty() { self.sel = n }
            }
            Split => self.edit_comp("Split Layer", false, |c| for i in ids { ops::split(c, i, t); }),
            Delete => {
                if self.verts_delete() {
                } else if !self.keys.is_empty() {
                    self.on_keys("Delete Keyframes", |p, ix| {
                        if ix.len() == p.keys.len() { p.value = p.keys[0].v.clone() }
                        for i in ix.iter().rev() { p.keys.remove(*i); }
                    });
                    self.keys.clear();
                } else if let Some(g) = self.group.filter(|g| ids.iter().any(|l| self.layer(*l).is_some_and(|l| l.root.find_group(*g).is_some()))) {
                    self.edit_layers("Delete Group", false, &ids, |l| { l.root.remove_group(g); });
                    self.group = None;
                } else if !ids.is_empty() {
                    let ids: Vec<u64> = ids.into_iter().filter(|i| self.layer(*i).is_some_and(|l| !l.lock)).collect();
                    let n = ids.len();
                    self.edit_comp("Delete Layers", false, |c| ops::delete_layers(c, &ids));
                    if n > 0 { self.say_undo(if n == 1 { "Layer dihapus".into() } else { format!("{n} layer dihapus") }) }
                } else if !self.items.is_empty() {
                    let it = std::mem::take(&mut self.items);
                    self.edit("Delete Items", false, |p| ops::delete_items(p, &it));
                    self.say_undo("Item dihapus dari proyek, beserta layer yang memakainya");
                }
            }
            Palette => self.dialog = Some(Dialog::Palette { q: String::new(), sel: 0 }),
            NewComp => self.dialog = Some(Dialog::Comp(self.comp_form(None))),
            CompSettings => if let (Some(id), Some(c)) = (self.comp, self.cur()) {
                self.dialog = Some(Dialog::Comp(CompForm { id: Some(id), name: self.proj.item(id).map_or(String::new(), |i| i.name.clone()), c: Comp { layers: vec![], ..c.clone() }, from: None, anchor: [1, 1] }));
            },
            TrimComp => { self.edit_comp("Trim Comp to Work Area", false, |c| { let (a, z) = c.work; c.layers.iter_mut().for_each(|l| l.shift(-a)); c.markers.iter_mut().for_each(|m| m.t -= a); c.dur = z - a; c.work = (0., c.dur) }); self.tl.fit = true }
            Marker | CompMarker | MarkerSet | MarkersDel | MarkersLock => self.marker_cmd(c),
            Queue => self.queue(),
            SaveFrame => if let (Some(id), Some(f)) = (self.comp, rfd::FileDialog::new().set_file_name("frame.png").add_filter("PNG", &["png"]).save_file()) {
                let b = bm_render::Renderer::new(&self.proj, &self.engine.media, &self.engine.content).shown(id, t, 1., false);
                match image::save_buffer(&f, &b.to_rgba8(), b.w as u32, b.h as u32, image::ColorType::Rgba8) { Ok(()) => self.say("Frame disimpan"), Err(e) => self.err(format!("Frame tidak bisa disimpan: {e}")) }
            },
            CopyFrame => if let Some(id) = self.comp {
                let b = bm_render::Renderer::new(&self.proj, &self.engine.media, &self.engine.content).shown(id, t, 1., true);
                match copy_image(b.w as u32, b.h as u32, &b.to_rgba8()) { Ok(()) => self.say("Frame disalin. Tempel di aplikasi lain dengan Ctrl+V."), Err(e) => self.err(e) }
            },
            CropLayer => {
                let (ids, p) = (ids.clone(), self.proj.clone());
                let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
                let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for i in ids { if let (Some(b), Some(l)) = (self.layer_bounds(i), c.layer(i)) { for q in [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]] { let Some(q) = bm_core::eval::layer_to_comp(&p, c, l, t, [q[0], q[1], 0.]) else { continue }; r = [r[0].min(q[0]), r[1].min(q[1]), r[2].max(q[0]), r[3].max(q[1])] } } }
                if r[0] >= r[2] || r[2] - r[0].max(0.) < 2. { return self.err("Pilih layer yang terlihat di komposisi dulu") }
                self.edit_comp("Crop Comp to Layer(s)", false, |c| crate::paint::crop(c, r));
                self.view.fit = true;
            }
            New3dText => {
                let mut l = Layer::new("3D Text", LayerKind::Text, dur, size);
                l.tr_mut("position").value = mid;
                l.three_d = true;
                l.tr_mut("rotation_y").value = Value::Num(25.);
                for (g, k, v) in [("text", "size", (size[0].min(size[1]) * 0.2).round()), ("geometry", "depth", (size[0].min(size[1]) * 0.05).round()), ("geometry", "bevel_size", 3.)] { if let Some(p) = l.root.child_mut(g).and_then(|g| g.prop_mut(k)) { p.value = Value::Num(v) } }
                self.add_layer(l);
                self.open_pane(crate::dock::Pane::Props);
                self.focus_text = true;
            }
            NewText => self.text_new([size[0] / 2., size[1] / 2.], None),
            NewSolid | NewAdjust => {
                let adj = c == NewAdjust;
                let mut l = Layer::new(if adj { "Adjustment Layer" } else { "Solid" }, LayerKind::Solid, dur, size);
                l.adjustment = adj;
                l.tr_mut("anchor").value = mid;
                if let Some(g) = l.root.child_mut("source") {
                    if let Some(p) = g.prop_mut("size") { p.value = Value::V2(size) }
                    if let Some(p) = g.prop_mut("color") { p.value = Value::Color(if adj { [1.; 4] } else { [0.93, 0.42, 0.29, 1.] }) }
                }
                self.add_layer(l);
            }
            NewShape => { let l = Layer::new("Shape Layer", LayerKind::Shape, dur, size); let id = l.id; self.add_layer(l); self.tl.open.insert(id); }
            NewSphere | NewCube | NewCylinder | NewCone | NewTorus | NewCapsule | NewPlane => {
                let k = [NewSphere, NewCube, NewCylinder, NewCone, NewTorus, NewCapsule, NewPlane].iter().position(|x| *x == c).unwrap_or(0);
                let mut l = Layer::new(name(c), LayerKind::Mesh, dur, size);
                let e = (size[0].min(size[1]) * 0.35).round();
                let z = match c { NewCylinder | NewCapsule => [e * 0.7, e, e * 0.7], _ => [e; 3] };
                if let Some(g) = l.root.child_mut("mesh") {
                    for (n, v) in [("shape", Value::Num(k as f64)), ("size", Value::V3(z))] { if let Some(p) = g.prop_mut(n) { p.value = v } }
                }
                l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
                // Sedikit miring supaya kedalamannya langsung terlihat.
                if !matches!(c, NewSphere | NewPlane) { l.tr_mut("rotation_x").value = Value::Num(-20.); l.tr_mut("rotation_y").value = Value::Num(30.) }
                self.add_layer(l);
                self.open_pane(crate::dock::Pane::Props);
            }
            NewScene => {
                let mut l = Layer::new("3D Scene", LayerKind::Mesh, dur, size);
                let e = (size[0].min(size[1]) * 0.35).round();
                let mut id = 0;
                if let Some(g) = l.root.child_mut("mesh") {
                    id = g.uid;
                    if let Some(p) = g.prop_mut("size") { p.value = Value::V3([e; 3]) }
                    let mut o = new_group("obj.model", size);
                    o.name = "Cube".into();
                    if let Some(p) = o.prop_mut("shape") { p.value = Value::Num(1.) }
                    g.items.push(Node::Group(o));
                }
                if let Some(g) = l.root.child_mut("effects") { g.items.push(Node::Group(crate::designer::studio_env())) }
                l.tr_mut("anchor").value = Value::V3([e / 2., e / 2., 0.]);
                l.tr_mut("rotation_x").value = Value::Num(18.);
                l.tr_mut("rotation_y").value = Value::Num(28.);
                let u = l.id;
                self.add_layer(l);
                self.open_designer(u, id);
            }
            SyncAudio => self.sync_audio(),
            NewNull => { let mut l = Layer::new("Null", LayerKind::Null, dur, size); l.tr_mut("anchor").value = Value::V3([50., 50., 0.]); self.add_layer(l); }
            NewCamera => self.dialog = self.cam_form(None).map(Dialog::Tool),
            NewLight => self.dialog = Layer::new("Light", LayerKind::Light, dur, size).root.child("light").map(|g| Dialog::Tool(crate::menus::Tool::Light { id: None, name: "Light".into(), l: g.clone() })),
            Precompose => self.dialog = Some(Dialog::Precomp { name: format!("Pre-comp {}", self.proj.comps().count()), leave: false, span: false, open: false }),
            BlendOff | BlendMix | BlendMotion => {
                let (p, m) = (self.proj.clone(), match c { BlendOff => FrameBlend::Off, BlendMix => FrameBlend::Mix, _ => FrameBlend::Motion });
                self.edit_layers("Frame Blending", false, &ids, |l| if blendable(&p, l) { l.frame_blend = m });
                if m == FrameBlend::Motion { self.say("Pixel Motion menghitung gerak di antara frame. Render lebih lama, hasilnya paling mulus untuk slow motion.") }
            }
            Separate => {
                let on = !ids.iter().filter_map(|i| self.layer(*i)).all(|l| l.tr("position").split.is_some());
                self.edit_layers("Separate Dimensions", false, &ids, |l| { let q = l.tr_mut("position"); if on { q.separate([next_id(), next_id(), next_id()]) } else { q.join() } });
                self.keys.clear();
                self.prop = None;
                self.tl.reveal = Some(crate::timeline::Reveal::Keys(&["position"]));
                self.tl.open.extend(ids);
            }
            Collapse => self.edit_layers("Collapse Transformations", false, &ids, |l| l.collapse = !l.collapse),
            Toggle3d => if !self.keep_3d(&ids) { self.edit_layers("3D Layer", false, &ids, |l| if l.is_visual() || l.kind == LayerKind::Null { l.three_d = !l.three_d }) },
            Remap => {
                let p = self.proj.clone();
                self.edit_layers("Enable Time Remapping", false, &ids, |l| if let LayerKind::Item(i) = l.kind { if let Some((_, d)) = p.item_size(i).filter(|s| s.1 > 0.) { let on = !l.remap; ops::enable_remap(l, d, on) } });
                self.tl.open.extend(ids);
            }
            Reverse => {
                let p = self.proj.clone();
                self.edit_layers("Time-Reverse Layer", false, &ids, |l| if matches!(l.kind, LayerKind::Item(i) if p.item_size(i).is_some_and(|s| s.1 > 0.)) {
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
                    self.edit_layers("Center Anchor Point", true, &[id], |l| { let lt = l.local(t); l.tr_mut("anchor").set(lt, Value::V3([a[0], a[1], 0.])); l.tr_mut("position").set(lt, Value::V3(w.to_array())) });
                }
            },
            CenterLayer => self.edit_layers("Center in View", false, &ids, |l| { let lt = l.local(t); let z = l.tr("position").at(lt).v3()[2]; l.tr_mut("position").set(lt, Value::V3([size[0] / 2., size[1] / 2., z])) }),
            FitComp => for id in ids {
                if let Some(b) = self.layer_bounds(id) {
                    let k = (size[0] / (b[2] - b[0]).max(1.)).min(size[1] / (b[3] - b[1]).max(1.)) * 100.;
                    let a = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2., 0.];
                    self.edit_layers("Fit to Comp", true, &[id], |l| { let lt = l.local(t); l.tr_mut("anchor").set(lt, Value::V3(a)); l.tr_mut("scale").set(lt, Value::V3([k, k, 100.])); l.tr_mut("position").set(lt, Value::V3([size[0] / 2., size[1] / 2., 0.])) });
                }
            },
            FlipH | FlipV => { let i = (c == FlipV) as usize; self.edit_layers("Flip Layer", false, &ids, |l| { let f = |v: &Value| { let mut s = v.v3(); s[i] = -s[i]; Value::V3(s) }; let p = l.tr_mut("scale"); p.value = f(&p.value); p.keys.iter_mut().for_each(|k| k.v = f(&k.v)) }) }
            TrimIn => self.edit_layers("Trim In Point", false, &ids, |l| if t < l.tout - fd / 2. { l.tin = t }),
            TrimOut => self.edit_layers("Trim Out Point", false, &ids, |l| if t + fd > l.tin + fd / 2. { l.tout = t + fd }),
            MoveIn => self.edit_layers("Move In Point", false, &ids, |l| l.shift(t - l.tin)),
            MoveOut => self.edit_layers("Move Out Point", false, &ids, |l| l.shift(t + fd - l.tout)),
            Up | Down => self.edit_comp("Layer Order", false, |k| ops::reorder(k, &ids, if c == Up { -1 } else { 1 })),
            Sequence => self.dialog = Some(Dialog::Tool(crate::menus::Tool::More(crate::more::More::Sequence { overlap: false, dur: 1., fade: 0 }))),
            EasyEase | EaseIn | EaseOut | Hold | LinearKeys => {
                let e = match c { EasyEase => EaseKind::Easy, EaseIn => EaseKind::In, EaseOut => EaseKind::Out, Hold => EaseKind::Hold, _ => EaseKind::Linear };
                self.on_keys("Keyframe Interpolation", |p, i| ops::apply_ease(p, i, e));
            }
            KeysLeft => self.nudge_keys(-1),
            KeysRight => self.nudge_keys(1),
            TrackMotion => { self.tool = Tool::Track; self.say("Klik detail yang kontras di viewer. Pelacakan berjalan sampai akhir work area.") }
            AudioKeys => self.audio_keys(),
            TrackPlane => self.ask_plane(),
            TrackCamera => self.ask_camera(),
            RotoSpread => self.roto_spread(),
            Subject => self.roto_subject(),
            ToolRoto => { self.fxui.hair = self.tool == Tool::Roto && !self.fxui.hair; self.start_roto() }
            ToolRefine => { self.fxui.hair = true; self.fxui.minus = false; self.fxui.object = false; self.start_roto() }
            ToolPaint => self.next_paint(),
            ToolFeather => self.set_tool(Tool::Feather),
            ToolPuppet => self.start_puppet(),
            ToolPoints => { self.fxui.pts.clear(); self.set_tool(Tool::Points) }
            KeyPos | KeyScale | KeyRot | KeyOpacity => {
                let n = match c { KeyPos => "position", KeyScale => "scale", KeyRot => "rotation", _ => "opacity" };
                self.edit_layers("Keyframe", false, &ids, |l| { let lt = l.local(t); let off = l.tr_mut(n).parts_mut().iter().any(|p| p.key_at(lt).is_some()); for p in l.tr_mut(n).parts_mut() { match p.key_at(lt) { Some(i) if off => { if p.keys.len() == 1 { p.value = p.keys[0].v.clone() } p.keys.remove(i); p.retime(); } None if !off => { let v = p.at(lt); p.set_key(lt, v); } _ => {} } } });
                self.reveal(match c { KeyPos => &["position"], KeyScale => &["scale"], KeyRot => &["rotation"], _ => &["opacity"] });
            }
            Play => self.toggle_play(),
            PlayB => self.toggle_b(),
            Loop => self.looping = !self.looping,
            EveryFrame => { self.every_frame = !self.every_frame; self.say(if self.every_frame { "Semua frame diputar, walau lebih lambat dari waktu sebenarnya" } else { "Pemutaran mengikuti waktu; frame yang terlambat dilewati" }) }
            PrevFrame | NextFrame | Back10 | Fwd10 | Home | End if self.foot.is_some() => self.foot_step(match c { PrevFrame => -1, NextFrame => 1, Back10 => -10, Fwd10 => 10, Home => i64::MIN / 4, _ => i64::MAX / 4 }),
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
            // Tekan dua kali cepat: UU properti yang diubah, EE yang punya ekspresi.
            ShowU | ShowE | ShowL | ShowT | ShowM | ShowR | ShowA | ShowS if self.twice(c, ctx) => self.extra(match c { ShowU => ShowUU, ShowE => ShowEE, ShowL => ShowLL, ShowT => ShowTT, ShowM => ShowMM, ShowR => ShowRR, ShowA => ShowAA, _ => ShowSS }, ctx),
            ShowU => self.show(crate::timeline::Reveal::Animated),
            ShowP => self.reveal(&["position"]),
            ShowS => self.reveal(&["scale"]),
            ShowR => self.reveal(&["rotation", "rotation_x", "rotation_y", "orientation"]),
            ShowT => self.reveal(&["opacity"]),
            ShowA => self.reveal(&["anchor"]),
            ShowM => self.reveal(&["mask"]),
            ShowE => {
                self.tl.reveal = None;
                let g: Vec<u64> = ids.iter().filter_map(|i| self.layer(*i)).filter_map(|l| l.root.child("effects").map(|g| g.uid)).collect();
                self.tl.open.extend(ids);
                self.tl.open.extend(g);
            }
            // Lewat jendela supaya memakai papan klip sistem yang sama dengan Ctrl+C.
            Copy => ctx.send_viewport_cmd(egui::ViewportCommand::RequestCopy),
            Cut => ctx.send_viewport_cmd(egui::ViewportCommand::RequestCut),
            Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Purge => { self.engine.clear(); self.stale(); self.say("Cache memori dikosongkan") }
            WinProject => self.open_pane(crate::dock::Pane::Project),
            WinFx => self.open_pane(crate::dock::Pane::Effects),
            WinProps => self.open_pane(crate::dock::Pane::Props),
            WinEss => self.open_pane(crate::dock::Pane::Essential),
            AddEss => match self.prop { Some((l, u)) => self.essential_add(l, u), None => self.err("Pilih sebuah properti di timeline dulu") },
            WinLib => self.open_pane(crate::dock::Pane::Library),
            WinTime => { self.show_queue = false; self.open_pane(crate::dock::Pane::Timeline) }
            WinQueue => { self.show_queue = true; self.open_pane(crate::dock::Pane::Timeline) }
            Measure => self.work("Measuring Performance", |_, _, t| bm_render::speed::report(std::time::Duration::from_millis(1500), &|a, b| t(a, b)), |a, s| a.dialog = Some(Dialog::Speed(s))),
            WhatsNew => ctx.open_url(egui::OpenUrl::new_tab(format!("https://github.com/Bernkaa/bernka-motion/releases/tag/v{}", env!("CARGO_PKG_VERSION")))),
            CheckUpdate => { self.dialog = Some(Dialog::Update); self.check_update(ctx) }
            ManageFx => self.dialog = Some(Dialog::Plugins),
            MakeFx => self.make_plugin(None),
            SaveTemplate => self.ask_template(),
            ScriptRun => if let Some(f) = rfd::FileDialog::new().add_filter("Script", &["jsx", "js", "jsxbin"]).pick_file() { self.script_file(ctx, &f) },
            ScriptAdd => self.script_install(),
            ScriptEdit => self.sed.open = true,
            ScriptDir => crate::script::open_folder(),
            AddTemplate => if let Some(f) = rfd::FileDialog::new().add_filter("Template dan preset", crate::library::EXTS).pick_files() { f.iter().for_each(|f| self.install(f)) },
            SavePreset => match self.sel.first().and_then(|i| self.layer(*i)).map(|l| (l.name.clone(), bm_core::preset::Preset::available(l))) {
                Some((n, w)) if w.effects || w.animators || w.transform => self.dialog = Some(Dialog::SavePreset { name: n, what: w }),
                Some(_) => self.err("Layer ini belum punya efek, animator teks, atau keyframe untuk disimpan"),
                None => self.err("Pilih layer yang efek atau animasinya mau disimpan"),
            },
            Presets => { self.open_pane(crate::dock::Pane::Library); if self.sel.is_empty() { if let Some(i) = self.cur().and_then(|c| c.layers.first()).map(|l| l.id) { self.select(i, false) } } }
            Graph => self.tl.graph = !self.tl.graph,
            ZoomFit => self.view.fit = true,
            TlFit => self.tl.fit = true,
            ToolSelect => self.set_tool(Tool::Select),
            ToolHand => self.set_tool(Tool::Hand),
            ToolRotate => self.set_tool(Tool::Rotate),
            ToolAnchor => self.set_tool(Tool::Anchor),
            ToolRect => self.set_tool(match self.tool { Tool::Rect => Tool::Round, Tool::Round => Tool::Ellipse, Tool::Ellipse => Tool::Poly, Tool::Poly => Tool::Star, _ => Tool::Rect }),
            ToolEllipse => self.set_tool(Tool::Ellipse),
            ToolStar => self.set_tool(Tool::Star),
            ToolRound => self.set_tool(Tool::Round),
            ToolPoly => self.set_tool(Tool::Poly),
            ToolPen => self.set_tool(Tool::Pen),
            ToolText if self.has_act() && self.view.verts.prop != 0 => self.path_cmd(Cmd::FreePath),
            ToolText => self.set_tool(Tool::Text),
            ToolOrbit => self.set_tool(match self.tool { Tool::Orbit => Tool::PanCam, Tool::PanCam => Tool::Dolly, _ => Tool::Orbit }),
            ToolPanCam => self.set_tool(Tool::PanCam),
            ToolDolly => self.set_tool(Tool::Dolly),
            Keys => self.dialog = Some(Dialog::Keys(crate::space::KeyEdit { q: String::new(), rec: None, note: String::new() })),
            Guide => { self.prefs.seen_welcome = false; self.prefs.save(); self.sel.clear(); self.open_pane(crate::dock::Pane::Props) }
            LogDir => { let _ = std::fs::create_dir_all(config_dir()); reveal(&crate::crash::log_path()) }
            About => self.dialog = Some(Dialog::About),
            _ => self.extra(c, ctx),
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
    pub fn show(&mut self, r: crate::timeline::Reveal) {
        use crate::timeline::Reveal;
        if std::mem::take(&mut self.tl.add) { if let Some(old) = self.tl.reveal.take() {
            let mut v = match old { Reveal::Many(v) => v, x => vec![x] };
            if let Some(i) = v.iter().position(|x| *x == r) { v.remove(i); } else { v.push(r) }
            if v.is_empty() { let ids = self.sel.clone(); ids.iter().for_each(|i| { self.tl.open.remove(i); }); } else { self.tl.reveal = Some(Reveal::Many(v)) }
            return;
        } }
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
    fn audio_keys(&mut self) {
        let (Some(cid), Some(c)) = (self.comp, self.cur()) else { return };
        let Some(l) = self.sel.first().and_then(|i| c.layer(*i)).filter(|l| crate::timeline::has_sound(&self.proj, l)) else { return self.err("Pilih layer yang punya suara") };
        let (p, e, tx, id, name) = (self.proj.clone(), self.engine.clone(), self.tx.clone(), l.id, format!("Audio Amplitude {}", l.name));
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

/// Frame Blending hanya berarti untuk video dan urutan gambar.
fn blendable(p: &Project, l: &Layer) -> bool {
    matches!(l.kind, LayerKind::Item(i) if p.footage(i).is_some_and(|f| f.fps > 0. && f.w > 0))
}
