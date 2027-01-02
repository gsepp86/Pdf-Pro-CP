use crate::*;
use crate::{settings::*,render::*,save_share_update::*,spooler::*,forms::*,dialogs::*,app_state::*,app_open::*,app_editor::*,app_print::*,app_extra::*,app_frame::*};

// ---------- editor semplice (prototipo PDF Pro CP) ----------
/// Strumento dell'editor. Le coordinate delle modifiche sono in punti PDF (origine in basso a sinistra).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum EditTool { ModifyText, Select, Text, Highlight, Underline, Strike, Note, Rect, Circle, Ink, Sign, Stamp, CopyArea, Paste }
impl EditTool {
    pub(crate) fn label(self, lang: Lang) -> &'static str {
        match self {
            EditTool::ModifyText => tr(lang, "Modifica testo", "Edit text"),
            EditTool::Select => tr(lang, "Seleziona/sposta", "Select/move"),
            EditTool::Text => tr(lang, "Aggiungi testo", "Add text"),
            EditTool::Highlight => tr(lang, "Evidenzia", "Highlight"),
            EditTool::Underline => tr(lang, "Sottolinea", "Underline"),
            EditTool::Strike => tr(lang, "Barra", "Strikethrough"),
            EditTool::Note => tr(lang, "Nota", "Note"),
            EditTool::Rect => tr(lang, "Rettangolo", "Rectangle"),
            EditTool::Circle => tr(lang, "Cerchio", "Circle"),
            EditTool::Ink => tr(lang, "Disegna", "Draw"),
            EditTool::Sign => tr(lang, "Firma", "Sign"),
            EditTool::Stamp => tr(lang, "Timbro", "Stamp"),
            EditTool::CopyArea => tr(lang, "Copia area", "Copy area"),
            EditTool::Paste => tr(lang, "Incolla", "Paste"),
        }
    }
    /// Colore proposto quando si sceglie lo strumento (poi si puo' cambiare col selettore colore).
    pub(crate) fn default_color(self) -> [u8; 3] {
        match self { EditTool::Highlight => [255, 214, 0], EditTool::Note => [255, 170, 0], EditTool::Text | EditTool::ModifyText => [0, 0, 0],
            EditTool::Ink | EditTool::Sign => [23, 54, 93], EditTool::Stamp => [198, 47, 47], _ => [198, 47, 47] }
    }
}
#[derive(Clone, PartialEq)]
pub(crate) enum EditKind { Text(String), Note(String), Replace { original: String, text: String }, ReplacePara { text: String }, Stamp(String), Sign(Vec<Vec<(f32, f32)>>), Image(u32, u32, Vec<u8>), Highlight, Underline, Strike, Rect, Circle, Ink(Vec<(f32, f32)>) }
/// Una modifica aggiunta dall'utente: non tocca il PDF originale, viene scritta solo nella copia salvata.
#[derive(Clone)]
pub(crate) struct Edit { pub(crate) page: usize, pub(crate) kind: EditKind, pub(crate) rect: [f32; 4], pub(crate) color: [u8; 3], pub(crate) size: f32, pub(crate) width: f32 } // rect = [sinistra, basso, destra, alto]
/// Trascinamento in corso sulla pagina (nuova forma/disegno oppure spostamento di un elemento).
pub(crate) struct EditDrag { pub(crate) doc: usize, pub(crate) page: usize, pub(crate) start: (f32, f32), pub(crate) cur: (f32, f32), pub(crate) points: Vec<(f32, f32)>, pub(crate) moving: Option<usize>, pub(crate) orig_rect: [f32; 4], pub(crate) orig_points: Vec<(f32, f32)> }
/// Testo/nota in attesa di scrittura nella finestrella.
pub(crate) struct PendingText { pub(crate) doc: usize, pub(crate) page: usize, pub(crate) rect: [f32; 4], pub(crate) note: bool, pub(crate) original: Option<String>, pub(crate) size: f32, pub(crate) text: String, pub(crate) first: bool, pub(crate) para: bool, pub(crate) para_text: Option<String>, pub(crate) para_rect: [f32; 4] }
/// Chiusura da confermare perche' ci sono modifiche non salvate.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ConfirmClose { Doc(usize), All, Quit }
pub(crate) fn edit_rect(a: (f32, f32), b: (f32, f32)) -> [f32; 4] { [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)] }
/// Riga di testo esistente al punto cliccato: testo, rettangolo e dimensione stimata.
pub(crate) fn line_at(chars: &[TCh], x: f32, y: f32) -> Option<(String, [f32; 4], f32)> {
    let k = hit(chars, x, y)?;
    let base = chars[k].r;
    if base[3] - base[1] < 0.5 { return None; }
    let same_line = |c: &TCh| c.c != '\n' && c.c != '\r' && (c.r[3] - base[3]).abs() < 3.5 && (c.r[1] - base[1]).abs() < 3.5;
    let mut lo = k;
    while lo > 0 && same_line(&chars[lo - 1]) && (chars[lo].r[0] - chars[lo - 1].r[2]).abs() < 28.0 { lo -= 1; }
    let mut hi = k;
    while hi + 1 < chars.len() && same_line(&chars[hi + 1]) && (chars[hi + 1].r[0] - chars[hi].r[2]).abs() < 28.0 { hi += 1; }
    let text: String = chars[lo..=hi].iter().map(|c| c.c).collect::<String>().trim().to_string();
    if text.is_empty() { return None; }
    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for c in &chars[lo..=hi] {
        if c.r[2] - c.r[0] > 0.01 && c.r[3] - c.r[1] > 0.01 {
            rect[0] = rect[0].min(c.r[0]); rect[1] = rect[1].min(c.r[1]);
            rect[2] = rect[2].max(c.r[2]); rect[3] = rect[3].max(c.r[3]);
        }
    }
    if rect[0] == f32::MAX { return None; }
    let size = (rect[3] - rect[1]).clamp(6.0, 72.0);
    Some((text, rect, size))
}
/// Paragrafo al punto cliccato: righe vicine e allineate, come una casella di testo.
/// Restituisce (testo con a capo, rettangolo, dimensione stimata).
pub(crate) fn paragraph_at(chars: &[TCh], x: f32, y: f32) -> Option<(String, [f32; 4], f32)> {
    let (_, first_rect, size) = line_at(chars, x, y)?;
    // tutte le righe della pagina: (testo, rettangolo)
    let mut lines: Vec<(String, [f32; 4])> = Vec::new();
    let mut cur: Vec<&TCh> = Vec::new();
    let flush = |cur: &mut Vec<&TCh>, lines: &mut Vec<(String, [f32; 4])>| {
        if cur.is_empty() { return; }
        let text: String = cur.iter().map(|c| c.c).collect::<String>().trim().to_string();
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for c in cur.iter() {
            if c.r[2] - c.r[0] > 0.01 && c.r[3] - c.r[1] > 0.01 {
                r[0] = r[0].min(c.r[0]); r[1] = r[1].min(c.r[1]); r[2] = r[2].max(c.r[2]); r[3] = r[3].max(c.r[3]);
            }
        }
        if !text.is_empty() && r[0] != f32::MAX { lines.push((text, r)); }
        cur.clear();
    };
    for c in chars {
        if c.c == '\n' || c.c == '\r' { flush(&mut cur, &mut lines); continue; }
        if let Some(last) = cur.last() {
            if (c.r[3] - last.r[3]).abs() > 3.5 { flush(&mut cur, &mut lines); }
        }
        cur.push(c);
    }
    flush(&mut cur, &mut lines);
    let idx = lines.iter().position(|(_, r)| (r[3] - first_rect[3]).abs() < 3.5 && (r[1] - first_rect[1]).abs() < 3.5)?;
    let (mut lo, mut hi) = (idx, idx);
    let fits = |a: &[f32; 4], b: &[f32; 4]| {
        let gap = (a[1] - b[3]).abs().min((b[1] - a[3]).abs());
        let overlap = (a[2].min(b[2]) - a[0].max(b[0])) > 10.0;
        gap < size * 1.1 && overlap
    };
    while lo > 0 && fits(&lines[lo].1, &lines[lo - 1].1) { lo -= 1; }
    while hi + 1 < lines.len() && fits(&lines[hi].1, &lines[hi + 1].1) { hi += 1; }
    if hi - lo > 14 { hi = lo + 14; }
    let text = lines[lo..=hi].iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n");
    let mut rect = lines[lo].1;
    for (_, r) in &lines[lo..=hi] {
        rect[0] = rect[0].min(r[0]); rect[1] = rect[1].min(r[1]);
        rect[2] = rect[2].max(r[2]); rect[3] = rect[3].max(r[3]);
    }
    Some((text, rect, size))
}
/// Frammento di testo trascinato col mouse: testo, rettangolo, dimensione.
pub(crate) fn fragment_at(chars: &[TCh], a: (f32, f32), b: (f32, f32)) -> Option<(String, [f32; 4], f32)> {
    let ka = hit(chars, a.0, a.1)?;
    let kb = hit(chars, b.0, b.1)?;
    let (lo, hi) = (ka.min(kb), ka.max(kb));
    if hi - lo < 1 { return None; }
    let text: String = chars[lo..=hi].iter().map(|c| c.c).collect::<String>().replace(['\n', '\r'], " ").trim().to_string();
    if text.is_empty() { return None; }
    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for c in &chars[lo..=hi] {
        if c.r[2] - c.r[0] > 0.01 && c.r[3] - c.r[1] > 0.01 {
            rect[0] = rect[0].min(c.r[0]); rect[1] = rect[1].min(c.r[1]);
            rect[2] = rect[2].max(c.r[2]); rect[3] = rect[3].max(c.r[3]);
        }
    }
    if rect[0] == f32::MAX { return None; }
    Some((text, rect, ((rect[3] - rect[1]) * 0.82).clamp(6.0, 72.0)))
}
/// Testo di una pagina riadattato per la lettura (stile ebook): righe unite in paragrafi.
pub(crate) fn reading_text(chars: &[TCh]) -> String {
    let mut out = String::new();
    let mut line = String::new();
    let mut last_top: Option<f32> = None;
    let mut last_size = 12.0_f32;
    for c in chars {
        if c.c == '\n' || c.c == '\r' { continue; }
        if let Some(t) = last_top {
            if (c.r[3] - t).abs() > 3.5 {
                let gap = t - c.r[3];
                let l = line.trim_end().to_string();
                if !l.is_empty() {
                    if gap > last_size * 1.9 { out.push_str(&l); out.push_str("\n\n"); }
                    else if l.ends_with('-') { out.push_str(l.trim_end_matches('-')); }
                    else { out.push_str(&l); out.push(' '); }
                }
                line.clear();
            }
        }
        last_top = Some(c.r[3]);
        if c.r[3] - c.r[1] > 1.0 { last_size = c.r[3] - c.r[1]; }
        line.push(c.c);
    }
    out.push_str(line.trim());
    out.trim().to_string()
}
/// Punti di un'ellisse per disegnarla con egui (che ha solo il cerchio).
pub(crate) fn ellipse_points(r: egui::Rect) -> Vec<egui::Pos2> {
    let (c, rad) = (r.center(), r.size() / 2.0);
    (0..=48).map(|k| { let a = k as f32 / 48.0 * std::f32::consts::TAU; egui::pos2(c.x + rad.x * a.cos(), c.y + rad.y * a.sin()) }).collect()
}
pub(crate) fn edit_contains(e: &Edit, x: f32, y: f32) -> bool {
    let m = 4.0;
    if x >= e.rect[0] - m && x <= e.rect[2] + m && y >= e.rect[1] - m && y <= e.rect[3] + m { return true; }
    if let EditKind::Ink(pts) = &e.kind { return pts.iter().any(|&(px, py)| (px - x).abs() < 6.0 && (py - y).abs() < 6.0); }
    false
}

