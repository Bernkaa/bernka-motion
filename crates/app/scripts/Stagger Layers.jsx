// Menggeser layer terpilih satu per satu, seperti Animation > Keyframe Assistant > Sequence Layers tetapi dengan jeda bebas.
(function () {
    var comp = app.project.activeItem;
    if (!(comp instanceof CompItem) || comp.selectedLayers.length < 2) { alert("Pilih dua layer atau lebih di Timeline."); return; }

    var w = new Window("dialog", "Stagger Layers");
    var a = w.add("group");
    a.add("statictext", undefined, "Jeda (frame)");
    var gap = a.add("edittext", undefined, "3"); gap.characters = 8;
    var b = w.add("group");
    b.add("statictext", undefined, "Urutan");
    var order = b.add("dropdownlist", undefined, ["Atas ke bawah", "Bawah ke atas", "Acak"]); order.selection = 0;
    var btn = w.add("group");
    btn.add("button", undefined, "OK");
    btn.add("button", undefined, "Cancel");
    if (w.show() != 1) return;

    var frames = parseFloat(gap.text);
    if (isNaN(frames)) { alert("Jeda harus berupa angka."); return; }
    app.beginUndoGroup("Stagger Layers");
    var list = comp.selectedLayers.slice(0);
    if (order.selection.index == 1) list.reverse();
    if (order.selection.index == 2) for (var i = list.length - 1; i > 0; i--) {
        var j = Math.floor(Math.random() * (i + 1)), t = list[i];
        list[i] = list[j]; list[j] = t;
    }
    var start = list[0].startTime;
    for (var k = 0; k < list.length; k++) list[k].startTime = start + k * frames * comp.frameDuration;
    app.endUndoGroup();
})();
