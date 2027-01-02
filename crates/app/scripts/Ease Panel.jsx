// Panel yang tetap terbuka: atur pengaruh Easy Ease lalu terapkan ke keyframe terpilih.
(function () {
    var w = new Window("palette", "Ease Panel");
    function row(name, value) {
        var g = w.add("group"), s;
        g.add("statictext", undefined, name);
        s = g.add("slider", undefined, value, 0, 100);
        return s;
    }
    var out = row("Keluar", 33), into = row("Masuk", 80);
    var g = w.add("group"), go = g.add("button", undefined, "Terapkan"), lin = g.add("button", undefined, "Linear");

    function each(f) {
        var comp = app.project.activeItem, n = 0;
        if (!(comp instanceof CompItem)) { alert("Buka sebuah komposisi dulu."); return; }
        app.beginUndoGroup("Ease Panel");
        var props = comp.selectedProperties;
        for (var i = 0; i < props.length; i++) {
            var p = props[i], keys = p.selectedKeys;
            if (!keys) continue;
            for (var k = 0; k < keys.length; k++) { f(p, keys[k]); n++; }
        }
        app.endUndoGroup();
        if (!n) alert("Pilih keyframe di Timeline dulu.");
    }
    go.onClick = function () {
        each(function (p, k) { p.setTemporalEaseAtKey(k, [new KeyframeEase(0, Math.max(0.1, into.value))], [new KeyframeEase(0, Math.max(0.1, out.value))]); });
    };
    lin.onClick = function () {
        each(function (p, k) { p.setInterpolationTypeAtKey(k, KeyframeInterpolationType.LINEAR); });
    };
    w.show();
})();
