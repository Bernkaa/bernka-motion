//! Potongan minimum pada graf (algoritma dua pohon Boykov-Kolmogorov).
const NONE: u32 = u32::MAX;
const TERMINAL: u32 = u32::MAX - 1;
const ORPHAN: u32 = u32::MAX - 2;

pub struct Graph {
    first: Vec<u32>,
    parent: Vec<u32>,
    sink: Vec<bool>,
    /// >0 = sisa kapasitas dari sumber, <0 = menuju tujuan.
    tr: Vec<f32>,
    ts: Vec<u32>,
    dist: Vec<u32>,
    head: Vec<u32>,
    next: Vec<u32>,
    cap: Vec<f32>,
}
impl Graph {
    pub fn new(n: usize) -> Graph {
        Graph { first: vec![NONE; n], parent: vec![NONE; n], sink: vec![false; n], tr: vec![0.; n], ts: vec![0; n], dist: vec![0; n], head: vec![], next: vec![], cap: vec![] }
    }
    /// Biaya bila simpul berada di sisi tujuan (`s`) atau sisi sumber (`t`).
    pub fn terminal(&mut self, i: usize, s: f32, t: f32) {
        self.tr[i] += s - t;
    }
    pub fn edge(&mut self, a: usize, b: usize, w: f32) {
        for (x, y) in [(a, b), (b, a)] {
            self.head.push(y as u32);
            self.next.push(self.first[x]);
            self.cap.push(w);
            self.first[x] = self.head.len() as u32 - 1;
        }
    }
    /// Benar = sisi sumber.
    pub fn solve(mut self) -> Vec<bool> {
        let n = self.first.len();
        let mut act = std::collections::VecDeque::new();
        let mut queued = vec![false; n];
        for i in 0..n {
            if self.tr[i] != 0. {
                self.sink[i] = self.tr[i] < 0.;
                self.parent[i] = TERMINAL;
                self.dist[i] = 1;
                act.push_back(i as u32);
                queued[i] = true;
            }
        }
        let mut time = 0u32;
        let mut cur: Option<u32> = None;
        let mut orphans = std::collections::VecDeque::new();
        loop {
            let i = match cur.take().filter(|i| self.parent[*i as usize] != NONE) {
                Some(i) => i,
                None => {
                    let mut f = None;
                    while let Some(i) = act.pop_front() {
                        queued[i as usize] = false;
                        if self.parent[i as usize] != NONE { f = Some(i); break }
                    }
                    match f { Some(i) => i, None => break }
                }
            };
            let iu = i as usize;
            // Tumbuhkan pohon sampai kedua pohon bertemu.
            let mut meet = None;
            let mut a = self.first[iu];
            while a != NONE {
                let au = a as usize;
                let c = if self.sink[iu] { self.cap[au ^ 1] } else { self.cap[au] };
                if c > 0. {
                    let j = self.head[au] as usize;
                    if self.parent[j] == NONE {
                        self.sink[j] = self.sink[iu];
                        self.parent[j] = a ^ 1;
                        self.ts[j] = self.ts[iu];
                        self.dist[j] = self.dist[iu] + 1;
                        if !queued[j] { queued[j] = true; act.push_back(j as u32) }
                    } else if self.sink[j] != self.sink[iu] {
                        // Sisi selalu dicatat dari pohon sumber ke pohon tujuan.
                        meet = Some(if self.sink[iu] { a ^ 1 } else { a });
                        break;
                    } else if self.ts[j] <= self.ts[iu] && self.dist[j] > self.dist[iu] {
                        self.parent[j] = a ^ 1;
                        self.ts[j] = self.ts[iu];
                        self.dist[j] = self.dist[iu] + 1;
                    }
                }
                a = self.next[au];
            }
            time += 1;
            let Some(m) = meet else { continue };
            cur = Some(i);
            self.augment(m as usize, &mut orphans);
            while let Some(o) = orphans.pop_front() { self.adopt(o, time, &mut orphans, &mut act, &mut queued) }
        }
        (0..n).map(|i| self.parent[i] != NONE && !self.sink[i]).collect()
    }
    fn augment(&mut self, m: usize, orphans: &mut std::collections::VecDeque<u32>) {
        let mut f = self.cap[m];
        for src in [true, false] {
            let mut i = if src { self.head[m ^ 1] } else { self.head[m] } as usize;
            loop {
                let a = self.parent[i];
                if a == TERMINAL { break }
                f = f.min(if src { self.cap[a as usize ^ 1] } else { self.cap[a as usize] });
                i = self.head[a as usize] as usize;
            }
            f = f.min(self.tr[i].abs());
        }
        self.cap[m] -= f;
        self.cap[m ^ 1] += f;
        for src in [true, false] {
            let mut i = if src { self.head[m ^ 1] } else { self.head[m] } as usize;
            loop {
                let a = self.parent[i];
                if a == TERMINAL { break }
                let a = a as usize;
                let (x, y) = if src { (a ^ 1, a) } else { (a, a ^ 1) };
                self.cap[x] -= f;
                self.cap[y] += f;
                if self.cap[x] <= 0. { self.cap[x] = 0.; self.parent[i] = ORPHAN; orphans.push_front(i as u32) }
                i = self.head[a] as usize;
            }
            self.tr[i] += if src { -f } else { f };
            if (src && self.tr[i] <= 0.) || (!src && self.tr[i] >= 0.) { self.tr[i] = 0.; self.parent[i] = ORPHAN; orphans.push_front(i as u32) }
        }
    }
    fn adopt(&mut self, o: u32, time: u32, orphans: &mut std::collections::VecDeque<u32>, act: &mut std::collections::VecDeque<u32>, queued: &mut [bool]) {
        let i = o as usize;
        let sk = self.sink[i];
        let (mut best, mut bd) = (NONE, u32::MAX);
        let mut a = self.first[i];
        while a != NONE {
            let au = a as usize;
            let c = if sk { self.cap[au] } else { self.cap[au ^ 1] };
            if c > 0. {
                let mut j = self.head[au] as usize;
                if self.sink[j] == sk && self.parent[j] != NONE {
                    // Pastikan calon induk masih tersambung ke terminalnya.
                    let mut d = 0;
                    loop {
                        if self.ts[j] == time { d += self.dist[j]; break }
                        let p = self.parent[j];
                        d += 1;
                        if p == TERMINAL { self.ts[j] = time; self.dist[j] = 1; break }
                        if p == ORPHAN || p == NONE { d = u32::MAX; break }
                        j = self.head[p as usize] as usize;
                    }
                    if d < u32::MAX {
                        if d < bd { best = a; bd = d }
                        let mut j = self.head[au] as usize;
                        while self.ts[j] != time {
                            self.ts[j] = time;
                            self.dist[j] = d;
                            d -= 1;
                            j = self.head[self.parent[j] as usize] as usize;
                        }
                    }
                }
            }
            a = self.next[au];
        }
        if best != NONE {
            self.parent[i] = best;
            self.ts[i] = time;
            self.dist[i] = bd + 1;
            return;
        }
        let mut a = self.first[i];
        while a != NONE {
            let au = a as usize;
            let j = self.head[au] as usize;
            if self.sink[j] == sk && self.parent[j] != NONE {
                let c = if sk { self.cap[au] } else { self.cap[au ^ 1] };
                if c > 0. && !queued[j] { queued[j] = true; act.push_back(j as u32) }
                let p = self.parent[j];
                if p < ORPHAN && self.head[p as usize] as usize == i { self.parent[j] = ORPHAN; orphans.push_back(j as u32) }
            }
            a = self.next[au];
        }
        self.parent[i] = NONE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::la::Rng;
    /// Bandingkan dengan pencarian semua kemungkinan pada graf kecil.
    #[test]
    fn matches_brute_force() {
        let mut r = Rng(5);
        for _ in 0..400 {
            let n = 9;
            let t: Vec<(f32, f32)> = (0..n).map(|_| (r.below(8) as f32, r.below(8) as f32)).collect();
            let mut e = vec![];
            for a in 0..n { for b in 0..a { if r.below(3) > 0 { e.push((a, b, r.below(6) as f32)) } } }
            let mut g = Graph::new(n);
            t.iter().enumerate().for_each(|(i, t)| g.terminal(i, t.0, t.1));
            e.iter().for_each(|e| g.edge(e.0, e.1, e.2));
            let cost = |f: &dyn Fn(usize) -> bool| (0..n).map(|i| if f(i) { t[i].1 } else { t[i].0 }).sum::<f32>() + e.iter().filter(|e| f(e.0) != f(e.1)).map(|e| e.2).sum::<f32>();
            let s = g.solve();
            let got = cost(&|i| s[i]);
            let best = (0..1u32 << n).map(|m| cost(&|i| m >> i & 1 == 1)).fold(f32::MAX, f32::min);
            assert_eq!(got, best);
        }
    }
}
