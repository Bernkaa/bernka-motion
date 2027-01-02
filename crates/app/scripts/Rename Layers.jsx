// Cari dan ganti nama banyak layer sekaligus, dengan awalan dan nomor urut.
(function () {
    var comp = app.project.activeItem;
    if (!(comp instanceof CompItem)) { alert("Buka sebuah komposisi dulu."); return; }
    var list = comp.selectedLayers;
    if (!list.length) { list = []; for (var i = 1; i <= comp.numLayers; i++) list.push(comp.layer(i)); }
    if (!list.length) { alert("Komposisi ini belum punya layer."); return; }

    var w = new Window("dialog { text: 'Rename Layers', \
        find: Group { l: StaticText { text: 'Cari' }, e: EditText { characters: 26 } }, \
        put: Group { l: StaticText { text: 'Ganti' }, e: EditText { characters: 26 } }, \
        pre: Group { l: StaticText { text: 'Awalan' }, e: EditText { characters: 26 } }, \
        num: Checkbox { text: 'Tambahkan nomor urut' }, \
        btn: Group { ok: Button { text: 'OK' }, no: Button { text: 'Cancel' } } }");
    if (w.show() != 1) return;

    app.beginUndoGroup("Rename Layers");
    for (var k = 0; k < list.length; k++) {
        var n = list[k].name;
        if (w.find.e.text) n = n.split(w.find.e.text).join(w.put.e.text);
        n = w.pre.e.text + n;
        if (w.num.value) n += " " + (k + 1);
        list[k].name = n;
    }
    app.endUndoGroup();
})();
