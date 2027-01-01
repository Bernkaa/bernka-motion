use crate::model::Project;
use std::sync::Arc;

/// Undo/redo berbasis snapshot; murah karena item proyek berbagi `Arc`.
pub struct History {
    undo: Vec<(String, Arc<Project>)>,
    redo: Vec<(String, Arc<Project>)>,
    merge: Option<String>,
    pub limit: usize,
}
impl Default for History {
    fn default() -> Self {
        History { undo: vec![], redo: vec![], merge: None, limit: 100 }
    }
}
impl History {
    /// Catat keadaan sebelum perubahan. `merge` yang sama berturut-turut menjadi satu langkah (mis. satu seretan).
    pub fn record(&mut self, label: &str, before: &Arc<Project>, merge: Option<String>) {
        if merge.is_some() && merge == self.merge && !self.undo.is_empty() {
            return;
        }
        self.merge = merge;
        self.redo.clear();
        self.undo.push((label.into(), before.clone()));
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
    }
    pub fn end_merge(&mut self) {
        self.merge = None;
    }
    pub fn undo(&mut self, now: &Arc<Project>) -> Option<(String, Arc<Project>)> {
        self.merge = None;
        let (l, p) = self.undo.pop()?;
        self.redo.push((l.clone(), now.clone()));
        Some((l, p))
    }
    pub fn redo(&mut self, now: &Arc<Project>) -> Option<(String, Arc<Project>)> {
        self.merge = None;
        let (l, p) = self.redo.pop()?;
        self.undo.push((l.clone(), now.clone()));
        Some((l, p))
    }
    /// Nama semua langkah yang bisa diurungkan, terbaru lebih dulu.
    pub fn steps(&self) -> Vec<String> {
        self.undo.iter().rev().map(|x| x.0.clone()).collect()
    }
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|x| x.0.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|x| x.0.as_str())
    }
}
