// Menyalin layer terpilih menjadi susunan kotak yang rata.
(function () {
    var comp = app.project.activeItem;
    if (!(comp instanceof CompItem) || comp.selectedLayers.length != 1) { alert("Pilih satu layer di Timeline."); return; }
    var src = comp.selectedLayers[0];

    var w = new Window("dialog", "Grid Duplicate");
    function field(name, value) {
        var g = w.add("group");
        g.add("statictext", undefined, name);
        var e = g.add("edittext", undefined, value); e.characters = 8;
        return e;
    }
    var cols = field("Kolom", "4"), rows = field("Baris", "3"), gapX = field("Jarak X", "200"), gapY = field("Jarak Y", "200");
    var g = w.add("group");
    g.add("button", undefined, "OK");
    g.add("button", undefined, "Cancel");
    if (w.show() != 1) return;

    var c = Math.round(Number(cols.text)), r = Math.round(Number(rows.text)), dx = Number(gapX.text), dy = Number(gapY.text);
    if (!(c > 0 && r > 0 && c * r <= 1000) || isNaN(dx) || isNaN(dy)) { alert("Isi angka yang wajar; paling banyak 1000 salinan."); return; }
    app.beginUndoGroup("Grid Duplicate");
    var p = src.property("Transform").property("Position").value;
    for (var y = 0; y < r; y++) for (var x = 0; x < c; x++) {
        var l = x + y == 0 ? src : src.duplicate();
        l.property("Transform").property("Position").setValue([p[0] + (x - (c - 1) / 2) * dx, p[1] + (y - (r - 1) / 2) * dy, p[2]]);
    }
    app.endUndoGroup();
})();
