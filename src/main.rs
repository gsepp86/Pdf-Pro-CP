// PDF Pro CP 1.2.3 (prototipo con editor) - Programma opensource progettato da Peppe CP con l'aiuto della IA.
// Deriva da PDF Reader CP: lettura e stampa rapida, piu' un editor semplice (testo, evidenziazioni, note, forme, disegno).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui::{self, Button, Color32, RichText, Vec2};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf, time::{Duration, Instant}};
use std::io::{BufRead as _, BufReader, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};
mod pdfprotect; // spunta «Proteggi con password» al salvataggio PDF (AES-256)

const ACCENT: Color32 = Color32::from_rgb(198, 47, 47);
const BAR: Color32 = Color32::from_rgb(229, 231, 235);
const A4: (f32, f32) = (595.0, 842.0); // punti (1/72")
const ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/icon.png")); // icona standard come PDF Reader CP (barra/desktop)
const LOGO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/logo.png")); // logo dentro il programma: «READ & EDIT» obliquo in alto a sinistra
const DONATE_URL: &str = "https://paypal.me/PeppeCP";
const GITHUB_URL: &str = "https://github.com/gsepp86/Pdf-Pro-CP";
const VERSION: &str = "1.2.3";
const NUPS: [u32; 6] = [1, 2, 4, 6, 9, 16]; // pagine per foglio
const QUICK_SECS: u64 = 3; // secondi in cui si puo' annullare la stampa subito prima che parta

// ---------- impostazioni di stampa (salvate: servono a "Stampa subito") ----------
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum PageSel { All, Current, Custom, Except }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum ScaleMode { Fit, Actual, Custom }

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum ColorMode { Color, #[serde(alias = "Gray")] Auto, Bw }

/// Impostazioni di stampa all'avvio: ultime usate oppure quelle scelte dall'utente.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum StartMode { Last, Mine }

/// Vista delle pagine all'avvio: anteprime a sinistra, pagine affiancate oppure come al precedente avvio.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
enum PageView { Thumbs, Facing, Last }

/// Fronte/retro della stampa: solo fronte, verticale (lato lungo) oppure orizzontale (lato corto).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
enum DuplexMode { #[default] #[serde(alias = "Driver")] Fronte, Vertical, Horizontal }
impl DuplexMode {
    /// Valore per il driver (DEVMODE): 0 = lascia l'impostazione del driver (che stampa una sola facciata se non fa
    /// fronte/retro), 2 = verticale, 3 = orizzontale. Così il programma non forza mai una sola facciata.
    fn devmode(self) -> u32 { match self { DuplexMode::Fronte => 0, DuplexMode::Vertical => 2, DuplexMode::Horizontal => 3 } }
    /// Fronte/retro salvato nel driver: 1 = solo fronte, 2 = verticale, 3 = orizzontale (0 = non indicato).
    fn from_driver(v: u8) -> Option<Self> { match v { 1 => Some(DuplexMode::Fronte), 2 => Some(DuplexMode::Vertical), 3 => Some(DuplexMode::Horizontal), _ => None } }
    /// true con il fronte/retro orizzontale (rilegatura sul lato corto).
    fn horizontal(self) -> bool { self == DuplexMode::Horizontal }
}

/// Lingua della finestra Impostazioni (salvata in settings.json).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default)]
enum Lang { #[default] It, En }

/// Scritta della finestra Impostazioni in italiano o in inglese.
fn tr(lang: Lang, it: &'static str, en: &'static str) -> &'static str { if lang == Lang::En { en } else { it } }

/// "Le mie impostazioni predefinite" di stampa (stampante, copie, colore e funzioni del driver, es. fronte/retro).
#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
struct PrintPrefs { printer: String, copies: u32, color: ColorMode, bright: i32, contrast: i32, satur: i32, invert: bool, duplex: DuplexMode, drv_printer: String, drv_mode: String }
impl Default for PrintPrefs {
    fn default() -> Self { Self { printer: String::new(), copies: 1, color: ColorMode::Color, bright: 0, contrast: 0, satur: 0, invert: false, duplex: DuplexMode::Fronte, drv_printer: String::new(), drv_mode: String::new() } }
}
impl PrintPrefs {
    fn from_settings(st: &Settings) -> Self {
        Self { printer: st.printer.clone(), copies: st.copies, color: st.color, bright: st.bright, contrast: st.contrast, satur: st.satur, invert: st.invert, duplex: st.duplex, drv_printer: st.drv_printer.clone(), drv_mode: st.drv_mode.clone() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
struct Settings { printer: String, copies: u32, collate: bool, sel: PageSel, custom: String, except: String, pdf_text: bool, scale: ScaleMode, pct: u32, shift_x: f32, shift_y: f32, rotate: bool, center: bool, nup: u32, poster: u32, poster_overlap: u32, border: bool, color: ColorMode, bright: i32, contrast: i32, satur: i32, invert: bool, duplex: DuplexMode, drv_printer: String, drv_mode: String, background: bool, start_max: bool, start_pan: bool, fit_page: bool, ask_copies: bool, start_mode: StartMode, reset_std: bool, use_driver_defaults: bool, view: PageView, thumb_on: bool, facing: bool, lang: Lang, quick_wait: bool, mine: PrintPrefs }
impl Default for Settings {
    fn default() -> Self {
        Self { printer: String::new(), copies: 1, collate: true, sel: PageSel::All, custom: "1-".into(), except: String::new(), pdf_text: true, scale: ScaleMode::Actual, pct: 100, shift_x: 0.0, shift_y: 0.0, rotate: true, center: true, nup: 1, poster: 0, poster_overlap: 0, border: true, color: ColorMode::Color, bright: 0, contrast: 0, satur: 0, invert: false, duplex: DuplexMode::Fronte, drv_printer: String::new(), drv_mode: String::new(), background: false, start_max: true, start_pan: false, fit_page: false, ask_copies: true, start_mode: StartMode::Last, reset_std: true, use_driver_defaults: true, view: PageView::Thumbs, thumb_on: true, facing: false, lang: Lang::It, quick_wait: true, mine: PrintPrefs::default() }
    }
}
impl Settings {
    /// Quand'è che parte la stampa subito: tra `QUICK_SECS` secondi (per poter annullare) oppure subito,
    /// se l'avviso e' stato tolto con «Non mostrare piu'» o in Impostazioni > Conferme.
    fn quick_start(&self) -> Instant { if self.quick_wait { Instant::now() + Duration::from_secs(QUICK_SECS) } else { Instant::now() } }
    /// Politica di avvio per la stampa: ultime impostazioni o "le mie predefinite"; poi ripristino della stampa standard
    /// (1 su 1, tutte le pagine, scala adatta) e delle impostazioni predefinite del driver (es. fronte/retro).
    fn apply_startup(&mut self, printers: &[String]) {
        if self.start_mode == StartMode::Mine {
            let m = self.mine.clone();
            if !m.printer.is_empty() && printers.contains(&m.printer) { self.printer = m.printer; }
            self.copies = m.copies.max(1);
            self.color = m.color;
            self.bright = m.bright;
            self.contrast = m.contrast;
            self.satur = m.satur;
            self.invert = m.invert;
            self.duplex = m.duplex;
            self.drv_printer = m.drv_printer;
            self.drv_mode = m.drv_mode;
        } else {
            if self.reset_std { self.copies = 1; }
            if self.use_driver_defaults { self.drv_printer.clear(); self.drv_mode.clear(); } // si usano le impostazioni predefinite del driver
        }
        if self.reset_std {
            self.nup = 1; self.poster = 0; self.sel = PageSel::All; self.custom = "1-".into(); self.except.clear();
            self.scale = ScaleMode::Actual; self.pct = 100; self.shift_x = 0.0; self.shift_y = 0.0; self.collate = true;
        }
    }

    fn path() -> Option<PathBuf> { dirs::config_dir().map(|d| d.join("PDFProCP").join("settings.json")) }
    fn load() -> Self {
        Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self) {
        if let Some(p) = Self::path() {
            let _ = std::fs::create_dir_all(p.parent().unwrap());
            let _ = std::fs::write(p, serde_json::to_string_pretty(self).unwrap());
        }
    }
}

fn pages_for(st: &Settings, cur: usize, n: usize) -> Vec<usize> {
    match st.sel {
        PageSel::All => (0..n).collect(),
        PageSel::Current => vec![cur],
        PageSel::Except => {
            // tutte le pagine tranne quelle scritte: "3,4" oppure "3-4" (anche "1-3, 7")
            let ex = excluded_pages(&st.except, n);
            (0..n).filter(|p| !ex.contains(p)).collect()
        }
        PageSel::Custom => {
            // es. "1-3, 5"  |  "1,1" = pagina 1 due volte  |  "2x3" = pagina 2 per 3 volte (anche "1-3x2": ogni pagina due volte)
            let mut v = vec![];
            for part in st.custom.split(',') {
                let part = part.trim().to_lowercase();
                let (spec, rep) = match part.split_once('x') {
                    Some((a, k)) => (a.trim().to_string(), k.trim().parse::<usize>().unwrap_or(1).clamp(1, 99)),
                    None => (part.clone(), 1),
                };
                let (a, b) = match spec.split_once('-') {
                    Some((a, b)) => (a.trim().parse::<usize>().unwrap_or(1), if b.trim().is_empty() { n } else { b.trim().parse::<usize>().unwrap_or(n) }),
                    None => { let x = spec.trim().parse::<usize>().unwrap_or(0); (x, x) }
                };
                for p in a.max(1)..=b.min(n) { for _ in 0..rep { v.push(p - 1); } }
            }
            v
        }
    }
}

/// Pagine da NON stampare (indici da 0), lette da "3,4", "3-4" oppure "1-3, 7".
fn excluded_pages(spec: &str, n: usize) -> Vec<usize> {
    let mut v = vec![];
    for part in spec.split(',') {
        let part = part.trim().to_lowercase();
        if part.is_empty() { continue; }
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim().parse::<usize>().unwrap_or(1), if b.trim().is_empty() { n } else { b.trim().parse::<usize>().unwrap_or(n) }),
            None => { let x = part.parse::<usize>().unwrap_or(0); (x, x) }
        };
        if a == 0 { continue; }
        for p in a.max(1)..=b.min(n) { v.push(p - 1); }
    }
    v
}

/// Un foglio da stampare: le pagine (documento + indice) che ci vanno sopra e, in modalita' poster, il riquadro.
#[derive(Clone)]
struct Sheet { items: Vec<(u64, usize)>, tile: Option<(u32, u32)> }

/// Divide le pagine di un documento in fogli (N su 1) oppure nei riquadri di un poster.
fn sheets_for(st: &Settings, doc: u64, pages: &[usize]) -> Vec<Sheet> {
    sheets_for_items(st, &pages.iter().map(|&p| (doc, p)).collect::<Vec<_>>())
}

/// Divide un elenco di pagine (anche di documenti diversi) in fogli: cosi' il 2 su 1 puo' unire file diversi.
fn sheets_for_items(st: &Settings, items: &[(u64, usize)]) -> Vec<Sheet> {
    let g = st.poster;
    if g >= 2 {
        let mut v = Vec::with_capacity(items.len() * (g * g) as usize);
        for &(id, p) in items { for r in 0..g { for c in 0..g { v.push(Sheet { items: vec![(id, p)], tile: Some((r, c)) }); } } }
        v
    } else {
        let nup = st.nup.max(1) as usize;
        items.chunks(nup).map(|c| Sheet { items: c.to_vec(), tile: None }).collect()
    }
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n { format!("{}…", s.chars().take(n - 1).collect::<String>()) } else { s.to_string() }
}

// ---------- rendering ----------
fn rot90(w: usize, h: usize, d: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut o = vec![0u8; d.len()];
    for y in 0..h { for x in 0..w {
        let (s, t) = ((y * w + x) * 4, (x * h + (h - 1 - y)) * 4);
        o[t..t + 4].copy_from_slice(&d[s..s + 4]);
    } }
    (h, w, o)
}


/// Rotazione inversa di `rot90` (per mostrare dritto il foglio composto orizzontale).
fn rot90_inv(w: usize, h: usize, d: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut o = vec![0u8; d.len()];
    for y in 0..h { for x in 0..w {
        let (s, t) = ((y * w + x) * 4, ((w - 1 - x) * h + y) * 4);
        o[t..t + 4].copy_from_slice(&d[s..s + 4]);
    } }
    (h, w, o)
}

/// true se il foglio composto e' orizzontale (stessa regola di `compose`):
/// 2/6 su 1 con pagine verticali, pagina orizzontale 1 su 1/poster, 4/9/16 su 1
/// con pagine orizzontali. Con «Ruota» spento il foglio resta verticale.
fn sheet_landscape(page: (f32, f32), nup: usize, poster: bool, rotate: bool) -> bool {
    let n = if poster { 1 } else { nup.max(1) };
    let land = page.0 > page.1;
    let pg = match n { 2 => (1, 2), 4 => (2, 2), 6 => (2, 3), 9 => (3, 3), 16 => (4, 4), _ => (1, 1) };
    rotate && if n == 1 { land } else if pg.0 != pg.1 { !land } else { land }
}

/// Come mostrare l'anteprima (correzione Jos 24 dic 19:00): (orizzontale?,
/// rotazione da applicare all'immagine di `compose`: +1 = 90° orario,
/// -1 = 90° antiorario, 0 = nessuna).
/// - Foglio composto orizzontale: anteprima orizzontale e dritta (pagine
///   affiancate leggibili); se la carta fisica e' verticale `compose` ha
///   ruotato il foglio per la stampante e qui si ruota indietro. La stampa
///   non cambia: sul foglio fisico le pagine escono affiancate e dritte
///   girando il foglio in orizzontale, come ci si aspetta.
/// - Carta orizzontale (driver): anteprima orizzontale come la carta.
/// - Solo fronte/retro orizzontale (lato corto): anteprima ruotata come prima.
/// - Altrimenti verticale, come prima.
fn preview_transform(sheet_land: bool, paper: (f32, f32), duplex_h: bool) -> (bool, i8) {
    let paper_land = paper.0 > paper.1;
    if sheet_land {
        (true, if paper_land { 0 } else { -1 })
    } else if paper_land {
        (true, 0)
    } else if duplex_h {
        (true, 1)
    } else {
        (false, 0)
    }
}

/// true se trascinando l'anteprima gli assi X/Y dello spostamento vanno
/// scambiati: succede quando l'anteprima mostra il foglio ruotato di 90°
/// in senso orario rispetto alle coordinate logiche del foglio composto.
/// Con l'anteprima orizzontale dritta (2 su 1) il trascinamento e' diretto:
/// destra = X positivo, basso = Y positivo, come si vede.
fn preview_drag_swapped(sheet_land: bool, paper: (f32, f32), duplex_h: bool) -> bool {
    match preview_transform(sheet_land, paper, duplex_h).1 {
        1 => true,
        -1 => false,
        _ => !sheet_land && paper.0 > paper.1,
    }
}

/// true se i byte grezzi restituiti da PDFium sono BGRA (da scambiare in RGBA). Impostato all'avvio da detect_byte_order().
static BGRA_RAW: AtomicBool = AtomicBool::new(false);

/// Rileva l'ordine dei byte di PDFium disegnando un minuscolo PDF tutto rosso: cosi' i colori sono giusti con qualsiasi versione della libreria.
fn detect_byte_order(pdfium: &Pdfium) {
    const PROBE: &[u8] = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 20 20]/Contents 4 0 R>>endobj\n4 0 obj<</Length 24>>stream\n1 0 0 rg 0 0 20 20 re f\nendstream\nendobj\ntrailer<</Root 1 0 R>>\n";
    let Ok(doc) = pdfium.load_pdf_from_byte_vec(PROBE.to_vec(), None) else { return };
    let Ok(page) = doc.pages().get(0) else { return };
    let Ok(bmp) = page.render_with_config(&PdfRenderConfig::new().set_target_width(20)) else { return };
    let raw = bmp.as_raw_bytes();
    let (w, h) = (bmp.width() as usize, bmp.height() as usize);
    let i = ((h / 2) * w + w / 2) * 4;
    if raw.len() < i + 4 { return; }
    // rosso puro: in RGBA e' [255,0,0], in BGRA e' [0,0,255]
    BGRA_RAW.store(raw[i] < 128 && raw[i + 2] > 128, Ordering::Relaxed);
}

/// Rende una pagina in RGBA con la larghezza indicata (px).
fn render(doc: &PdfDocument, page: usize, width: i32) -> Option<(usize, usize, Vec<u8>)> {
    let p = doc.pages().get(page as u16).ok()?;
    let bmp = p.render_with_config(&PdfRenderConfig::new().set_target_width(width)).ok()?;
    let (w, h) = (bmp.width() as usize, bmp.height() as usize);
    let mut d = bmp.as_raw_bytes().to_vec();
    let bgra = BGRA_RAW.load(Ordering::Relaxed);
    for c in d.chunks_exact_mut(4) { if bgra { c.swap(0, 2); } c[3] = 255; }
    Some((w, h, d))
}

#[allow(dead_code)] // sostituita da blit_scaled; resta per usi futuri
fn blit(dst: &mut [u8], dw: usize, dh: usize, src: &[u8], sw: usize, sh: usize, x: i32, y: i32) {
    for r in 0..sh {
        let ty = y + r as i32;
        if ty < 0 || ty >= dh as i32 { continue; }
        let x0 = x.max(0) as usize;
        let x1 = (x + sw as i32).min(dw as i32).max(0) as usize;
        if x1 <= x0 { continue; }
        let (sx, len) = ((x0 as i32 - x) as usize, x1 - x0);
        let (d, s) = ((ty as usize * dw + x0) * 4, (r * sw + sx) * 4);
        dst[d..d + len * 4].copy_from_slice(&src[s..s + len * 4]);
    }
}

/// Come `blit`, ma l'immagine sorgente puo' essere resa a risoluzione ridotta (tetto di
/// memoria con ingrandimenti forti) e viene stirata sul rettangolo di destinazione.
/// Il ritaglio ai bordi del foglio e' voluto: la parte fuori foglio non viene disegnata.
fn blit_scaled(dst: &mut [u8], dw: usize, dh: usize, src: &[u8], sw: usize, sh: usize, x: i32, y: i32, w: i32, h: i32) {
    if w <= 0 || h <= 0 || sw == 0 || sh == 0 { return; }
    let x0 = x.max(0); let x1 = (x + w).min(dw as i32);
    let y0 = y.max(0); let y1 = (y + h).min(dh as i32);
    if x1 <= x0 || y1 <= y0 { return; }
    let cols: Vec<usize> = (x0..x1).map(|dx| (((dx - x) as i64 * sw as i64) / w as i64).clamp(0, sw as i64 - 1) as usize).collect();
    for dy in y0..y1 {
        let sy = (((dy - y) as i64 * sh as i64) / h as i64).clamp(0, sh as i64 - 1) as usize;
        let (drow, srow) = (dy as usize * dw, sy * sw);
        for (k, &sx) in cols.iter().enumerate() {
            let d = (drow + (x0 as usize + k)) * 4;
            let q = (srow + sx) * 4;
            dst[d..d + 4].copy_from_slice(&src[q..q + 4]);
        }
    }
}

/// Scrive un file in modo atomico: prima un temporaneo nella stessa cartella, poi rinomina.
/// Se qualcosa va storto il file di destinazione precedente resta intatto.
fn atomic_write(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("pdf.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", tmp.display()))?;
    if path.exists() { let _ = std::fs::remove_file(path); }
    std::fs::rename(&tmp, path).map_err(|e| format!("Non riesco a completare il salvataggio di «{}»: {e}", path.display()))
}

fn outline(dst: &mut [u8], dw: usize, dh: usize, x: i32, y: i32, w: usize, h: usize) {
    let mut px = |xx: i32, yy: i32| {
        if xx >= 0 && yy >= 0 && (xx as usize) < dw && (yy as usize) < dh {
            let i = (yy as usize * dw + xx as usize) * 4;
            dst[i..i + 3].copy_from_slice(&[140, 140, 140]);
        }
    };
    for i in 0..w as i32 { px(x + i, y); px(x + i, y + h as i32 - 1); }
    for j in 0..h as i32 { px(x, y + j); px(x + w as i32 - 1, y + j); }
}

/// Compone UN foglio (1, 2, 4, 6, 9 o 16 pagine) su carta `pap` (punti). Usata sia per l'anteprima sia per la stampa.
/// `ppp` = pixel per punto. Restituisce RGBA gia' ruotato come la carta fisica.
fn compose(_pdfium: &Pdfium, docs: &[Doc], edited: &HashMap<u64, PdfDocument<'static>>, items: &[(u64, usize)], pap: (f32, f32), st: &Settings, ppp: f32, apply_tone: bool, tile: Option<(u32, u32)>) -> Option<(usize, usize, Vec<u8>)> {
    let n = if st.poster >= 2 { 1 } else { st.nup.max(1) as usize };
    let (id0, p0) = *items.first()?;
    let d0 = docs.iter().find(|d| d.id == id0)?;
    let (pw0, ph0) = d0.sizes[p0];
    let land = pw0 > ph0;
    let pg = match n { 2 => (1, 2), 4 => (2, 2), 6 => (2, 3), 9 => (3, 3), 16 => (4, 4), _ => (1, 1) }; // colonne x righe su foglio verticale
    // 2 su 1 / 6 su 1 con pagine verticali: foglio orizzontale (pagine affiancate)
    let sheet_land = st.rotate && if n == 1 { land } else if pg.0 != pg.1 { !land } else { land };
    let (cols, rows) = if sheet_land { (pg.1, pg.0) } else { pg };
    let (mx, mn) = (pap.0.max(pap.1), pap.0.min(pap.1));
    let (sw, sh) = if sheet_land { (mx, mn) } else { (mn, mx) };
    let rot = sheet_land != (pap.0 > pap.1);
    // poster: questo foglio e' solo un riquadro ingrandito della pagina
    if let Some(t) = tile { return compose_poster(d0, edited.get(&id0).unwrap_or(&d0.pdf), p0, (sw, sh), rot, st, ppp, apply_tone, t); }
    let (bw, bh) = (((sw * ppp) as usize).max(1), ((sh * ppp) as usize).max(1));
    let mut buf = vec![255u8; bw * bh * 4];
    let (cw, ch) = (sw / cols as f32, sh / rows as f32);
    let m = if n > 1 { 6.0 } else { 0.0 };
    for (i, &(id, p)) in items.iter().enumerate() {
        let Some(d) = docs.iter().find(|d| d.id == id) else { continue };
        let (pw, ph) = d.sizes[p];
        let (aw, ah) = (cw - 2.0 * m, ch - 2.0 * m);
        let fit = (aw / pw).min(ah / ph);
        // Proporzione personalizzata 10-400%: con 1 su 1 la percentuale e' la dimensione
        // reale; con N su 1 e' rispetto all'adattamento nella cella (100% = come sempre).
        // Oltre il 100% la pagina esce dai margini e viene ritagliata ai bordi del foglio:
        // e' voluto, per ingrandire una parte della pagina.
        let custom = st.scale == ScaleMode::Custom;
        let pct = st.pct.clamp(10, 400) as f32 / 100.0;
        let s = if custom { if n > 1 { fit * pct } else { pct } }
            else if n > 1 { fit }
            else { match st.scale { ScaleMode::Fit => fit, _ => 1.0 } };
        let (w, h) = (pw * s, ph * s);
        let (cx, cy) = ((i % cols) as f32 * cw + m, (i / cols) as f32 * ch + m);
        let (mut x, mut y) = if st.center || n > 1 { (cx + (aw - w) / 2.0, cy + (ah - h) / 2.0) } else { (cx, cy) };
        // Spostamento personalizzato (mm): vale anche con N su 1 (sposta tutto il foglio
        // composto); la parte che esce dal foglio viene ritagliata.
        if custom {
            x += st.shift_x / 25.4 * 72.0;
            y += st.shift_y / 25.4 * 72.0;
        }
        // tetto di memoria: la pagina resa non supera ~24 milioni di pixel anche al 400%
        // a 300 dpi; la parte visibile sul foglio resta nitida, il resto e' ritagliato.
        let cap = (24_000_000.0f32 / (w * ppp * h * ppp).max(1.0)).sqrt().min(1.0);
        let (iw, ih, data) = render(edited.get(&id).unwrap_or(&d.pdf), p, ((w * ppp * cap) as i32).max(8))?;
        let (xi, yi) = ((x * ppp) as i32, (y * ppp) as i32);
        let (wi, hi) = (((w * ppp) as i32).max(1), ((h * ppp) as i32).max(1));
        blit_scaled(&mut buf, bw, bh, &data, iw, ih, xi, yi, wi, hi);
        if n > 1 && st.border {
            for t in 0..((ppp / 2.0).max(1.0) as i32) {
                outline(&mut buf, bw, bh, xi + t, yi + t, (wi - 2 * t).max(1) as usize, (hi - 2 * t).max(1) as usize);
            }
        }
    }
    if apply_tone { tone(&mut buf, st); }
    Some(if rot { rot90(bw, bh, &buf) } else { (bw, bh, buf) })
}

/// Copia un rettangolo dell'immagine `src` dentro `dst` (stessi pixel, nessuna scala).
fn blit_rect(dst: &mut [u8], dw: usize, dh: usize, src: &[u8], sw: usize, sh: usize, sx: i32, sy: i32, w: i32, h: i32, dx: i32, dy: i32) {
    if w <= 0 || h <= 0 { return; }
    for r in 0..h {
        let (ty, srow) = (dy + r, sy + r);
        if ty < 0 || ty >= dh as i32 || srow < 0 || srow >= sh as i32 { continue; }
        let x0 = dx.max(0);
        let x1 = (dx + w).min(dw as i32);
        if x1 <= x0 { continue; }
        let sx0 = sx + (x0 - dx);
        let len = (x1 - x0) as usize;
        if sx0 < 0 || sx0 as usize + len > sw { continue; }
        let d = (ty as usize * dw + x0 as usize) * 4;
        let s = (srow as usize * sw + sx0 as usize) * 4;
        dst[d..d + len * 4].copy_from_slice(&src[s..s + len * 4]);
    }
}

/// Un riquadro del poster: la pagina ingrandita e divisa su piu' fogli, con sovrapposizione per incollarla.
fn compose_poster(d: &Doc, pdf: &PdfDocument<'static>, page: usize, sheet: (f32, f32), rot: bool, st: &Settings, ppp: f32, apply_tone: bool, tile: (u32, u32)) -> Option<(usize, usize, Vec<u8>)> {
    let g = st.poster.max(2) as usize;
    let (sw, sh) = sheet;
    let ov = (st.poster_overlap as f32 / 25.4 * 72.0).clamp(0.0, sw.min(sh) / 4.0);
    let (tw, th) = (sw - ov, sh - ov); // parte di poster coperta da un foglio
    let (total_w, total_h) = (tw * g as f32 + ov, th * g as f32 + ov);
    let (pw, ph) = d.sizes[page];
    let s = (total_w / pw).min(total_h / ph) as f32; // il poster sta dentro il blocco di fogli
    let (poster_w, poster_h) = (pw * s, ph * s);
    let (ox, oy) = ((total_w - poster_w) / 2.0, (total_h - poster_h) / 2.0);
    let (x0, y0) = (tile.1 as f32 * tw, tile.0 as f32 * th); // riquadro di questo foglio nel blocco
    // risoluzione: 300 dpi, ridotta solo se l'intera pagina in memoria sarebbe troppo grande
    let lim = (24_000_000.0f32 / (poster_w * poster_h * ppp * ppp)).sqrt().min(1.0);
    let pp = (ppp * lim).max(0.4);
    let (bw, bh) = (((sw * pp) as usize).max(1), ((sh * pp) as usize).max(1));
    let mut buf = vec![255u8; bw * bh * 4];
    // parte di pagina visibile in questo riquadro (punti PDF, origine in alto a sinistra)
    let (px0, py0) = (((x0 - ox) / s).max(0.0), ((y0 - oy) / s).max(0.0));
    let (px1, py1) = (((x0 + sw - ox) / s).min(pw), ((y0 + sh - oy) / s).min(ph));
    if px1 > px0 && py1 > py0 {
        let (iw, ih, data) = render(pdf, page, ((poster_w * pp) as i32).max(8))?;
        let k = iw as f32 / pw; // pixel per punto dell'immagine resa
        let (sx, sy) = ((px0 * k) as i32, (py0 * k) as i32);
        let (cw, ch) = (((px1 - px0) * k) as i32, ((py1 - py0) * k) as i32);
        let (dx, dy) = (((px0 * s + ox - x0) * pp) as i32, ((py0 * s + oy - y0) * pp) as i32);
        blit_rect(&mut buf, bw, bh, &data, iw, ih, sx, sy, cw, ch, dx, dy);
    }
    if apply_tone { tone(&mut buf, st); }
    Some(if rot { rot90(bw, bh, &buf) } else { (bw, bh, buf) })
}

/// Legge i caratteri (con posizione) di una pagina dal livello di testo del PDF.
fn load_chars(doc: &PdfDocument, page: usize) -> Vec<TCh> {
    let mut v = vec![];
    let Ok(p) = doc.pages().get(page as u16) else { return v };
    let Ok(t) = p.text() else { return v };
    for ch in t.chars().iter() {
        let c = ch.unicode_char().unwrap_or('\0');
        let r = ch.loose_bounds().map(|b| [b.left().value, b.bottom().value, b.right().value, b.top().value]).unwrap_or([0.0; 4]);
        v.push(TCh { c, r });
    }
    v
}

/// Carattere piu' vicino al punto (x, y) in coordinate pagina PDF.
fn hit(chars: &[TCh], x: f32, y: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, c) in chars.iter().enumerate() {
        let [l, b, r, t] = c.r;
        if r - l < 0.01 || t - b < 0.01 { continue; }
        let dx = if x < l { l - x } else if x > r { x - r } else { 0.0 };
        let dy = if y < b { b - y } else if y > t { y - t } else { 0.0 };
        let d = dx * dx + dy * dy * 4.0; // privilegia la stessa riga
        if best.map_or(true, |(_, bd)| d < bd) { best = Some((i, d)); }
        if d == 0.0 { break; }
    }
    best.map(|(i, _)| i)
}

/// Colore / automatico / bianco e nero (scala di grigi, così le linee chiare restano visibili), chiaro-scuro (curva gamma: il bianco della carta resta bianco),
/// contrasto, regolazione dei colori (saturazione, solo con «Colori» e «Automatico») e inversione dei colori, valida anche per il bianco e nero.
fn tone(buf: &mut [u8], st: &Settings) {
    let bw = st.color == ColorMode::Bw;
    let sat = if bw { 0 } else { st.satur.clamp(-100, 100) }; // in bianco e nero i colori non ci sono: la regolazione non serve
    if !bw && st.bright == 0 && st.contrast == 0 && sat == 0 && !st.invert { return; }
    let gam = 2f32.powf(-(st.bright as f32) / 50.0); // >0 = piu' chiaro, <0 = piu' scuro
    let f = 1.0 + st.contrast as f32 / 100.0 * 0.8; // contrasto: -100 = piu' piatto, +100 = piu' deciso
    let lut: Vec<u8> = (0..256).map(|v| {
        let x = (v as f32 / 255.0).powf(gam);
        let c = ((x - 0.5) * f + 0.5).clamp(0.0, 1.0);
        (255.0 * c).round() as u8
    }).collect();
    let k = 1.0 + sat as f32 / 100.0; // colori: -100 = solo grigi, 0 = tinte del PDF, +100 = tinte piu' vive
    for p in buf.chunks_exact_mut(4) {
        let (mut r, mut g, mut b) = (lut[p[0] as usize], lut[p[1] as usize], lut[p[2] as usize]);
        if bw || k != 1.0 {
            let l = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32; // grigio equivalente del colore
            if bw {
                // bianco e nero = scala di grigi: niente soglia netta, altrimenti le linee sottili chiare (griglie, bordi, scansioni sbiadite) diventavano bianche e sparivano
                r = l.round().clamp(0.0, 255.0) as u8; g = r; b = r;
            } else { // la distanza dal grigio si allarga (>1) o si stringe (<1): a -100 resta solo il grigio
                r = (l + (r as f32 - l) * k).clamp(0.0, 255.0).round() as u8;
                g = (l + (g as f32 - l) * k).clamp(0.0, 255.0).round() as u8;
                b = (l + (b as f32 - l) * k).clamp(0.0, 255.0).round() as u8;
            }
        }
        if st.invert { p[0] = 255 - r; p[1] = 255 - g; p[2] = 255 - b; }
        else { p[0] = r; p[1] = g; p[2] = b; }
    }
}

// ---------- salvataggio in PDF ----------
/// Un foglio del PDF da salvare: immagine JPEG del foglio e dimensione della pagina in punti.
struct PdfPage { jpeg: Vec<u8>, w: u32, h: u32, pw: f32, ph: f32 }

/// Converte un foglio RGBA in JPEG (RGB) per il file PDF.
fn jpeg_rgb(rgba: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 { return Err("Foglio non valido per il PDF".into()); }
    let mut rgb = Vec::with_capacity(w * h * 3);
    for p in rgba.chunks_exact(4) { rgb.extend_from_slice(&p[..3]); }
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    enc.encode(&rgb, w as u32, h as u32, image::ExtendedColorType::Rgb8).map_err(|e| format!("Conversione dell'immagine non riuscita: {e}"))?;
    Ok(out)
}

/// Scrive un oggetto PDF (con eventuale stream) e ne ricorda l'offset per la tabella xref.
fn pdf_obj(out: &mut Vec<u8>, off: &mut [usize], id: usize, dict: &str, stream: Option<&[u8]>) {
    off[id] = out.len();
    out.extend_from_slice(format!("{id} 0 obj\n{dict}\n").as_bytes());
    if let Some(s) = stream {
        out.extend_from_slice(b"stream\n");
        out.extend_from_slice(s);
        out.extend_from_slice(b"\nendstream\n");
    }
    out.extend_from_slice(b"endobj\n");
}

/// Costruisce il file PDF: una pagina per ogni foglio, con l'immagine JPEG che riempie la pagina.
/// Non serve nessun driver o stampante virtuale: il PDF viene scritto direttamente dal programma.
fn build_pdf(pages: &[PdfPage]) -> Vec<u8> {
    let n = pages.len();
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut off = vec![0usize; 2 + 3 * n + 1]; // off[numero oggetto] = posizione nel file
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
    pdf_obj(&mut out, &mut off, 1, "<< /Type /Catalog /Pages 2 0 R >>", None);
    pdf_obj(&mut out, &mut off, 2, &format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")), None);
    for (i, p) in pages.iter().enumerate() {
        let (pg, ct, im) = (3 + 2 * i, 4 + 2 * i, 3 + 2 * n + i);
        let (pw, ph) = (p.pw.max(1.0), p.ph.max(1.0));
        pdf_obj(&mut out, &mut off, pg, &format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im0 {im} 0 R >> >> /Contents {ct} 0 R >>"), None);
        let content = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q");
        pdf_obj(&mut out, &mut off, ct, &format!("<< /Length {} >>", content.len()), Some(content.as_bytes()));
        let dict = format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", p.w, p.h, p.jpeg.len());
        pdf_obj(&mut out, &mut off, im, &dict, Some(&p.jpeg));
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", off.len()).as_bytes());
    for o in off.iter().skip(1) { out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()); }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", off.len()).as_bytes());
    out
}

/// Posizioni (indice di carattere) di tutte le occorrenze di `q` in `t`.
fn find_all(t: &[char], q: &[char]) -> Vec<usize> {
    let mut v = vec![];
    if q.is_empty() || t.len() < q.len() { return v; }
    for i in 0..=t.len() - q.len() { if t[i..i + q.len()] == *q { v.push(i); } }
    v
}

fn to_hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn from_hex(s: &str) -> Vec<u8> { (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect() }

fn confirm(title: &str, text: &str) -> bool {
    rfd::MessageDialog::new().set_title(title).set_description(text).set_buttons(rfd::MessageButtons::YesNo).set_level(rfd::MessageLevel::Warning).show() == rfd::MessageDialogResult::Yes
}

fn err(msg: &str) {
    rfd::MessageDialog::new().set_title("PDF Pro CP").set_description(msg).set_level(rfd::MessageLevel::Error).show();
}


// ---------- condivisione file (menu File > Condividi…) ----------
// Azioni oneste e senza nuove dipendenze: il file viene copiato negli appunti come
// file (si incolla con Ctrl+V / Cmd+V in WhatsApp, e-mail ecc.) e, per e-mail e
// WhatsApp, si apre il client/la pagina: nessun allegato automatico promesso,
// perché i client di posta e WhatsApp Web non lo garantiscono da un programma esterno.
// I percorsi viaggiano sempre come argomenti separati o variabile d'ambiente,
// mai interpolati in una riga di comando: nomi con spazi/apostrofi sono sicuri.
mod share {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    #[derive(Clone, Copy, PartialEq)]
    pub enum Act { CopyFile, Mail, WhatsApp, CopyPath, Reveal }

    fn msg(en: bool, it: &str, en_s: &str) -> String { if en { en_s.to_string() } else { it.to_string() } }

    /// Percent-encoding per URL (mailto, file://): lascia solo caratteri non riservati e '/'.
    fn pct_encode(s: &str, keep_slash: bool) -> String {
        let mut out = String::new();
        for b in s.bytes() {
            let ok = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') || (keep_slash && b == b'/');
            if ok { out.push(b as char); } else { out.push_str(&format!("%{b:02X}")); }
        }
        out
    }

    fn run_ok(cmd: &mut Command) -> Result<(), String> {
        match cmd.status() {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("comando terminato con {s}")),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Apre un URL con il programma predefinito del sistema (argomento separato, nessuna shell).
    fn open_url(url: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            run_ok(Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000))
        }
        #[cfg(target_os = "macos")]
        { run_ok(Command::new("open").arg(url)) }
        #[cfg(all(unix, not(target_os = "macos")))]
        { run_ok(Command::new("xdg-open").arg(url)) }
        #[cfg(not(any(windows, unix)))]
        { let _ = url; Err("sistema non supportato".into()) }
    }

    /// Copia il FILE negli appunti (come "Copia" in Esplora risorse/Finder):
    /// incollandolo in WhatsApp o in una e-mail viene allegato/inviato il file.
    fn copy_file(path: &Path, en: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // percorso in variabile d'ambiente: nessuna interpolazione nello script
            run_ok(Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", "Set-Clipboard -LiteralPath $env:PDFCP_SHARE_PATH"])
                .env("PDFCP_SHARE_PATH", path)
                .creation_flags(0x0800_0000))
                .map_err(|e| format!("{} ({e})", msg(en, "Copia del file non riuscita", "Could not copy the file")))
        }
        #[cfg(target_os = "macos")]
        {
            run_ok(Command::new("osascript")
                .args(["-e", "set the clipboard to (POSIX file (system attribute \"PDFCP_SHARE_PATH\"))"])
                .env("PDFCP_SHARE_PATH", path))
                .map_err(|e| format!("{} ({e})", msg(en, "Copia del file non riuscita", "Could not copy the file")))
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            use std::io::Write as _;
            let uri = format!("file://{}\r\n", pct_encode(&path.to_string_lossy(), true));
            // Wayland: wl-copy; X11: xclip. Entrambi con tipo text/uri-list (file, non testo).
            let tools: Vec<(&str, Vec<&str>)> = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                vec![("wl-copy", vec!["--type", "text/uri-list"]), ("xclip", vec!["-selection", "clipboard", "-t", "text/uri-list"])]
            } else {
                vec![("xclip", vec!["-selection", "clipboard", "-t", "text/uri-list"]), ("wl-copy", vec!["--type", "text/uri-list"])]
            };
            let mut last = String::new();
            for (tool, args) in tools {
                match Command::new(tool).args(&args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
                    Ok(mut child) => {
                        if let Some(mut sin) = child.stdin.take() { let _ = sin.write_all(uri.as_bytes()); }
                        match child.wait() {
                            Ok(s) if s.success() => return Ok(()),
                            Ok(s) => last = format!("{tool}: {s}"),
                            Err(e) => last = format!("{tool}: {e}"),
                        }
                    }
                    Err(e) => last = format!("{tool}: {e}"),
                }
            }
            Err(format!("{} ({last}). {}", msg(en, "Copia del file non riuscita", "Could not copy the file"),
                msg(en, "Su Linux serve xclip (X11) o wl-clipboard (Wayland).", "On Linux xclip (X11) or wl-clipboard (Wayland) is needed.")))
        }
        #[cfg(not(any(windows, unix)))]
        { let _ = (path, en); Err("sistema non supportato".into()) }
    }

    /// Mostra il file nella sua cartella (selezionato dove il sistema lo permette).
    fn reveal(path: &Path) -> Result<(), String> {
        #[cfg(windows)]
        {
            // explorer restituisce spesso codice 1 anche quando riesce: conta solo l'avvio
            Command::new("explorer").arg(format!("/select,\"{}\"", path.display()))
                .spawn().map(|_| ()).map_err(|e| e.to_string())
        }
        #[cfg(target_os = "macos")]
        { run_ok(Command::new("open").arg("-R").arg(path)) }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let dir: PathBuf = path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
            // FileManager1 (GNOME/KDE) seleziona il file; se manca, si apre la cartella
            let uri = format!("file://{}", pct_encode(&path.to_string_lossy(), true));
            let shown = Command::new("gdbus").args(["call", "--session", "--dest", "org.freedesktop.FileManager1",
                "--object-path", "/org/freedesktop/FileManager1", "--method", "org.freedesktop.FileManager1.ShowItems",
                &format!("[\"{uri}\"]"), ""])
                .stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
            if shown { Ok(()) } else { run_ok(Command::new("xdg-open").arg(dir)) }
        }
        #[cfg(not(any(windows, unix)))]
        { let _ = path; Err("sistema non supportato".into()) }
    }

    /// Esegue l'azione di condivisione e restituisce il messaggio da mostrare (toast).
    /// `note` = avviso extra già pronto (es. "copia con le modifiche" in PDF Pro CP).
    pub fn run(act: Act, path: &Path, note: &str, ctx: &eframe::egui::Context, en: bool) -> Result<String, String> {
        if !path.is_file() {
            return Err(msg(en, &format!("File non trovato: {}", path.display()), &format!("File not found: {}", path.display())));
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let paste = if cfg!(target_os = "macos") { "Cmd+V" } else { "Ctrl+V" };
        let extra = if note.is_empty() { String::new() } else { format!(" ({note})") };
        match act {
            Act::CopyFile => {
                copy_file(path, en)?;
                Ok(format!("{}: «{name}»{extra}. {} {paste} {}.",
                    msg(en, "File copiato", "File copied"),
                    msg(en, "Incollalo con", "Paste it with"),
                    msg(en, "in WhatsApp o in una e-mail", "in WhatsApp or an e-mail")))
            }
            Act::Mail => {
                let copied = copy_file(path, en).is_ok();
                let subject = pct_encode(&name, false);
                let body = pct_encode(&msg(en,
                    &format!("Ti invio il file «{name}». (Se non è allegato, incollalo con {paste}: è già copiato.)"),
                    &format!("Here is the file \"{name}\". (If it is not attached, paste it with {paste}: it is already copied.)")), false);
                open_url(&format!("mailto:?subject={subject}&body={body}"))
                    .map_err(|e| format!("{} ({e})", msg(en, "Non riesco ad aprire il programma di posta", "Could not open the mail program")))?;
                Ok(if copied {
                    format!("{}: «{name}»{extra}. {} {paste} {}.",
                        msg(en, "Posta aperta e file copiato", "Mail opened and file copied"),
                        msg(en, "Incollalo nella e-mail con", "Paste it into the e-mail with"),
                        msg(en, "per allegarlo", "to attach it"))
                } else {
                    format!("{}: «{name}»{extra}. {}",
                        msg(en, "Posta aperta", "Mail opened"),
                        msg(en, "Allega il file a mano: la copia negli appunti non è riuscita.", "Attach the file by hand: copying it to the clipboard failed."))
                })
            }
            Act::WhatsApp => {
                let copied = copy_file(path, en).is_ok();
                open_url("https://web.whatsapp.com/")
                    .map_err(|e| format!("{} ({e})", msg(en, "Non riesco ad aprire WhatsApp Web", "Could not open WhatsApp Web")))?;
                Ok(if copied {
                    format!("{}: «{name}»{extra}. {} {paste} {}.",
                        msg(en, "WhatsApp Web aperto e file copiato", "WhatsApp Web opened and file copied"),
                        msg(en, "Apri la chat e incolla con", "Open the chat and paste with"),
                        msg(en, "per inviarlo", "to send it"))
                } else {
                    format!("{}: «{name}»{extra}. {}",
                        msg(en, "WhatsApp Web aperto", "WhatsApp Web opened"),
                        msg(en, "Allega il file a mano: la copia negli appunti non è riuscita.", "Attach the file by hand: copying it to the clipboard failed."))
                })
            }
            Act::CopyPath => {
                ctx.copy_text(path.to_string_lossy().to_string());
                Ok(format!("{}: {}", msg(en, "Percorso copiato", "Path copied"), path.display()))
            }
            Act::Reveal => {
                reveal(path).map_err(|e| format!("{} ({e})", msg(en, "Non riesco ad aprire la cartella", "Could not open the folder")))?;
                Ok(format!("{}: «{name}»{extra}", msg(en, "Cartella aperta", "Folder opened")))
            }
        }
    }
}

// ---------- controllo aggiornamenti ----------
/// Esito del controllo aggiornamenti fatto dal pulsante nella finestra Info.
#[derive(Clone, PartialEq)]
enum Upd { None, Wait, Ver(String), Err(String) }

/// Esito del download diretto dell'installer (pulsante nella finestra Info).
#[derive(Clone, PartialEq)]
enum Inst { None, Wait, Err(String) }

fn version_tuple(v: &str) -> (u32, u32, u32) {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|x| x.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u32>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// Ultima versione pubblicata su GitHub (usa curl.exe, presente in Windows 10/11; nessuna finestra).
fn latest_version() -> Result<String, String> {
    const API: &str = "https://api.github.com/repos/gsepp86/Pdf-Pro-CP/releases/latest";
    let mut c = std::process::Command::new("curl");
    c.args(["-sSL", "--max-time", "20", "-H", "User-Agent: PDFProCP", "-H", "Accept: application/vnd.github+json", API]);
    no_window(&mut c); // nessun lampo di console
    let out = c.output().map_err(|_| "Controllo non riuscito: curl non disponibile".to_string())?;
    if !out.status.success() { return Err("Controllo non riuscito (sei collegato a internet?)".into()); }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Risposta non valida".to_string())?;
    let tag = v.get("tag_name").and_then(|t| t.as_str()).ok_or("Nessuna versione pubblicata")?;
    Ok(tag.trim().trim_start_matches('v').to_string())
}

/// Evita il lampo della finestra di console quando si esegue curl (solo Windows).
fn no_window(c: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    { let _ = c; }
}

/// Link dell'installer (.exe) allegato all'ultima release di GitHub.
fn latest_installer() -> Result<(String, String), String> {
    const API: &str = "https://api.github.com/repos/gsepp86/Pdf-Pro-CP/releases/latest";
    let mut c = std::process::Command::new("curl");
    c.args(["-sSL", "--max-time", "30", "-H", "User-Agent: PDFProCP", "-H", "Accept: application/vnd.github+json", API]);
    no_window(&mut c);
    let out = c.output().map_err(|_| "Download non riuscito: curl non disponibile".to_string())?;
    if !out.status.success() { return Err("Download non riuscito (sei collegato a internet?)".into()); }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Nessuna versione pubblicata".to_string())?;
    let ver = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").trim().trim_start_matches('v').to_string();
    if ver.is_empty() { return Err("Nessuna versione pubblicata".into()); }
    let url = v.get("assets").and_then(|a| a.as_array()).and_then(|list| list.iter().find_map(|a| {
        let name = a.get("name").and_then(|n| n.as_str())?;
        if name.starts_with("PDFProCP_Setup") && name.ends_with(".exe") {
            a.get("browser_download_url").and_then(|u| u.as_str()).map(|u| u.to_string())
        } else { None }
    }));
    match url {
        Some(u) => Ok((ver, u)),
        None => Err(format!("La versione {ver} non ha l'installer allegato")),
    }
}

/// Scarica l'installer dell'ultima versione e lo avvia; restituisce la versione.
fn download_and_run() -> Result<String, String> {
    let (ver, url) = latest_installer()?;
    let path = std::env::temp_dir().join(format!("PDFProCP_Setup_{ver}.exe"));
    let mut c = std::process::Command::new("curl");
    c.args(["-sSL", "--max-time", "600", "-o"]).arg(&path).arg(&url);
    no_window(&mut c);
    let out = c.output().map_err(|_| "Download non riuscito: curl non disponibile".to_string())?;
    if !out.status.success() { return Err("Download dell'installer non riuscito (sei collegato a internet?)".into()); }
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) < 100_000 { return Err("Il file scaricato non è valido".into()); }
    std::process::Command::new(&path).spawn().map_err(|_| "Impossibile avviare l'installer".to_string())?;
    Ok(ver)
}

// ---------- spooler Windows (GDI) ----------
#[cfg(windows)]
mod spool {
    use windows::{core::{w, PCWSTR}, Win32::Foundation::HANDLE, Win32::Graphics::Gdi::*, Win32::Graphics::Printing::{ClosePrinter, DocumentPropertiesW, GetPrinterW, OpenPrinterW, PRINTER_INFO_8W, PRINTER_INFO_9W}, Win32::Storage::Xps::*, Win32::UI::WindowsAndMessaging::GetForegroundWindow};
    pub struct Job { dc: HDC, aborted: bool }

    /// Crea il contesto di stampa, applicando (se presenti) le impostazioni del driver (DEVMODE).
    unsafe fn make_dc(printer: &str, devmode: Option<&[u8]>) -> HDC {
        let p: Vec<u16> = printer.encode_utf16().chain([0]).collect();
        let mut al: Vec<u64> = Vec::new(); // copia allineata del DEVMODE
        let dm: Option<*const DEVMODEW> = match devmode {
            Some(d) if d.len() >= std::mem::size_of::<DEVMODEW>() => {
                al = vec![0u64; (d.len() + 7) / 8];
                std::ptr::copy_nonoverlapping(d.as_ptr(), al.as_mut_ptr() as *mut u8, d.len());
                Some(al.as_ptr() as *const DEVMODEW)
            }
            _ => None,
        };
        let dc = CreateDCW(w!("WINSPOOL"), PCWSTR(p.as_ptr()), PCWSTR::null(), dm);
        drop(al);
        dc
    }

    /// Finestra "Proprieta'" del driver (fronte/retro, vassoio, qualita', colore...). Some(DEVMODE) se l'utente preme OK.
    pub fn driver_dialog(printer: &str, current: Option<&[u8]>) -> Option<Vec<u8>> {
        unsafe {
            let name: Vec<u16> = printer.encode_utf16().chain([0]).collect();
            let pn = PCWSTR(name.as_ptr());
            let mut h = HANDLE::default();
            OpenPrinterW(pn, &mut h, None).ok()?;
            let hwnd = GetForegroundWindow();
            let size = DocumentPropertiesW(hwnd, h, pn, None, None, 0);
            let mut out = None;
            if size > 0 {
                let mut buf = vec![0u64; (size as usize + 7) / 8];
                let dm = buf.as_mut_ptr() as *mut DEVMODEW;
                let mut mode = 4u32 | 2u32; // DM_IN_PROMPT | DM_OUT_BUFFER
                let mut input: Option<*const DEVMODEW> = None;
                if let Some(c) = current {
                    if c.len() == size as usize {
                        std::ptr::copy_nonoverlapping(c.as_ptr(), buf.as_mut_ptr() as *mut u8, c.len());
                        mode |= 8; // DM_IN_BUFFER: riparte dalle impostazioni attuali
                        input = Some(dm as *const DEVMODEW);
                    }
                }
                if DocumentPropertiesW(hwnd, h, pn, Some(dm), input, mode) == 1 { // IDOK
                    out = Some(std::slice::from_raw_parts(buf.as_ptr() as *const u8, size as usize).to_vec());
                }
            }
            let _ = ClosePrinter(h);
            out
        }
    }

    /// Preferenze predefinite del driver lette dal DEVMODE: colore, fronte/retro, orientamento, copie.
    #[derive(Clone, Copy, Default)]
    pub struct DriverPrefs { pub mono: bool, pub duplex: u8, pub landscape: bool, pub copies: u32 }

    /// DEVMODE salvato da Windows per la stampante: prima quello dell'utente (livello 9), poi quello globale
    /// (livello 8). È qui che il driver mette fronte/retro e orientamento scelti in «Preferenze stampa»: senza
    /// leggerlo le impostazioni fatte nel driver fuori dal programma non arrivavano mai all'applicazione.
    pub fn user_devmode(printer: &str) -> Option<Vec<u8>> {
        unsafe {
            let name: Vec<u16> = printer.encode_utf16().chain([0]).collect();
            let pn = PCWSTR(name.as_ptr());
            let mut h = HANDLE::default();
            if OpenPrinterW(pn, &mut h, None).is_err() { return None; }
            let mut out = None;
            for level in [9u32, 8u32] {
                let mut need = 0u32;
                let _ = GetPrinterW(h, level, None, &mut need);
                if need == 0 { continue; }
                let mut buf = vec![0u64; (need as usize + 7) / 8];
                let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, need as usize);
                if GetPrinterW(h, level, Some(bytes), &mut need).is_err() { continue; }
                let ptr = if level == 9 {
                    (*(buf.as_ptr() as *const PRINTER_INFO_9W)).pDevMode
                } else {
                    (*(buf.as_ptr() as *const PRINTER_INFO_8W)).pDevMode
                };
                if ptr.is_null() { continue; }
                let dm = &*ptr;
                let size = dm.dmSize as usize + dm.dmDriverExtra as usize;
                let off = ptr as usize - buf.as_ptr() as usize;
                if size >= std::mem::size_of::<DEVMODEW>() && off + size <= need as usize {
                    out = Some(std::slice::from_raw_parts(ptr as *const u8, size).to_vec());
                    break;
                }
            }
            let _ = ClosePrinter(h);
            out
        }
    }

    unsafe fn parse_devmode(dm: *const DEVMODEW) -> DriverPrefs {
        let d = &*dm;
        let mut p = DriverPrefs { copies: 1, ..Default::default() };
        let f = d.dmFields.0;
        if f & 0x0800 != 0 { p.mono = d.dmColor.0 == 1; }                     // DM_COLOR, DMCOLOR_MONOCHROME = 1, DMCOLOR_COLOR = 2
        // 1 = solo fronte, 2 = verticale, 3 = orizzontale. Molti driver non mettono DM_DUPLEX tra i campi validi
        // ma valorizzano lo stesso dmDuplex: si legge quindi il valore quando è uno di quelli previsti.
        if (1..=3).contains(&d.dmDuplex.0) { p.duplex = d.dmDuplex.0 as u8; }
        if f & 0x0001 != 0 { p.landscape = d.Anonymous1.Anonymous1.dmOrientation == 2; } // DM_ORIENTATION, DMORIENT_LANDSCAPE
        if f & 0x0100 != 0 && d.Anonymous1.Anonymous1.dmCopies > 0 { p.copies = d.Anonymous1.Anonymous1.dmCopies as u32; } // DM_COPIES
        p
    }

    /// Legge le preferenze del driver: quelle salvate nel DEVMODE indicato oppure quelle predefinite della stampante.
    pub fn driver_prefs(printer: &str, devmode: Option<&[u8]>) -> Option<DriverPrefs> {
        unsafe {
            const DM_OUT_BUFFER: u32 = 2;
            let name: Vec<u16> = printer.encode_utf16().chain([0]).collect();
            let pn = PCWSTR(name.as_ptr());
            let mut h = HANDLE::default();
            OpenPrinterW(pn, &mut h, None).ok()?;
            let mut out = None;
            match devmode {
                Some(d) if d.len() >= std::mem::size_of::<DEVMODEW>() => {
                    let mut buf = vec![0u64; (d.len() + 7) / 8];
                    std::ptr::copy_nonoverlapping(d.as_ptr(), buf.as_mut_ptr() as *mut u8, d.len());
                    out = Some(parse_devmode(buf.as_ptr() as *const DEVMODEW));
                }
                _ => {
                    // prima le impostazioni salvate da Windows per questa stampante (fronte/retro, orientamento…)
                    if let Some(d) = user_devmode(printer) {
                        let mut buf = vec![0u64; (d.len() + 7) / 8];
                        std::ptr::copy_nonoverlapping(d.as_ptr(), buf.as_mut_ptr() as *mut u8, d.len());
                        out = Some(parse_devmode(buf.as_ptr() as *const DEVMODEW));
                    }
                    if out.is_none() {
                        let size = DocumentPropertiesW(GetForegroundWindow(), h, pn, None, None, 0);
                        if size > 0 {
                            let mut buf = vec![0u64; (size as usize + 7) / 8];
                            let dm = buf.as_mut_ptr() as *mut DEVMODEW;
                            if DocumentPropertiesW(GetForegroundWindow(), h, pn, Some(dm), None, DM_OUT_BUFFER) == 1 {
                                out = Some(parse_devmode(dm as *const DEVMODEW));
                            }
                        }
                    }
                }
            }
            let _ = ClosePrinter(h);
            out
        }
    }

    /// DEVMODE da usare per la stampa: quello scelto nel driver (se c'e') con il fronte/retro impostato
    /// nella finestra di stampa. `duplex`: 0 = lascia l'impostazione del driver, 2 = verticale, 3 = orizzontale.
    pub fn print_devmode(printer: &str, devmode: Option<&[u8]>, duplex: u32) -> Option<Vec<u8>> {
        let mut out = match devmode {
            Some(d) if d.len() >= std::mem::size_of::<DEVMODEW>() => Some(d.to_vec()),
            // nessuna impostazione salvata dal programma: si parte da quelle salvate da Windows per la stampante,
            // così fronte/retro e orientamento scelti nel driver valgono anche per «Stampa subito» e «Fronte»
            _ => user_devmode(printer),
        };
        if duplex == 0 { return out; }
        unsafe {
            if out.is_none() { // nessuna impostazione del driver salvata: si parte dalle predefinite
                const DM_OUT_BUFFER: u32 = 2;
                let name: Vec<u16> = printer.encode_utf16().chain([0]).collect();
                let pn = PCWSTR(name.as_ptr());
                let mut h = HANDLE::default();
                if OpenPrinterW(pn, &mut h, None).is_err() { return None; }
                let size = DocumentPropertiesW(GetForegroundWindow(), h, pn, None, None, 0);
                if size > 0 {
                    let mut buf = vec![0u64; (size as usize + 7) / 8];
                    let dm = buf.as_mut_ptr() as *mut DEVMODEW;
                    if DocumentPropertiesW(GetForegroundWindow(), h, pn, Some(dm), None, DM_OUT_BUFFER) == 1 {
                        out = Some(std::slice::from_raw_parts(buf.as_ptr() as *const u8, size as usize).to_vec());
                    }
                }
                let _ = ClosePrinter(h);
            }
            if let Some(v) = out.as_mut() {
                let d = &mut *(v.as_mut_ptr() as *mut DEVMODEW);
                d.dmDuplex.0 = duplex as i16;
                d.dmFields.0 |= 0x1000; // DM_DUPLEX
            }
        }
        out
    }

    /// Dimensione fisica della carta (punti) con le impostazioni correnti del driver.
    pub fn paper_pts(printer: &str, devmode: Option<&[u8]>) -> Option<(f32, f32)> {
        unsafe {
            let dc = make_dc(printer, devmode);
            if dc.is_invalid() { return None; }
            let (dx, dy) = (GetDeviceCaps(dc, LOGPIXELSX) as f32, GetDeviceCaps(dc, LOGPIXELSY) as f32);
            let r = (GetDeviceCaps(dc, PHYSICALWIDTH) as f32 / dx * 72.0, GetDeviceCaps(dc, PHYSICALHEIGHT) as f32 / dy * 72.0);
            let _ = DeleteDC(dc);
            if r.0 > 50.0 && r.1 > 50.0 { Some(r) } else { None }
        }
    }

    impl Job {
        pub fn new(printer: &str, name: &str, devmode: Option<&[u8]>) -> Result<Job, String> {
            unsafe {
                let dc = make_dc(printer, devmode);
                if dc.is_invalid() { return Err(format!("Impossibile aprire la stampante «{printer}»")); }
                let n: Vec<u16> = name.encode_utf16().chain([0]).collect();
                let di = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(n.as_ptr()), ..Default::default() };
                if StartDocW(dc, &di) <= 0 { let _ = DeleteDC(dc); return Err("Avvio del lavoro di stampa non riuscito".into()); }
                Ok(Job { dc, aborted: false })
            }
        }
        /// Area stampabile in punti e risoluzione (dpi).
        pub fn area(&self) -> (f32, f32, f32) {
            unsafe {
                let d = GetDeviceCaps(self.dc, LOGPIXELSX) as f32;
                (GetDeviceCaps(self.dc, HORZRES) as f32 / d * 72.0, GetDeviceCaps(self.dc, VERTRES) as f32 / d * 72.0, d)
            }
        }
        /// Annulla il lavoro: non viene mandato alla stampante.
        pub fn abort(&mut self) { if !self.aborted { self.aborted = true; unsafe { AbortDoc(self.dc); } } }
        pub fn page(&self, bgra: &[u8], w: i32, h: i32, x: i32, y: i32, dw: i32, dh: i32) {
            unsafe {
                StartPage(self.dc);
                let mut bi = BITMAPINFO::default();
                bi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: 0, ..Default::default() };
                StretchDIBits(self.dc, x, y, dw, dh, 0, 0, w, h, Some(bgra.as_ptr() as *const _), &bi, DIB_RGB_COLORS, SRCCOPY);
                EndPage(self.dc);
            }
        }
    }
    impl Drop for Job { fn drop(&mut self) { unsafe { if !self.aborted { EndDoc(self.dc); } let _ = DeleteDC(self.dc); } } }
}
#[cfg(not(windows))]
mod spool {
    pub struct Job;
    impl Job {
        pub fn new(_: &str, _: &str, _: Option<&[u8]>) -> Result<Job, String> { Err("La stampa e' disponibile solo su Windows".into()) }
        pub fn area(&self) -> (f32, f32, f32) { (595.0, 842.0, 72.0) }
        pub fn abort(&mut self) {}
        pub fn page(&self, _: &[u8], _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) {}
    }
    pub fn driver_dialog(_: &str, _: Option<&[u8]>) -> Option<Vec<u8>> { None }
    pub fn paper_pts(_: &str, _: Option<&[u8]>) -> Option<(f32, f32)> { None }
    #[derive(Clone, Copy, Default)]
    pub struct DriverPrefs { pub mono: bool, pub duplex: u8, pub landscape: bool, pub copies: u32 }
    pub fn driver_prefs(_: &str, _: Option<&[u8]>) -> Option<DriverPrefs> { None }
    pub fn print_devmode(_: &str, _: Option<&[u8]>, _: u32) -> Option<Vec<u8>> { None }
}

/// Scrive una modifica come annotazione PDF standard nella pagina della copia.
/// Nota: PdfRect::new_from_values prende (basso, sinistra, alto, destra).
/// Copre e riscrive SOLO la parte cambiata della riga, con un carattere simile
/// all'originale (grassetto, corsivo, con grazie o a larghezza fissa).
fn replace_changed_span(page: &mut pdfium_render::prelude::PdfPage, doc: &PdfDocument, fonts: &[PdfFontToken; 12], e: &Edit, original: &str, text: &str) -> Result<(), String> {
    let fail = |x: PdfiumError| format!("{x}");
    let oc: Vec<char> = original.chars().collect();
    let nc: Vec<char> = text.chars().collect();
    let mut pre = 0;
    while pre < oc.len().min(nc.len()) && oc[pre] == nc[pre] { pre += 1; }
    let mut suf = 0;
    while suf < (oc.len() - pre).min(nc.len() - pre) && oc[oc.len() - 1 - suf] == nc[nc.len() - 1 - suf] { suf += 1; }
    let mid: String = nc[pre..nc.len() - suf].iter().collect();
    // caratteri della riga con le loro posizioni
    let bounds = PdfRect::new_from_values(e.rect[1] - 2.0, e.rect[0] - 2.0, e.rect[3] + 2.0, e.rect[2] + 2.0);
    let mut items: Vec<(char, [f32; 4])> = {
        let page_text = page.text().map_err(fail)?;
        let chars = page_text.chars_inside_rect(bounds).map_err(fail)?;
        chars.iter().map(|ch| {
            (ch.unicode_char().unwrap_or(' '), ch.loose_bounds().map(|b| [b.left().value, b.bottom().value, b.right().value, b.top().value]).unwrap_or([0.0; 4]))
        }).filter(|(_, r)| r[2] - r[0] > 0.01).collect()
    };
    items.sort_by(|a, b| a.1[0].partial_cmp(&b.1[0]).unwrap_or(std::cmp::Ordering::Equal));
    let joined: String = items.iter().map(|x| x.0).collect();
    // allinea original nella riga (tollerando spazi doppi/mancanti)
    let norm = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    if norm(&joined) != norm(original) && !norm(&joined).contains(&norm(original)) { return Err("riga non allineata".into()); }
    let pos_of = |idx: usize, items: &[(char, [f32; 4])]| -> Option<(f32, f32)> {
        // posizione x del carattere numero idx di original (contando solo non-spazi se serve)
        let mut count = 0usize;
        for (c, r) in items {
            if count == idx { return Some((r[0], r[2])); }
            count += 1;
            let _ = c;
        }
        items.last().map(|(_, r)| (r[2], r[2]))
    };
    let (x0, _) = pos_of(pre, &items).ok_or("inizio")?;
    let x1 = if suf > 0 { pos_of(oc.len() - suf, &items).map(|v| v.0).unwrap_or(e.rect[2]) } else { e.rect[2] };
    // stile dal carattere originale sotto la parte cambiata
    let cx = (x0 + x1.max(x0 + 1.0)) / 2.0;
    let cy = (e.rect[1] + e.rect[3]) / 2.0;
    let mut style = 0usize;
    let mut size = e.size.min((e.rect[3] - e.rect[1]) * 0.78);
    let mut best_area = 0.0f32;
    for obj in page.objects().iter() {
        if let Some(t) = obj.as_text_object() {
            if let Ok(b) = t.bounds() {
                let ow = (b.right().value.min(x1.max(x0 + 1.0)) - b.left().value.max(x0)).max(0.0);
                let oh = (b.top().value.min(e.rect[3]) - b.bottom().value.max(e.rect[1])).max(0.0);
                let area = ow * oh;
                let _ = (cx, cy);
                if area > best_area {
                    best_area = area;
                    let f = t.font();
                    let name = format!("{} {}", f.name(), f.family()).to_lowercase();
                    let bold = ["bold", "black", "semibold", "demi", "heavy", "extrabold", "-bd", "bdmt"].iter().any(|k| name.contains(k))
                        || f.is_bold_reenforced()
                        || matches!(f.weight(), Ok(PdfFontWeight::Weight600) | Ok(PdfFontWeight::Weight700Bold) | Ok(PdfFontWeight::Weight800) | Ok(PdfFontWeight::Weight900));
                    let italic = name.contains("italic") || name.contains("oblique") || f.is_italic();
                    let base = if f.is_fixed_pitch() || name.contains("courier") || name.contains("mono") { 8 }
                        else if f.is_serif() || name.contains("times") || name.contains("georgia") || name.contains("garamond") { 4 } else { 0 };
                    style = base + if bold && italic { 3 } else if bold { 1 } else if italic { 2 } else { 0 };
                    size = t.scaled_font_size().value.min((e.rect[3] - e.rect[1]) * 0.78).max(5.0);
                }
            }
        }
    }
    let cover = PdfRect::new_from_values(e.rect[1] - 1.5, x0 - 1.0, e.rect[3] + 1.5, x1 + 1.0);
    let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
    a.set_bounds(cover).map_err(fail)?;
    a.objects_mut().create_path_object_rect(cover, None, None, Some(PdfColor::new(255, 255, 255, 255))).map_err(fail)?;
    if !mid.trim().is_empty() {
        let gap = (x1 - x0).max(10.0);
        let est = mid.chars().count() as f32 * size * 0.52;
        let sz = if suf > 0 && est > gap { (size * gap / est).max(5.0) } else { size };
        let mut obj = PdfPageTextObject::new(doc, &mid, fonts[style], PdfPoints::new(sz)).map_err(fail)?;
        obj.set_fill_color(PdfColor::new(e.color[0], e.color[1], e.color[2], 255)).map_err(fail)?;
        obj.translate(PdfPoints::new(x0), PdfPoints::new(e.rect[1] + (e.rect[3] - e.rect[1] - sz) * 0.22)).map_err(fail)?;
        a.objects_mut().add_text_object(obj).map_err(fail)?;
    }
    a.set_is_printed(true).map_err(fail)?;
    let _ = a.set_contents(text);
    let _ = a.set_creator("PDF Pro CP");
    Ok(())
}
fn edit_fonts(doc: &mut PdfDocument) -> [PdfFontToken; 12] {
    let f = doc.fonts_mut();
    [f.helvetica(), f.helvetica_bold(), f.helvetica_oblique(), f.helvetica_bold_oblique(),
     f.times_roman(), f.times_bold(), f.times_italic(), f.times_bold_italic(),
     f.courier(), f.courier_bold(), f.courier_oblique(), f.courier_bold_oblique()]
}

/// La sostituzione diretta dentro l'oggetto PDF (set_text) riscrive il testo
/// nel carattere incorporato nel documento, che di solito contiene SOLO le
/// lettere gia' usate (font "subset"): un carattere nuovo non ha il suo segno
/// e PDFium lo disegna come quadratino o lettera sbagliata, pur rispondendo Ok.
/// Quindi la via diretta si usa solo se ogni carattere del nuovo testo esiste
/// gia' nel testo dell'oggetto; altrimenti si passa alla copertura e
/// riscrittura della sola parte cambiata (replace_changed_span).
fn can_set_text_in_place(cur: &str, text: &str) -> bool {
    text.chars().all(|c| cur.contains(c))
}
fn apply_edit_annotation(page: &mut pdfium_render::prelude::PdfPage, doc: &PdfDocument, fonts: [PdfFontToken; 12], e: &Edit) -> Result<(), String> {
    let font = fonts[0];
    let col = PdfColor::new(e.color[0], e.color[1], e.color[2], 255);
    let bounds = PdfRect::new_from_values(e.rect[1], e.rect[0], e.rect[3], e.rect[2]);
    let fail = |x: PdfiumError| format!("Scrittura della modifica non riuscita: {x}");
    match &e.kind {
        EditKind::Text(txt) => {
            // Timbro con oggetti di testo veri: dimensione e colore restano quelli scelti
            // (con l'annotazione FreeText PDFium imponeva riquadro e testo neri).
            let width = (e.rect[2] - e.rect[0]).max(20.0);
            let cpl = ((width / (e.size * 0.52)) as usize).max(8);
            let mut lines: Vec<String> = Vec::new();
            for raw in txt.lines() {
                let mut cur = String::new();
                for word in raw.split_whitespace() {
                    if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > cpl {
                        lines.push(std::mem::take(&mut cur));
                    }
                    if !cur.is_empty() { cur.push(' '); }
                    cur.push_str(word);
                }
                lines.push(cur);
            }
            if lines.is_empty() { lines.push(String::new()); }
            let height = lines.len() as f32 * e.size * 1.3;
            let b = PdfRect::new_from_values(e.rect[3] - height, e.rect[0], e.rect[3], e.rect[2]);
            let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
            a.set_bounds(b).map_err(fail)?;
            for (k, line) in lines.iter().enumerate() {
                if line.is_empty() { continue; }
                let y = e.rect[3] - e.size - k as f32 * e.size * 1.3;
                let mut obj = PdfPageTextObject::new(doc, line, font, PdfPoints::new(e.size)).map_err(fail)?;
                obj.set_fill_color(col).map_err(fail)?;
                obj.translate(PdfPoints::new(e.rect[0]), PdfPoints::new(y)).map_err(fail)?;
                a.objects_mut().add_text_object(obj).map_err(fail)?;
            }
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_contents(txt);
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Replace { original, text } => {
            // Prima si prova a sostituire il testo vero nell'oggetto PDF della riga
            // (cosi' il vecchio testo sparisce anche da ricerca e copia).
            let mut done = false;
            {
                if let Ok(page_text) = page.text() {
                    for mut obj in page.objects().iter() {
                        let (cur, covers) = match obj.as_text_object() {
                            Some(t) => {
                                let cur = page_text.for_object(t);
                                let covers = t.bounds().map(|b| {
                                    let (l, bo, r, to) = (b.left().value, b.bottom().value, b.right().value, b.top().value);
                                    let ow = (r.min(e.rect[2]) - l.max(e.rect[0])).max(0.0);
                                    let oh = (to.min(e.rect[3]) - bo.max(e.rect[1])).max(0.0);
                                    ow * oh > 0.5 * (e.rect[2] - e.rect[0]).max(1.0) * (e.rect[3] - e.rect[1]).max(1.0)
                                }).unwrap_or(false);
                                (cur, covers)
                            }
                            None => continue,
                        };
                        if covers && cur.contains(original.as_str()) && can_set_text_in_place(&cur, text) {
                            if let Some(t) = obj.as_text_object_mut() {
                                if t.set_text(cur.replacen(original.as_str(), text.as_str(), 1)).is_ok() { done = true; }
                            }
                            if done { break; }
                        }
                    }
                }
            }
            if done {
                page.regenerate_content().map_err(fail)?;
            } else if replace_changed_span(page, doc, &fonts, e, original, text).is_ok() {
                // Solo la parte cambiata e' stata coperta e riscritta con carattere
                // simile (grassetto/corsivo/serif): il resto della riga resta originale.
            } else {
                // Riga spezzata in piu' oggetti o font particolare: si copre il vecchio
                // testo e si scrive il nuovo sopra, nella stessa posizione e dimensione.
                let cover = PdfRect::new_from_values(e.rect[1] - 1.5, e.rect[0] - 1.5, e.rect[3] + 1.5, e.rect[2] + 1.5);
                let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
                a.set_bounds(cover).map_err(fail)?;
                a.objects_mut().create_path_object_rect(cover, None, None, Some(PdfColor::new(255, 255, 255, 255))).map_err(fail)?;
                let width = (e.rect[2] - e.rect[0]).max(20.0);
                let est = text.chars().count() as f32 * e.size * 0.52;
                let size = if est > width { (e.size * width / est).max(5.0) } else { e.size };
                let mut obj = PdfPageTextObject::new(doc, text, font, PdfPoints::new(size)).map_err(fail)?;
                obj.set_fill_color(col).map_err(fail)?;
                obj.translate(PdfPoints::new(e.rect[0]), PdfPoints::new(e.rect[1] + (e.size - size) * 0.5)).map_err(fail)?;
                a.objects_mut().add_text_object(obj).map_err(fail)?;
                a.set_is_printed(true).map_err(fail)?;
                let _ = a.set_contents(text.as_str());
                let _ = a.set_creator("PDF Pro CP");
            }
        }
        EditKind::ReplacePara { text } => {
            // Paragrafo riscritto come casella di testo: si copre il vecchio e si scrive
            // il nuovo a capo automatico dentro lo stesso rettangolo.
            let cover = PdfRect::new_from_values(e.rect[1] - 2.0, e.rect[0] - 2.0, e.rect[3] + 2.0, e.rect[2] + 2.0);
            let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
            a.set_bounds(cover).map_err(fail)?;
            a.objects_mut().create_path_object_rect(cover, None, None, Some(PdfColor::new(255, 255, 255, 255))).map_err(fail)?;
            let width = (e.rect[2] - e.rect[0]).max(20.0);
            let cpl = ((width / (e.size * 0.52)) as usize).max(8);
            let mut lines: Vec<String> = Vec::new();
            for raw in text.lines() {
                let mut cur = String::new();
                for word in raw.split_whitespace() {
                    if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > cpl { lines.push(std::mem::take(&mut cur)); }
                    if !cur.is_empty() { cur.push(' '); }
                    cur.push_str(word);
                }
                lines.push(cur);
            }
            for (k, line) in lines.iter().enumerate() {
                if line.is_empty() { continue; }
                let y = e.rect[3] - e.size - k as f32 * e.size * 1.3;
                if y < e.rect[1] - e.size { break; }
                let mut obj = PdfPageTextObject::new(doc, line, font, PdfPoints::new(e.size)).map_err(fail)?;
                obj.set_fill_color(col).map_err(fail)?;
                obj.translate(PdfPoints::new(e.rect[0]), PdfPoints::new(y)).map_err(fail)?;
                a.objects_mut().add_text_object(obj).map_err(fail)?;
            }
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_contents(text.as_str());
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Stamp(txt) => {
            let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
            a.set_bounds(bounds).map_err(fail)?;
            a.objects_mut().create_path_object_rect(bounds, Some(col), Some(PdfPoints::new(2.5)), None).map_err(fail)?;
            let inner = PdfRect::new_from_values(e.rect[1] + 4.0, e.rect[0] + 4.0, e.rect[3] - 4.0, e.rect[2] - 4.0);
            a.objects_mut().create_path_object_rect(inner, Some(col), Some(PdfPoints::new(1.0)), None).map_err(fail)?;
            let w = (e.rect[2] - e.rect[0]).max(20.0);
            let size = ((w - 16.0) / (txt.chars().count().max(1) as f32 * 0.62)).clamp(8.0, 34.0);
            let tw = txt.chars().count() as f32 * size * 0.62;
            let x = e.rect[0] + ((w - tw) / 2.0).max(6.0);
            let y = (e.rect[1] + e.rect[3]) / 2.0 - size * 0.36;
            let mut obj = PdfPageTextObject::new(doc, txt, font, PdfPoints::new(size)).map_err(fail)?;
            obj.set_fill_color(col).map_err(fail)?;
            obj.translate(PdfPoints::new(x), PdfPoints::new(y)).map_err(fail)?;
            a.objects_mut().add_text_object(obj).map_err(fail)?;
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_contents(txt.as_str());
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Sign(strokes) => {
            let mut a = page.annotations_mut().create_ink_annotation().map_err(fail)?;
            a.set_bounds(bounds).map_err(fail)?;
            a.set_stroke_color(col).map_err(fail)?;
            let (w, h) = (e.rect[2] - e.rect[0], e.rect[3] - e.rect[1]);
            for stroke in strokes {
                for seg in stroke.windows(2) {
                    a.objects_mut().create_path_object_line(
                        PdfPoints::new(e.rect[0] + seg[0].0 * w), PdfPoints::new(e.rect[3] - seg[0].1 * h),
                        PdfPoints::new(e.rect[0] + seg[1].0 * w), PdfPoints::new(e.rect[3] - seg[1].1 * h),
                        col, PdfPoints::new(1.8)).map_err(fail)?;
                }
            }
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_contents("Firma (PDF Pro CP)");
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Image(iw, ih, rgba) => {
            if let Some(buf) = image::RgbaImage::from_raw(*iw, *ih, rgba.clone()) {
                let img = image::DynamicImage::ImageRgba8(buf);
                page.objects_mut().create_image_object(
                    PdfPoints::new(e.rect[0]), PdfPoints::new(e.rect[1]), &img,
                    Some(PdfPoints::new((e.rect[2] - e.rect[0]).max(1.0))),
                    Some(PdfPoints::new((e.rect[3] - e.rect[1]).max(1.0)))).map_err(fail)?;
                page.regenerate_content().map_err(fail)?;
            }
        }
        EditKind::Note(txt) => {
            let mut a = page.annotations_mut().create_text_annotation(txt).map_err(fail)?;
            a.set_bounds(bounds).map_err(fail)?;
            a.set_stroke_color(col).map_err(fail)?;
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Highlight | EditKind::Underline | EditKind::Strike | EditKind::Rect => {
            // Timbro con forma disegnata: visibile e stampabile in ogni lettore.
            // (Le annotazioni markup native senza aspetto grafico non vengono rese da PDFium.)
            let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
            a.set_bounds(bounds).map_err(fail)?;
            match e.kind {
                EditKind::Highlight => {
                    let fill = PdfColor::new(e.color[0], e.color[1], e.color[2], 90);
                    a.objects_mut().create_path_object_rect(bounds, None, None, Some(fill)).map_err(fail)?;
                    let _ = a.set_contents("Evidenziazione (PDF Pro CP)");
                }
                EditKind::Underline | EditKind::Strike => {
                    let y = if e.kind == EditKind::Underline { e.rect[1] + 1.0 } else { (e.rect[1] + e.rect[3]) / 2.0 };
                    a.objects_mut().create_path_object_line(
                        PdfPoints::new(e.rect[0]), PdfPoints::new(y),
                        PdfPoints::new(e.rect[2]), PdfPoints::new(y),
                        col, PdfPoints::new(e.width)).map_err(fail)?;
                    let _ = a.set_contents(if e.kind == EditKind::Underline { "Sottolineatura (PDF Pro CP)" } else { "Barratura (PDF Pro CP)" });
                }
                _ => {
                    a.objects_mut().create_path_object_rect(bounds, Some(col), Some(PdfPoints::new(e.width)), None).map_err(fail)?;
                    let _ = a.set_contents("Rettangolo (PDF Pro CP)");
                }
            }
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Circle => {
            // non esiste un costruttore "cerchio": si usa un timbro con un'ellisse disegnata
            let mut a = page.annotations_mut().create_stamp_annotation().map_err(fail)?;
            a.set_bounds(bounds).map_err(fail)?;
            a.objects_mut().create_path_object_ellipse(bounds, Some(col), Some(PdfPoints::new(e.width)), None).map_err(fail)?;
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_creator("PDF Pro CP");
        }
        EditKind::Ink(pts) => {
            let mut a = page.annotations_mut().create_ink_annotation().map_err(fail)?;
            a.set_bounds(bounds).map_err(fail)?;
            a.set_stroke_color(col).map_err(fail)?;
            for w in pts.windows(2) {
                a.objects_mut().create_path_object_line(
                    PdfPoints::new(w[0].0), PdfPoints::new(w[0].1),
                    PdfPoints::new(w[1].0), PdfPoints::new(w[1].1),
                    col, PdfPoints::new(e.width)).map_err(fail)?;
            }
            a.set_is_printed(true).map_err(fail)?;
            let _ = a.set_creator("PDF Pro CP");
        }
    }
    Ok(())
}

// ---------- editor semplice (prototipo PDF Pro CP) ----------
/// Strumento dell'editor. Le coordinate delle modifiche sono in punti PDF (origine in basso a sinistra).
#[derive(Clone, Copy, PartialEq)]
enum EditTool { ModifyText, Select, Text, Highlight, Underline, Strike, Note, Rect, Circle, Ink, Sign, Stamp, CopyArea, Paste }
impl EditTool {
    fn label(self, lang: Lang) -> &'static str {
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
    fn default_color(self) -> [u8; 3] {
        match self { EditTool::Highlight => [255, 214, 0], EditTool::Note => [255, 170, 0], EditTool::Text | EditTool::ModifyText => [0, 0, 0],
            EditTool::Ink | EditTool::Sign => [23, 54, 93], EditTool::Stamp => [198, 47, 47], _ => [198, 47, 47] }
    }
}
#[derive(Clone, PartialEq)]
enum EditKind { Text(String), Note(String), Replace { original: String, text: String }, ReplacePara { text: String }, Stamp(String), Sign(Vec<Vec<(f32, f32)>>), Image(u32, u32, Vec<u8>), Highlight, Underline, Strike, Rect, Circle, Ink(Vec<(f32, f32)>) }
/// Una modifica aggiunta dall'utente: non tocca il PDF originale, viene scritta solo nella copia salvata.
#[derive(Clone)]
struct Edit { page: usize, kind: EditKind, rect: [f32; 4], color: [u8; 3], size: f32, width: f32 } // rect = [sinistra, basso, destra, alto]
/// Trascinamento in corso sulla pagina (nuova forma/disegno oppure spostamento di un elemento).
struct EditDrag { doc: usize, page: usize, start: (f32, f32), cur: (f32, f32), points: Vec<(f32, f32)>, moving: Option<usize>, orig_rect: [f32; 4], orig_points: Vec<(f32, f32)> }
/// Testo/nota in attesa di scrittura nella finestrella.
struct PendingText { doc: usize, page: usize, rect: [f32; 4], note: bool, original: Option<String>, size: f32, text: String, first: bool, para: bool, para_text: Option<String>, para_rect: [f32; 4] }
/// Chiusura da confermare perche' ci sono modifiche non salvate.
#[derive(Clone, Copy, PartialEq)]
enum ConfirmClose { Doc(usize), All, Quit }
fn edit_rect(a: (f32, f32), b: (f32, f32)) -> [f32; 4] { [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)] }
/// Riga di testo esistente al punto cliccato: testo, rettangolo e dimensione stimata.
fn line_at(chars: &[TCh], x: f32, y: f32) -> Option<(String, [f32; 4], f32)> {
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
fn paragraph_at(chars: &[TCh], x: f32, y: f32) -> Option<(String, [f32; 4], f32)> {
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
fn fragment_at(chars: &[TCh], a: (f32, f32), b: (f32, f32)) -> Option<(String, [f32; 4], f32)> {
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
fn reading_text(chars: &[TCh]) -> String {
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
fn ellipse_points(r: egui::Rect) -> Vec<egui::Pos2> {
    let (c, rad) = (r.center(), r.size() / 2.0);
    (0..=48).map(|k| { let a = k as f32 / 48.0 * std::f32::consts::TAU; egui::pos2(c.x + rad.x * a.cos(), c.y + rad.y * a.sin()) }).collect()
}
fn edit_contains(e: &Edit, x: f32, y: f32) -> bool {
    let m = 4.0;
    if x >= e.rect[0] - m && x <= e.rect[2] + m && y >= e.rect[1] - m && y <= e.rect[3] + m { return true; }
    if let EditKind::Ink(pts) = &e.kind { return pts.iter().any(|&(px, py)| (px - x).abs() < 6.0 && (py - y).abs() < 6.0); }
    false
}

// ---------- applicazione ----------
// ---------- compilazione moduli PDF (AcroForm) ----------
#[derive(Clone, Copy, PartialEq)]
enum FormKind { Text, Check, Radio, Choice }
#[derive(Clone)]
struct FormField { page: usize, rect: [f32; 4], kind: FormKind, value: String, checked: bool, options: Vec<String>, name: String }
fn load_form_fields(pdf: &PdfDocument) -> Vec<FormField> {
    let mut out = Vec::new();
    for p in 0..pdf.pages().len() {
        let Ok(page) = pdf.pages().get(p) else { continue };
        for a in page.annotations().iter() {
            let Some(w) = a.as_widget_annotation() else { continue };
            let Some(f) = w.form_field() else { continue };
            let Ok(b) = a.bounds() else { continue };
            let rect = [b.left().value, b.bottom().value, b.right().value, b.top().value];
            let (kind, value, checked, options) = match f.field_type() {
                PdfFormFieldType::Text => (FormKind::Text, f.as_text_field().and_then(|t| t.value()).unwrap_or_default(), false, Vec::new()),
                PdfFormFieldType::Checkbox => (FormKind::Check, String::new(), f.as_checkbox_field().and_then(|c| c.is_checked().ok()).unwrap_or(false), Vec::new()),
                PdfFormFieldType::RadioButton => (FormKind::Radio, String::new(), f.as_radio_button_field().and_then(|c| c.is_checked().ok()).unwrap_or(false), Vec::new()),
                PdfFormFieldType::ComboBox => (FormKind::Choice, f.as_combo_box_field().and_then(|c| c.value()).unwrap_or_default(), false,
                    f.as_combo_box_field().map(|c| c.options().iter().filter_map(|o| o.label().cloned()).collect()).unwrap_or_default()),
                PdfFormFieldType::ListBox => (FormKind::Choice, f.as_list_box_field().and_then(|c| c.value()).unwrap_or_default(), false,
                    f.as_list_box_field().map(|c| c.options().iter().filter_map(|o| o.label().cloned()).collect()).unwrap_or_default()),
                _ => continue,
            };
            out.push(FormField { page: p as usize, rect, kind, value, checked, options, name: f.name().unwrap_or_default() });
        }
    }
    out
}
/// Scrive il valore nel campo vero del documento in memoria (testo/checkbox/radio);
/// combo/list non hanno set in pdfium-render: restano materializzati in stampa/copia.
fn apply_form_value(pdf: &mut PdfDocument, fld: &FormField) {
    let Ok(mut page) = pdf.pages_mut().get(fld.page as u16) else { return };
    for mut a in page.annotations_mut().iter() {
        let Ok(b) = a.bounds() else { continue };
        if (b.left().value - fld.rect[0]).abs() > 1.0 || (b.bottom().value - fld.rect[1]).abs() > 1.0 { continue; }
        if let Some(w) = a.as_widget_annotation_mut() {
            if let Some(f) = w.form_field_mut() {
                match fld.kind {
                    FormKind::Text => { if let Some(t) = f.as_text_field_mut() { let _ = t.set_value(&fld.value); } }
                    FormKind::Check => { if let Some(c) = f.as_checkbox_field_mut() { let _ = c.set_checked(fld.checked); } }
                    FormKind::Radio => { if fld.checked { if let Some(c) = f.as_radio_button_field_mut() { let _ = c.set_checked(); } } }
                    FormKind::Choice => {}
                }
            }
        }
    }
}
/// Scrive i valori combo/list nel campo vero (/V e /I) con un aggiornamento
/// incrementale sul file salvato: pdfium-render non ha un setter per questi
/// campi, ma cosi' il valore e' leggibile anche dai sistemi automatici, come
/// con Adobe. Imposta anche NeedAppearances per rigenerare l'aspetto.
fn write_choice_values(path: &std::path::Path, fields: &[FormField]) -> Result<usize, String> {
    let choices: Vec<&FormField> = fields.iter().filter(|f| f.kind == FormKind::Choice && !f.value.trim().is_empty() && !f.name.is_empty()).collect();
    if choices.is_empty() { return Ok(0); }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&data).into_owned();
    // oggetti indiretti non compressi: "N G obj ... endobj"
    let mut objects: Vec<(u32, u32, String)> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
            let num: u32 = text[start..i].parse().unwrap_or(0);
            let save = i;
            while i < bytes.len() && bytes[i] == b' ' { i += 1; }
            let gstart = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
            if gstart < i && text[i..].starts_with(" obj") {
                let gen: u32 = text[gstart..i].parse().unwrap_or(0);
                let body_start = i + 4;
                if let Some(end) = text[body_start..].find("endobj") {
                    let body = &text[body_start..body_start + end];
                    if !body.contains("stream") { objects.push((num, gen, body.trim().to_string())); }
                    i = body_start + end + 6;
                    continue;
                }
            }
            i = save.max(start + 1);
        } else { i += 1; }
    }
    fn pdf_escape(s: &str) -> String { s.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)") }
    fn strip_key(dict: &str, key: &str) -> String {
        // rimuove "/V (...)" "/V <..>" "/V [..]" "/I [..]" semplici
        let mut out = dict.to_string();
        loop {
            let Some(pos) = out.find(key) else { break };
            let after = &out[pos + key.len()..];
            if !after.starts_with([' ', '\t', '\n', '\r', '(', '<', '[']) { break; }
            let mut j = pos + key.len();
            let b = out.as_bytes();
            while j < b.len() && b[j].is_ascii_whitespace() { j += 1; }
            if j >= b.len() { break; }
            let end = match b[j] {
                b'(' => { let mut d = 0i32; let mut k = j; while k < b.len() { match b[k] { b'\\' => k += 1, b'(' => d += 1, b')' => { d -= 1; if d == 0 { break; } } _ => {} } k += 1; } (k + 1).min(b.len()) }
                b'<' if b.get(j + 1) == Some(&b'<') => break,
                b'<' => out[j..].find('>').map(|p| j + p + 1).unwrap_or(b.len()),
                b'[' => out[j..].find(']').map(|p| j + p + 1).unwrap_or(b.len()),
                _ => { let mut k = j; while k < b.len() && !b[k].is_ascii_whitespace() && b[k] != b'/' && b[k] != b'>' { k += 1; } k }
            };
            out.replace_range(pos..end, "");
        }
        out
    }
    let mut updated: Vec<(u32, u32, String)> = Vec::new();
    for fld in &choices {
        let needle = format!("/T ({})", pdf_escape(&fld.name));
        let needle_hex = format!("/T <{}>", [0xFEu8,0xFF].into_iter().chain(fld.name.encode_utf16().flat_map(|u| u.to_be_bytes())).map(|b| format!("{b:02X}")).collect::<String>());
        let needle2 = format!("/T({})", pdf_escape(&fld.name));
        let Some((num, gen, body)) = objects.iter().rev().find(|(_, _, b)| (b.contains("/FT /Ch") || b.contains("/FT/Ch")) && (b.contains(&needle) || b.contains(&needle2) || b.contains(&needle_hex.to_lowercase()) || b.contains(&needle_hex))) else { continue };
        let mut dict = strip_key(&strip_key(body, "/V"), "/I");
        let idx = fld.options.iter().position(|o| o == &fld.value);
        let insert = match idx { Some(ix) => format!(" /V ({}) /I [{ix}] ", pdf_escape(&fld.value)), None => format!(" /V ({}) ", pdf_escape(&fld.value)) };
        if let Some(pos) = dict.rfind(">>") { dict.insert_str(pos, &insert); } else { continue; }
        updated.retain(|(n, _, _)| n != num);
        updated.push((*num, *gen, dict));
    }
    if updated.is_empty() { return Err("campo a tendina non trovato nel file salvato".into()); }
    // NeedAppearances true nell'AcroForm (catalogo o oggetto AcroForm)
    if let Some((num, gen, body)) = objects.iter().rev().find(|(_, _, b)| b.contains("/AcroForm")).cloned() {
        if !updated.iter().any(|(n, _, _)| *n == num) {
            let mut dict = body.clone();
            if dict.contains("/NeedAppearances") {
                dict = dict.replace("/NeedAppearances false", "/NeedAppearances true");
            } else if let Some(pos) = dict.find("/AcroForm") {
                if let Some(open) = dict[pos..].find("<<") { dict.insert_str(pos + open + 2, " /NeedAppearances true "); }
            }
            if dict != body { updated.push((num, gen, dict)); }
        }
    }
    let prev: usize = text.rsplit("startxref").next().and_then(|s| s.split_whitespace().next()).and_then(|s| s.parse().ok()).ok_or("startxref non trovato")?;
    let root = text.rsplit("/Root").next().and_then(|s| { let mut it = s.split_whitespace(); Some(format!("{} {} R", it.next()?, it.next()?)) }).ok_or("Root non trovato")?;
    let size = text.rsplit("/Size").next().and_then(|s| s.split_whitespace().next()).and_then(|s| s.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u32>().ok()).unwrap_or(0).max(updated.iter().map(|(n, _, _)| n + 1).max().unwrap_or(0));
    let mut out = data.clone();
    if !out.ends_with(b"\n") { out.push(b'\n'); }
    let mut offsets: Vec<(u32, u32, usize)> = Vec::new();
    for (num, gen, body) in &updated {
        offsets.push((*num, *gen, out.len()));
        out.extend_from_slice(format!("{num} {gen} obj\n{body}\nendobj\n").as_bytes());
    }
    let xref = out.len();
    offsets.sort();
    out.extend_from_slice(b"xref\n");
    for (num, gen, off) in &offsets {
        out.extend_from_slice(format!("{num} 1\n{off:010} {gen:05} n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {size} /Root {root} /Prev {prev} >>\nstartxref\n{xref}\n%%EOF\n").as_bytes());
    std::fs::write(path, out).map_err(|e| e.to_string())?;
    Ok(choices.len())
}
/// Materializza i valori compilati come testo/X su una pagina copiata (stampa su PDF/copia con modifiche).
fn stamp_form_values(page: &mut pdfium_render::prelude::PdfPage, doc: &PdfDocument, font: PdfFontToken, fields: &[FormField], page_idx: usize, skip_choice: bool) {
    for fld in fields.iter().filter(|f| f.page == page_idx) {
        let bounds = PdfRect::new_from_values(fld.rect[1], fld.rect[0], fld.rect[3], fld.rect[2]);
        if matches!(fld.kind, FormKind::Check | FormKind::Radio) {
            if !fld.checked { continue; }
            if let Ok(mut a) = page.annotations_mut().create_stamp_annotation() {
                let _ = a.set_bounds(bounds);
                let _ = a.objects_mut().create_path_object_line(
                    PdfPoints::new(fld.rect[0] + 2.0), PdfPoints::new(fld.rect[1] + 2.0),
                    PdfPoints::new(fld.rect[2] - 2.0), PdfPoints::new(fld.rect[3] - 2.0),
                    PdfColor::new(0, 0, 0, 255), PdfPoints::new(1.8));
                let _ = a.objects_mut().create_path_object_line(
                    PdfPoints::new(fld.rect[0] + 2.0), PdfPoints::new(fld.rect[3] - 2.0),
                    PdfPoints::new(fld.rect[2] - 2.0), PdfPoints::new(fld.rect[1] + 2.0),
                    PdfColor::new(0, 0, 0, 255), PdfPoints::new(1.8));
                let _ = a.set_is_printed(true);
            }
        } else if !fld.value.trim().is_empty() && !(skip_choice && fld.kind == FormKind::Choice) {
            if let Ok(mut a) = page.annotations_mut().create_stamp_annotation() {
                let _ = a.set_bounds(bounds);
                let size = ((fld.rect[3] - fld.rect[1]) * 0.62).clamp(7.0, 14.0);
                if let Ok(mut obj) = PdfPageTextObject::new(doc, &fld.value, font, PdfPoints::new(size)) {
                    let _ = obj.set_fill_color(PdfColor::new(0, 0, 0, 255));
                    let _ = obj.translate(PdfPoints::new(fld.rect[0] + 2.0), PdfPoints::new(fld.rect[1] + (fld.rect[3] - fld.rect[1] - size) * 0.32));
                    let _ = a.objects_mut().add_text_object(obj);
                }
                let _ = a.set_is_printed(true);
            }
        }
    }
}
struct Doc { id: u64, pdf: PdfDocument<'static>, path: PathBuf, name: String, sizes: Vec<(f32, f32)>, cur: usize, zoom: f32, fitpage: bool, tex: HashMap<(usize, i32), egui::TextureHandle>, text: HashMap<usize, Vec<TCh>>, ptext: HashMap<usize, Vec<char>>, edits: Vec<Edit>, undo: Vec<Vec<Edit>>, redo: Vec<Vec<Edit>>, dirty: bool, edits_rev: u64 , form: Vec<FormField>, form_dirty: bool}
#[derive(PartialEq, Clone, Copy)]
enum Tab { Home, Doc(usize) }
type PvKey = (u64, ColorMode, i32, i32, i32, bool); // versione del foglio + colore + chiaro/scuro + contrasto + colori + inversione
/// Cosa determina la ricomposizione del foglio d'anteprima (pagine, scala, carta, poster e risoluzione).
#[derive(PartialEq, Clone)]
struct RawKey {
    di: usize,
    prev: usize,
    sel: PageSel,
    custom: String,
    except: String,
    nup: u32,
    border: bool,
    scale: ScaleMode,
    pct: u32,
    shift: (i32, i32),
    rotate: bool,
    center: bool,
    paper: (i32, i32),
    poster: (u32, u32), edits_rev: u64,
    duplex: DuplexMode,
    res: u32,
    grp: String, // pagine del gruppo scelte (vuoto = stampa normale)
}
/// Carattere del testo di una pagina: unicode + riquadro [sinistra, basso, destra, alto] in punti PDF.
struct TCh { c: char, r: [f32; 4] }
/// Selezione di testo: documento, pagina, indice del primo e dell'ultimo carattere.
struct Sel { doc: usize, page: usize, a: usize, b: usize }

/// Lavoro di stampa in corso: procede un passo (un foglio) per volta cosi' l'interfaccia resta viva e mostra il cerchio di caricamento.
struct PrintTask {
    ids: Vec<u64>, items: Vec<(u64, usize)>, group: bool, st: Settings, di: usize, job: Option<spool::Job>,
    sheets: Vec<Sheet>, order: Vec<usize>, pos: usize, area: (f32, f32, f32),
    last: Option<(usize, usize, usize, Vec<u8>)>, total: usize, done: usize, cancel: bool, quick: bool, start: Instant,
    pdf: Option<PathBuf>, pdf_dest: Option<PathBuf>, pdf_pages: Vec<PdfPage>, jpgs: HashMap<usize, Vec<u8>>, // salvataggio in PDF: pdf=temporaneo, pdf_dest=destinazione finale
}

/// Richiesta di password per un PDF protetto.
struct PwdReq { path: PathBuf, text: String, wrong: bool, first: bool }
/// Esito dell'apertura di un file.
enum Load { Ok, NeedPwd, Fail(String) }

// ---------- Invio / Esc / Tab nei dialoghi (stesso comportamento nelle tre varianti) ----------
// Regole comuni:
// - il dialogo si apre col fuoco sul pulsante principale (rosso; Annulla se l'azione
//   principale sarebbe distruttiva, es. chiudere senza salvare): Invio lo attiva subito;
// - se il fuoco e' su un altro controllo, Invio/Spazio attivano quel controllo (egui)
//   e NON anche l'azione principale: niente doppie azioni. In un campo di testo su una
//   riga Invio conferma solo il campo (non stampa/salva); nel multilinea va a capo;
// - senza fuoco su nessun controllo, Invio attiva l'azione principale;
// - Esc annulla/chiude il dialogo in cima; se e' aperto un elenco (stampante, menu)
//   Esc chiude solo l'elenco e Invio sceglie la voce, il dialogo resta aperto;
// - Tab/Maiusc+Tab girano solo dentro il dialogo (primo <-> ultimo controllo),
//   nell'ordine in cui i controlli sono disegnati; il fuoco si vede dal bordo scuro.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dlg { Pwd, Pall, Cfg, Print, Info, Text, Close, Protect }
#[derive(Default)]
struct DlgFocus {
    seen: Option<Dlg>,                 // dialogo in cima al fotogramma precedente (fuoco iniziale)
    pending: Option<(Dlg, egui::Id)>,  // fuoco da dare al prossimo fotogramma (giro Tab ai bordi)
    frame_focused: Option<egui::Id>,   // fuoco a inizio fotogramma, prima che egui lo sposti
}
struct DlgKeys { enter: bool, esc: bool, tab: i8, focused: Option<egui::Id>, just_opened: bool }

/// Decide Invio/Esc/Tab del dialogo dagli eventi del fotogramma (funzione pura, testata sotto).
/// Invio vale come azione principale solo senza fuoco su un controllo e senza elenchi aperti:
/// altrimenti lo usa gia' il controllo col fuoco (pulsante, campo, elenco) e sarebbe doppio.
fn dlg_decide(events: &[egui::Event], focused: Option<egui::Id>, popup: bool) -> (bool, bool, i8) {
    let (mut enter, mut esc, mut tab) = (false, false, 0i8);
    for e in events {
        if let egui::Event::Key { key, pressed: true, repeat, modifiers, .. } = e {
            let plain = !modifiers.command && !modifiers.ctrl && !modifiers.alt && !modifiers.shift;
            match key {
                // niente ripetizione: tenere premuto Invio/Esc non conferma/annulla due volte
                egui::Key::Enter if plain && !repeat => enter = true,
                egui::Key::Escape if plain && !repeat => esc = true,
                // Ctrl+Tab cambia scheda, non deve anche spostare il fuoco nel dialogo
                egui::Key::Tab if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                    tab = if modifiers.shift { -1 } else { 1 };
                }
                _ => {}
            }
        }
    }
    (enter && focused.is_none() && !popup, esc && !popup, if popup { 0 } else { tab })
}

/// Sense clic/trascina senza fuoco da tastiera: aree di trascinamento, pagina e anteprime
/// non devono rubare il Tab (li' il fuoco sarebbe invisibile e Invio non farebbe nulla di chiaro).
fn sense_no_focus(click: bool, drag: bool) -> egui::Sense {
    egui::Sense { click, drag, focusable: false }
}

impl App {
    /// Dialogo in cima: l'ultimo disegnato. Solo lui riceve Invio/Esc/Tab, gli altri sotto no.
    fn top_dlg(&self) -> Option<Dlg> {
        if !self.pending_save.is_empty() { Some(Dlg::Protect) }
        else if self.show_info { Some(Dlg::Info) }
        else if self.show_print { Some(Dlg::Print) }
        else if self.show_cfg { Some(Dlg::Cfg) }
        else if self.show_pall { Some(Dlg::Pall) }
        else if self.pwd_req.is_some() { Some(Dlg::Pwd) }
        else if self.confirm_close.is_some() { Some(Dlg::Close) }
        else if self.pending_text.is_some() { Some(Dlg::Text) }
        else { None }
    }
    fn dlg_open(&self) -> bool { self.top_dlg().is_some() }

    /// Tasti del dialogo per questo fotogramma; da chiamare prima di disegnarlo.
    fn dlg_keys(&mut self, ctx: &egui::Context, dlg: Dlg) -> DlgKeys {
        let focused = self.dlg_focus.frame_focused;
        // inerte solo se sopra c'e' un altro dialogo; se top_dlg e' None questo dialogo
        // e' comunque aperto (password/testo vengono tolti dallo stato mentre si disegnano)
        if matches!(self.top_dlg(), Some(top) if top != dlg) {
            return DlgKeys { enter: false, esc: false, tab: 0, focused, just_opened: false };
        }
        // giro Tab ai bordi deciso al fotogramma prima: si applica ora, dopo la barra
        // del titolo (che altrimenti ruberebbe il fuoco come primo controllo disegnato)
        if let Some((d, id)) = self.dlg_focus.pending.take() {
            if d == dlg { ctx.memory_mut(|m| m.request_focus(id)); }
        }
        let just_opened = self.dlg_focus.seen != Some(dlg);
        if just_opened { self.dlg_focus.seen = Some(dlg); }
        let popup = ctx.memory(|m| m.any_popup_open());
        let (enter, esc, tab) = ctx.input(|i| dlg_decide(&i.events, focused, popup));
        DlgKeys { enter, esc, tab, focused, just_opened }
    }

    /// Dopo aver disegnato il dialogo: fuoco iniziale sul pulsante principale e giro
    /// Tab ai bordi (dall'ultimo controllo al primo e viceversa, anche senza fuoco).
    fn dlg_finish(&mut self, ctx: &egui::Context, dlg: Dlg, keys: &DlgKeys,
                  first: Option<egui::Id>, last: Option<egui::Id>, initial: Option<egui::Id>) {
        if keys.just_opened {
            if let Some(id) = initial {
                ctx.memory_mut(|m| m.request_focus(id));
                ctx.request_repaint(); // l'anello di fuoco si vede subito
            }
        }
        // Maiusc+Tab in egui sposta il fuoco al fotogramma dopo: senza repaint
        // l'anello resterebbe fermo fino al prossimo movimento del mouse
        if keys.tab < 0 { ctx.request_repaint(); }
        let wrap = if keys.tab > 0 && (keys.focused.is_none() || keys.focused == last) { first }
            else if keys.tab < 0 && (keys.focused.is_none() || keys.focused == first) { last }
            else { None };
        if let Some(id) = wrap {
            self.dlg_focus.pending = Some((dlg, id));
            ctx.request_repaint(); // il fuoco nuovo si deve vedere subito, senza aspettare un altro tasto
        }
    }
}

struct App {
    pdfium: &'static Pdfium, docs: Vec<Doc>, tab: Tab,
    st: Settings, draft: Settings, printers: Vec<String>,
    show_print: bool, prev: usize, pv: Option<(PvKey, egui::TextureHandle)>,
    msg: String, msg_at: Option<Instant>, logo: egui::TextureHandle, fs: bool, show_info: bool, scroll_tab: bool,
    ipc: Option<std::sync::mpsc::Receiver<Ipc>>, boot: u8, boot_frames: u8, sel: Option<Sel>, paper: (f32, f32), paper_key: (String, String),
    pv_raw: Option<(RawKey, usize, usize, Vec<u8>)>, pv_gen: u64, last_size: (i32, i32), last_change: Instant,
    pan: bool, search: String, search_hit: Option<(usize, usize)>, search_focus: bool, jump: bool,
    show_cfg: bool, cfg: Settings, cfg_tab: usize,
    show_pall: bool, pa_mode: bool, dlg_focus: DlgFocus,
    over_acc: f32, over_at: Instant, edge: (bool, bool), scroll_reset: Option<bool>, tabs_overflow: bool,
    task: Vec<PrintTask>, tab_drag: Option<usize>, next_id: u64, quick_rect: egui::Rect,
    pwd_req: Option<PwdReq>, form_edit: Option<(usize, usize, String, bool)>, pwd_queue: Vec<PathBuf>,
    pending_save: Vec<pdfprotect::PendingSave>, close_after_save: Option<ConfirmClose>,
    upd: Upd, upd_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    inst: Inst, inst_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    drv_key: String, drv_info: Option<spool::DriverPrefs>, drv_sync: bool,
    grp_use: bool, grp_pages: Vec<(u64, String)>, thumb_panel: bool, facing: bool, thumbs: HashMap<(u64, usize), egui::TextureHandle>,
    edited_cache: HashMap<u64, PdfDocument<'static>>, edited_rev: HashMap<u64, u64>, // copie con modifiche per stampa/anteprima
    editor: bool, tool: EditTool, edit_color: [u8; 3], edit_size: f32, edit_width: f32,
    sel_edit: Option<(usize, usize)>, allow_close: bool, edit_drag: Option<EditDrag>, pending_text: Option<PendingText>, confirm_close: Option<ConfirmClose>,
    reading: bool, read_size: f32, stamp_text: String, sign_open: bool, sign_strokes: Vec<Vec<(f32, f32)>>, sign_cur: Vec<(f32, f32)>,
    clip_img: Option<(u32, u32, Vec<u8>, f32, f32)>, clip_tex: Option<egui::TextureHandle>,
}

impl App {
    fn new(cc: &eframe::CreationContext, listener: Option<std::net::TcpListener>, init: Vec<PathBuf>) -> Self {
        let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
        let lib = Pdfium::pdfium_platform_library_name_at_path(&exe);
        let bind = match Pdfium::bind_to_library(lib).or_else(|_| Pdfium::bind_to_system_library()) {
            Ok(b) => b,
            Err(_) => { err("Libreria pdfium.dll non trovata. Reinstalla il programma."); std::process::exit(1) }
        };
        let mut v = egui::Visuals::light();
        v.selection.bg_fill = ACCENT;
        // fuoco da tastiera (Tab) ben visibile: bordo scuro spesso, anche sul pulsante rosso principale
        v.selection.stroke = egui::Stroke::new(2.0_f32, Color32::from_gray(20));
        v.widgets.active.bg_stroke = egui::Stroke::new(2.5_f32, Color32::from_gray(20));
        v.widgets.active.expansion = 2.0;
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.5_f32, Color32::from_gray(80));
        cc.egui_ctx.set_visuals(v);
        let ic = eframe::icon_data::from_png_bytes(LOGO).expect("logo");
        let logo = cc.egui_ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([ic.width as usize, ic.height as usize], &ic.rgba), Default::default());
        let mut printers: Vec<String> = printers::get_printers().into_iter().map(|p| p.name).collect();
        printers.sort_by_key(|p| p.to_lowercase()); // ordine alfabetico
        printers.dedup();
        let mut st = Settings::load();
        st.apply_startup(&printers);
        // vista iniziale delle pagine: scelta nelle impostazioni o come l'ultima volta
        let (thumb_panel, facing) = match st.view {
            PageView::Thumbs => (true, false),
            PageView::Facing => (false, true),
            PageView::Last => (st.thumb_on, st.facing),
        };
        if !printers.contains(&st.printer) {
            st.printer = printers::get_default_printer().map(|p| p.name).or_else(|| printers.first().cloned()).unwrap_or_default();
        }
        let pdfium: &'static Pdfium = Box::leak(Box::new(Pdfium::new(bind))); // vive per tutto il programma: i PDF aperti restano in memoria
        detect_byte_order(pdfium);
        let start_pan = st.start_pan;
        let ipc = listener.map(|l| { let (tx, rx) = std::sync::mpsc::channel(); serve(l, tx, cc.egui_ctx.clone()); rx });
        let mut app = App { pdfium, docs: vec![], tab: Tab::Home, draft: st.clone(), st, printers, show_print: false, prev: 0, pv: None, msg: String::new(), msg_at: None, logo, fs: false, show_info: false, scroll_tab: false, ipc, boot: 0, boot_frames: 0, sel: None, paper: A4, paper_key: (String::new(), String::new()), pv_raw: None, pv_gen: 0, last_size: (0, 0), last_change: Instant::now(), pan: start_pan, search: String::new(), search_hit: None, search_focus: false, jump: false, show_cfg: false, cfg: Settings::default(), cfg_tab: 0, show_pall: false, pa_mode: false, dlg_focus: DlgFocus::default(), over_acc: 0.0, over_at: Instant::now(), edge: (true, false), scroll_reset: None, tabs_overflow: false, task: vec![], tab_drag: None, next_id: 1, quick_rect: egui::Rect::NOTHING, pwd_req: None, form_edit: None, pwd_queue: vec![], pending_save: vec![], close_after_save: None, upd: Upd::None, upd_rx: None, inst: Inst::None, inst_rx: None, drv_key: String::new(), drv_info: None, drv_sync: false, grp_use: false, grp_pages: vec![], thumb_panel, facing, thumbs: HashMap::new(), edited_cache: HashMap::new(), edited_rev: HashMap::new(), editor: false, tool: EditTool::ModifyText, edit_color: [0, 0, 0], edit_size: 14.0, edit_width: 2.0, sel_edit: None, allow_close: false, edit_drag: None, pending_text: None, confirm_close: None, reading: false, read_size: 19.0, stamp_text: "APPROVATO".into(), sign_open: false, sign_strokes: vec![], sign_cur: vec![], clip_img: None, clip_tex: None };
        for a in init { app.open(a); }
        app
    }

    /// Sposta una scheda (trascinandola): STAMPA TUTTO stampa le schede nell'ordine in cui sono disposte.
    fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.docs.len() || to >= self.docs.len() { return; }
        let cur_id = if let Tab::Doc(i) = self.tab { self.docs.get(i).map(|d| d.id) } else { None };
        let d = self.docs.remove(from);
        self.docs.insert(to, d);
        if let Some(id) = cur_id { if let Some(i) = self.docs.iter().position(|d| d.id == id) { self.tab = Tab::Doc(i); } }
        self.sel = None; self.pv = None; self.pv_raw = None; self.show_print = false; self.scroll_tab = true;
    }

    fn toast(&mut self, s: String) { self.msg = s; self.msg_at = Some(Instant::now()); }

    /// Mette in coda un PDF gia' scritto sul temporaneo: la finestra con la spunta
    /// «Proteggi con password» decide poi salvataggio normale o cifrato.
    fn queue_save(&mut self, tmp: PathBuf, dest: PathBuf, success: String, after: pdfprotect::AfterSave) {
        self.pending_save.push(pdfprotect::PendingSave::new(tmp, dest, success, after, self.st.lang == Lang::En));
    }

    /// Piccola finestra discreta al salvataggio: spunta «Proteggi con password»
    /// non attiva di partenza, password solo se la si attiva.
    fn protect_window(&mut self, ctx: &egui::Context) {
        if self.pending_save.is_empty() { return; }
        let keys = self.dlg_keys(ctx, Dlg::Protect);
        let mut p = self.pending_save.remove(0);
        let (action, id_first, id_last, id_save) = pdfprotect::draw(ctx, &mut p, keys.enter, keys.esc, ACCENT);
        self.dlg_finish(ctx, Dlg::Protect, &keys, id_first, id_last, id_save);
        match action {
            pdfprotect::ProtectAction::None => self.pending_save.insert(0, p),
            pdfprotect::ProtectAction::Cancel => {
                p.discard();
                self.toast(if self.st.lang == Lang::En { "PDF save cancelled".into() } else { "Salvataggio in PDF annullato".into() });
                if self.close_after_save.is_some() { self.confirm_close = self.close_after_save.take(); }
            }
            pdfprotect::ProtectAction::Save => match p.finalize() {
                Ok(protected) => {
                    match p.after {
                        pdfprotect::AfterSave::EditedCopy(di) => if let Some(d) = self.docs.get_mut(di) { d.dirty = false; d.form_dirty = false; },
                        pdfprotect::AfterSave::FilledCopy(di) => if let Some(d) = self.docs.get_mut(di) { d.form_dirty = false; },
                        pdfprotect::AfterSave::None => {}
                    }
                    let suffix = if protected { if self.st.lang == Lang::En { " (password protected)" } else { " (protetto con password)" } } else { "" };
                    self.toast(format!("{}{suffix}", p.success));
                if let Some(what) = self.close_after_save.take() {
                    match what {
                        ConfirmClose::Doc(i) => {
                            if i < self.docs.len() { self.docs.remove(i); }
                            self.tab = match self.tab { Tab::Doc(j) if j == i => Tab::Home, Tab::Doc(j) if j > i => Tab::Doc(j - 1), t => t };
                            self.show_print = false; self.pv = None; self.pv_raw = None; self.sel = None; self.sel_edit = None;
                        }
                        ConfirmClose::All => { self.docs.clear(); self.tab = Tab::Home; self.show_print = false; self.pv = None; self.pv_raw = None; self.sel = None; self.sel_edit = None; }
                        ConfirmClose::Quit => { self.allow_close = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                    }
                }
                }
                Err(e) => { p.error = Some(e); self.pending_save.insert(0, p); }
            },
        }
    }

    fn ensure_chars(&mut self, di: usize, page: usize) {
        if di >= self.docs.len() || self.docs[di].text.contains_key(&page) { return; }
        let v = load_chars(&self.docs[di].pdf, page);
        let d = &mut self.docs[di];
        if d.text.len() >= 20 { d.text.clear(); }
        d.text.insert(page, v);
    }

    /// Testo (minuscolo) di una pagina, per la ricerca.
    fn ensure_ptext(&mut self, di: usize, page: usize) {
        if di >= self.docs.len() || self.docs[di].ptext.contains_key(&page) { return; }
        let v: Vec<char> = self.docs[di].pdf.pages().get(page as u16).ok()
            .and_then(|p| p.text().ok().map(|t| t.all().chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<char>>()))
            .unwrap_or_default();
        self.docs[di].ptext.insert(page, v);
    }

    /// Cerca il risultato successivo/precedente (anche in altre pagine) e porta li' la vista.
    fn search_step(&mut self, di: usize, forward: bool) {
        let q: Vec<char> = self.search.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
        if q.is_empty() { return; }
        let n = self.docs[di].sizes.len();
        let p0 = self.docs[di].cur;
        let from = self.search_hit.filter(|(p, _)| *p == p0).map(|(_, s)| s);
        let mut found = None;
        for k in 0..=n {
            let p = if forward { (p0 + k) % n } else { (p0 + n - k % n) % n };
            self.ensure_ptext(di, p);
            let hits = find_all(&self.docs[di].ptext[&p], &q);
            let pick = if forward { hits.iter().copied().find(|&h| k > 0 || from.map_or(true, |f| h > f)) }
                       else { hits.iter().copied().rev().find(|&h| k > 0 || from.map_or(true, |f| h < f)) };
            if let Some(h) = pick { found = Some((p, h)); break; }
        }
        match found {
            Some((p, h)) => { self.docs[di].cur = p; self.search_hit = Some((p, h)); self.jump = true; }
            None => { let t = self.search.clone(); self.toast(format!("Nessun risultato per «{t}»")); }
        }
    }

    fn selected_text(&self) -> Option<String> {
        let s = self.sel.as_ref()?;
        let ch = self.docs.get(s.doc)?.text.get(&s.page)?;
        let (lo, hi) = (s.a.min(s.b), s.a.max(s.b));
        let t: String = ch.get(lo..=hi)?.iter().map(|c| c.c).filter(|c| *c >= ' ' || matches!(*c, '\n' | '\r' | '\t')).collect();
        if t.trim().is_empty() { None } else { Some(t) }
    }

    /// Apre un PDF (con la password, se serve). Se e' protetto da password e non e' stata data, restituisce Load::NeedPwd.
    fn open_with(&mut self, path: PathBuf, pwd: Option<&'static str>) -> Load { // pdfium-render lega la vita del documento a quella della password
        // gia' aperto: passa a quella scheda invece di duplicarla
        if let Some(i) = self.docs.iter().position(|d| d.path == path) { self.tab = Tab::Doc(i); self.scroll_tab = true; return Load::Ok; }
        let pdf = match self.pdfium.load_pdf_from_file(&path, pwd) {
            Ok(d) => d,
            Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => return Load::NeedPwd,
            Err(e) => return Load::Fail(format!("{e:?}")),
        };
        let sizes: Vec<(f32, f32)> = pdf.pages().iter().map(|p| (p.width().value, p.height().value)).collect();
        if sizes.is_empty() { return Load::Fail("il documento non contiene pagine".into()); }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let id = self.next_id; self.next_id += 1;
        let form = load_form_fields(&pdf);
                    self.docs.push(Doc { id, pdf, form, form_dirty: false, path, name, sizes, cur: 0, zoom: 1.0, fitpage: self.st.fit_page, tex: HashMap::new(), text: HashMap::new(), ptext: HashMap::new(), edits: Vec::new(), undo: Vec::new(), redo: Vec::new(), dirty: false, edits_rev: 0 });
        self.tab = Tab::Doc(self.docs.len() - 1);
        self.scroll_tab = true;
        Load::Ok
    }

    fn open(&mut self, path: PathBuf) {
        match self.open_with(path.clone(), None) {
            Load::Ok => {}
            Load::NeedPwd => { // chiede la password (se ce ne sono piu' di una, in coda)
                if self.pwd_req.is_some() { self.pwd_queue.push(path); }
                else { self.pwd_req = Some(PwdReq { path, text: String::new(), wrong: false, first: true }); }
            }
            Load::Fail(e) => err(&format!("Impossibile aprire il file:\n{}\n\nDettaglio: {e}", path.display())),
        }
    }

    fn next_pwd(&mut self) {
        self.pwd_req = if self.pwd_queue.is_empty() { None } else { Some(PwdReq { path: self.pwd_queue.remove(0), text: String::new(), wrong: false, first: true }) };
    }

    /// Finestra "PDF protetto da password".
    fn pwd_window(&mut self, ctx: &egui::Context) {
        let Some(mut req) = self.pwd_req.take() else { return };
        let keys = self.dlg_keys(ctx, Dlg::Pwd);
        let (mut ok, mut cancel, mut open) = (keys.enter, keys.esc, true);
        let (mut id_first, mut id_last) = (None, None);
        let name = req.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        egui::Window::new("PDF protetto da password").open(&mut open).collapsible(false).resizable(false)
            .pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.label(format!("Il file «{}» è protetto da password.", short(&name, 48)));
            if req.wrong { ui.label(RichText::new("Password errata, riprova.").strong().color(ACCENT)); }
            let r = ui.add(egui::TextEdit::singleline(&mut req.text).password(true).hint_text("Password").desired_width(320.0));
            if req.first { r.request_focus(); req.first = false; }
            id_first = Some(r.id);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { ok = true; }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new("Apri").strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(100.0, 32.0))).clicked() { ok = true; }
                let r = ui.add(Button::new("Annulla").min_size(Vec2::new(100.0, 32.0)));
                id_last = Some(r.id);
                if r.clicked() { cancel = true; }
            });
        });
        self.dlg_finish(ctx, Dlg::Pwd, &keys, id_first, id_last, None);
        if cancel || !open { self.next_pwd(); return; }
        if ok {
            // la password serve solo durante la lettura del file, ma pdfium-render la lega al documento:
            // la rendo 'static (pochi byte, una volta per apertura)
            let pwd: &'static str = Box::leak(req.text.clone().into_boxed_str());
            match self.open_with(req.path.clone(), Some(pwd)) {
                Load::Ok => { self.next_pwd(); return; }
                Load::NeedPwd => { req.wrong = true; req.text.clear(); req.first = true; }
                Load::Fail(e) => { err(&format!("Impossibile aprire il file:\n{}\n\nDettaglio: {e}", req.path.display())); self.next_pwd(); return; }
            }
        }
        self.pwd_req = Some(req);
    }

    fn pick(&mut self) {
        if let Some(v) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_title("Apri PDF").pick_files() {
            for p in v { self.open(p); }
        }
    }

    fn get_tex(&mut self, ctx: &egui::Context, di: usize, page: usize, width: i32) -> Option<egui::TextureHandle> {
        if let Some(t) = self.docs[di].tex.get(&(page, width)) { return Some(t.clone()); }
        // mentre ridimensioni o fai zoom mostro la versione gia' pronta (scalata) e rifaccio il rendering a riposo: niente blocchi
        if self.last_change.elapsed() < Duration::from_millis(180) {
            if let Some(t) = self.docs[di].tex.iter().filter(|(k, _)| k.0 == page).min_by_key(|(k, _)| (k.1 - width).abs()).map(|(_, t)| t.clone()) {
                ctx.request_repaint_after(Duration::from_millis(200));
                return Some(t);
            }
        }
        let (w, h, d) = render(&self.docs[di].pdf, page, width)?;
        let t = ctx.load_texture("page", egui::ColorImage::from_rgba_unmultiplied([w, h], &d), egui::TextureOptions::LINEAR);
        let doc = &mut self.docs[di];
        doc.tex.retain(|k, _| k.0 != page);
        if doc.tex.len() >= 6 { doc.tex.clear(); }
        doc.tex.insert((page, width), t.clone());
        Some(t)
    }

    /// Disegna una pagina nell'area documento e ne gestisce selezione testo ed editor.
    /// Restituisce (pagina senza testo selezionabile, copia richiesta).
    fn page_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, i: usize, page: usize, w: f32, h: f32, centered: bool) -> (bool, bool) {
        let mut form_click: Option<usize> = None;
        let (mut no_text, mut copy_req) = (false, false);
        let bucket = (((w * ctx.pixels_per_point()) as i32).clamp(800, 3200) + 399) / 400 * 400;
        let Some(t) = self.get_tex(ctx, i, page, bucket) else { return (false, false) };
        let (pw, ph) = self.docs[i].sizes[page];
        let editor = self.editor;
        let tool = self.tool;
        let img = egui::Image::new(egui::load::SizedTexture::new(t.id(), Vec2::new(w, h)))
            .sense(sense_no_focus(true, !(self.pan && !editor)));
        let resp = if centered { ui.vertical_centered(|ui| ui.add(img)).inner } else { ui.add(img) };
        let to_pt = |p: egui::Pos2| (((p.x - resp.rect.min.x) / w * pw).clamp(0.0, pw), (ph - (p.y - resp.rect.min.y) / h * ph).clamp(0.0, ph));
        let scr = |x: f32, y: f32| egui::pos2(resp.rect.min.x + x / pw * w, resp.rect.min.y + (ph - y) / ph * h);
        let rect_scr = |r: [f32; 4]| egui::Rect::from_min_max(scr(r[0], r[3]), scr(r[2], r[1]));
        if resp.hovered() {
            if editor { ctx.set_cursor_icon(if tool == EditTool::Select { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair }); }
            else if self.pan { ctx.set_cursor_icon(if ui.input(|i| i.pointer.primary_down()) { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab }); }
        }
        // ---- editor: trascinamenti sulla pagina ----
        if editor {
            if resp.drag_started() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let pt = to_pt(p);
                    let mut moving = None;
                    let mut orig_rect = [pt.0, pt.1, pt.0, pt.1];
                    let mut orig_points = Vec::new();
                    if tool == EditTool::Select {
                        if let Some(k) = self.docs[i].edits.iter().rposition(|e| e.page == page && edit_contains(e, pt.0, pt.1)) {
                            self.push_undo(i);
                            moving = Some(k);
                            self.sel_edit = Some((i, k));
                            orig_rect = self.docs[i].edits[k].rect;
                            if let EditKind::Ink(pts) = &self.docs[i].edits[k].kind { orig_points = pts.clone(); }
                        } else { self.sel_edit = None; }
                    }
                    self.edit_drag = Some(EditDrag { doc: i, page, start: pt, cur: pt, points: vec![pt], moving, orig_rect, orig_points });
                }
            } else if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let pt = to_pt(p);
                    if let Some(d) = self.edit_drag.as_mut().filter(|d| d.doc == i && d.page == page) {
                        d.cur = pt;
                        if tool == EditTool::Ink && d.points.last().map_or(true, |&l| (l.0 - pt.0).abs() + (l.1 - pt.1).abs() > 1.5) { d.points.push(pt); }
                        if let Some(k) = d.moving {
                            let (dx, dy) = (pt.0 - d.start.0, pt.1 - d.start.1);
                            if dx != 0.0 || dy != 0.0 {
                                let orig = d.orig_rect;
                                let orig_pts = d.orig_points.clone();
                                if let Some(e) = self.docs[i].edits.get_mut(k) {
                                    e.rect = [orig[0] + dx, orig[1] + dy, orig[2] + dx, orig[3] + dy];
                                    if let EditKind::Ink(pts) = &mut e.kind { *pts = orig_pts.iter().map(|&(x, y)| (x + dx, y + dy)).collect(); }
                                }
                                self.docs[i].dirty = true; self.docs[i].edits_rev += 1;
                            }
                        }
                    }
                }
            } else if resp.drag_stopped() {
                if let Some(d) = self.edit_drag.take().filter(|d| d.doc == i && d.page == page) {
                    if d.moving.is_none() {
                        let r = edit_rect(d.start, d.cur);
                        let (rw, rh) = (r[2] - r[0], r[3] - r[1]);
                        match tool {
                            EditTool::Text | EditTool::Note => {
                                let note = tool == EditTool::Note;
                                let rect = if rw < 12.0 || rh < 8.0 {
                                    if note { [d.start.0, (d.start.1 - 24.0).max(0.0), (d.start.0 + 24.0).min(pw), d.start.1] }
                                    else { [d.start.0, (d.start.1 - self.edit_size * 1.6).max(0.0), (d.start.0 + 200.0).min(pw), d.start.1] }
                                } else { r };
                                self.pending_text = Some(PendingText { doc: i, page, rect, note, original: None, size: self.edit_size, text: String::new(), first: true, para: false, para_text: None, para_rect: [0.0; 4] });
                            }
                            EditTool::Ink => {
                                if d.points.len() > 1 {
                                    let pts = d.points.clone();
                                    let mut rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                                    for &(x, y) in &pts { rect[0] = rect[0].min(x); rect[1] = rect[1].min(y); rect[2] = rect[2].max(x); rect[3] = rect[3].max(y); }
                                    self.add_edit(i, Edit { page, kind: EditKind::Ink(pts), rect, color: self.edit_color, size: self.edit_size, width: self.edit_width });
                                }
                            }
                            EditTool::Highlight | EditTool::Underline | EditTool::Strike | EditTool::Rect | EditTool::Circle => {
                                if rw > 3.0 && rh > 3.0 {
                                    let kind = match tool { EditTool::Highlight => EditKind::Highlight, EditTool::Underline => EditKind::Underline,
                                        EditTool::Strike => EditKind::Strike, EditTool::Rect => EditKind::Rect, _ => EditKind::Circle };
                                    self.add_edit(i, Edit { page, kind, rect: r, color: self.edit_color, size: self.edit_size, width: self.edit_width });
                                }
                            }
                            EditTool::ModifyText => {
                                self.ensure_chars(i, page);
                                let dragged = (d.cur.0 - d.start.0).abs() > 6.0 || (d.cur.1 - d.start.1).abs() > 6.0;
                                let found = self.docs[i].text.get(&page).and_then(|ch| {
                                    if dragged { fragment_at(ch, d.start, d.cur).or_else(|| line_at(ch, d.start.0, d.start.1)) }
                                    else { line_at(ch, d.start.0, d.start.1) }
                                });
                                let para = self.docs[i].text.get(&page).and_then(|ch| paragraph_at(ch, d.start.0, d.start.1));
                                match found {
                                    Some((original, rect, size)) => {
                                        let (para_text, para_rect) = match para { Some((t, r, _)) => (Some(t), r), None => (None, [0.0; 4]) };
                                        self.pending_text = Some(PendingText { doc: i, page, rect, note: false, original: Some(original.clone()), size: size * 0.82, text: original, first: true, para: false, para_text, para_rect });
                                    }
                                    None => { no_text = true; }
                                }
                            }
                            EditTool::Stamp => {
                                let rect = if rw < 30.0 || rh < 14.0 { [d.start.0, (d.start.1 - 44.0).max(0.0), (d.start.0 + 190.0).min(pw), d.start.1] } else { r };
                                let txt = self.stamp_text.trim().to_uppercase();
                                if !txt.is_empty() { self.add_edit(i, Edit { page, kind: EditKind::Stamp(txt), rect, color: self.edit_color, size: self.edit_size, width: self.edit_width }); }
                            }
                            EditTool::CopyArea => {
                                if rw > 8.0 && rh > 8.0 { self.copy_area(ctx, i, page, r); }
                            }
                            EditTool::Sign | EditTool::Paste | EditTool::Select => {}
                        }
                    }
                }
            } else if resp.clicked() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let pt = to_pt(p);
                    match tool {
                        EditTool::Select => {
                            self.sel_edit = self.docs[i].edits.iter().rposition(|e| e.page == page && edit_contains(e, pt.0, pt.1)).map(|k| (i, k));
                        }
                        EditTool::Text | EditTool::Note => {
                            let note = tool == EditTool::Note;
                            let rect = if note { [pt.0, (pt.1 - 24.0).max(0.0), (pt.0 + 24.0).min(pw), pt.1] }
                                else { [pt.0, (pt.1 - self.edit_size * 1.6).max(0.0), (pt.0 + 200.0).min(pw), pt.1] };
                            self.pending_text = Some(PendingText { doc: i, page, rect, note, original: None, size: self.edit_size, text: String::new(), first: true, para: false, para_text: None, para_rect: [0.0; 4] });
                        }
                        EditTool::ModifyText => {
                            self.ensure_chars(i, page);
                            let found = self.docs[i].text.get(&page).and_then(|ch| line_at(ch, pt.0, pt.1));
                            let para = self.docs[i].text.get(&page).and_then(|ch| paragraph_at(ch, pt.0, pt.1));
                            match found {
                                Some((original, rect, size)) => {
                                    let (para_text, para_rect) = match para { Some((t, r, _)) => (Some(t), r), None => (None, [0.0; 4]) };
                                    self.pending_text = Some(PendingText { doc: i, page, rect, note: false, original: Some(original.clone()), size: size * 0.82, text: original, first: true, para: false, para_text, para_rect });
                                }
                                None => { no_text = true; }
                            }
                        }
                        EditTool::Sign => {
                            if self.sign_strokes.is_empty() { self.sign_open = true; }
                            else {
                                let rect = [pt.0, (pt.1 - 64.0).max(0.0), (pt.0 + 200.0).min(pw), pt.1];
                                let strokes = self.sign_strokes.clone();
                                self.add_edit(i, Edit { page, kind: EditKind::Sign(strokes), rect, color: self.edit_color, size: self.edit_size, width: self.edit_width });
                            }
                        }
                        EditTool::Paste => {
                            if let Some((iw, ih, rgba, wpt, hpt)) = self.clip_img.clone() {
                                let rect = [pt.0, (pt.1 - hpt).max(0.0), (pt.0 + wpt).min(pw), pt.1];
                                self.add_edit(i, Edit { page, kind: EditKind::Image(iw, ih, rgba), rect, color: self.edit_color, size: self.edit_size, width: self.edit_width });
                            }
                        }
                        EditTool::Stamp => {
                            let rect = [pt.0, (pt.1 - 44.0).max(0.0), (pt.0 + 190.0).min(pw), pt.1];
                            let txt = self.stamp_text.trim().to_uppercase();
                            if !txt.is_empty() { self.add_edit(i, Edit { page, kind: EditKind::Stamp(txt), rect, color: self.edit_color, size: self.edit_size, width: self.edit_width }); }
                        }
                        _ => {}
                    }
                }
            }
        }
        // ---- selezione testo / ricerca (come PDF Reader CP) ----
        let empty: Vec<TCh> = Vec::new();
        let loaded = self.docs[i].text.contains_key(&page);
        let chars = self.docs[i].text.get(&page).unwrap_or(&empty);
        let ptext = self.docs[i].ptext.get(&page);
        let sel = &mut self.sel;
        let pan = self.pan;
        let shit = self.search_hit;
        let q: Vec<char> = self.search.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
        let rect_of = |c: &TCh| rect_scr(c.r);
        if resp.hovered() && !editor && !pan && (!loaded || !chars.is_empty()) { ctx.set_cursor_icon(egui::CursorIcon::Text); }
        if !pan && !editor {
            if resp.drag_started() {
                if loaded && chars.is_empty() { no_text = true; }
                *sel = resp.interact_pointer_pos().and_then(|p| { let (x, y) = to_pt(p); hit(chars, x, y) }).map(|k| Sel { doc: i, page, a: k, b: k });
            } else if resp.dragged() {
                if let (Some(p), Some(s)) = (resp.interact_pointer_pos(), sel.as_mut()) {
                    let (x, y) = to_pt(p);
                    if let Some(k) = hit(chars, x, y) { s.b = k; }
                }
            } else if resp.clicked() {
                *sel = None;
                if let Some(pos) = resp.interact_pointer_pos() {
                    let (x, y) = to_pt(pos);
                    form_click = self.docs[i].form.iter().position(|f| f.page == page && x >= f.rect[0] && x <= f.rect[2] && y >= f.rect[1] && y <= f.rect[3]);
                }
            }
        }
        if let (false, Some(tx)) = (q.is_empty(), ptext) {
            let cur_hit = shit.filter(|(p, _)| *p == page).map(|(_, st)| st);
            for st in find_all(tx, &q) {
                let col = if Some(st) == cur_hit { Color32::from_rgba_unmultiplied(255, 140, 0, 150) } else { Color32::from_rgba_unmultiplied(255, 214, 0, 110) };
                for c in chars.iter().skip(st).take(q.len()) { if c.r[2] - c.r[0] >= 0.01 { ui.painter().rect_filled(rect_of(c), 0.0, col); } }
            }
        }
        if let Some(s) = sel.as_ref() {
            if s.doc == i && s.page == page {
                let (lo, hi) = (s.a.min(s.b), s.a.max(s.b));
                for c in chars.iter().skip(lo).take(hi + 1 - lo) { if c.r[2] - c.r[0] >= 0.01 { ui.painter().rect_filled(rect_of(c), 0.0, Color32::from_rgba_unmultiplied(51, 144, 255, 90)); } }
            }
        }
        // campi modulo: bordo azzurro, X checkbox, valore scelte
        for fld in self.docs[i].form.iter().filter(|f| f.page == page) {
            let fr = rect_scr(fld.rect);
            ui.painter().rect_stroke(fr, 0.0, egui::Stroke::new(1.2_f32, Color32::from_rgb(70, 140, 220)));
            if fld.checked && matches!(fld.kind, FormKind::Check | FormKind::Radio) {
                ui.painter().line_segment([fr.min + egui::vec2(2.0, 2.0), fr.max - egui::vec2(2.0, 2.0)], egui::Stroke::new(1.8_f32, Color32::BLACK));
                ui.painter().line_segment([egui::pos2(fr.min.x + 2.0, fr.max.y - 2.0), egui::pos2(fr.max.x - 2.0, fr.min.y + 2.0)], egui::Stroke::new(1.8_f32, Color32::BLACK));
            }
            if fld.kind == FormKind::Choice && !fld.value.is_empty() {
                let fs = (fr.height() * 0.62).clamp(8.0, 22.0);
                let galley = ui.painter().layout_no_wrap(fld.value.clone(), egui::FontId::proportional(fs), Color32::BLACK);
                ui.painter().galley(egui::pos2(fr.min.x + 3.0, fr.center().y - galley.size().y / 2.0), galley, Color32::BLACK);
            }
        }
        // ---- modifiche aggiunte (anteprima sopra la pagina) ----
        let scale = w / pw;
        for (k, e) in self.docs[i].edits.iter().enumerate().filter(|(_, e)| e.page == page) {
            let col = Color32::from_rgb(e.color[0], e.color[1], e.color[2]);
            let r = rect_scr(e.rect);
            match &e.kind {
                EditKind::Highlight => { ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(e.color[0], e.color[1], e.color[2], 90)); }
                EditKind::Underline => { ui.painter().line_segment([egui::pos2(r.left(), r.bottom() - 1.0), egui::pos2(r.right(), r.bottom() - 1.0)], egui::Stroke::new((e.width * scale).max(1.0), col)); }
                EditKind::Strike => { let y = r.center().y; ui.painter().line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y)], egui::Stroke::new((e.width * scale).max(1.0), col)); }
                EditKind::Rect => { ui.painter().rect_stroke(r, 0.0, egui::Stroke::new((e.width * scale).max(1.0), col)); }
                EditKind::Circle => { ui.painter().add(egui::Shape::line(ellipse_points(r), egui::Stroke::new((e.width * scale).max(1.0), col))); }
                EditKind::Ink(pts) => {
                    let sp: Vec<egui::Pos2> = pts.iter().map(|&(x, y)| scr(x, y)).collect();
                    if sp.len() > 1 { ui.painter().add(egui::Shape::line(sp, egui::Stroke::new((e.width * scale).max(1.0), col))); }
                }
                EditKind::Text(txt) => {
                    let fs = (e.size * scale).max(6.0);
                    let galley = ui.painter().layout(txt.clone(), egui::FontId::proportional(fs), col, r.width().max(20.0));
                    ui.painter().galley(r.min, galley, col);
                }
                EditKind::Replace { original, text } => {
                    // anteprima fedele: si copre solo la parte cambiata, il resto
                    // della riga (grassetto compreso) resta quello originale
                    let oc: Vec<char> = original.chars().collect();
                    let nc: Vec<char> = text.chars().collect();
                    let mut pre = 0;
                    while pre < oc.len().min(nc.len()) && oc[pre] == nc[pre] { pre += 1; }
                    let mut suf = 0;
                    while suf < (oc.len() - pre).min(nc.len() - pre) && oc[oc.len() - 1 - suf] == nc[nc.len() - 1 - suf] { suf += 1; }
                    let mid: String = nc[pre..nc.len() - suf].iter().collect();
                    let total = oc.len().max(1) as f32;
                    let x0 = r.left() + r.width() * pre as f32 / total;
                    let x1 = r.left() + r.width() * (oc.len() - suf) as f32 / total;
                    let cover = egui::Rect::from_min_max(egui::pos2(x0 - 1.0, r.top() - 1.5), egui::pos2(x1.max(x0 + 2.0) + 1.0, r.bottom() + 1.5));
                    ui.painter().rect_filled(cover, 0.0, Color32::WHITE);
                    if !mid.trim().is_empty() {
                        let fs = (e.size * scale).max(6.0);
                        let galley = ui.painter().layout_no_wrap(mid, egui::FontId::proportional(fs), col);
                        // doppio passaggio leggermente spostato: simula il grassetto originale
                        ui.painter().galley(egui::pos2(x0, r.top()), galley.clone(), col);
                        ui.painter().galley(egui::pos2(x0 + (fs * 0.045).max(0.5), r.top()), galley, col);
                    }
                    if editor { ui.painter().rect_stroke(cover.expand(1.0), 0.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(23, 54, 93))); }
                }
                EditKind::ReplacePara { text } => {
                    ui.painter().rect_filled(r.expand(1.5), 0.0, Color32::WHITE);
                    let fs = (e.size * scale).max(6.0);
                    let galley = ui.painter().layout(text.clone(), egui::FontId::proportional(fs), col, r.width().max(20.0));
                    ui.painter().galley(r.min, galley, col);
                    if editor { ui.painter().rect_stroke(r.expand(2.0), 0.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(23, 54, 93))); }
                }
                EditKind::Stamp(txt) => {
                    ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(2.2_f32, col));
                    ui.painter().rect_stroke(r.shrink(4.0), 0.0, egui::Stroke::new(1.0_f32, col));
                    let fs = ((r.width() - 16.0) / (txt.chars().count().max(1) as f32 * 0.62)).clamp(8.0, 40.0);
                    let galley = ui.painter().layout_no_wrap(txt.clone(), egui::FontId::proportional(fs), col);
                    let pos = egui::pos2(r.center().x - galley.size().x / 2.0, r.center().y - galley.size().y / 2.0);
                    ui.painter().galley(pos, galley, col);
                }
                EditKind::Sign(strokes) => {
                    for stroke in strokes {
                        let sp: Vec<egui::Pos2> = stroke.iter().map(|&(x, y)| egui::pos2(r.left() + x * r.width(), r.top() + y * r.height())).collect();
                        if sp.len() > 1 { ui.painter().add(egui::Shape::line(sp, egui::Stroke::new(1.8_f32, col))); }
                    }
                }
                EditKind::Image(iw, ih, rgba) => {
                    let key = egui::Id::new(("edit_img", i, k));
                    let tex = ui.ctx().data_mut(|d| d.get_temp::<egui::TextureHandle>(key)).unwrap_or_else(|| {
                        let img = egui::ColorImage::from_rgba_unmultiplied([*iw as usize, *ih as usize], rgba);
                        let t = ui.ctx().load_texture(format!("edit_img_{i}_{k}"), img, Default::default());
                        ui.ctx().data_mut(|d| d.insert_temp(key, t.clone()));
                        t
                    });
                    ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                }
                EditKind::Note(_) => {
                    ui.painter().rect_filled(r, 2.0, Color32::from_rgb(255, 214, 64));
                    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.2_f32, Color32::from_rgb(160, 110, 0)));
                    let c = r.center();
                    ui.painter().line_segment([egui::pos2(c.x - 5.0, c.y - 3.0), egui::pos2(c.x + 5.0, c.y - 3.0)], egui::Stroke::new(1.6_f32, Color32::from_gray(60)));
                    ui.painter().line_segment([egui::pos2(c.x - 5.0, c.y + 2.0), egui::pos2(c.x + 3.0, c.y + 2.0)], egui::Stroke::new(1.6_f32, Color32::from_gray(60)));
                }
            }
            if editor && self.sel_edit == Some((i, k)) {
                ui.painter().rect_stroke(r.expand(3.0), 0.0, egui::Stroke::new(1.6_f32, Color32::from_rgb(23, 54, 93)));
                for c in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
                    ui.painter().rect_filled(egui::Rect::from_center_size(c, Vec2::splat(7.0)), 0.0, Color32::from_rgb(23, 54, 93));
                }
            }
        }
        // anteprima del trascinamento in corso
        if editor {
            if let Some(d) = self.edit_drag.as_ref().filter(|d| d.doc == i && d.page == page && d.moving.is_none()) {
                let col = Color32::from_rgb(self.edit_color[0], self.edit_color[1], self.edit_color[2]);
                if tool == EditTool::Ink {
                    let sp: Vec<egui::Pos2> = d.points.iter().map(|&(x, y)| scr(x, y)).collect();
                    if sp.len() > 1 { ui.painter().add(egui::Shape::line(sp, egui::Stroke::new((self.edit_width * scale).max(1.0), col))); }
                } else if tool != EditTool::Select {
                    let r = rect_scr(edit_rect(d.start, d.cur));
                    if tool == EditTool::Circle { ui.painter().add(egui::Shape::line(ellipse_points(r), egui::Stroke::new(1.6_f32, col))); }
                    else if tool == EditTool::Highlight { ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(self.edit_color[0], self.edit_color[1], self.edit_color[2], 90)); }
                    else { ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.6_f32, col)); }
                }
            }
        }
        resp.context_menu(|ui| {
            if ui.button("Copia").clicked() { copy_req = true; ui.close_menu(); }
            if ui.button("Seleziona tutto").clicked() {
                let mut it = chars.iter().enumerate().filter(|(_, c)| c.r[2] - c.r[0] > 0.01 && c.r[3] - c.r[1] > 0.01).map(|(k, _)| k);
                if let Some(a) = it.next() { let b = it.last().unwrap_or(a); *sel = Some(Sel { doc: i, page, a, b }); }
                ui.close_menu();
            }
        });
        if let Some(fi) = form_click {
            let fld = self.docs[i].form[fi].clone();
            if matches!(fld.kind, FormKind::Check | FormKind::Radio) {
                let d = &mut self.docs[i];
                if fld.kind == FormKind::Radio { for f in d.form.iter_mut().filter(|f| f.kind == FormKind::Radio) { f.checked = false; } }
                d.form[fi].checked = !fld.checked || fld.kind == FormKind::Radio;
                let f2 = d.form[fi].clone();
                apply_form_value(&mut d.pdf, &f2);
                d.form_dirty = true; d.dirty = true; d.edits_rev += 1;
                d.tex.retain(|k, _| k.0 != page);
                self.pv = None; self.pv_raw = None;
            } else {
                self.form_edit = Some((i, fi, fld.value.clone(), true));
            }
        }
        (no_text, copy_req)
    }

    // ---------- editor: operazioni ----------
    fn push_undo(&mut self, di: usize) {
        if let Some(d) = self.docs.get_mut(di) {
            let cur = d.edits.clone();
            d.undo.push(cur);
            if d.undo.len() > 50 { d.undo.remove(0); }
            d.redo.clear();
        }
    }
    fn add_edit(&mut self, di: usize, e: Edit) {
        self.push_undo(di);
        if let Some(d) = self.docs.get_mut(di) {
            d.edits.push(e);
            d.dirty = true; d.edits_rev += 1;
            self.sel_edit = Some((di, d.edits.len() - 1));
        }
    }
    fn undo_edit(&mut self, di: usize) {
        if let Some(d) = self.docs.get_mut(di) {
            if let Some(prev) = d.undo.pop() {
                let cur = std::mem::replace(&mut d.edits, prev);
                d.redo.push(cur);
                d.dirty = true; d.edits_rev += 1;
                self.sel_edit = None;
            }
        }
    }
    fn redo_edit(&mut self, di: usize) {
        if let Some(d) = self.docs.get_mut(di) {
            if let Some(next) = d.redo.pop() {
                let cur = std::mem::replace(&mut d.edits, next);
                d.undo.push(cur);
                d.dirty = true; d.edits_rev += 1;
                self.sel_edit = None;
            }
        }
    }
    fn delete_sel_edit(&mut self, di: usize) {
        if let Some((d0, k)) = self.sel_edit.filter(|(d0, _)| *d0 == di) { let _ = d0;
            if k < self.docs.get(di).map(|d| d.edits.len()).unwrap_or(0) {
                self.push_undo(di);
                self.docs[di].edits.remove(k);
                self.docs[di].dirty = true; self.docs[di].edits_rev += 1;
                self.sel_edit = None;
            }
        }
    }
    /// Evidenzia/sottolinea/barra il testo attualmente selezionato (una modifica per riga).
    fn apply_markup_to_selection(&mut self) {
        let Some(sel) = self.sel.as_ref().map(|s| (s.doc, s.page, s.a.min(s.b), s.a.max(s.b))) else {
            self.toast("Seleziona prima del testo sulla pagina (strumento Seleziona testo, poi trascina)".into());
            return;
        };
        let (di, page, lo, hi) = sel;
        self.ensure_chars(di, page);
        let rects: Vec<[f32; 4]> = match self.docs.get(di).and_then(|d| d.text.get(&page)) {
            Some(ch) => ch.iter().skip(lo).take(hi + 1 - lo).filter(|c| c.r[2] - c.r[0] > 0.01 && c.r[3] - c.r[1] > 0.01).map(|c| c.r).collect(),
            None => Vec::new(),
        };
        if rects.is_empty() { self.toast("Nessun testo selezionato in questa pagina".into()); return; }
        // unisci i caratteri della stessa riga in un unico rettangolo
        let mut lines: Vec<[f32; 4]> = Vec::new();
        for r in rects {
            if let Some(l) = lines.last_mut().filter(|l: &&mut [f32; 4]| (l[3] - r[3]).abs() < 3.0 && (l[1] - r[1]).abs() < 3.0) {
                l[0] = l[0].min(r[0]); l[1] = l[1].min(r[1]); l[2] = l[2].max(r[2]); l[3] = l[3].max(r[3]);
            } else { lines.push(r); }
        }
        let kind = match self.tool { EditTool::Underline => EditKind::Underline, EditTool::Strike => EditKind::Strike, _ => EditKind::Highlight };
        let color = if kind == EditKind::Highlight && self.edit_color == [0, 0, 0] { [255, 214, 0] } else { self.edit_color };
        self.push_undo(di);
        let n = lines.len();
        if let Some(d) = self.docs.get_mut(di) {
            for r in lines { d.edits.push(Edit { page, kind: kind.clone(), rect: r, color, size: self.edit_size, width: self.edit_width }); }
            d.dirty = true; d.edits_rev += 1;
            self.sel_edit = Some((di, d.edits.len() - 1));
        }
        self.toast(format!("Applicato a {n} riga/e di testo"));
    }
    /// Copia un'area della pagina come immagine (resta in memoria: poi «Incolla» la mette dove vuoi).
    fn copy_area(&mut self, ctx: &egui::Context, di: usize, page: usize, r: [f32; 4]) {
        let (pw, ph) = self.docs[di].sizes[page];
        let width = ((pw * 200.0 / 72.0) as i32).clamp(800, 2400);
        let Some((w, h, rgba)) = render(&self.docs[di].pdf, page, width) else { self.toast("Copia area non riuscita".into()); return };
        let x0 = ((r[0] / pw) * w as f32).clamp(0.0, w as f32 - 1.0) as usize;
        let x1 = ((r[2] / pw) * w as f32).clamp(1.0, w as f32) as usize;
        let y0 = (((ph - r[3]) / ph) * h as f32).clamp(0.0, h as f32 - 1.0) as usize;
        let y1 = (((ph - r[1]) / ph) * h as f32).clamp(1.0, h as f32) as usize;
        if x1 <= x0 || y1 <= y0 { return; }
        let (cw, ch) = (x1 - x0, y1 - y0);
        let mut out = Vec::with_capacity(cw * ch * 4);
        for y in y0..y1 { out.extend_from_slice(&rgba[(y * w + x0) * 4..(y * w + x1) * 4]); }
        self.clip_tex = Some(ctx.load_texture("clip_img", egui::ColorImage::from_rgba_unmultiplied([cw, ch], &out), Default::default()));
        self.clip_img = Some((cw as u32, ch as u32, out, r[2] - r[0], r[3] - r[1]));
        self.tool = EditTool::Paste;
        self.toast("Area copiata: clicca sulla pagina dove vuoi incollarla (anche in un'altra scheda)".into());
    }
    /// Immagine personalizzata (timbro/firma/logo): la sceglie l'utente, poi clicca dove metterla.
    fn pick_image(&mut self, ctx: &egui::Context) {
        let Some(path) = rfd::FileDialog::new().add_filter("Immagini", &["png", "jpg", "jpeg"]).pick_file() else { return };
        match image::open(&path) {
            Ok(img) => {
                let img = if img.width() > 1200 { img.resize(1200, 1200, image::imageops::FilterType::Triangle) } else { img };
                let rgba = img.to_rgba8();
                let (iw, ih) = (rgba.width(), rgba.height());
                let wpt = 190.0_f32.min(iw as f32);
                let hpt = wpt * ih as f32 / iw.max(1) as f32;
                self.clip_tex = Some(ctx.load_texture("clip_img", egui::ColorImage::from_rgba_unmultiplied([iw as usize, ih as usize], rgba.as_raw()), Default::default()));
                self.clip_img = Some((iw, ih, rgba.into_raw(), wpt, hpt));
                self.tool = EditTool::Paste;
                self.toast("Immagine pronta: clicca sulla pagina dove vuoi metterla".into());
            }
            Err(e) => self.toast(format!("Immagine non leggibile: {e}")),
        }
    }
    /// Finestra per disegnare la firma col mouse (o col dito sulle tavolette).
    fn sign_window(&mut self, ctx: &egui::Context) {
        if !self.sign_open { return; }
        let mut open = true;
        let mut done = false;
        egui::Window::new(tr(self.st.lang, "La tua firma", "Your signature")).open(&mut open).collapsible(false).resizable(false)
            .pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            ui.label(tr(self.st.lang, "Disegna la firma nel riquadro tenendo premuto il mouse. Poi premi «Usa questa firma» e clicca sulla pagina dove metterla.", "Draw your signature in the box holding the mouse button. Then press Use this signature and click on the page where it goes."));
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(520.0, 170.0), egui::Sense::drag());
            ui.painter().rect_filled(rect, 4.0, Color32::WHITE);
            ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.4_f32, Color32::from_gray(120)));
            ui.painter().line_segment([egui::pos2(rect.left() + 16.0, rect.bottom() - 34.0), egui::pos2(rect.right() - 16.0, rect.bottom() - 34.0)], egui::Stroke::new(1.0_f32, Color32::from_gray(190)));
            let norm = |p: egui::Pos2| (((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0), ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0));
            if resp.drag_started() { self.sign_cur.clear(); if let Some(p) = resp.interact_pointer_pos() { self.sign_cur.push(norm(p)); } }
            if resp.dragged() { if let Some(p) = resp.interact_pointer_pos() { let n = norm(p); if self.sign_cur.last().map_or(true, |&l| (l.0 - n.0).abs() + (l.1 - n.1).abs() > 0.004) { self.sign_cur.push(n); } } }
            if resp.drag_stopped() && self.sign_cur.len() > 1 { let cur = std::mem::take(&mut self.sign_cur); self.sign_strokes.push(cur); }
            let col = Color32::from_rgb(23, 54, 93);
            for stroke in self.sign_strokes.iter().chain(std::iter::once(&self.sign_cur)) {
                let sp: Vec<egui::Pos2> = stroke.iter().map(|&(x, y)| egui::pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height())).collect();
                if sp.len() > 1 { ui.painter().add(egui::Shape::line(sp, egui::Stroke::new(2.2_f32, col))); }
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.sign_strokes.is_empty(), Button::new(RichText::new(tr(self.st.lang, "Usa questa firma", "Use this signature")).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(170.0, 34.0))).clicked() { done = true; }
                if ui.button(tr(self.st.lang, "Cancella", "Clear")).clicked() { self.sign_strokes.clear(); self.sign_cur.clear(); }
                ui.label(RichText::new(tr(self.st.lang, "La firma resta solo in questo programma, niente viene inviato fuori.", "Your signature stays in this program only, nothing is sent out.")).weak().small());
            });
        });
        if done { self.sign_open = false; self.tool = EditTool::Sign; self.toast("Firma pronta: clicca sulla pagina dove vuoi metterla".into()); }
        if !open { self.sign_open = false; }
    }
    /// Barra degli strumenti dell'editor (sotto la barra del titolo).
    fn editor_bar(&mut self, ctx: &egui::Context, di: usize) {
        let mut save = false;
        let mut apply_sel = false;
        egui::TopBottomPanel::top("editor_bar")
            .frame(egui::Frame::none().fill(Color32::from_rgb(255, 248, 225)).inner_margin(egui::Margin::symmetric(8.0, 5.0)))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr(self.st.lang, "MODIFICA", "EDIT")).strong().color(ACCENT));
                    for t in [EditTool::ModifyText, EditTool::Select, EditTool::Text, EditTool::Highlight, EditTool::Underline, EditTool::Strike, EditTool::Note, EditTool::Rect, EditTool::Circle, EditTool::Ink, EditTool::Sign, EditTool::Stamp, EditTool::CopyArea, EditTool::Paste] {
                        if ui.selectable_label(self.tool == t, t.label(self.st.lang)).clicked() { self.tool = t; self.edit_color = t.default_color(); }
                    }
                    ui.separator();
                    ui.label(tr(self.st.lang, "Colore", "Color"));
                    ui.color_edit_button_srgb(&mut self.edit_color);
                    ui.label(tr(self.st.lang, "Testo", "Text"));
                    ui.add(egui::Slider::new(&mut self.edit_size, 8.0..=36.0).suffix(" pt").fixed_decimals(0));
                    ui.label(tr(self.st.lang, "Linea", "Line"));
                    ui.add(egui::Slider::new(&mut self.edit_width, 1.0..=6.0).fixed_decimals(1));
                });
                if self.tool == EditTool::Stamp || self.tool == EditTool::Sign || self.tool == EditTool::Paste || self.tool == EditTool::CopyArea {
                    ui.horizontal_wrapped(|ui| {
                        if self.tool == EditTool::Stamp {
                            ui.label(tr(self.st.lang, "Timbro:", "Stamp:"));
                            for t in if self.st.lang == Lang::En { ["APPROVED", "PAID", "RECEIVED", "CONFORMING", "URGENT", "COPY"] } else { ["APPROVATO", "PAGATO", "RICEVUTO", "CONFORME", "URGENTE", "COPIA"] } {
                                if ui.selectable_label(self.stamp_text == t, t).clicked() { self.stamp_text = t.into(); }
                            }
                            ui.label(tr(self.st.lang, "oppure scrivi il tuo:", "or type your own:"));
                            ui.add(egui::TextEdit::singleline(&mut self.stamp_text).desired_width(170.0));
                            ui.label(RichText::new(tr(self.st.lang, "poi clicca sulla pagina", "then click on the page")).weak().small());
                        }
                        if self.tool == EditTool::Sign {
                            if ui.button(if self.sign_strokes.is_empty() { tr(self.st.lang, "Disegna la firma…", "Draw your signature…") } else { tr(self.st.lang, "Ridisegna la firma…", "Redraw signature…") }).clicked() { self.sign_open = true; }
                            ui.label(RichText::new(if self.sign_strokes.is_empty() { tr(self.st.lang, "prima disegna la firma, poi clicca sulla pagina", "draw your signature first, then click on the page") } else { tr(self.st.lang, "clicca sulla pagina dove mettere la firma", "click on the page where the signature goes") }).weak().small());
                        }
                        if self.tool == EditTool::CopyArea {
                            ui.label(RichText::new(tr(self.st.lang, "Trascina un rettangolo sulla pagina: l'area viene copiata come immagine.", "Drag a rectangle on the page: the area is copied as an image.")).weak().small());
                        }
                        if self.tool == EditTool::Paste {
                            if let Some(t) = &self.clip_tex { ui.image(egui::load::SizedTexture::new(t.id(), Vec2::new(54.0, 34.0))); }
                            ui.label(RichText::new(if self.clip_img.is_some() { tr(self.st.lang, "clicca sulla pagina dove incollare", "click on the page where to paste") } else { tr(self.st.lang, "niente da incollare: usa prima «Copia area» o «Immagine…»", "nothing to paste: use Copy area or Custom image first") }).weak().small());
                        }
                        if ui.button(tr(self.st.lang, "Immagine personalizzata…", "Custom image…")).on_hover_text(tr(self.st.lang, "Timbro, firma o logo da un file PNG/JPG: poi clicca dove metterlo", "Stamp, signature or logo from a PNG/JPG file: then click where to place it")).clicked() { self.pick_image(ctx); }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    let (n_edits, dirty, can_undo, can_redo) = self.docs.get(di)
                        .map(|d| (d.edits.len(), d.dirty, !d.undo.is_empty(), !d.redo.is_empty())).unwrap_or((0, false, false, false));
                    if ui.add_enabled(self.sel.is_some(), Button::new("Applica alla selezione")).on_hover_text("Evidenzia/sottolinea/barra il testo selezionato (scegli prima lo strumento)").clicked() { apply_sel = true; }
                    if ui.add_enabled(self.sel_edit.map_or(false, |(d0, _)| d0 == di), Button::new("Elimina elemento")).clicked() { self.delete_sel_edit(di); }
                    if ui.add_enabled(can_undo, Button::new("Annulla (Ctrl+Z)")).clicked() { self.undo_edit(di); }
                    if ui.add_enabled(can_redo, Button::new("Ripristina (Ctrl+Y)")).clicked() { self.redo_edit(di); }
                    if ui.add_enabled(n_edits > 0, Button::new(RichText::new("Salva copia con modifiche… (Ctrl+S)").strong().color(Color32::WHITE)).fill(ACCENT)).clicked() { save = true; }
                    ui.label(RichText::new(format!("{n_edits} modifiche{}", if dirty { " · non salvate" } else { "" })).small());
                    ui.label(RichText::new(tr(self.st.lang, "«Modifica testo»: clicca una riga o trascina sul pezzo da correggere, il carattere resta originale. Puoi stampare subito, senza salvare.", "Edit text: click a line or drag over the piece to fix, the original font is kept. You can print right away, without saving.")).weak().small());
                });
            });
        if apply_sel { self.apply_markup_to_selection(); }
        if save { self.save_edited_copy(di); }
    }
    /// Finestrella per scrivere testo/nota dopo il clic o il trascinamento sulla pagina.
    fn pending_text_window(&mut self, ctx: &egui::Context) {
        let Some(mut pt) = self.pending_text.take() else { return };
        let keys = self.dlg_keys(ctx, Dlg::Text);
        let (mut ok, mut cancel, mut open) = (false, keys.esc, true);
        if !matches!(self.top_dlg(), Some(top) if top != Dlg::Text)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)) { ok = true; }
        let (mut id_first, mut id_last) = (None, None);
        let title = if pt.note { "Nota" } else if pt.original.is_some() { "Modifica testo esistente" } else { "Testo da aggiungere" };
        egui::Window::new(title).open(&mut open).collapsible(false).resizable(false)
            .pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            ui.set_min_width(420.0);
            ui.label(if pt.note { "Scrivi la nota: nel PDF comparirà come commento (icona gialla). Invio va a capo, Ctrl+Invio conferma." } else if pt.original.is_some() { tr(self.st.lang, "Correggi solo questa parte: il carattere resta quello originale. Trascina sul testo per scegliere un pezzo più piccolo o più grande. Invio va a capo, Ctrl+Invio conferma.", "Edit only this part: the original font is kept. Drag over the text to choose a smaller or larger piece. Enter for a new line, Ctrl+Enter to confirm.") } else { "Scrivi il testo: comparirà sulla pagina nella posizione scelta. Invio va a capo, Ctrl+Invio conferma." });
            if pt.para_text.is_some() {
                let mut para = pt.para;
                if ui.checkbox(&mut para, tr(self.st.lang, "Modifica intero paragrafo (casella di testo, carattere standard)", "Edit whole paragraph (text box, standard font)")).changed() {
                    pt.para = para;
                    pt.text = if para { pt.para_text.clone().unwrap_or_default() } else { pt.original.clone().unwrap_or_default() };
                }
            }
            let r = ui.add(egui::TextEdit::multiline(&mut pt.text).hint_text("Scrivi qui…").desired_width(420.0).desired_rows(4));
            if pt.first { r.request_focus(); pt.first = false; }
            id_first = Some(r.id);
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new(if pt.original.is_some() { "Sostituisci" } else { "Aggiungi" }).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(110.0, 32.0))).clicked() { ok = true; }
                let r = ui.add(Button::new("Annulla").min_size(Vec2::new(110.0, 32.0)));
                id_last = Some(r.id);
                if r.clicked() { cancel = true; }
            });
        });
        self.dlg_finish(ctx, Dlg::Text, &keys, id_first, id_last, None);
        if ok {
            let txt = pt.text.trim().to_string();
            if !txt.is_empty() && pt.doc < self.docs.len() {
                let kind = if pt.note { EditKind::Note(txt) }
                    else if pt.para { EditKind::ReplacePara { text: txt } }
                    else if let Some(original) = pt.original.clone() { EditKind::Replace { original, text: txt } }
                    else { EditKind::Text(txt) };
                let rect = if pt.para { pt.para_rect } else { pt.rect };
                let e = Edit { page: pt.page, kind, rect, color: self.edit_color, size: pt.size, width: self.edit_width };
                self.add_edit(pt.doc, e);
            }
            return;
        }
        if cancel || !open { return; }
        self.pending_text = Some(pt);
    }
    /// Conferma chiusura con modifiche non salvate. Restituisce true se si puo' chiudere subito.
    fn confirm_close_window(&mut self, ctx: &egui::Context) {
        let Some(what) = self.confirm_close else { return };
        let keys = self.dlg_keys(ctx, Dlg::Close);
        // Invio senza fuoco = Annulla (sicuro): salvare o buttare le modifiche va scelto col Tab/clic
        let (mut save, mut discard, mut cancel, mut open) = (false, false, keys.enter || keys.esc, true);
        let (mut id_first, mut id_last) = (None, None);
        egui::Window::new("Modifiche non salvate").open(&mut open).collapsible(false).resizable(false)
            .pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            ui.set_min_width(400.0);
            ui.label("Ci sono modifiche non ancora salvate in una copia. Se chiudi ora, andranno perse.");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let r = ui.add(Button::new(RichText::new("Salva copia…").strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(130.0, 32.0)));
                id_first = Some(r.id);
                if r.clicked() { save = true; }
                if ui.add(Button::new("Chiudi senza salvare").min_size(Vec2::new(160.0, 32.0))).clicked() { discard = true; }
                let r = ui.add(Button::new("Annulla").min_size(Vec2::new(90.0, 32.0)));
                id_last = Some(r.id);
                if r.clicked() { cancel = true; }
            });
        });
        self.dlg_finish(ctx, Dlg::Close, &keys, id_first, id_last, id_last);
        if cancel || !open { self.confirm_close = None; return; }
        if save {
            let di = match what { ConfirmClose::Doc(i) => Some(i), _ => if let Tab::Doc(i) = self.tab { Some(i) } else { self.docs.iter().position(|d| d.dirty) } };
            let saved = di.map(|i| self.save_edited_copy(i)).unwrap_or(false);
            if !saved { return; } // salvataggio annullato: resta la conferma
            if !self.pending_save.is_empty() {
                // prima la finestra «Proteggi con password»: chiude solo a salvataggio
                // riuscito; se l'utente annulla li', questa conferma ricompare
                self.close_after_save = Some(what);
                self.confirm_close = None;
                return;
            }
        }
        if save || discard {
            self.confirm_close = None;
            match what {
                ConfirmClose::Doc(i) => {
                    if i < self.docs.len() { self.docs.remove(i); }
                    self.tab = match self.tab { Tab::Doc(j) if j == i => Tab::Home, Tab::Doc(j) if j > i => Tab::Doc(j - 1), t => t };
                    self.show_print = false; self.pv = None; self.pv_raw = None; self.sel = None; self.sel_edit = None;
                }
                ConfirmClose::All => { self.docs.clear(); self.tab = Tab::Home; self.show_print = false; self.pv = None; self.pv_raw = None; self.sel = None; self.sel_edit = None; }
                ConfirmClose::Quit => { self.allow_close = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            }
        }
    }
    /// Copia in memoria del documento con le modifiche applicate: serve per stampare
    /// (e vedere in anteprima) senza dover prima salvare la copia su file.
    fn build_edited_doc(&self, di: usize) -> Result<PdfDocument<'static>, String> { self.build_edited_doc_ex(di, false) }
    fn build_edited_doc_ex(&self, di: usize, skip_choice_stamp: bool) -> Result<PdfDocument<'static>, String> {
        let d = self.docs.get(di).ok_or("Documento non trovato")?;
        let mut dest = self.pdfium.create_new_pdf().map_err(|e| format!("Creazione del PDF non riuscita: {e}"))?;
        dest.pages_mut().copy_page_range_from_document(&d.pdf, 0..=(d.sizes.len() - 1) as u16, 0)
            .map_err(|e| format!("Copia delle pagine non riuscita: {e}"))?;
        let font = edit_fonts(&mut dest);
        for e in &d.edits {
            let mut page = dest.pages().get(e.page as u16).map_err(|x| format!("Pagina {} non raggiungibile: {x}", e.page + 1))?;
            apply_edit_annotation(&mut page, &dest, font, e)?;
        }
        if d.form_dirty {
            for p in 0..d.sizes.len() {
                if let Ok(mut page) = dest.pages().get(p as u16) {
                    stamp_form_values(&mut page, &dest, font[0], &d.form, p, skip_choice_stamp);
                }
            }
        }
        Ok(dest)
    }
    /// Aggiorna la cache delle copie modificate per i documenti indicati (solo se cambiati).
    fn refresh_edited(&mut self, ids: &[u64]) {
        for &id in ids {
            let Some(di) = self.docs.iter().position(|d| d.id == id) else { continue };
            if self.docs[di].edits.is_empty() && !self.docs[di].form_dirty {
                self.edited_cache.remove(&id); self.edited_rev.remove(&id);
            } else if self.edited_rev.get(&id) != Some(&self.docs[di].edits_rev) {
                if let Ok(doc) = self.build_edited_doc(di) {
                    self.edited_rev.insert(id, self.docs[di].edits_rev);
                    self.edited_cache.insert(id, doc);
                }
            }
        }
    }
    /// Salva una copia del documento con le modifiche come annotazioni PDF standard.
    /// L'originale non viene mai sovrascritto. Restituisce true se il file e' stato scritto.
    fn save_edited_copy(&mut self, di: usize) -> bool {
        let Some((doc_path, doc_name, edits, n_pages)) = self.docs.get(di).map(|d| (d.path.clone(), d.name.clone(), d.edits.clone(), d.sizes.len())) else { return false };
        if edits.is_empty() && !self.docs[di].form_dirty { self.toast("Nessuna modifica da salvare: aggiungi prima testo, evidenziazioni o forme".into()); return false; }
        let stem = doc_path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(doc_name);
        let mut dlg = rfd::FileDialog::new().set_title("Salva copia con modifiche").set_file_name(format!("{stem} (modificato).pdf")).add_filter("PDF", &["pdf"]);
        if let Some(dir) = doc_path.parent() { dlg = dlg.set_directory(dir); }
        let Some(mut path) = dlg.save_file() else { return false };
        if path.extension().map(|e| e.to_string_lossy().to_lowercase()) != Some("pdf".to_string()) { path.set_extension("pdf"); }
        let same = std::fs::canonicalize(&path).ok().zip(std::fs::canonicalize(&doc_path).ok()).map(|(a, b)| a == b).unwrap_or(path == doc_path);
        if same {
            err("Per sicurezza il prototipo non sovrascrive il PDF originale.\nScegli un nome diverso per la copia con le modifiche.");
            return false;
        }
        let _ = n_pages;
        let only_form = edits.is_empty();
        // scrittura sul temporaneo: la destinazione viene sostituita solo dopo la
        // finestra con la spunta «Proteggi con password» (annullando resta intatta)
        let tmp = pdfprotect::tmp_path(&path);
        let result = (|| -> Result<(), String> {
            if only_form {
                // solo moduli: salvataggio vero dei campi AcroForm
                self.docs[di].pdf.save_to_file(&tmp).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", tmp.display()))?;
                let _ = write_choice_values(&tmp, &self.docs[di].form);
                return Ok(());
            }
            let dest = self.build_edited_doc_ex(di, true)?;
            dest.save_to_file(&tmp).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", tmp.display()))?;
            if write_choice_values(&tmp, &self.docs[di].form).is_err() {
                // campo a tendina non scrivibile nel campo vero: ripiego sul valore scritto in pagina
                let dest2 = self.build_edited_doc(di)?;
                dest2.save_to_file(&tmp).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", tmp.display()))?;
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                let nome = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.queue_save(tmp, path, format!("Copia con modifiche salvata: {nome}"), pdfprotect::AfterSave::EditedCopy(di));
                true
            }
            Err(e) => { let _ = std::fs::remove_file(&tmp); err(&e); false }
        }
    }

    /// Texture della miniatura di una pagina (resa a bassa risoluzione la prima volta che serve).
    fn thumb_tex(&mut self, ctx: &egui::Context, di: usize, page: usize) -> Option<egui::TextureHandle> {
        let id = self.docs.get(di)?.id;
        if let Some(t) = self.thumbs.get(&(id, page)) { return Some(t.clone()); }
        let (w, h, b) = render(&self.docs[di].pdf, page, 120)?;
        let t = ctx.load_texture("thumb", egui::ColorImage::from_rgba_unmultiplied([w, h], &b), egui::TextureOptions::LINEAR);
        if self.thumbs.len() > 240 { self.thumbs.clear(); }
        self.thumbs.insert((id, page), t.clone());
        Some(t)
    }

    /// Mini anteprime delle pagine accanto al documento: clic su una miniatura per saltare a quella pagina.
    fn thumbs_panel(&mut self, ctx: &egui::Context, di: usize) {
        let (n, cur) = { let d = &self.docs[di]; (d.sizes.len(), d.cur) };
        let mut go = None;
        egui::SidePanel::left("page_thumbs").resizable(false).exact_width(158.0)
            .frame(egui::Frame::none().fill(Color32::from_gray(232)).inner_margin(egui::Margin::symmetric(4.0, 4.0)))
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("PAGINE · {n}")).strong().small().color(ACCENT));
                ui.add_space(2.0);
                let row_h = 152.0;
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_h, n, |ui, range| {
                    for p in range {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h - 8.0), egui::Sense::click());
                        if p == cur { ui.painter().rect_filled(rect.shrink(2.0), 4.0, Color32::from_rgb(250, 218, 218)); }
                        if resp.hovered() { ui.painter().rect_stroke(rect.shrink(2.0), 4.0, egui::Stroke::new(1.5_f32, ACCENT)); }
                        if resp.has_focus() { ui.painter().rect_stroke(rect.shrink(2.0), 4.0, egui::Stroke::new(2.5_f32, ACCENT)); }
                        if let Some(t) = self.thumb_tex(ctx, di, p) {
                            let sz = t.size_vec2();
                            let max = Vec2::new(rect.width() - 14.0, rect.height() - 24.0);
                            let k = (max.x / sz.x).min(max.y / sz.y);
                            let s = Vec2::new(sz.x * k, sz.y * k);
                            let r = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.center().y - 5.0), s);
                            ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, Color32::from_gray(150)));
                        }
                        ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 7.0), egui::Align2::CENTER_CENTER, (p + 1).to_string(), egui::FontId::proportional(11.0), Color32::from_gray(60));
                        if resp.clicked() { go = Some(p); }
                    }
                });
            });
        if let Some(p) = go { self.docs[di].cur = p; self.sel = None; self.jump = false; self.scroll_reset = Some(false); }
    }

    /// Avvia la stampa delle schede indicate (nell'ordine dato). `all_pages` = true: tutte le pagine di ogni scheda (STAMPA TUTTO).
    /// Solo «Stampa subito» (`quick`) aspetta `QUICK_SECS` secondi e mostra vicino al tasto un riepilogo con Annulla;
    /// le altre stampe partono subito.
    fn print_docs(&mut self, idx: &[usize], all_pages: bool, quick: bool) {
        if self.st.printer.is_empty() { err("Nessuna stampante selezionata"); return; }
        let mut st = self.st.clone();
        if all_pages { st.sel = PageSel::All; }
        let ids: Vec<u64> = idx.iter().filter_map(|&i| self.docs.get(i).map(|d| d.id)).collect();
        if ids.is_empty() { return; }
        let c = st.copies.max(1) as usize;
        let total: usize = ids.iter().filter_map(|id| self.docs.iter().find(|d| d.id == *id))
            .map(|d| sheets_for(&st, d.id, &pages_for(&st, d.cur, d.sizes.len())).len() * c).sum();
        if total == 0 { err("Nessuna pagina da stampare con l'intervallo scelto"); return; }
        self.refresh_edited(&ids); // le modifiche non salvate vanno in stampa lo stesso
        let start = if quick { st.quick_start() } else { Instant::now() };
        self.task.push(PrintTask { ids, items: vec![], group: false, st, di: 0, job: None, sheets: vec![], order: vec![], pos: 0, area: (595.0, 842.0, 72.0), last: None, total, done: 0, cancel: false, quick, start, pdf: None, pdf_dest: None, pdf_pages: vec![], jpgs: HashMap::new() });
    }

    /// SALVA IN PDF: compone gli stessi fogli della stampa (pagine, esclusioni, scala, colore, copie) e li
    /// scrive in un file PDF scelto dall'utente, senza inviare niente alla stampante e senza driver virtuali.
    fn save_pdf(&mut self, idx: &[usize], all_pages: bool) {
        let mut st = self.st.clone();
        if all_pages { st.sel = PageSel::All; }
        let ids: Vec<u64> = idx.iter().filter_map(|&i| self.docs.get(i).map(|d| d.id)).collect();
        if ids.is_empty() { return; }
        let (mut nome, mut dir) = ("PDF Pro CP".to_string(), None);
        if let Some(d) = idx.first().and_then(|&i| self.docs.get(i)) {
            nome = if all_pages { "PDF Pro CP - tutte le schede".to_string() } else {
                format!("{} (stampa)", d.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| d.name.clone()))
            };
            dir = d.path.parent().map(|p| p.to_path_buf());
        }
        let mut dlg = rfd::FileDialog::new().set_title("Salva in PDF").set_file_name(format!("{nome}.pdf")).add_filter("PDF", &["pdf"]);
        if let Some(d) = dir { dlg = dlg.set_directory(d); }
        let Some(mut path) = dlg.save_file() else { return; };
        if path.extension().map(|e| e.to_string_lossy().to_lowercase()) != Some("pdf".to_string()) { path.set_extension("pdf"); }
        let c = st.copies.max(1) as usize;
        let total: usize = ids.iter().filter_map(|id| self.docs.iter().find(|d| d.id == *id))
            .map(|d| sheets_for(&st, d.id, &pages_for(&st, d.cur, d.sizes.len())).len() * c).sum();
        if total == 0 { err("Nessuna pagina da salvare con l'intervallo scelto"); return; }
        // testo selezionabile: le pagine originali vengono copiate nel nuovo PDF (nessuna rasterizzazione)
        if st.pdf_text && st.nup == 1 && st.poster < 2 && st.scale != ScaleMode::Custom {
            let tmp = pdfprotect::tmp_path(&path);
            match self.save_pdf_vector(idx, &st, &tmp) {
                Ok(np) => {
                    let nome = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    self.queue_save(tmp, path, format!("PDF salvato con testo selezionabile: {nome} ({np} pagine)"), pdfprotect::AfterSave::None);
                }
                Err(e) => { let _ = std::fs::remove_file(&tmp); err(&e); }
            }
            return;
        }
        self.refresh_edited(&ids);
        self.task.push(PrintTask { ids, items: vec![], group: false, st, di: 0, job: None, sheets: vec![], order: vec![], pos: 0, area: (self.paper.0, self.paper.1, 300.0), last: None, total, done: 0, cancel: false, quick: false, start: Instant::now(), pdf: Some(pdfprotect::tmp_path(&path)), pdf_dest: Some(path), pdf_pages: vec![], jpgs: HashMap::new() });
    }

    /// Salva in PDF copiando le pagine originali: testo selezionabile e ricercabile, file leggero.
    /// Rispetta intervallo, esclusioni, ordine e copie; le pagine restano come sono (niente scala o ritocchi).
    fn save_pdf_vector(&self, idx: &[usize], st: &Settings, path: &std::path::Path) -> Result<usize, String> {
        let mut dest = self.pdfium.create_new_pdf().map_err(|e| format!("Creazione del PDF non riuscita: {e}"))?;
        let c = st.copies.max(1) as usize;
        let mut jobs: Vec<(&Doc, usize)> = Vec::new(); // (documento, pagina)
        for &i in idx {
            let Some(d) = self.docs.get(i) else { continue };
            let pages = pages_for(st, d.cur, d.sizes.len());
            if pages.is_empty() { continue; }
            if st.collate { for _ in 0..c { for &p in &pages { jobs.push((d, p)); } } }
            else { for &p in &pages { for _ in 0..c { jobs.push((d, p)); } } }
        }
        if jobs.is_empty() { return Err("Nessuna pagina da salvare con l'intervallo scelto".into()); }
        let font = edit_fonts(&mut dest);
        for (d, p) in &jobs {
            let at = dest.pages().len();
            dest.pages_mut().copy_page_range_from_document(&d.pdf, *p as u16..=*p as u16, at)
                .map_err(|e| format!("Copia della pagina non riuscita: {e}"))?;
            for e in d.edits.iter().filter(|e| e.page == *p) {
                let mut page = dest.pages().get(at).map_err(|x| format!("Pagina non raggiungibile: {x}"))?;
                apply_edit_annotation(&mut page, &dest, font, e)?;
            }
        }
        dest.save_to_file(path).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", path.display()))?;
        Ok(jobs.len())
    }


    /// UNISCI IN PDF: le pagine scelte dalle varie schede (gruppo) in un nuovo PDF,
    /// un foglio composto per pagina, con le stesse impostazioni della stampa
    /// (N su 1, scala/spostamento personalizzati, colore). Le copie vengono ripetute
    /// come in stampa. Nessuna stampa viene inviata; scrittura atomica.
    fn save_group_pdf(&mut self, items: Vec<(u64, usize)>) {
        if items.is_empty() { err("Nessuna pagina scelta da unire in PDF"); return; }
        let st = self.st.clone();
        let ids: Vec<u64> = items.iter().map(|x| x.0).collect();
        self.refresh_edited(&ids); // le modifiche non salvate vanno anche nel PDF unito
        let sheets = sheets_for_items(&st, &items);
        if sheets.is_empty() { return; }
        let total = sheets.len() * st.copies.max(1) as usize;
        let dir = items.first().and_then(|(id, _)| self.docs.iter().find(|d| d.id == *id)).and_then(|d| d.path.parent().map(|p| p.to_path_buf()));
        let mut dlg = rfd::FileDialog::new().set_title("Unisci le pagine scelte in un PDF")
            .set_file_name("Pagine unite (PDF Pro CP).pdf").add_filter("PDF", &["pdf"]);
        if let Some(d) = dir { dlg = dlg.set_directory(d); }
        let Some(mut path) = dlg.save_file() else { return };
        if path.extension().map(|e| e.to_string_lossy().to_lowercase()) != Some("pdf".to_string()) { path.set_extension("pdf"); }
        // testo selezionabile: pagine originali copiate, solo quando il foglio composto
        // coincide con la pagina originale (1 su 1, niente poster/scala/toni)
        let tone_on = st.bright != 0 || st.contrast != 0 || st.satur != 0 || st.invert || st.color == ColorMode::Bw;
        if st.pdf_text && st.nup == 1 && st.poster < 2 && st.scale != ScaleMode::Custom && !tone_on {
            let tmp = pdfprotect::tmp_path(&path);
            match self.save_group_pdf_vector(&items, &st, &tmp) {
                Ok(np) => {
                    let nome = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    self.queue_save(tmp, path, format!("PDF unito salvato con testo selezionabile: {nome} ({np} pagine)"), pdfprotect::AfterSave::None);
                }
                Err(e) => { let _ = std::fs::remove_file(&tmp); err(&e); }
            }
            return;
        }
        self.task.push(PrintTask { ids: vec![], items, group: true, st, di: 0, job: None, sheets: vec![], order: vec![], pos: 0, area: (self.paper.0, self.paper.1, 300.0), last: None, total, done: 0, cancel: false, quick: false, start: Instant::now(), pdf: Some(pdfprotect::tmp_path(&path)), pdf_dest: Some(path), pdf_pages: vec![], jpgs: HashMap::new() });
        let _ = ids;
    }

    /// Unione vettoriale: copia le pagine originali scelte (anche da file diversi)
    /// nell'ordine del gruppo, ripetendo le copie come in stampa.
    fn save_group_pdf_vector(&self, items: &[(u64, usize)], st: &Settings, path: &std::path::Path) -> Result<usize, String> {
        let mut dest = self.pdfium.create_new_pdf().map_err(|e| format!("Creazione del PDF non riuscita: {e}"))?;
        let c = st.copies.max(1) as usize;
        let order: Vec<usize> = if st.collate { (0..c).flat_map(|_| 0..items.len()).collect() }
            else { (0..items.len()).flat_map(|i| std::iter::repeat(i).take(c)).collect() };
        if order.is_empty() { return Err("Nessuna pagina da unire".into()); }
            let font = edit_fonts(&mut dest);
        for &k in &order {
            let (id, p) = items[k];
            let Some(d) = self.docs.iter().find(|d| d.id == id) else { continue };
            let at = dest.pages().len();
            dest.pages_mut().copy_page_range_from_document(&d.pdf, p as u16..=p as u16, at)
                .map_err(|e| format!("Copia della pagina non riuscita: {e}"))?;
            for e in d.edits.iter().filter(|e| e.page == p) {
                let mut page = dest.pages().get(at).map_err(|x| format!("Pagina non raggiungibile: {x}"))?;
                apply_edit_annotation(&mut page, &dest, font, e)?;
            }
        }
        dest.save_to_file(path).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", path.display()))?;
        Ok(order.len())
    }

    /// Anteprima reale del primo foglio composto del gruppo (finestra STAMPA TUTTO):
    /// si ricompone solo quando cambiano pagine scelte o impostazioni rilevanti.

    /// File da condividere per la scheda attiva e avviso da mostrare.
    /// In PDF Pro CP con modifiche non salvate si condivide una copia temporanea CON le
    /// modifiche (nome chiaro): l'originale vecchio non viene mai inviato di nascosto.
    fn share_target(&mut self, di: usize) -> Result<(PathBuf, String), String> {
        let d = self.docs.get(di).ok_or("Nessuna scheda aperta")?;
        if !d.edits.is_empty() {
            let stem = d.path.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| d.name.clone());
            let dir = std::env::temp_dir().join("PDFProCP-condivisione");
            std::fs::create_dir_all(&dir).map_err(|e| format!("Cartella temporanea non creata: {e}"))?;
            let path = dir.join(format!("{stem} (con modifiche).pdf"));
            let dest = self.build_edited_doc(di)?;
            let tmp = path.with_extension("pdf.tmp");
            dest.save_to_file(&tmp).map_err(|e| format!("Non riesco a scrivere «{}»: {e}", tmp.display()))?;
            if path.exists() { let _ = std::fs::remove_file(&path); }
            std::fs::rename(&tmp, &path).map_err(|e| format!("Non riesco a completare la copia con modifiche: {e}"))?;
            return Ok((path, "copia con le modifiche non salvate".to_string()));
        }
        Ok((d.path.clone(), String::new()))
    }

    /// Azione del menu File > Condividi… sulla scheda attiva.
    fn share_current(&mut self, act: share::Act, ctx: &egui::Context) {
        let Some(di) = (if let Tab::Doc(i) = self.tab { Some(i) } else { None }) else {
            self.toast("Apri prima un PDF da condividere".into()); return;
        };
        match self.share_target(di) {
            Ok((path, note)) => match share::run(act, &path, &note, ctx, self.st.lang == Lang::En) {
                Ok(m) => self.toast(m),
                Err(e) => err(&e),
            },
            Err(e) => err(&e),
        }
    }


    /// STAMPA A GRUPPO: le pagine scelte (anche da file diversi) vanno in un unico lavoro e vengono impaginate
    /// insieme, cosi' il 2 su 1 puo' affiancare per esempio pagina 1 del primo file e pagina 3 del secondo.
    fn print_group(&mut self, items: Vec<(u64, usize)>) {
        if self.st.printer.is_empty() { err("Nessuna stampante selezionata"); return; }
        if items.is_empty() { err("Nessuna pagina scelta per la stampa a gruppo".into()); return; }
        let st = self.st.clone();
        let ids: Vec<u64> = items.iter().map(|x| x.0).collect();
        self.refresh_edited(&ids);
        let sheets = sheets_for_items(&st, &items);
        if sheets.is_empty() { return; }
        let total = sheets.len() * st.copies.max(1) as usize;
        self.task.push(PrintTask { ids: vec![], items, group: true, st, di: 0, job: None, sheets: vec![], order: vec![], pos: 0, area: (595.0, 842.0, 72.0), last: None, total, done: 0, cancel: false, quick: false, start: Instant::now(), pdf: None, pdf_dest: None, pdf_pages: vec![], jpgs: HashMap::new() });
    }

    /// Elenco delle pagine scelte per la stampa a gruppo (documento + pagina, nell'ordine delle schede).
    fn group_items(&self) -> Vec<(u64, usize)> {
        let mut v = Vec::new();
        for (id, spec) in &self.grp_pages {
            let Some(d) = self.docs.iter().find(|d| d.id == *id) else { continue };
            let mut tmp = self.st.clone();
            tmp.sel = PageSel::Custom;
            tmp.custom = spec.clone();
            for p in pages_for(&tmp, d.cur, d.sizes.len()) { v.push((*id, p)); }
        }
        v
    }

    /// Riquadro della stampa a gruppo, usato dalle finestre di stampa: pagine scelte scheda per scheda
    /// (anche da file diversi) unite in un unico lavoro. Restituisce true quando si preme STAMPA A GRUPPO.
    /// Allinea l'elenco delle pagine scelte alle schede aperte (nuove schede: tutte le pagine).
    fn group_sync(&mut self) {
        let gp: Vec<(u64, String)> = self.docs.iter().map(|d| {
            let spec = self.grp_pages.iter().find(|(id, _)| *id == d.id).map(|x| x.1.clone()).unwrap_or_else(|| format!("1-{}", d.sizes.len()));
            (d.id, spec)
        }).collect();
        self.grp_pages = gp;
    }

    /// Sezione «Pagine da unire tra schede» della finestra Stampa normale: pagine scelte
    /// scheda per scheda (anche da file diversi) impaginate insieme in un unico lavoro.
    fn group_ui(&mut self, ui: &mut egui::Ui) {
        self.group_sync();
        let names: Vec<(String, usize)> = self.docs.iter().map(|d| (d.name.clone(), d.sizes.len())).collect();
        ui.checkbox(&mut self.grp_use, RichText::new("Usa le pagine scelte qui sotto (gruppo)").strong().size(13.5));
        ui.label(RichText::new("Es. «1» nella prima scheda e «4» nella seconda: con 2 su 1 finiscono sullo stesso foglio. «1-3, 5» · «2x3» = pagina 2 tre volte · vuoto = nessuna pagina.").weak().small());
        ui.add_enabled_ui(self.grp_use, |ui| {
            egui::ScrollArea::vertical().id_salt("grp_files").drag_to_scroll(false).max_height(96.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, (name, np)) in names.iter().enumerate() {
                    let Some((_, spec)) = self.grp_pages.get_mut(i) else { continue };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}. {}", i + 1, short(name, 26))).size(13.0));
                        ui.label(RichText::new(format!("({np} pag.)")).weak().small());
                        ui.add(egui::TextEdit::singleline(spec).hint_text("pagine").desired_width(120.0).font(egui::FontId::proportional(14.0)));
                    });
                }
            });
        });
    }

    /// Compone un foglio del lavoro (con cache dell'ultimo foglio reso) e lo invia alla stampante oppure lo
    /// aggiunge al PDF che si sta salvando.
    fn send_sheet(&self, t: &mut PrintTask, s: usize) -> Result<(), String> {
        if t.last.as_ref().map(|l| l.0) != Some(s) {
            let (aw, ah, _) = t.area;
            let (w, h, mut b) = compose(&self.pdfium, &self.docs, &self.edited_cache, &t.sheets[s].items, (aw, ah), &t.st, 300.0 / 72.0, true, t.sheets[s].tile).ok_or("Rendering della pagina non riuscito")?;
            if t.pdf.is_none() { for q in b.chunks_exact_mut(4) { q.swap(0, 2); } } // RGBA -> BGRA per GDI
            t.last = Some((s, w, h, b));
        }
        if t.pdf.is_some() { // salvataggio in PDF: ogni foglio diventa una pagina del file
            let jpeg = match t.jpgs.get(&s) {
                Some(j) => j.clone(),
                None => {
                    let Some(l) = t.last.as_ref() else { return Ok(()) };
                    let j = jpeg_rgb(&l.3, l.1, l.2)?;
                    t.jpgs.insert(s, j.clone()); j
                }
            };
            let (w, h) = t.last.as_ref().map(|l| (l.1, l.2)).unwrap_or((1, 1));
            t.pdf_pages.push(PdfPage { jpeg, w: w as u32, h: h as u32, pw: t.area.0, ph: t.area.1 });
            return Ok(());
        }
        if let (Some(l), Some(job)) = (t.last.as_ref(), t.job.as_ref()) {
            let (aw, ah, dpi) = t.area;
            let f = dpi / 72.0;
            job.page(&l.3, l.1 as i32, l.2 as i32, 0, 0, (aw * f) as i32, (ah * f) as i32);
        }
        Ok(())
    }

    /// Un passo per ogni lavoro di stampa in corso (anche piu' lavori insieme). Quando un lavoro finisce,
    /// e' in coda nella stampante e il suo cerchio di caricamento sparisce.
    fn print_step(&mut self, ctx: &egui::Context) {
        if self.task.is_empty() { return; }
        let mut running = std::mem::take(&mut self.task);
        let mut kept: Vec<PrintTask> = Vec::with_capacity(running.len());
        let now = Instant::now();
        let mut wait = false;
        for mut t in running.drain(..) {
            if t.cancel {
                if let Some(j) = t.job.as_mut() { j.abort(); }
                if let Some(p) = t.pdf.as_ref() { let _ = std::fs::remove_file(p); }
                self.toast(if t.pdf.is_some() { "Salvataggio in PDF annullato".into() } else { "Stampa annullata".into() });
                continue;
            }
            if now < t.start { // attesa prima di iniziare: si puo' annullare o continuare a lavorare nel frattempo
                wait = true;
                kept.push(t);
                continue;
            }
            match self.advance(&mut t) {
                Ok(true) => kept.push(t),
                Ok(false) => {
                    if let Some(p) = t.pdf.as_ref() {
                        let dest = t.pdf_dest.clone().unwrap_or_else(|| p.clone());
                        let nome = dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        self.queue_save(p.clone(), dest, format!("PDF salvato: {nome}"), pdfprotect::AfterSave::None);
                    } else {
                        let p = t.st.printer.clone();
                        let cosa = if t.group { format!("{} fogli in coda", t.sheets.len()) } else { format!("{} schede in coda", t.ids.len()) };
                        self.toast(format!("Lavoro inviato a «{p}» ({cosa})"));
                    }
                }
                Err(e) => { if let Some(j) = t.job.as_mut() { j.abort(); } if let Some(p) = t.pdf.as_ref() { let _ = std::fs::remove_file(p); } err(&e); }
            }
        }
        let busy = !kept.is_empty();
        self.task = kept;
        if wait { ctx.request_repaint_after(Duration::from_millis(100)); }
        else if busy { ctx.request_repaint(); }
    }

    /// Esegue un'unita' di lavoro: apre il lavoro di una scheda, oppure invia un foglio, oppure chiude il lavoro (che va in coda).
    fn advance(&self, t: &mut PrintTask) -> Result<bool, String> {
        if t.pdf.is_some() { return self.advance_pdf(t); } // salvataggio in PDF: un solo file con tutti i fogli
        if t.group { // stampa a gruppo: un solo lavoro con le pagine scelte da piu' file
            if t.job.is_none() {
                if t.pos >= t.order.len() && t.pos > 0 { return Ok(false); }
                let sheets = sheets_for_items(&t.st, &t.items);
                if sheets.is_empty() { return Err("Nessuna pagina da stampare".into()); }
                let (c, ns) = (t.st.copies.max(1) as usize, sheets.len());
                t.sheets = sheets;
                t.order = if t.st.collate { (0..c).flat_map(|_| 0..ns).collect() } else { (0..ns).flat_map(|s| std::iter::repeat(s).take(c)).collect() };
                let stored: Option<Vec<u8>> = if t.st.drv_printer == t.st.printer && !t.st.drv_mode.is_empty() { Some(from_hex(&t.st.drv_mode)) } else { None };
                let dm = spool::print_devmode(&t.st.printer, stored.as_deref(), t.st.duplex.devmode());
                let job = spool::Job::new(&t.st.printer, "PDF Pro CP - gruppo", dm.as_deref()).or_else(|e| if dm.is_some() { spool::Job::new(&t.st.printer, "PDF Pro CP - gruppo", None) } else { Err(e) })?;
                t.area = job.area(); t.pos = 0; t.last = None; t.job = Some(job);
                return Ok(true);
            }
            if t.pos < t.order.len() {
                self.send_sheet(t, t.order[t.pos])?;
                t.pos += 1; t.done += 1;
                return Ok(true);
            }
            t.job = None;
            return Ok(false);
        }
        if t.job.is_none() { // apri la scheda successiva
            if t.di >= t.ids.len() { return Ok(false); }
            let Some(d) = self.docs.iter().find(|d| d.id == t.ids[t.di]) else { t.di += 1; return Ok(true); }; // scheda chiusa nel frattempo
            let pages = pages_for(&t.st, d.cur, d.sizes.len());
            if pages.is_empty() { return Err(format!("Nessuna pagina da stampare in {}", d.name)); }
            t.sheets = sheets_for(&t.st, d.id, &pages);
            let (c, ns) = (t.st.copies.max(1) as usize, t.sheets.len());
            t.order = if t.st.collate { (0..c).flat_map(|_| 0..ns).collect() } else { (0..ns).flat_map(|s| std::iter::repeat(s).take(c)).collect() };
            let stored: Option<Vec<u8>> = if t.st.drv_printer == t.st.printer && !t.st.drv_mode.is_empty() { Some(from_hex(&t.st.drv_mode)) } else { None };
            let dm = spool::print_devmode(&t.st.printer, stored.as_deref(), t.st.duplex.devmode());
            let job = spool::Job::new(&t.st.printer, &d.name, dm.as_deref()).or_else(|e| if dm.is_some() { spool::Job::new(&t.st.printer, &d.name, None) } else { Err(e) })?;
            t.area = job.area(); t.pos = 0; t.last = None; t.job = Some(job);
            return Ok(true);
        }
        if t.pos < t.order.len() { // invia un foglio
            if !self.docs.iter().any(|d| d.id == t.ids[t.di]) { // scheda chiusa nel frattempo
                if let Some(j) = t.job.as_mut() { j.abort(); }
                t.job = None; t.di += 1; return Ok(true);
            }
            self.send_sheet(t, t.order[t.pos])?;
            t.pos += 1; t.done += 1;
            return Ok(true);
        }
        t.job = None; // chiude il lavoro: la scheda e' in coda nella stampante
        t.di += 1;
        Ok(true)
    }

    /// Un passo del salvataggio in PDF: compone un foglio per volta e alla fine scrive il file scelto,
    /// con tutti i fogli (anche di schede diverse) in un unico documento.
    fn advance_pdf(&self, t: &mut PrintTask) -> Result<bool, String> {
        if t.group { // UNISCI IN PDF: un solo file con i fogli del gruppo (copie ripetute)
            if t.sheets.is_empty() && t.di == 0 {
                let sheets = sheets_for_items(&t.st, &t.items);
                if sheets.is_empty() { return Err("Nessuna pagina da unire".into()); }
                let (c, ns) = (t.st.copies.max(1) as usize, sheets.len());
                t.sheets = sheets;
                t.order = if t.st.collate { (0..c).flat_map(|_| 0..ns).collect() } else { (0..ns).flat_map(|s| std::iter::repeat(s).take(c)).collect() };
                t.pos = 0; t.last = None; t.jpgs.clear(); t.di = 1;
                return Ok(true);
            }
            if t.pos < t.order.len() {
                self.send_sheet(t, t.order[t.pos])?;
                t.pos += 1; t.done += 1;
                return Ok(true);
            }
            let path = t.pdf.clone().ok_or("File di destinazione mancante")?;
            if t.pdf_pages.is_empty() { return Err("Nessuna pagina da unire".into()); }
            atomic_write(&path, &build_pdf(&t.pdf_pages))?;
            return Ok(false);
        }
        if t.sheets.is_empty() { // apre la scheda successiva
            if t.di >= t.ids.len() {
                let path = t.pdf.clone().ok_or("File di destinazione mancante")?;
                if t.pdf_pages.is_empty() { return Err("Nessuna pagina da salvare".into()); }
                atomic_write(&path, &build_pdf(&t.pdf_pages))?;
                return Ok(false);
            }
            let Some(d) = self.docs.iter().find(|d| d.id == t.ids[t.di]) else { t.di += 1; return Ok(true) }; // scheda chiusa nel frattempo
            let pages = pages_for(&t.st, d.cur, d.sizes.len());
            if pages.is_empty() { return Err(format!("Nessuna pagina da salvare in {}", d.name)); }
            t.sheets = sheets_for(&t.st, d.id, &pages);
            let (c, ns) = (t.st.copies.max(1) as usize, t.sheets.len());
            t.order = if t.st.collate { (0..c).flat_map(|_| 0..ns).collect() } else { (0..ns).flat_map(|s| std::iter::repeat(s).take(c)).collect() };
            t.pos = 0; t.last = None; t.jpgs.clear();
            return Ok(true);
        }
        if t.pos < t.order.len() { // aggiunge un foglio al PDF
            self.send_sheet(t, t.order[t.pos])?;
            t.pos += 1; t.done += 1;
            return Ok(true);
        }
        t.sheets.clear(); t.order.clear(); t.last = None; t.di += 1; // scheda finita: passa alla successiva
        Ok(true)
    }

    /// STAMPA TUTTO: tutte le schede aperte (ognuna per intero), in sequenza, con un solo messaggio di conferma.
    fn print_all(&mut self) {
        if !self.docs.is_empty() { self.show_pall = true; }
    }

    /// STAMPA TUTTO semplificata: copie in sezione separata e sobria, riepilogo breve, conferma.
    fn pall_window(&mut self, ctx: &egui::Context) {
        // Visione semplice e sobria (correzione Jos 24 dic): niente gruppo/unione qui,
        // quella sta nella finestra Stampa normale. Caratteri moderati, copie in una
        // sezione separata ma senza esagerare.
        let n = self.docs.len();
        if n == 0 { self.show_pall = false; return; }
        let keys = self.dlg_keys(ctx, Dlg::Pall);
        let (mut open, mut go, mut one, mut change, mut cancel) =
            (true, keys.enter, false, false, keys.esc);
        let (mut id_first, mut id_last, mut id_def) = (None, None, None);
        let scr = ctx.screen_rect();
        let win_w = (scr.width() - 16.0).clamp(560.0, 700.0);
        egui::Window::new("STAMPA TUTTO").open(&mut open).collapsible(false).resizable(true)
            .default_width(win_w).min_width(540.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.set_min_width(win_w - 24.0);
            {
                let s = ui.style_mut();
                s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
                s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
                s.spacing.button_padding = Vec2::new(12.0, 6.0);
                s.spacing.interact_size.y = 28.0;
            }
            ui.spacing_mut().item_spacing.y = 6.0;
            // valori ricalcolati a ogni fotogramma: le copie aggiornano subito il totale
            let c = self.st.copies.max(1);
            let nup = self.st.nup.max(1) as usize;
            let pagine: usize = self.docs.iter().map(|d| d.sizes.len()).sum();
            let fogli: usize = self.docs.iter().map(|d| sheets_for(&self.st, d.id, &(0..d.sizes.len()).collect::<Vec<_>>()).len()).sum();
            let colore = match self.st.color { ColorMode::Color => "Colori", ColorMode::Auto => "Automatico", ColorMode::Bw => "Bianco e nero" };
            let stampante = if self.st.printer.is_empty() { "(nessuna)".to_string() } else { self.st.printer.clone() };
            let scala_txt = if self.st.poster >= 2 { format!("Poster {} × {}", self.st.poster, self.st.poster) }
                else { match self.st.scale {
                    ScaleMode::Fit => "Adatta alla pagina".to_string(),
                    ScaleMode::Actual => "Dimensioni reali (100%)".to_string(),
                    ScaleMode::Custom => format!("Personalizzata {}% · spostamento X {:+.0} mm, Y {:+.0} mm",
                        self.st.pct.clamp(10, 400), self.st.shift_x, self.st.shift_y),
                } };
            ui.label(RichText::new("Stampare tutte le schede aperte con le impostazioni attuali?").strong().size(17.0));
            // ===== Copie a sinistra, TOTALE FOGLI grande a destra (correzione Jos 19:00) =====
            egui::Frame::group(ui.style()).fill(Color32::from_rgb(253, 242, 242))
                .stroke(egui::Stroke::new(2.0_f32, ACCENT)).inner_margin(egui::Margin::same(10.0)).show(ui, |ui| {
                ui.set_min_width(win_w - 48.0);
                ui.horizontal_top(|ui| {
                    // ---- sinistra: numero di copie ----
                    ui.vertical(|ui| {
                        ui.set_width(372.0);
                        ui.label(RichText::new("COPIE CHE STANNO PER ESSERE STAMPATE").strong().size(15.0).color(ACCENT));
                        ui.horizontal(|ui| {
                            let r = ui.add(Button::new(RichText::new("−").strong().size(22.0)).min_size(Vec2::splat(44.0)));
                            id_first = Some(r.id);
                            if r.on_hover_text("Una copia in meno").clicked() {
                                self.st.copies = self.st.copies.saturating_sub(1).max(1); self.st.save();
                            }
                            ui.label(RichText::new(format!("{c}")).strong().size(32.0).color(ACCENT));
                            if ui.add(Button::new(RichText::new("+").strong().size(22.0)).min_size(Vec2::splat(44.0)))
                                .on_hover_text("Una copia in più").clicked() {
                                self.st.copies = (self.st.copies + 1).min(99); self.st.save();
                            }
                            ui.label(RichText::new(if c == 1 { "copia per ogni file" } else { "copie per ogni file" }).size(15.0));
                            let mut typed = self.st.copies;
                            if ui.add(egui::DragValue::new(&mut typed).range(1..=99)).changed() {
                                self.st.copies = typed.clamp(1, 99); self.st.save();
                            }
                        });
                        if c > 1 {
                            ui.label(RichText::new(format!("⚠ Attenzione: verranno stampate {c} copie di ogni file.")).strong().size(14.5).color(ACCENT));
                        }
                    });
                    // ---- destra: totale fogli, numero ben piu' grande ----
                    ui.vertical(|ui| {
                        ui.set_width(238.0);
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            ui.label(RichText::new("TOTALE FOGLI").strong().size(15.0).color(ACCENT));
                            ui.label(RichText::new(format!("{}", fogli * c as usize)).strong().size(46.0).color(ACCENT));
                            ui.label(RichText::new(format!("{fogli} fogli per copia × {c} {}", if c == 1 { "copia" } else { "copie" })).weak().size(13.5));
                        });
                    });
                });
            });
            // ===== Riepilogo breve =====
            ui.group(|ui| {
                ui.set_min_width(win_w - 44.0);
                ui.label(format!("Schede aperte: {n} · Pagine in tutte le schede: {pagine}"));
                if self.st.poster >= 2 {
                    ui.label(format!("Fogli per copia: {fogli} (poster {} × {})", self.st.poster, self.st.poster));
                } else {
                    ui.label(format!("Fogli per copia: {fogli} · {nup} {} per foglio", if nup == 1 { "pagina" } else { "pagine" }));
                }
                ui.label(format!("Stampante: {stampante}"));
                ui.label(format!("Colore: {colore}{}", if self.st.invert { " · colori invertiti (negativo)" } else { "" }));
                ui.label(format!("Ingrandimento: {scala_txt}"));
                ui.horizontal_wrapped(|ui| {
                    let two = self.st.nup == 2 && self.st.poster < 2;
                    let mut b = Button::new(RichText::new(if two { "Affiancate (2 su 1): attiva" } else { "Affianca 2 pagine (2 su 1)" }).size(14.5)
                        .color(if two { Color32::WHITE } else { Color32::from_gray(30) })).min_size(Vec2::new(230.0, 34.0));
                    if two { b = b.fill(ACCENT); }
                    if ui.add(b).on_hover_text("Mette due pagine per foglio (2 su 1); premilo di nuovo per tornare a una pagina per foglio").clicked() {
                        if two { self.st.nup = 1; } else { self.st.nup = 2; self.st.poster = 0; }
                        self.st.save();
                    }
                    if self.st.poster >= 2 { ui.label(RichText::new("Poster attivo: le pagine per foglio non vengono usate.").weak().size(13.5)); }
                });
                ui.label(RichText::new("Le schede vengono stampate nell'ordine in cui sono disposte. Per unire pagine di schede diverse usa la finestra Stampa.").weak().size(13.5));
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(Button::new(RichText::new("STAMPA").strong().size(15.0).color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(130.0, 38.0)));
                id_def = Some(r.id);
                if r.on_hover_text("Stampa tutte le schede aperte, ognuna per intero").clicked() { go = true; }
                if ui.add(Button::new(RichText::new("CAMBIA IMPOSTAZIONI").size(14.5)).min_size(Vec2::new(190.0, 38.0)))
                    .on_hover_text("Apre le impostazioni di stampa").clicked() { change = true; }
                if c > 1 && ui.add(Button::new(RichText::new("1 COPIA PER FILE").size(14.5)).min_size(Vec2::new(170.0, 38.0)))
                    .on_hover_text("Imposta 1 copia per file e stampa").clicked() { one = true; }
                let r = ui.add(Button::new(RichText::new("ANNULLA").size(14.5)).min_size(Vec2::new(110.0, 38.0)));
                id_last = Some(r.id);
                if r.on_hover_text("Chiude senza stampare").clicked() { cancel = true; }
            });
        });
        self.dlg_finish(ctx, Dlg::Pall, &keys, id_first, id_last, id_def);
        let all: Vec<usize> = (0..n).collect();
        if go { self.show_pall = false; self.print_docs(&all, true, false); }
        else if one { self.show_pall = false; self.st.copies = 1; self.st.save(); self.print_docs(&all, true, false); }
        else if change { // impostazioni di stampa: lì il pulsante principale stampa tutte le schede
            self.show_pall = false;
            if !matches!(self.tab, Tab::Doc(_)) { self.tab = Tab::Doc(0); }
            self.show_print = true; self.drv_sync = true; self.draft = self.st.clone(); self.prev = 0; self.pv = None; self.pv_raw = None; self.pa_mode = true;
        }
        else if cancel || !open { self.show_pall = false; }
    }

    /// Avvia in un thread il controllo della versione piu' recente: l'interfaccia non si blocca.
    fn check_updates(&mut self, ctx: &egui::Context) {
        if self.upd_rx.is_some() { return; }
        self.upd = Upd::Wait;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || { let r = latest_version(); let _ = tx.send(r); ctx.request_repaint(); });
        self.upd_rx = Some(rx);
    }

    /// Scarica e avvia l'installer dell'ultima versione: il programma si chiude per aggiornare i file.
    fn install_update(&mut self, ctx: &egui::Context) {
        if self.inst_rx.is_some() { return; }
        let go = rfd::MessageDialog::new().set_title("Installa l'ultima versione")
            .set_description("Il programma scarica l'installer dell'ultima versione da GitHub e lo avvia.\nPDF Pro CP si chiuderà: salva il lavoro aperto prima di continuare.\n\nContinuare?")
            .set_buttons(rfd::MessageButtons::YesNo).show() == rfd::MessageDialogResult::Yes;
        if !go { return; }
        self.inst = Inst::Wait;
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || { let r = download_and_run(); let _ = tx.send(r); ctx.request_repaint(); });
        self.inst_rx = Some(rx);
    }

    /// Stampa subito la scheda indicata; con piu' di una copia chiede conferma.
    fn print_one(&mut self, di: usize) {
        // anche «Stampa subito» segue il fronte/retro del driver, come la finestra di stampa
        self.sync_duplex_from_driver();
        let c = self.st.copies;
        if c > 1 && self.st.ask_copies && !confirm("Stampa", &format!("Sicuro di voler stampare {c} copie del file?\n\n{}", self.docs[di].name)) { return; }
        self.print_docs(&[di], false, true);
    }

    /// Finestra Impostazioni: si modifica una copia e si applica/salva con "Salva".
    fn settings_window(&mut self, ctx: &egui::Context) {
        let keys = self.dlg_keys(ctx, Dlg::Cfg);
        let (mut open, mut save, mut cancel, mut reset) = (true, keys.enter, keys.esc, false);
        let (mut id_first, mut id_last, mut id_def) = (None, None, None);
        let (mut cfg_drv, mut take) = (false, false);
        let l = self.cfg.lang; // lingua scelta nella finestra: cambia subito, anche prima di "Salva"
        egui::Window::new(tr(l, "Impostazioni", "Settings")).open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            ui.set_min_width(470.0);
            ui.horizontal(|ui| {
                for (i, n) in [tr(l, "Generale", "General"), tr(l, "Stampa", "Printing")].into_iter().enumerate() {
                    let r = ui.selectable_label(self.cfg_tab == i, RichText::new(n).size(16.0));
                    if i == 0 { id_first = Some(r.id); }
                    if r.clicked() { self.cfg_tab = i; }
                }
            });
            ui.separator();
            if self.cfg_tab == 0 {
                ui.group(|ui| {
                    ui.label(RichText::new(tr(l, "Lingua", "Language")).strong().color(ACCENT));
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.cfg.lang, Lang::It, "Italiano");
                        ui.radio_value(&mut self.cfg.lang, Lang::En, "English");
                    });
                    ui.label(RichText::new(tr(l, "La lingua vale per questa finestra e si salva con «Salva». Italiano resta la lingua predefinita del programma.", "The language applies to this window and is stored with “Save”. Italian remains the default language of the program.")).weak().small());
                });
                ui.group(|ui| {
                    ui.label(RichText::new(tr(l, "Avvio e finestre", "Startup and windows")).strong().color(ACCENT));
                    ui.checkbox(&mut self.cfg.background, tr(l, "Apri sempre la finestra in secondo piano (non ruba il focus)", "Always open the window in the background (it does not take focus)"));
                    ui.label(RichText::new(tr(l, "Aprendo altri PDF con il programma già aperto, restano nella sua finestra senza portarla davanti.", "When other PDFs are opened while the program is already running, they stay in its window without bringing it to the front.")).weak());
                    ui.checkbox(&mut self.cfg.start_max, tr(l, "Avvia sempre ingrandita", "Always start maximized"));
                });
                ui.group(|ui| {
                    ui.label(RichText::new(tr(l, "Visualizzazione", "View")).strong().color(ACCENT));
                    ui.horizontal(|ui| {
                        ui.label(tr(l, "Strumento iniziale:", "Initial tool:"));
                        ui.radio_value(&mut self.cfg.start_pan, false, tr(l, "Seleziona testo", "Select text"));
                        ui.radio_value(&mut self.cfg.start_pan, true, tr(l, "Sposta pagina", "Move page"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr(l, "Vista iniziale:", "Initial view:"));
                        ui.radio_value(&mut self.cfg.fit_page, false, tr(l, "Larghezza", "Width"));
                        ui.radio_value(&mut self.cfg.fit_page, true, tr(l, "Pagina intera", "Whole page"));
                    });
                    ui.separator();
                    ui.label(RichText::new(tr(l, "Pagine all'avvio:", "Pages at startup:")).small());
                    ui.radio_value(&mut self.cfg.view, PageView::Thumbs, tr(l, "Mini anteprime sulla sinistra", "Thumbnails on the left"));
                    ui.radio_value(&mut self.cfg.view, PageView::Facing, tr(l, "Pagine affiancate (2 per volta)", "Facing pages (2 at a time)"));
                    ui.radio_value(&mut self.cfg.view, PageView::Last, tr(l, "Come al precedente avvio (salva le modifiche)", "As on the previous start (saves changes)"));
                    ui.label(RichText::new(tr(l, "Con l'ultima scelta la vista cambiata dal menu File > Visualizzazione pagine viene salvata a ogni modifica.", "With the last choice, the view changed from the File > Page view menu is saved on every change.")).weak().small());
                });
            } else {
                ui.group(|ui| {
                    ui.label(RichText::new(tr(l, "All'avvio del programma", "At program startup")).strong().color(ACCENT));
                    ui.radio_value(&mut self.cfg.start_mode, StartMode::Last, tr(l, "Usa le ultime impostazioni di stampa utilizzate", "Use the last print settings used"));
                    ui.radio_value(&mut self.cfg.start_mode, StartMode::Mine, tr(l, "Usa le mie impostazioni predefinite (qui sotto)", "Use my default settings (below)"));
                    ui.checkbox(&mut self.cfg.reset_std, tr(l, "Ripristina sempre la stampa standard (1 su 1, tutte le pagine)", "Always restore standard printing (1 per sheet, all pages)"));
                    ui.checkbox(&mut self.cfg.use_driver_defaults, tr(l, "Usa le impostazioni predefinite del driver (es. fronte/retro)", "Use the driver defaults (e.g. duplex)"));
                });
                ui.add_enabled_ui(self.cfg.start_mode == StartMode::Mine, |ui| {
                    ui.group(|ui| {
                        ui.label(RichText::new(tr(l, "Le mie impostazioni predefinite", "My default settings")).strong().color(ACCENT));
                        ui.horizontal(|ui| {
                            ui.label(tr(l, "Stampante:", "Printer:"));
                            egui::ComboBox::from_id_salt("cfg_pr").width(300.0).selected_text(self.cfg.mine.printer.clone()).show_ui(ui, |ui| {
                                for p in &self.printers { ui.selectable_value(&mut self.cfg.mine.printer, p.clone(), p); }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr(l, "Copie:", "Copies:"));
                            ui.add(egui::DragValue::new(&mut self.cfg.mine.copies).range(1..=99));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr(l, "Colore:", "Color:"));
                            ui.radio_value(&mut self.cfg.mine.color, ColorMode::Color, tr(l, "Colori", "Color"));
                            ui.radio_value(&mut self.cfg.mine.color, ColorMode::Auto, tr(l, "Automatico", "Automatic"));
                            ui.radio_value(&mut self.cfg.mine.color, ColorMode::Bw, tr(l, "Bianco e nero", "Black and white"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr(l, "Fronte/retro:", "Duplex:"));
                            ui.radio_value(&mut self.cfg.mine.duplex, DuplexMode::Fronte, tr(l, "Fronte", "Front"));
                            ui.radio_value(&mut self.cfg.mine.duplex, DuplexMode::Vertical, tr(l, "Verticale", "Vertical"));
                            ui.radio_value(&mut self.cfg.mine.duplex, DuplexMode::Horizontal, tr(l, "Orizzontale", "Horizontal"));
                        });
                        ui.horizontal(|ui| {
                            if ui.add(Button::new(tr(l, "Impostazioni driver stampante…", "Printer driver settings…")).min_size(Vec2::new(250.0, 32.0))).clicked() { cfg_drv = true; }
                            if !self.cfg.mine.drv_mode.is_empty() { ui.label(RichText::new(tr(l, "attive", "active")).weak()); }
                        });
                        if ui.add(Button::new(tr(l, "Prendi le impostazioni di stampa attuali", "Take the current print settings")).min_size(Vec2::new(250.0, 32.0))).clicked() { take = true; }
                    });
                });
                ui.group(|ui| {
                    ui.label(RichText::new(tr(l, "Conferme", "Confirmations")).strong().color(ACCENT));
                    ui.checkbox(&mut self.cfg.ask_copies, tr(l, "Chiedi conferma quando stampo più di una copia", "Ask for confirmation when printing more than one copy"));
                    ui.checkbox(&mut self.cfg.quick_wait, tr(l, "Mostra l'avviso di annullamento per 3 secondi prima di «Stampa subito»", "Show the 3-second cancel notice before Quick print"))
                        .on_hover_text(tr(l, "Si può togliere anche con «Non mostrare più» nell'avviso; senza avviso la stampa subito parte subito", "It can also be turned off with 'Don't show again' in the notice; without the notice Quick print starts immediately"));
                });
            }
            ui.separator();
            ui.label(RichText::new(format!("{}: {}", tr(l, "Salvate in", "Saved in"), Settings::path().map(|p| p.display().to_string()).unwrap_or_default())).weak().small());
            ui.horizontal(|ui| {
                let r = ui.add(Button::new(RichText::new(tr(l, "Salva", "Save")).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(110.0, 34.0)));
                id_def = Some(r.id);
                if r.clicked() { save = true; }
                if ui.add(Button::new(tr(l, "Annulla", "Cancel")).min_size(Vec2::new(90.0, 34.0))).clicked() { cancel = true; }
                let r = ui.add(Button::new(tr(l, "Ripristina predefinite", "Restore defaults")).min_size(Vec2::new(170.0, 34.0)));
                id_last = Some(r.id);
                if r.clicked() { reset = true; }
            });
        });
        self.dlg_finish(ctx, Dlg::Cfg, &keys, id_first, id_last, id_def);
        if reset { let p = self.cfg.printer.clone(); self.cfg = Settings::default(); self.cfg.printer = p; }
        if cfg_drv {
            if self.cfg.mine.printer.is_empty() { self.cfg.mine.printer = self.st.printer.clone(); }
            let cur = if self.cfg.mine.drv_printer == self.cfg.mine.printer && !self.cfg.mine.drv_mode.is_empty() { Some(from_hex(&self.cfg.mine.drv_mode)) } else { None };
            if let Some(dm) = spool::driver_dialog(&self.cfg.mine.printer, cur.as_deref()) {
                self.cfg.mine.drv_printer = self.cfg.mine.printer.clone();
                self.cfg.mine.drv_mode = to_hex(&dm);
            }
        }
        if take { self.cfg.mine = PrintPrefs::from_settings(&self.st); }
        if save {
            if self.cfg.view == PageView::Last { self.cfg.thumb_on = self.thumb_panel; self.cfg.facing = self.facing; }
            self.st = self.cfg.clone();
            self.st.save();
            match self.cfg.view {
                PageView::Thumbs => { self.thumb_panel = true; self.facing = false; }
                PageView::Facing => { self.thumb_panel = false; self.facing = true; }
                PageView::Last => { self.thumb_panel = self.cfg.thumb_on; self.facing = self.cfg.facing; }
            }
            self.show_cfg = false;
            self.toast(tr(self.st.lang, "Impostazioni salvate", "Settings saved").into());
        }
        if cancel || !open { self.show_cfg = false; }
    }

    /// DEVMODE salvato per la stampante scelta (solo se appartiene a quella stampante).
    fn saved_devmode(&self) -> Option<Vec<u8>> {
        if self.draft.drv_printer == self.draft.printer && !self.draft.drv_mode.is_empty() { Some(from_hex(&self.draft.drv_mode)) } else { None }
    }

    /// Rilegge le preferenze del driver: prima le impostazioni scelte in «Impostazioni driver stampante…»,
    /// poi quelle salvate da Windows per la stampante. Così fronte/retro e orientamento impostati nel driver
    /// si vedono subito nella finestra di stampa.
    fn refresh_driver(&mut self) {
        let dm = self.saved_devmode();
        self.drv_info = spool::driver_prefs(&self.draft.printer, dm.as_deref()).filter(|p| p.duplex != 0)
            .or_else(|| spool::driver_prefs(&self.draft.printer, None));
    }

    /// Allinea il fronte/retro alle impostazioni del driver (usato da «Stampa subito», che non apre la finestra).
    fn sync_duplex_from_driver(&mut self) {
        let dm = if self.st.drv_printer == self.st.printer && !self.st.drv_mode.is_empty() { Some(from_hex(&self.st.drv_mode)) } else { None };
        let p = spool::driver_prefs(&self.st.printer, dm.as_deref()).filter(|p| p.duplex != 0)
            .or_else(|| spool::driver_prefs(&self.st.printer, None));
        if let Some(d) = p.and_then(|p| DuplexMode::from_driver(p.duplex)) { self.st.duplex = d; }
    }

    /// Spunta Verticale oppure Orizzontale in base al fronte/retro salvato nel driver.
    fn duplex_from_driver(&mut self) {
        if let Some(d) = self.drv_info.and_then(|p| DuplexMode::from_driver(p.duplex)) { self.draft.duplex = d; }
    }

    fn print_dialog(&mut self, ctx: &egui::Context, di: usize) {
        let keys = self.dlg_keys(ctx, Dlg::Print);
        let (mut open, mut go, mut cancel, mut drv, mut drv_reset, mut pdf_go, mut grp_go, mut grp_pdf) = (true, keys.enter, keys.esc, false, false, false, false, false);
        let (mut id_first, mut id_last, mut id_def) = (None, None, None);
        let n = self.docs[di].sizes.len();
        // le impostazioni del driver valgono solo per la stampante per cui sono state fatte
        if self.draft.drv_printer != self.draft.printer { self.draft.drv_mode.clear(); }
        // a ogni apertura il fronte/retro riparte da come è impostato il driver (anche se è stato cambiato nel frattempo)
        if self.drv_sync {
            self.drv_sync = false;
            self.refresh_driver();
            self.duplex_from_driver();
        }
        // cambiando stampante le selezioni ripartono dalle preferenze salvate nel driver (colore/b/n, fronte/retro, copie)
        if self.drv_key != self.draft.printer {
            self.drv_key = self.draft.printer.clone();
            self.refresh_driver();
            if let Some(p) = self.drv_info {
                self.draft.color = if p.mono { ColorMode::Bw } else { ColorMode::Color };
                if p.copies > 1 { self.draft.copies = p.copies.clamp(1, 99); }
            }
            self.duplex_from_driver();
        }
        let pk = (self.draft.printer.clone(), self.draft.drv_mode.clone());
        if self.paper_key != pk {
            let dm = if pk.1.is_empty() { None } else { Some(from_hex(&pk.1)) };
            self.paper = spool::paper_pts(&pk.0, dm.as_deref()).unwrap_or(A4);
            self.paper_key = pk;
        }
        let nup = self.draft.nup.max(1) as usize;
        let pages = pages_for(&self.draft, self.docs[di].cur, n);
        // gruppo/unione tra schede (solo stampa normale, non nelle impostazioni STAMPA TUTTO):
        // con il gruppo attivo l'anteprima mostra i fogli composti delle pagine scelte
        self.group_sync();
        let g_items = if self.pa_mode { Vec::new() } else { self.group_items() };
        let grp_on = self.grp_use && !self.pa_mode && !g_items.is_empty();
        let g_sheets = sheets_for_items(&self.draft, &g_items).len();
        let list = if grp_on { sheets_for_items(&self.draft, &g_items) }
            else { sheets_for(&self.draft, self.docs[di].id, &pages) };
        let sheets = list.len();
        let prev = self.prev.min(sheets.saturating_sub(1));
        // anteprima: il foglio si ricompone solo se cambiano pagine/scala/carta; colore, chiaro/scuro e contrasto si applicano al volo.
        // Il foglio viene reso alla risoluzione mostrata sullo schermo (circa 1,5x i pixel del riquadro): testo piu' nitido e
        // nessun rimpicciolimento pesante della GPU, senza appesantire l'interfaccia (la texture e' anche piu' piccola).
        // Anteprima regolata sulle dimensioni del foglio composto (correzione Jos 19:00):
        // foglio orizzontale (2/6 su 1, pagina orizzontale, carta orizzontale) -> anteprima
        // orizzontale e dritta e finestra piu' larga; foglio verticale -> come prima.
        let first_size = list.get(prev).and_then(|sh| sh.items.first())
            .and_then(|&(id, p)| self.docs.iter().find(|d| d.id == id).and_then(|d| d.sizes.get(p).copied()))
            .unwrap_or_else(|| self.docs[di].sizes.get(self.docs[di].cur).copied().unwrap_or(A4));
        let sheet_land = sheet_landscape(first_size, nup, self.draft.poster >= 2, self.draft.rotate);
        let (disp_land, pv_rot) = preview_transform(sheet_land, self.paper, self.draft.duplex.horizontal());
        let drag_swap = preview_drag_swapped(sheet_land, self.paper, self.draft.duplex.horizontal());
        let (dw, dh) = if disp_land { (self.paper.0.max(self.paper.1), self.paper.0.min(self.paper.1)) }
            else { (self.paper.0.min(self.paper.1), self.paper.0.max(self.paper.1)) };
        let scr = ctx.screen_rect();
        let (box_w, box_h) = if disp_land {
            ((scr.width() - 530.0).clamp(260.0, 380.0), (scr.height() - 330.0).clamp(180.0, 280.0))
        } else {
            ((scr.width() - 530.0).clamp(220.0, 300.0), 360.0)
        };
        let boxk = (box_w / dw).min(box_h / dh);
        let ppp = (boxk * ctx.pixels_per_point() * 1.5).clamp(0.5, 4.0);
        let d0 = &self.draft;
        let rk = RawKey {
            di, prev, sel: d0.sel, custom: d0.custom.clone(), except: d0.except.clone(), nup: d0.nup, border: d0.border, scale: d0.scale, pct: d0.pct,
            shift: ((d0.shift_x * 10.0) as i32, (d0.shift_y * 10.0) as i32),
            rotate: d0.rotate, center: d0.center, paper: (self.paper.0 as i32, self.paper.1 as i32),
            poster: (d0.poster, d0.poster_overlap), edits_rev: self.docs[di].edits_rev, duplex: d0.duplex, res: (ppp * 1000.0) as u32, grp: if grp_on { format!("{:?}|{:?}", g_items, self.docs.iter().map(|d| d.edits_rev).collect::<Vec<_>>()) } else { String::new() },
        };
        { let ids: Vec<u64> = if grp_on { g_items.iter().map(|x| x.0).collect() } else { vec![self.docs[di].id] }; self.refresh_edited(&ids); } // anteprima con le modifiche (anche delle altre schede del gruppo)
        if self.pv_raw.as_ref().map(|r| &r.0) != Some(&rk) {
            self.pv_gen += 1;
            self.pv_raw = list.get(prev)
                .and_then(|sh| compose(&self.pdfium, &self.docs, &self.edited_cache, &sh.items, self.paper, &self.draft, ppp, false, sh.tile))
                .map(|(w, h, b)| match pv_rot {
                    1 => { let (w, h, b) = rot90(w, h, &b); (rk, w, h, b) }
                    -1 => { let (w, h, b) = rot90_inv(w, h, &b); (rk, w, h, b) }
                    _ => (rk, w, h, b),
                });
        }
        let tk: PvKey = (self.pv_gen, self.draft.color, self.draft.bright, self.draft.contrast, self.draft.satur, self.draft.invert);
        if self.pv.as_ref().map(|p| &p.0) != Some(&tk) {
            self.pv = self.pv_raw.as_ref().map(|(_, w, h, b)| {
                let mut t = b.clone();
                tone(&mut t, &self.draft);
                (tk, ctx.load_texture("pv", egui::ColorImage::from_rgba_unmultiplied([*w, *h], &t), egui::TextureOptions::LINEAR))
            });
        }
        let maxh = (ctx.screen_rect().height() - 190.0).max(360.0);
        egui::Window::new("Stampa").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            { // testi compatti: le impostazioni stanno in due colonne senza scendere troppo in basso
                let s = ui.style_mut();
                s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
                s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(12.5));
                s.spacing.button_padding = Vec2::new(8.0, 3.0);
                s.spacing.interact_size.y = 22.0;
                s.spacing.item_spacing.y = 4.0;
                s.spacing.icon_width = 17.0;
                s.spacing.slider_width = 150.0;
            }
            if self.pa_mode {
                ui.label(RichText::new(format!("STAMPA TUTTO: LE IMPOSTAZIONI VALGONO PER TUTTE LE {} SCHEDE APERTE (TUTTE LE PAGINE DI OGNI SCHEDA)", self.docs.len())).strong().color(ACCENT));
                ui.add_space(2.0);
            }
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid(); // barra di scorrimento ben visibile se lo schermo è basso
            egui::ScrollArea::vertical().drag_to_scroll(false).max_height(maxh).auto_shrink([true, true]).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 5.0);
                    // ---- colonna sinistra: tutte le impostazioni, riquadri della stessa larghezza ----
                    ui.vertical(|ui| {
                        ui.set_width(430.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.group(|ui| {
                            ui.set_min_width(410.0);
                            ui.label(RichText::new("Stampante").strong().color(ACCENT));
                            let r = egui::ComboBox::from_id_salt("pr").width(396.0).selected_text(self.draft.printer.clone()).show_ui(ui, |ui| {
                                for p in &self.printers { ui.selectable_value(&mut self.draft.printer, p.clone(), p); }
                            });
                            id_first = Some(r.response.id);
                            ui.horizontal(|ui| {
                                if ui.add(Button::new("Impostazioni driver stampante…").min_size(Vec2::new(262.0, 26.0)))
                                    .on_hover_text("Apre le proprietà del driver: fronte/retro, vassoio, qualità, colore, finitura...").clicked() { drv = true; }
                                if !self.draft.drv_mode.is_empty() && ui.add(Button::new("Azzera").min_size(Vec2::new(56.0, 26.0))).on_hover_text("Torna alle impostazioni predefinite del driver").clicked() { drv_reset = true; }
                            });
                            let mut stato = if self.draft.drv_mode.is_empty() { "Predefinite del driver".to_string() } else { "Impostazioni del driver attive".to_string() };
                            if let Some(p) = self.drv_info {
                                let mut v = vec![if p.mono { "B/N" } else { "COLORI" }];
                                v.push(match p.duplex { 2 => "FRONTE/RETRO VERTICALE", 3 => "FRONTE/RETRO ORIZZONTALE", _ => "SOLO FRONTE" });
                                if p.landscape { v.push("ORIZZONTALE"); }
                                stato.push_str(&format!(" · {}", v.join(" · ")));
                            }
                            ui.label(RichText::new(stato).weak().small());
                            ui.horizontal_wrapped(|ui| {
                                ui.label("Fronte/retro");
                                ui.radio_value(&mut self.draft.duplex, DuplexMode::Fronte, "Fronte")
                                    .on_hover_text("Come è impostato il driver: se non fa fronte/retro si stampa una sola facciata");
                                ui.radio_value(&mut self.draft.duplex, DuplexMode::Vertical, "Verticale")
                                    .on_hover_text("Fronte/retro verticale: la pagina si gira sul lato lungo, come un libro");
                                ui.radio_value(&mut self.draft.duplex, DuplexMode::Horizontal, "Orizzontale")
                                    .on_hover_text("Fronte/retro orizzontale: la pagina si gira sul lato corto, come un blocco a fisarmonica");
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Copie").strong().size(16.0)
                                    .color(if self.draft.copies > 1 { ACCENT } else { Color32::from_gray(30) }));
                                if ui.add(Button::new(RichText::new("-").strong().size(20.0)).min_size(Vec2::new(36.0, 32.0))).clicked() { self.draft.copies = self.draft.copies.saturating_sub(1).max(1); }
                                ui.add(egui::DragValue::new(&mut self.draft.copies).range(1..=99));
                                if ui.add(Button::new(RichText::new("+").strong().size(20.0)).min_size(Vec2::new(36.0, 32.0))).clicked() { self.draft.copies = (self.draft.copies + 1).min(99); }
                                if self.draft.copies > 1 {
                                    ui.label(RichText::new(format!("⚠ {} copie", self.draft.copies)).strong().size(15.0).color(ACCENT));
                                }
                                ui.checkbox(&mut self.draft.collate, "Fascicola");
                                ui.add_space(10.0);
                                ui.label(RichText::new(format!("{n} pagine")).weak());
                            });
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.radio_value(&mut self.draft.sel, PageSel::All, "Tutto");
                                ui.radio_value(&mut self.draft.sel, PageSel::Current, "Corrente");
                                ui.radio_value(&mut self.draft.sel, PageSel::Custom, "Personalizzato");
                                ui.radio_value(&mut self.draft.sel, PageSel::Except, "Escludi")
                                    .on_hover_text("Stampa tutte le pagine tranne quelle indicate (es. tranne la 3 e la 4)");
                            });
                            if self.draft.sel == PageSel::Custom {
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut self.draft.custom).hint_text("1-3, 5").desired_width(180.0));
                                    ui.label(RichText::new("1-3, 5 · 2x3 = pagina 2 tre volte").weak().small());
                                });
                            }
                            if self.draft.sel == PageSel::Except {
                                ui.horizontal(|ui| {
                                    ui.label("Tranne le pagine");
                                    ui.add(egui::TextEdit::singleline(&mut self.draft.except).hint_text("3, 4").desired_width(110.0));
                                    let keep = pages_for(&self.draft, self.docs[di].cur, n).len();
                                    ui.label(RichText::new(format!("{keep} di {n} · vuoto = tutte")).weak().small());
                                });
                            }
                        });
                        ui.group(|ui| {
                            ui.set_min_width(410.0);
                            ui.label(RichText::new("Pagine per foglio e scala").strong().color(ACCENT));
                            ui.horizontal(|ui| {
                                ui.label("Pagine per foglio");
                                egui::ComboBox::from_id_salt("nu").width(80.0).selected_text(format!("{} su 1", self.draft.nup)).show_ui(ui, |ui| {
                                    for k in NUPS { ui.selectable_value(&mut self.draft.nup, k, format!("{k} su 1")); }
                                });
                                ui.add_enabled_ui(self.draft.nup > 1, |ui| ui.checkbox(&mut self.draft.border, "Bordo pagine"));
                            });
                            ui.add_enabled_ui(self.draft.poster < 2, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.radio_value(&mut self.draft.scale, ScaleMode::Fit, "Adatta alla pagina");
                                    ui.add_space(8.0);
                                    ui.radio_value(&mut self.draft.scale, ScaleMode::Actual, "Dimensioni reali (100%)");
                                });
                                ui.radio_value(&mut self.draft.scale, ScaleMode::Custom, "Ingrandimento / riduzione personalizzato (10-400%)");
                                if self.draft.scale == ScaleMode::Custom {
                                    ui.horizontal(|ui| {
                                        if ui.add(Button::new(RichText::new("−").strong().size(20.0)).min_size(Vec2::new(44.0, 36.0)))
                                            .on_hover_text("Riduci del 10%").clicked() {
                                            self.draft.pct = self.draft.pct.saturating_sub(10).clamp(10, 400);
                                        }
                                        ui.label(RichText::new(format!("{}%", self.draft.pct.clamp(10, 400))).strong().size(26.0).color(ACCENT));
                                        if ui.add(Button::new(RichText::new("+").strong().size(20.0)).min_size(Vec2::new(44.0, 36.0)))
                                            .on_hover_text("Ingrandisci del 10%").clicked() {
                                            self.draft.pct = (self.draft.pct + 10).clamp(10, 400);
                                        }
                                        ui.add(egui::DragValue::new(&mut self.draft.pct).range(10..=400).suffix(" %"));
                                    });
                                    ui.add(egui::Slider::new(&mut self.draft.pct, 10..=400).suffix(" %").text("ingrandimento"));
                                    ui.label(RichText::new(if self.draft.nup > 1 {
                                        "Con più pagine per foglio la percentuale è rispetto all'adattamento nella cella (100% = come sempre). Oltre il 100% le pagine escono dai margini e vengono ritagliate ai bordi del foglio."
                                    } else {
                                        "Oltre il 100% la pagina esce dai margini e viene ritagliata ai bordi del foglio: utile per ingrandire una parte della pagina."
                                    }).weak().small());
                                    ui.horizontal(|ui| {
                                        ui.label("Sposta");
                                        ui.add(egui::DragValue::new(&mut self.draft.shift_x).speed(0.5).range(-300.0..=300.0).prefix("X ").suffix(" mm"))
                                            .on_hover_text("Spostamento orizzontale: positivo a destra, negativo a sinistra");
                                        ui.add(egui::DragValue::new(&mut self.draft.shift_y).speed(0.5).range(-300.0..=300.0).prefix("Y ").suffix(" mm"))
                                            .on_hover_text("Spostamento verticale: positivo in basso, negativo in alto");
                                        if ui.add(Button::new("Centra / Azzera").min_size(Vec2::new(110.0, 28.0)))
                                            .on_hover_text("Riporta la pagina al centro del foglio (X 0, Y 0)").clicked() {
                                            self.draft.shift_x = 0.0; self.draft.shift_y = 0.0;
                                        }
                                    });
                                    ui.label(RichText::new("Trascina l'anteprima per spostare la pagina sul foglio, anche fuori dai margini.").weak().small());
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.draft.rotate, "Ruota").on_hover_text("Ruota automaticamente la pagina se serve");
                                ui.add_space(10.0);
                                ui.checkbox(&mut self.draft.center, "Centra").on_hover_text("Centra automaticamente la pagina sul foglio");
                            });
                        });
                        egui::CollapsingHeader::new(RichText::new(tr(self.st.lang, "Impostazioni extra (unione schede, poster, colore, salva in PDF)", "Extra settings (merge tabs, poster, color, save as PDF)")).strong().color(ACCENT))
                            .id_salt("print_extra").default_open(self.grp_use || self.draft.poster >= 2).show(ui, |ui| {
                        if !self.pa_mode {
                        ui.group(|ui| {
                            ui.set_min_width(410.0);
                            ui.label(RichText::new("Pagine da unire tra schede").strong().color(ACCENT));
                            self.group_ui(ui);
                            if self.grp_use {
                                ui.label(RichText::new(format!("Gruppo: {} pagine · {} fogli per copia · {} totali con {} copie",
                                    g_items.len(), g_sheets, g_sheets * self.draft.copies.max(1) as usize, self.draft.copies.max(1))).strong().size(13.5));
                            } else {
                                ui.label(RichText::new("Attiva il gruppo per stampare o unire in un PDF pagine di schede diverse.").weak().small());
                            }
                            ui.label(RichText::new("«Stampa gruppo» e «Unisci in PDF» usano copie, pagine per foglio, ingrandimento e colore scelti qui. Nell'unione le copie vengono ripetute come in stampa.").weak().small());
                        });
                        }
                        ui.group(|ui| {
                            ui.set_min_width(410.0);
                            ui.label(RichText::new("Poster").strong().color(ACCENT));
                            ui.horizontal(|ui| {
                                ui.label("Ingrandisci su");
                                egui::ComboBox::from_id_salt("po").width(170.0)
                                    .selected_text(if self.draft.poster < 2 { "Disattivato".to_string() } else { format!("{} × {} ({} fogli)", self.draft.poster, self.draft.poster, self.draft.poster * self.draft.poster) })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.draft.poster, 0, "Disattivato");
                                        for g in [2u32, 3, 4] { ui.selectable_value(&mut self.draft.poster, g, format!("{g} × {g} ({} fogli)", g * g)); }
                                    });
                                if self.draft.poster >= 2 {
                                    ui.label("Sovrapposizione");
                                    ui.add(egui::DragValue::new(&mut self.draft.poster_overlap).range(0..=30).suffix(" mm"))
                                        .on_hover_text("Margine sovrapposto tra i fogli per ritagliare e incollare i bordi");
                                }
                            });
                            if self.draft.poster >= 2 {
                                ui.label(RichText::new("Ogni pagina su più fogli da unire; con il poster «pagine per foglio» e la scala non vengono usate.").weak().small());
                            }
                        });
                        ui.group(|ui| {
                            ui.set_min_width(410.0);
                            ui.label(RichText::new("Colore, luminosità, contrasto e inversione").strong().color(ACCENT));
                            ui.horizontal_wrapped(|ui| {
                                ui.radio_value(&mut self.draft.color, ColorMode::Color, "Colori");
                                ui.radio_value(&mut self.draft.color, ColorMode::Auto, "Automatico");
                                ui.radio_value(&mut self.draft.color, ColorMode::Bw, "Bianco e nero");
                            });
                            ui.horizontal(|ui| {
                                ui.label("Scuro");
                                ui.add(egui::Slider::new(&mut self.draft.bright, -100..=100).show_value(false));
                                ui.label("Chiaro");
                                if ui.add(Button::new("0").min_size(Vec2::new(26.0, 22.0))).on_hover_text("Azzera chiaro/scuro").clicked() { self.draft.bright = 0; }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Contrasto");
                                ui.add(egui::Slider::new(&mut self.draft.contrast, -100..=100).show_value(false)).on_hover_text("Meno contrasto = grigi più tenui; più contrasto = neri più decisi, utile per scansioni sbiadite");
                                if ui.add(Button::new("0").min_size(Vec2::new(26.0, 22.0))).on_hover_text("Azzera contrasto").clicked() { self.draft.contrast = 0; }
                            });
                            // la regolazione dei colori vale solo con «Colori» e «Automatico»: il bianco e nero è già in scala di grigi
                            let colori = self.draft.color != ColorMode::Bw;
                            ui.horizontal(|ui| {
                                ui.add_enabled_ui(colori, |ui| {
                                    ui.label("Colori");
                                    ui.add(egui::Slider::new(&mut self.draft.satur, -100..=100).show_value(false))
                                        .on_hover_text("Meno colori = tinte più tenui, fino al grigio; più colori = tinte più vive. Vale con «Colori» e «Automatico»");
                                    ui.label("Vivi");
                                });
                                if ui.add_enabled(colori, Button::new("0").min_size(Vec2::new(26.0, 22.0))).on_hover_text("Azzera la regolazione dei colori").clicked() { self.draft.satur = 0; }
                            });
                            if !colori { ui.label(RichText::new("La regolazione dei colori vale con «Colori» e «Automatico».").weak().small()); }
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.draft.invert, "Inverti i colori (negativo)")
                                    .on_hover_text("Stampa le pagine come un negativo: il bianco diventa nero e il nero diventa bianco. Vale anche per il bianco e nero");
                                if ui.add(Button::new("Azzera").min_size(Vec2::new(56.0, 22.0)))
                                    .on_hover_text("Azzera luminosità, contrasto, colori e inversione").clicked() {
                                    self.draft.bright = 0; self.draft.contrast = 0; self.draft.satur = 0; self.draft.invert = false;
                                }
                            });
                        });
                        ui.group(|ui| {
                            ui.set_min_width(410.0);
                            ui.label(RichText::new("Salva in PDF").strong().color(ACCENT));
                            ui.checkbox(&mut self.draft.pdf_text, "Testo selezionabile (pagine originali)")
                                .on_hover_text("Il PDF salvato copia le pagine originali così come sono: il testo resta selezionabile e ricercabile e il file è più leggero. Togliendo la spunta il PDF è un'immagine identica alla stampa.");
                            ui.label(RichText::new(if self.draft.nup > 1 || self.draft.poster >= 2 {
                                "Con più pagine per foglio o con il poster attivo il PDF viene salvato come immagine."
                            } else if self.draft.pdf_text {
                                "Pagine originali: scala, spostamento, luminosità, colori e inversione non si applicano al PDF."
                            } else {
                                "Immagine: usa scala, colore, luminosità, contrasto, colori e inversione della stampa."
                            }).weak().small());
                        });
                        });
                        ui.label(RichText::new("Le impostazioni valgono anche per «Stampa subito» e «Salva in PDF…».").weak().small());
                    });
                    // ---- colonna destra: anteprima del foglio, più bassa per non allungare la finestra ----
                    ui.vertical(|ui| {
                        let mm = |p: f32| (p / 72.0 * 25.4).round() as i32;
                        // riquadro come il foglio composto: orizzontale largo e dritto,
                        // verticale come prima (la finestra si allarga di conseguenza)
                        let (w, h) = (dw * boxk, dh * boxk);
                        let k = boxk;
                        ui.set_width(w.max(240.0));
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(RichText::new(format!("Carta: {} × {} mm ({})", mm(dw), mm(dh), if disp_land { "orizzontale" } else { "verticale" })).strong().color(ACCENT));
                        // con «Proporzione personalizzata» l'anteprima si trascina (o si clicca) per centrare la pagina sul foglio
                        let can_shift = self.draft.poster < 2 && self.draft.scale == ScaleMode::Custom; // anche con N su 1: si sposta tutto il foglio composto
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), if can_shift { sense_no_focus(true, true) } else { egui::Sense::hover() });
                        if can_shift {
                            if resp.dragged() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                let d = ui.input(|i| i.pointer.delta());
                                // anteprima ruotata: assi scambiati; anteprima dritta: trascinamento diretto
                                let (dx, dy) = if drag_swap { (d.y, -d.x) } else { (d.x, d.y) };
                                self.draft.shift_x = (self.draft.shift_x + dx / k * 25.4 / 72.0).clamp(-300.0, 300.0);
                                self.draft.shift_y = (self.draft.shift_y + dy / k * 25.4 / 72.0).clamp(-300.0, 300.0);
                            } else if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                            if resp.clicked() {
                                if let Some(pos) = resp.interact_pointer_pos() { // clic: la pagina si centra nel punto scelto
                                    let c = rect.center();
                                    let (dx, dy) = if drag_swap { (pos.y - c.y, -(pos.x - c.x)) } else { (pos.x - c.x, pos.y - c.y) };
                                    self.draft.shift_x = (dx / k * 25.4 / 72.0).clamp(-300.0, 300.0);
                                    self.draft.shift_y = (dy / k * 25.4 / 72.0).clamp(-300.0, 300.0);
                                }
                            }
                        }
                        ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
                        if let Some((_, t)) = &self.pv {
                            ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        ui.painter().rect_stroke(rect, 0.0, (1.0, Color32::GRAY));
                        ui.label(RichText::new(if self.st.lang == Lang::En { format!("Sheets: {sheets} in total - tap a number for its preview") } else { format!("Fogli: {sheets} in tutto - tocca un numero per la sua anteprima") }).small().strong());
                        egui::ScrollArea::vertical().id_salt("sheet_numbers").max_height((ui.available_height() - 64.0).clamp(118.0, 460.0)).auto_shrink([false, true]).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for p in 0..sheets { if ui.selectable_label(prev == p, (p + 1).to_string()).clicked() { self.prev = p; } }
                            });
                        });
                        if self.draft.poster >= 2 {
                            let (r, c) = list.get(prev).and_then(|s| s.tile).unwrap_or((0, 0));
                            ui.label(format!("Foglio {} di {} · poster {}×{} · riquadro {}, {}", prev + 1, sheets.max(1), self.draft.poster, self.draft.poster, r + 1, c + 1));
                        } else {
                            ui.label(RichText::new(if self.st.lang == Lang::En { format!("Total: {} sheets - sheet {} of {} - {} page(s) per sheet", sheets.max(1), prev + 1, sheets.max(1), nup) } else { format!("Totale: {} fogli · foglio {} di {} · {} pag. per foglio", sheets.max(1), prev + 1, sheets.max(1), nup) }).size(16.0).strong());
                        }
                        if grp_on {
                            ui.label(RichText::new(format!("Gruppo: {} pagine da {} schede", g_items.len(),
                                g_items.iter().map(|x| x.0).collect::<std::collections::HashSet<_>>().len())).strong().size(13.0).color(ACCENT));
                        }
                        if pv_rot == 1 {
                            ui.label(RichText::new("Anteprima ruotata: fronte/retro orizzontale (lato corto)").weak().small());
                        }
                        if can_shift {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Trascina l'anteprima per spostare la pagina · clic = centra lì").weak().small());
                                if ui.add(Button::new("Centra").min_size(Vec2::new(52.0, 22.0)))
                                    .on_hover_text("Riporta la pagina al centro del foglio (X 0, Y 0)").clicked() {
                                    self.draft.shift_x = 0.0; self.draft.shift_y = 0.0;
                                }
                            });
                        }
                    });
                });
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let r = ui.add(Button::new(RichText::new(if self.pa_mode { "STAMPA TUTTO" } else { "Stampa" }).size(15.0).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(if self.pa_mode { 160.0 } else { 120.0 }, 38.0)));
                id_def = Some(r.id);
                if r.clicked() { go = true; }
                if ui.add(Button::new(RichText::new("Salva in PDF…").size(15.0)).min_size(Vec2::new(140.0, 38.0)))
                    .on_hover_text("Crea un file PDF con gli stessi fogli della stampa (pagine, esclusioni, scala, colore, copie) invece di inviare il lavoro alla stampante").clicked() { pdf_go = true; }
                if !self.pa_mode {
                    if ui.add_enabled(grp_on, Button::new(RichText::new("Stampa gruppo").size(15.0)).min_size(Vec2::new(140.0, 38.0)))
                        .on_hover_text("Stampa solo le pagine scelte nella sezione «Pagine da unire tra schede», impaginate insieme").clicked() { grp_go = true; }
                    if ui.add_enabled(grp_on, Button::new(RichText::new("Unisci in PDF").size(15.0)).min_size(Vec2::new(140.0, 38.0)))
                        .on_hover_text("Crea un nuovo PDF con le pagine scelte tra le schede, senza stampare").clicked() { grp_pdf = true; }
                }
                let r = ui.add(Button::new(RichText::new("Annulla").size(15.0)).min_size(Vec2::new(105.0, 38.0)));
                id_last = Some(r.id);
                if r.clicked() { cancel = true; }
            });
        });
        self.dlg_finish(ctx, Dlg::Print, &keys, id_first, id_last, id_def);
        if drv {
            let cur = self.saved_devmode();
            if let Some(dm) = spool::driver_dialog(&self.draft.printer, cur.as_deref()) {
                self.draft.drv_printer = self.draft.printer.clone();
                self.draft.drv_mode = to_hex(&dm);
                self.refresh_driver();
                self.duplex_from_driver();
            } else if !cfg!(windows) { self.toast("Le impostazioni del driver sono disponibili solo su Windows".into()); }
        }
        if drv_reset {
            self.draft.drv_mode.clear();
            self.refresh_driver();
            self.duplex_from_driver();
        }
        if go {
            let c = self.draft.copies;
            let testo = if self.pa_mode { format!("Sicuro di voler stampare {c} copie dei file aperti?") } else { format!("Sicuro di voler stampare {c} copie del file?

{}", self.docs[di].name) };
            if c > 1 && self.st.ask_copies && !confirm("Stampa", &testo) {
                // risposta "No": resta aperta la finestra di stampa
            } else {
                self.st = self.draft.clone(); self.st.save(); self.show_print = false;
                if self.pa_mode { self.pa_mode = false; let all: Vec<usize> = (0..self.docs.len()).collect(); self.print_docs(&all, true, false); }
                else { self.print_docs(&[di], false, false); }
            }
        }
        if pdf_go {
            self.st = self.draft.clone(); self.st.save(); self.show_print = false;
            if self.pa_mode { self.pa_mode = false; let all: Vec<usize> = (0..self.docs.len()).collect(); self.save_pdf(&all, true); }
            else { self.save_pdf(&[di], false); }
        }
        if grp_go {
            let c = self.draft.copies;
            if c > 1 && self.st.ask_copies && !confirm("Stampa", &format!("Sicuro di voler stampare {c} copie delle pagine unite?")) {
                // risposta "No": resta aperta la finestra di stampa
            } else {
                self.st = self.draft.clone(); self.st.save(); self.show_print = false;
                let items = self.group_items(); self.print_group(items);
            }
        }
        if grp_pdf {
            self.st = self.draft.clone(); self.st.save(); self.show_print = false;
            let items = self.group_items(); self.save_group_pdf(items);
        }
        if cancel || !open { self.show_print = false; self.pa_mode = false; }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ic { Preview, Quick, All, Min, Max, Close, Pan, Sel, Edit }

fn icon_btn(ui: &mut egui::Ui, ic: Ic, tip: &str, enabled: bool) -> bool { icon_btn_a(ui, ic, tip, enabled, false).0 }

/// Come `icon_btn_a`, ma restituisce anche il rettangolo del pulsante (serve per l'avviso vicino al tasto).
fn icon_btn_rect(ui: &mut egui::Ui, ic: Ic, tip: &str, enabled: bool, active: bool) -> (bool, egui::Rect) { icon_btn_a(ui, ic, tip, enabled, active) }

/// Pulsante-icona disegnato a mano (nessun font di icone necessario). `active` = strumento attivo (sfondo evidenziato).
/// Restituisce (cliccato, rettangolo).
fn icon_btn_a(ui: &mut egui::Ui, ic: Ic, tip: &str, enabled: bool, active: bool) -> (bool, egui::Rect) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let hov = enabled && resp.hovered();
    let p = ui.painter();
    if active { p.rect_filled(rect, 4.0, Color32::from_rgb(250, 218, 218)); }
    if hov { p.rect_filled(rect, 4.0, if ic == Ic::Close { Color32::from_rgb(232, 17, 35) } else { Color32::from_gray(205) }); }
    let col = if !enabled { Color32::from_gray(160) } else if ic == Ic::Close && hov { Color32::WHITE } else if ic == Ic::All || active { ACCENT } else { Color32::from_gray(35) };
    let st = egui::Stroke::new(1.6_f32, col);
    let c = rect.center();
    let v = |x: f32, y: f32| c + Vec2::new(x, y);
    match ic {
        Ic::Sel => { // cursore a I: seleziona testo
            p.line_segment([v(0.0, -9.0), v(0.0, 9.0)], st);
            p.line_segment([v(-4.0, -9.0), v(4.0, -9.0)], st);
            p.line_segment([v(-4.0, 9.0), v(4.0, 9.0)], st);
        }
        Ic::Pan => { // quattro frecce: sposta la pagina
            p.line_segment([v(-9.0, 0.0), v(9.0, 0.0)], st);
            p.line_segment([v(0.0, -9.0), v(0.0, 9.0)], st);
            for (dx, dy) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let (tx, ty, bx, by, px, py) = (dx * 11.0, dy * 11.0, dx * 6.0, dy * 6.0, -dy * 3.5, dx * 3.5);
                p.add(egui::Shape::convex_polygon(vec![v(tx, ty), v(bx + px, by + py), v(bx - px, by - py)], col, egui::Stroke::NONE));
            }
        }
        Ic::Edit => { // matita diagonale: editor
            p.line_segment([v(-8.0, 8.0), v(6.0, -6.0)], egui::Stroke::new(3.2_f32, col));
            p.add(egui::Shape::convex_polygon(vec![v(-10.0, 10.0), v(-5.0, 9.0), v(-9.0, 5.0)], col, egui::Stroke::NONE));
            p.line_segment([v(4.0, -8.0), v(8.0, -4.0)], st);
        }
        Ic::Min => { p.line_segment([v(-5.0, 4.0), v(5.0, 4.0)], st); }
        Ic::Max => { p.rect_stroke(egui::Rect::from_center_size(c, Vec2::splat(10.0)), 0.0, st); }
        Ic::Close => { p.line_segment([v(-5.0, -5.0), v(5.0, 5.0)], st); p.line_segment([v(-5.0, 5.0), v(5.0, -5.0)], st); }
        _ => {
            if ic == Ic::All { p.rect_stroke(egui::Rect::from_min_max(v(-2.0, -12.0), v(8.0, -4.0)), 0.0, st); } // pagine impilate
            p.rect_stroke(egui::Rect::from_min_max(v(-5.0, -9.0), v(5.0, -1.0)), 0.0, st);   // foglio in alto
            p.rect_stroke(egui::Rect::from_min_max(v(-10.0, -1.0), v(10.0, 7.0)), 2.0, st);  // corpo stampante
            let out = egui::Rect::from_min_max(v(-5.0, 4.0), v(5.0, 11.0));
            p.rect_filled(out, 0.0, BAR);
            p.rect_stroke(out, 0.0, st);                                                     // foglio in uscita
            match ic {
                Ic::Preview => { p.circle_stroke(v(8.0, 8.0), 3.5, st); p.line_segment([v(10.5, 10.5), v(13.0, 13.0)], st); }
                Ic::Quick => { p.add(egui::Shape::convex_polygon(vec![v(7.0, 3.0), v(7.0, 13.0), v(14.0, 8.0)], col, egui::Stroke::NONE)); }
                _ => {}
            }
        }
    }
    if enabled && resp.has_focus() { p.rect_stroke(rect.shrink(1.0), 4.0, egui::Stroke::new(2.5_f32, ACCENT)); }
    (resp.on_hover_text(tip).clicked(), rect)
}

/// Scheda con la "×" di chiusura integrata. Restituisce (risposta, chiusura_richiesta).
fn tab_widget(ui: &mut egui::Ui, text: &str, selected: bool, tip: &str, num: Option<usize>) -> (egui::Response, bool) {
    let col = if selected { Color32::from_gray(20) } else { Color32::from_gray(70) };
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::TextStyle::Button.resolve(ui.style()), col);
    let (pad, xw) = (10.0_f32, 18.0_f32);
    let extra = if num.is_some() { 13.0 } else { 0.0 };
    let (full, resp) = ui.allocate_exact_size(Vec2::new(pad + galley.size().x + 8.0 + xw + 4.0, 26.0 + extra), egui::Sense::click_and_drag());
    let rect = egui::Rect::from_min_size(full.min, Vec2::new(full.width(), 26.0));
    let xr = egui::Rect::from_center_size(egui::pos2(rect.right() - 4.0 - xw / 2.0, rect.center().y), Vec2::splat(xw));
    let hover_x = resp.hovered() && ui.input(|i| i.pointer.hover_pos()).map_or(false, |p| xr.contains(p));
    let close = resp.clicked() && resp.interact_pointer_pos().map_or(false, |p| xr.contains(p));
    let p = ui.painter();
    let bg = if selected { Color32::WHITE } else if resp.hovered() { Color32::from_gray(220) } else { Color32::from_gray(205) };
    p.rect_filled(rect, egui::Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 }, bg);
    if selected { p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0)), 0.0, ACCENT); }
    p.galley(egui::pos2(rect.left() + pad, rect.center().y - galley.size().y / 2.0), galley.clone(), col);
    if hover_x { p.rect_filled(xr, 4.0, Color32::from_rgb(232, 17, 35)); }
    let st = egui::Stroke::new(1.4_f32, if hover_x { Color32::WHITE } else { Color32::from_gray(90) });
    let c = xr.center();
    p.line_segment([c + Vec2::new(-3.5, -3.5), c + Vec2::new(3.5, 3.5)], st);
    p.line_segment([c + Vec2::new(-3.5, 3.5), c + Vec2::new(3.5, -3.5)], st);
    if let Some(k) = num { p.text(egui::pos2(rect.center().x, rect.bottom() + 7.0), egui::Align2::CENTER_CENTER, k.to_string(), egui::FontId::proportional(10.0), Color32::from_gray(100)); }
    if resp.has_focus() { p.rect_stroke(rect.shrink(1.0), 4.0, egui::Stroke::new(2.5_f32, ACCENT)); }
    (resp.on_hover_text(tip), close)
}

/// Voce di menu: chiude il menu al clic.
fn mi(ui: &mut egui::Ui, text: &str, shortcut: &str, en: bool) -> bool {
    let c = ui.add_enabled(en, Button::new(text).shortcut_text(shortcut)).clicked();
    if c { ui.close_menu(); }
    c
}

impl App {
    fn form_window(&mut self, ctx: &egui::Context) {
        let Some((di, fi, mut text, first)) = self.form_edit.take() else { return };
        if di >= self.docs.len() || fi >= self.docs[di].form.len() { return; }
        let fld = self.docs[di].form[fi].clone();
        let mut open = true;
        let mut done = false;
        let mut cancel = false;
        egui::Window::new(tr(self.st.lang, "Compila il campo", "Fill in the field")).open(&mut open).collapsible(false).resizable(false)
            .pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
            ui.set_min_width(340.0);
            if fld.kind == FormKind::Choice && !fld.options.is_empty() {
                for opt in &fld.options {
                    if ui.selectable_label(&text == opt, opt).clicked() { text = opt.clone(); }
                }
            }
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(340.0));
            if first { r.request_focus(); }
            ui.horizontal(|ui| {
                if ui.add(Button::new(RichText::new(tr(self.st.lang, "Conferma", "Confirm")).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(120.0, 32.0))).clicked() { done = true; }
                if ui.add(Button::new(tr(self.st.lang, "Annulla", "Cancel")).min_size(Vec2::new(100.0, 32.0))).clicked() { cancel = true; }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) { done = true; }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) { cancel = true; }
        });
        if done {
            let d = &mut self.docs[di];
            d.form[fi].value = text;
            let f2 = d.form[fi].clone();
            apply_form_value(&mut d.pdf, &f2);
            d.form_dirty = true;
            let page = f2.page;
            d.tex.retain(|k, _| k.0 != page);
            self.pv = None; self.pv_raw = None; self.docs[di].dirty = true; self.docs[di].edits_rev += 1;
        } else if open && !cancel {
            self.form_edit = Some((di, fi, text, false));
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        let before = self.st.clone();
        self.dlg_focus.frame_focused = ctx.memory(|m| m.focused());
        // Avvio finestra: su Windows/eframe lo stato puo' dire "ingrandita" mentre il rettangolo
        // resta quello ridotto e spostato in basso (succede soprattutto con with_active(false),
        // cioe' "secondo piano", e con la finestra senza bordi). Quindi non basta controllare
        // `maximized`: si verifica anche che la larghezza reale copra quasi tutto il monitor e,
        // se non e' cosi', si forza un ripristino+ingrandimento nei primi fotogrammi.
        // La dimensione minima si applica solo a finestra assestata: impostarla alla creazione,
        // insieme a with_maximized, e' una delle cause del rettangolo sbagliato.
        if self.boot < 3 {
            self.boot_frames += 1;
            ctx.request_repaint();
            let (maxed, inner_w, monitor_w) = ctx.input(|i| {
                let v = i.viewport();
                (v.maximized, v.inner_rect.map(|r| r.width()), v.monitor_size.map(|s| s.x))
            });
            let really_max = maxed == Some(true) && match (inner_w, monitor_w) {
                (Some(w), Some(m)) if m > 0.0 => w >= m * 0.92,
                _ => true,
            };
            if !self.st.start_max || really_max {
                if self.boot_frames >= 3 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(800.0, 500.0)));
                    self.boot = 3;
                }
            } else if self.boot == 0 && self.boot_frames >= 3 {
                if maxed == Some(true) {
                    // dice ingrandita ma il rettangolo e' quello ridotto: Maximized(true) da solo
                    // sarebbe un no-op, serve prima ripristinare
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                    self.boot = 1;
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                    self.boot = 2;
                }
                self.boot_frames = 0;
            } else if self.boot == 1 && self.boot_frames >= 2 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                self.boot = 2;
                self.boot_frames = 0;
            } else if self.boot == 2 && self.boot_frames >= 5 {
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(800.0, 500.0)));
                self.boot = 3;
            }
        }
        // PDF inviati da un secondo avvio del programma: si aprono qui, in nuove schede
        let msgs: Vec<Ipc> = self.ipc.as_ref().map(|r| r.try_iter().collect::<Vec<Ipc>>()).unwrap_or_default();
        if !msgs.is_empty() && !self.st.background { // in secondo piano: i file si aprono senza portare la finestra davanti
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        for m in msgs { if let Ipc::Open(p) = m { self.open(p); } }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped { self.open(p); }
        let dlg = self.dlg_open(); // con un dialogo aperto le scorciatoie sotto non agiscono
        let (mut o, mut pd, mut q, mut all) = (false, false, false, false);
        ctx.input_mut(|i| {
            o |= i.consume_key(egui::Modifiers::COMMAND, egui::Key::O);
            q |= i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P);
            pd |= i.consume_key(egui::Modifiers::COMMAND, egui::Key::P);
        });
        if dlg { o = false; pd = false; q = false; }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) { self.fs = !self.fs; ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fs)); }
        if self.fs && !dlg && self.dlg_focus.frame_focused.is_none() && !ctx.memory(|m| m.any_popup_open())
            && !self.task.iter().any(|t| t.quick && Instant::now() < t.start)
            && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.fs = false; ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        if let Tab::Doc(i) = self.tab {
            if !dlg && !ctx.wants_keyboard_input() {
                let (nx, pv, z) = ctx.input(|i| (i.key_pressed(egui::Key::PageDown) || i.key_pressed(egui::Key::ArrowRight), i.key_pressed(egui::Key::PageUp) || i.key_pressed(egui::Key::ArrowLeft), i.zoom_delta()));
                let step = if self.facing { 2 } else { 1 };
                if let Some(d) = self.docs.get_mut(i) {
                    if nx && d.cur + step < d.sizes.len() { d.cur += step; }
                    if pv && d.cur > 0 { d.cur = d.cur.saturating_sub(step); }
                    if z != 1.0 { d.zoom = (d.zoom * z).clamp(0.3, 4.0); }
                }
            }
        }

        // ---- UNICA barra = barra del titolo: [icona][File][schede ............][trascina][stampa][- o x] ----
        let (mut ctrl_w, mut next_t, mut prev_t) = (false, false, false);
        ctx.input_mut(|i| {
            prev_t = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Tab);
            next_t = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Tab);
            ctrl_w = i.consume_key(egui::Modifiers::COMMAND, egui::Key::W);
        });
        if dlg { ctrl_w = false; next_t = false; prev_t = false; }
        let typing = ctx.wants_keyboard_input();
        let mut sel_all = false;
        let mut no_text = false;
        let (mut search_next, mut search_prev) = (false, false);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) { if !dlg { self.search_focus = true; } }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) { if !dlg { self.show_cfg = true; self.cfg = self.st.clone(); } }
        if !typing && !dlg && !self.editor {
            ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::H) { self.pan = true; }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::T) { self.pan = false; }
            });
        }
        // scorciatoie editor: Ctrl+S salva copia, Ctrl+Z/Y annulla/ripristina, Canc elimina elemento
        let (mut save_copy, mut undo_k, mut redo_k, mut del_k) = (false, false, false, false);
        if self.editor && !typing && !dlg {
            ctx.input_mut(|i| {
                save_copy = i.consume_key(egui::Modifiers::COMMAND, egui::Key::S);
                undo_k = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
                redo_k = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
                del_k = i.consume_key(egui::Modifiers::NONE, egui::Key::Delete);
            });
        }
        let mut copy_req = !typing && !dlg && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        if !typing && !dlg { ctx.input_mut(|i| { sel_all = i.consume_key(egui::Modifiers::COMMAND, egui::Key::A); }); }
        let n_docs = self.docs.len();
        if n_docs > 0 {
            let i = if let Tab::Doc(i) = self.tab { i } else { 0 };
            if next_t { self.tab = Tab::Doc((i + 1) % n_docs); self.scroll_tab = true; }
            if prev_t { self.tab = Tab::Doc((i + n_docs - 1) % n_docs); self.scroll_tab = true; }
        }
        let has_docs = n_docs > 0;
        let cur_doc = if let Tab::Doc(i) = self.tab { Some(i) } else { None };
        let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let mut close: Option<usize> = None;
        let (mut tabs_w, mut tabs_avail) = (0.0_f32, 0.0_f32);
        let mut reorder: Option<(usize, usize)> = None;
        let (mut close_all, mut show_info, mut quit, mut fs_toggle) = (false, false, false, false);
        let mut share_act: Option<share::Act> = None;
        let mut quick_rect: Option<egui::Rect> = None;
        let want_scroll = std::mem::take(&mut self.scroll_tab);
        // totale delle copie calcolato al volo: basta fermare il mouse su STAMPA TUTTO
        let all_tip = if has_docs {
            let c = self.st.copies.max(1) as usize;
            let mut s = self.st.clone();
            s.sel = PageSel::All;
            let pagine: usize = self.docs.iter().map(|d| d.sizes.len()).sum();
            let fogli: usize = self.docs.iter().map(|d| sheets_for(&s, d.id, &(0..d.sizes.len()).collect::<Vec<_>>()).len()).sum();
            format!("STAMPA TUTTO: tutte le schede aperte, ognuna per intero\n{pagine} pagine in {} schede · {fogli} fogli per copia × {c} copie = {} fogli da stampare", self.docs.len(), fogli * c)
        } else { "STAMPA TUTTO: tutte le schede aperte, ognuna per intero".to_string() };
        egui::TopBottomPanel::top("top")
            .exact_height(if self.tabs_overflow { 52.0 } else { 38.0 })
            .frame(egui::Frame::none().fill(BAR).inner_margin(egui::Margin::symmetric(6.0, 3.0)))
            .show(ctx, |ui| {
                // tutta la barra e' una maniglia: trascinando negli spazi liberi si sposta la finestra; doppio clic = ingrandisci/ripristina
                let bar = ui.interact(ui.max_rect(), egui::Id::new("titlebar_drag"), sense_no_focus(true, true));
                if bar.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                if bar.double_clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)); }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_btn(ui, Ic::Close, "Chiudi", true) { quit = true; }
                        if icon_btn(ui, Ic::Max, if maxed { "Ripristina" } else { "Massimizza" }, true) { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)); }
                        if icon_btn(ui, Ic::Min, "Riduci a icona", true) { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); }
                        ui.separator();
                        all |= icon_btn(ui, Ic::All, &all_tip, has_docs);
                        let (qk, qr) = icon_btn_rect(ui, Ic::Quick, "Stampa subito: scheda corrente, ultime impostazioni (Ctrl+Maiusc+P)", cur_doc.is_some(), false);
                        q |= qk; quick_rect = Some(qr);
                        pd |= icon_btn(ui, Ic::Preview, "Stampa… con anteprima (Ctrl+P)", cur_doc.is_some());
                        ui.separator();
                        if icon_btn_a(ui, Ic::Edit, "Modifica PDF: testo, evidenziazioni, note, forme, disegno", cur_doc.is_some(), self.editor).0 { self.editor = !self.editor; if self.editor { self.pan = false; } }
                        if icon_btn_a(ui, Ic::Pan, "Sposta la pagina con il mouse (H)", cur_doc.is_some(), self.pan && !self.editor).0 { self.pan = true; self.editor = false; }
                        if icon_btn_a(ui, Ic::Sel, "Seleziona testo (T)", cur_doc.is_some(), !self.pan && !self.editor).0 { self.pan = false; self.editor = false; }
                        let (_, drag) = ui.allocate_exact_size(Vec2::new(56.0, 28.0), sense_no_focus(true, true));
                        if drag.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                        if drag.double_clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed)); }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.image(egui::load::SizedTexture::new(self.logo.id(), Vec2::splat(24.0)));
                            ui.menu_button(RichText::new("File").strong().color(ACCENT), |ui| {
                                ui.set_min_width(260.0);
                                if mi(ui, "Apri…", "Ctrl+O", true) { o = true; }
                                if mi(ui, "Chiudi scheda", "Ctrl+W", cur_doc.is_some()) { ctrl_w = true; }
                                if mi(ui, "Chiudi tutte le schede", "", has_docs) { close_all = true; }
                                ui.separator();
                                if mi(ui, if self.editor { "Chiudi editor" } else { "Modifica PDF (editor)…" }, "", cur_doc.is_some()) { self.editor = !self.editor; if self.editor { self.pan = false; } }
                                if mi(ui, "Salva copia con modifiche…", "Ctrl+S", cur_doc.map(|i| !self.docs[i].edits.is_empty() || self.docs[i].form_dirty).unwrap_or(false)) { save_copy = true; }
                                if mi(ui, if self.reading { tr(self.st.lang, "Chiudi modalità lettura", "Close reading mode") } else { tr(self.st.lang, "Modalità lettura (solo testo, stile ebook)", "Reading mode (text only, ebook style)") }, "", cur_doc.is_some()) { self.reading = !self.reading; }
                                ui.separator();
                                if mi(ui, "Copia testo selezionato", "Ctrl+C", cur_doc.is_some()) { copy_req = true; }
                                if mi(ui, "Seleziona tutto il testo", "Ctrl+A", cur_doc.is_some()) { sel_all = true; }
                                ui.separator();
                                if mi(ui, "Stampa…", "Ctrl+P", cur_doc.is_some()) { pd = true; }
                                if mi(ui, "Stampa subito", "Ctrl+Maiusc+P", cur_doc.is_some()) { q = true; }
                                if mi(ui, "STAMPA TUTTO", "", has_docs) { all = true; }
                                ui.add_enabled_ui(cur_doc.is_some(), |ui| {
                                    ui.menu_button("Condividi…", |ui| {
                                        ui.set_min_width(330.0);
                                        if mi(ui, "Copia file (incollalo in WhatsApp o e-mail)", "", true) { share_act = Some(share::Act::CopyFile); }
                                        if mi(ui, "Invia via e-mail…", "", true) { share_act = Some(share::Act::Mail); }
                                        if mi(ui, "Apri WhatsApp Web…", "", true) { share_act = Some(share::Act::WhatsApp); }
                                        ui.separator();
                                        if mi(ui, "Copia percorso", "", true) { share_act = Some(share::Act::CopyPath); }
                                        if mi(ui, "Mostra nella cartella", "", true) { share_act = Some(share::Act::Reveal); }
                                    });
                                });
                                ui.menu_button("Stampante", |ui| {
                                    for p in &self.printers {
                                        if ui.selectable_label(self.st.printer == *p, p.as_str()).clicked() { self.st.printer = p.clone(); ui.close_menu(); }
                                    }
                                });
                                ui.menu_button("Pagine per foglio", |ui| {
                                    for k in NUPS {
                                        if ui.selectable_label(self.st.nup == k, format!("{k} su 1")).clicked() { self.st.nup = k; ui.close_menu(); }
                                    }
                                });
                                ui.menu_button("Visualizzazione pagine", |ui| {
                                    ui.set_min_width(250.0);
                                    if ui.checkbox(&mut self.thumb_panel, "Mini anteprime sulla sinistra").changed() && self.thumb_panel { self.facing = false; }
                                    if ui.checkbox(&mut self.facing, "Pagine affiancate (2 per volta)").changed() && self.facing { self.thumb_panel = false; }
                                    ui.separator();
                                    ui.label(RichText::new("La vista predefinita all'avvio si sceglie in Impostazioni.").weak().small());
                                });
                                ui.separator();
                                if mi(ui, "Schermo intero", "F11", true) { fs_toggle = true; }
                                ui.checkbox(&mut self.st.background, "Apri sempre in secondo piano")
                                    .on_hover_text("Aprendo altri PDF la finestra del programma non passa davanti: non perdi il focus su quello che stai usando");
                                ui.separator();
                                if mi(ui, tr(self.st.lang, "Impostazioni…", "Settings…"), "Ctrl+,", true) { self.show_cfg = true; self.cfg = self.st.clone(); }
                                if mi(ui, "Info", "", true) { show_info = true; }
                                if mi(ui, "Esci", "", true) { quit = true; }
                            });
                            { // barra di scorrimento sotto le schede: compare solo quando servono, occupa 6 px e non le copre
                                let mut sc = egui::style::ScrollStyle::solid();
                                sc.bar_width = 5.0; sc.bar_inner_margin = 1.0; sc.bar_outer_margin = 0.0;
                                ui.spacing_mut().scroll = sc;
                                tabs_avail = ui.available_width();
                            }
                            egui::ScrollArea::horizontal().id_salt("tabs").drag_to_scroll(false).auto_shrink([false, false]).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let mut rects: Vec<egui::Rect> = vec![];
                                    for i in 0..self.docs.len() {
                                        let sel = self.tab == Tab::Doc(i);
                                        let tab_name = if self.docs[i].dirty { format!("● {}", short(&self.docs[i].name, 22)) } else { short(&self.docs[i].name, 24) };
                                        let (r, x) = tab_widget(ui, &tab_name, sel, &self.docs[i].name, if self.tabs_overflow { Some(i + 1) } else { None });
                                        if x || r.middle_clicked() { close = Some(i); } else if r.clicked() { self.tab = Tab::Doc(i); }
                                        rects.push(r.rect);
                                        if r.drag_started() { self.tab_drag = Some(i); }
                                        if sel && want_scroll { r.scroll_to_me(Some(egui::Align::Center)); }
                                    }
                                    // trascinamento di una scheda: segno di inserimento e spostamento al rilascio
                                    if let Some(from) = self.tab_drag {
                                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                                        if let (Some(pp), false) = (ctx.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos())), rects.is_empty()) {
                                            let ins = rects.iter().filter(|r| r.center().x < pp.x).count();
                                            let x = if ins < rects.len() { rects[ins].left() - 1.0 } else { rects[rects.len() - 1].right() + 1.0 };
                                            let top = rects[0].top();
                                            ui.painter().line_segment([egui::pos2(x, top), egui::pos2(x, top + 26.0)], egui::Stroke::new(2.5_f32, ACCENT));
                                            if !ctx.input(|i| i.pointer.primary_down()) {
                                                let to = if ins > from { ins - 1 } else { ins };
                                                if to != from { reorder = Some((from, to)); }
                                                self.tab_drag = None;
                                            }
                                        } else { self.tab_drag = None; }
                                    }
                                    tabs_w = ui.min_rect().width();
                                });
                            });
                        });
                    });
                });
            });
        if let Some(r) = quick_rect { self.quick_rect = r; }
        if let Some(act) = share_act { self.share_current(act, ctx); }
        if ctx.input(|i| i.viewport().close_requested()) && self.docs.iter().any(|d| d.dirty) && self.confirm_close.is_none() && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_close = Some(ConfirmClose::Quit);
        }
        if quit {
            if self.docs.iter().any(|d| d.dirty) { self.confirm_close = Some(ConfirmClose::Quit); }
            else { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }
        if fs_toggle { self.fs = !self.fs; ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fs)); }
        if show_info { self.show_info = true; }
        if ctrl_w { close = cur_doc; }
        if close_all {
            if self.docs.iter().any(|d| d.dirty) { self.confirm_close = Some(ConfirmClose::All); close_all = false; }
            else { self.docs.clear(); self.tab = Tab::Home; self.show_print = false; self.pv = None; self.pv_raw = None; self.sel_edit = None; }
        }
        if let Some((from, to)) = reorder { self.move_tab(from, to); }
        if tabs_w > 0.0 { // schede troppe per la barra: compaiono i numeri sotto le schede
            let ov = tabs_w > tabs_avail + 1.0;
            if ov != self.tabs_overflow { self.tabs_overflow = ov; ctx.request_repaint(); }
        }
        if let Some(i) = close.filter(|&i| i < self.docs.len() && self.docs[i].dirty) {
            self.confirm_close = Some(ConfirmClose::Doc(i));
            close = None;
        }
        if let Some(i) = close.filter(|&i| i < self.docs.len()) {
            self.docs.remove(i);
            self.tab = match self.tab { Tab::Doc(j) if j == i => Tab::Home, Tab::Doc(j) if j > i => Tab::Doc(j - 1), t => t };
            self.show_print = false; self.pv = None; self.pv_raw = None;
        }

        // ---- testo selezionabile: carica i caratteri della pagina e gestisce "seleziona tutto" ----
        if close_all || close.is_some() { self.sel = None; }
        if let Tab::Doc(i) = self.tab {
            if i < self.docs.len() {
                let cur = self.docs[i].cur;
                if self.sel.as_ref().map_or(false, |s| s.doc != i || s.page != cur) { self.sel = None; }
                let searching = !self.search.is_empty();
                if sel_all || searching || ctx.input(|i| i.pointer.primary_pressed()) { self.ensure_chars(i, cur); } // il testo si legge solo quando serve
                if searching { self.ensure_ptext(i, cur); }
                if sel_all {
                    let boxed: Vec<usize> = self.docs[i].text[&cur].iter().enumerate().filter(|(_, c)| c.r[2] - c.r[0] > 0.01 && c.r[3] - c.r[1] > 0.01).map(|(k, _)| k).collect();
                    self.sel = match (boxed.first(), boxed.last()) { (Some(&a), Some(&b)) => Some(Sel { doc: i, page: cur, a, b }), _ => { no_text = true; None } };
                }
            }
        } else { self.sel = None; }

        // ---- editor: scorciatoie e barra strumenti ----
        if let Tab::Doc(i) = self.tab {
            if i < self.docs.len() {
                if undo_k { self.undo_edit(i); }
                if redo_k { self.redo_edit(i); }
                if del_k { self.delete_sel_edit(i); }
                if save_copy { self.save_edited_copy(i); }
                if self.editor { self.editor_bar(ctx, i); }
            }
        }
        // ---- mini anteprime delle pagine accanto al documento ----
        if self.thumb_panel && !self.facing {
            if let Tab::Doc(i) = self.tab { if i < self.docs.len() { self.thumbs_panel(ctx, i); } }
        }

        // ---- area documento: occupa tutto lo spazio rimasto ----
        egui::CentralPanel::default().frame(egui::Frame::none().fill(Color32::from_rgb(107, 114, 128))).show(ctx, |ui| match self.tab {
            Tab::Home => {
                egui::Frame::none().fill(Color32::WHITE).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.vertical_centered(|ui| {
                        ui.add_space(80.0);
                        ui.image(egui::load::SizedTexture::new(self.logo.id(), Vec2::splat(96.0)));
                        ui.heading("PDF Pro CP");
                        ui.label("Trascina qui un PDF oppure premi Apri.");
                        ui.label(RichText::new("Prototipo con editor: apri un PDF e premi la matita in alto per modificarlo.").weak());
                        if ui.button("Apri PDF…").clicked() { o = true; }
                    });
                });
            }
            Tab::Doc(i) => {
                if i >= self.docs.len() { return; }
                if self.reading {
                    let cur = self.docs[i].cur;
                    self.ensure_chars(i, cur);
                    let text = self.docs[i].text.get(&cur).map(|c| reading_text(c)).unwrap_or_default();
                    let n = self.docs[i].sizes.len();
                    egui::Frame::none().fill(Color32::from_rgb(250, 247, 238)).show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.label(RichText::new(tr(self.st.lang, "MODALITÀ LETTURA", "READING MODE")).strong().color(ACCENT));
                            ui.label(if self.st.lang == Lang::En { format!("page {} of {}", cur + 1, n) } else { format!("pagina {} di {}", cur + 1, n) });
                            if ui.button(tr(self.st.lang, "< Prec.", "< Prev.")).clicked() && cur > 0 { self.docs[i].cur = cur - 1; }
                            if ui.button(tr(self.st.lang, "Succ. >", "Next >")).clicked() && cur + 1 < n { self.docs[i].cur = cur + 1; }
                            ui.separator();
                            if ui.button("A-").clicked() { self.read_size = (self.read_size - 1.5).max(13.0); }
                            if ui.button("A+").clicked() { self.read_size = (self.read_size + 1.5).min(34.0); }
                            ui.separator();
                            if ui.button(tr(self.st.lang, "Chiudi lettura", "Close reading")).clicked() { self.reading = false; }
                        });
                        ui.separator();
                        egui::ScrollArea::vertical().id_salt(("reading", i, cur)).auto_shrink([false; 2]).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let w = ui.available_width();
                                ui.add_space(((w - 760.0) / 2.0).max(18.0));
                                ui.vertical(|ui| {
                                    ui.set_max_width(760.0_f32.min(w - 36.0));
                                    ui.add_space(10.0);
                                    if text.is_empty() {
                                        ui.label(RichText::new(tr(self.st.lang, "Questa pagina non contiene testo leggibile (probabilmente è un'immagine scansionata): la modalità lettura funziona solo dove il PDF contiene testo vero.", "This page has no readable text (it is probably a scanned image): reading mode only works where the PDF contains real text.")).size(17.0));
                                    } else {
                                        ui.label(RichText::new(&text).size(self.read_size).line_height(Some(self.read_size * 1.55)));
                                    }
                                    ui.add_space(30.0);
                                });
                            });
                        });
                    });
                    return;
                }
                let (cur, zoom, fp) = (self.docs[i].cur, self.docs[i].zoom, self.docs[i].fitpage);
                let n_pages = self.docs[i].sizes.len();
                let pair = self.facing && cur + 1 < n_pages; // pagine affiancate: due per volta
                let gap = 10.0;
                let av = ui.available_size();
                let mut dims: Vec<(usize, f32, f32)> = Vec::with_capacity(2);
                for k in 0..if pair { 2 } else { 1 } {
                    let p = cur + k;
                    let (pw, ph) = self.docs[i].sizes[p];
                    let maxw = if pair { ((av.x - gap - 18.0) / 2.0).max(60.0) } else { (av.x - 16.0).max(60.0) };
                    let maxh = (av.y - 8.0).max(60.0);
                    let base = if fp || pair { maxw.min(maxh * pw / ph) } else { maxw };
                    let w = (base * zoom).max(50.0);
                    dims.push((p, w, w * ph / pw));
                }
                let sz = (dims.iter().map(|d| d.1).sum::<f32>() as i32, dims.iter().map(|d| d.2).fold(0.0_f32, f32::max) as i32);
                if sz != self.last_size { self.last_size = sz; self.last_change = Instant::now(); }
                // salto al risultato della ricerca: porta in vista il punto trovato (nella vista affiancata cambia gia' pagina)
                let target_y = if self.jump && !pair {
                    let (ph, h) = (self.docs[i].sizes[cur].1, dims[0].2);
                    self.docs[i].text.get(&cur).and_then(|c| self.search_hit.filter(|(p, _)| *p == cur).and_then(|(_, st)| c.get(st)).filter(|c| c.r[3] > c.r[1]).map(|c| ((ph - c.r[3]) / ph * h - 100.0).max(0.0)))
                } else { None };
                let mut sa = egui::ScrollArea::both().id_salt((i, cur, pair)).auto_shrink([false; 2]).drag_to_scroll(self.pan && !self.editor);
                if let Some(y) = target_y { sa = sa.vertical_scroll_offset(y); }
                else if let Some(bottom) = self.scroll_reset.take() { sa = sa.vertical_scroll_offset(if bottom { 1.0e9 } else { 0.0 }); }
                let out = sa.show(ui, |ui| {
                    ui.add_space(8.0);
                    if pair {
                        let total = dims[0].1 + gap + dims[1].1;
                        ui.horizontal(|ui| {
                            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
                            for (k, &(p, w, h)) in dims.iter().enumerate() {
                                if k > 0 { ui.add_space(gap); }
                                let (n, c) = self.page_view(ui, ctx, i, p, w, h, false);
                                no_text |= n; copy_req |= c;
                            }
                        });
                    } else {
                        let (p, w, h) = dims[0];
                        let (n, c) = self.page_view(ui, ctx, i, p, w, h, true);
                        no_text |= n; copy_req |= c;
                    }
                });
                if target_y.is_some() { self.jump = false; }
                // scorrendo oltre il fondo (o l'inizio) della pagina con rotella, touchpad o mano si passa alla pagina successiva (o precedente)
                let step = if self.facing { 2 } else { 1 };
                let max_off = (out.content_size.y - out.inner_rect.height()).max(0.0);
                let dy = ctx.input(|i| i.raw_scroll_delta.y + if self.pan && i.pointer.primary_down() { i.pointer.delta().y } else { 0.0 });
                if dy != 0.0 {
                    if self.over_at.elapsed() > Duration::from_millis(450) { self.over_acc = 0.0; }
                    self.over_at = Instant::now();
                    if dy < 0.0 && self.edge.1 { self.over_acc += -dy; }
                    else if dy > 0.0 && self.edge.0 { self.over_acc -= dy; }
                    else { self.over_acc = 0.0; }
                }
                self.edge = (out.state.offset.y <= 0.5, out.state.offset.y >= max_off - 0.5);
                if self.over_acc >= 140.0 && cur + step < n_pages {
                    self.docs[i].cur = cur + step; self.over_acc = 0.0; self.edge = (true, false); ctx.request_repaint();
                } else if self.over_acc <= -140.0 && cur > 0 {
                    self.docs[i].cur = cur.saturating_sub(step); self.over_acc = 0.0; self.edge = (false, true); self.scroll_reset = Some(true); ctx.request_repaint();
                } else if self.over_acc.abs() >= 140.0 { self.over_acc = 0.0; }
            }
        });

        if no_text { self.toast("Questa pagina non contiene testo selezionabile (immagine scansionata?)".into()); }
        if copy_req {
            match self.selected_text() {
                Some(t) => { ctx.copy_text(t); self.toast("Testo copiato negli appunti".into()); }
                None => self.toast("Seleziona prima del testo: trascina il mouse sulla pagina".into()),
            }
        }

        // ---- comandi pagina/zoom: barra fluttuante in basso (non toglie spazio al documento) ----
        let kstep = if self.facing { 2 } else { 1 };
        if let Tab::Doc(i) = self.tab {
            if let Some(d) = self.docs.get_mut(i) {
                egui::Area::new(egui::Id::new("nav")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -14.0]).show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("<").clicked() && d.cur > 0 { d.cur = d.cur.saturating_sub(kstep); }
                            ui.label(format!("{} / {}", d.cur + 1, d.sizes.len()));
                            if ui.button(">").clicked() && d.cur + kstep < d.sizes.len() { d.cur += kstep; }
                            ui.separator();
                            if ui.button("-").clicked() { d.zoom = (d.zoom - 0.1).max(0.3); }
                            ui.label(format!("{:.0}%", d.zoom * 100.0));
                            if ui.button("+").clicked() { d.zoom = (d.zoom + 0.1).min(4.0); }
                            if ui.button(if d.fitpage { "Pagina" } else { "Larghezza" }).on_hover_text("Adatta a larghezza / pagina intera").clicked() { d.fitpage = !d.fitpage; d.zoom = 1.0; }
                            ui.separator();
                            let r = ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Cerca nel PDF…").desired_width(170.0));
                            if self.search_focus { r.request_focus(); self.search_focus = false; }
                            if r.changed() { self.search_hit = None; }
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !dlg {
                                if ui.input(|i| i.modifiers.shift) { search_prev = true; } else { search_next = true; }
                                r.request_focus();
                            }
                            if ui.button("Prec.").clicked() { search_prev = true; }
                            if ui.button("Succ.").clicked() { search_next = true; }
                            if !self.search.is_empty() {
                                let q: Vec<char> = self.search.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
                                match d.ptext.get(&d.cur).map(|t| find_all(t, &q).len()) {
                                    Some(0) => { ui.label("nessun risultato in pagina"); }
                                    Some(k) => { ui.label(format!("{k} in pagina")); }
                                    None => {}
                                }
                            }
                        });
                    });
                });
            }
        }
        if search_next || search_prev {
            if let Tab::Doc(i) = self.tab { if i < self.docs.len() { self.search_step(i, search_next); ctx.request_repaint(); } }
        }
        if let Some(t) = self.msg_at {
            if t.elapsed().as_secs_f32() < 4.0 {
                egui::Area::new(egui::Id::new("toast")).anchor(egui::Align2::LEFT_BOTTOM, [14.0, -14.0]).show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| { ui.label(&self.msg); });
                });
                ctx.request_repaint_after(Duration::from_millis(500));
            } else { self.msg_at = None; }
        }

        // ---- azioni ----
        if o { self.pick(); }
        if let Some(i) = cur_doc.filter(|&i| i < self.docs.len()) {
            if pd { self.show_print = true; self.drv_sync = true; self.draft = self.st.clone(); self.prev = 0; self.pv = None; self.pv_raw = None; }
            if q { self.print_one(i); }
        }
        if all { self.print_all(); }
        // ---- stampa in corso: cerchio di caricamento e piccolo pulsante Annulla in basso a destra per ogni lavoro ----
        let mut cancel_print: Vec<usize> = vec![];
        if !self.task.is_empty() {
            let now = Instant::now();
            // solo «Stampa subito» aspetta 2 secondi: il suo riepilogo e' vicino al tasto, qui compare solo cio' che sta partendo
            if self.task.iter().any(|t| now >= t.start) {
            egui::Area::new(egui::Id::new("printing")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -16.0]).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    for (k, t) in self.task.iter().enumerate() {
                        if now < t.start { continue; }
                        let testo = if t.pdf.is_some() { format!("Creazione del PDF…  {}/{} fogli", t.done.min(t.total), t.total) }
                            else if t.group { format!("Invio alla stampante…  {}/{} fogli · stampa a gruppo", t.done.min(t.total), t.total) }
                            else { format!("Invio alla stampante…  {}/{} fogli · scheda {}/{}", t.done.min(t.total), t.total, (t.di + 1).min(t.ids.len()), t.ids.len()) };
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(16.0));
                            ui.label(RichText::new(testo).small());
                            if ui.small_button("Annulla").on_hover_text(if t.pdf.is_some() { "Annulla il salvataggio in PDF" } else { "Annulla questa stampa" }).clicked() { cancel_print.push(k); }
                        });
                    }
                });
            });
            }
        }
        for k in cancel_print { if let Some(t) = self.task.get_mut(k) { t.cancel = true; } }
        // ---- stampa subito: durante i 3 secondi di attesa, riepilogo ben visibile vicino al tasto per poter annullare ----
        let mut cancel_quick: Option<usize> = None;
        let mut skip_quick = false;
        let now_q = Instant::now();
        if let Some((k, t)) = self.task.iter().enumerate().find(|(_, t)| t.quick && t.pdf.is_none() && now_q < t.start) {
            let (nome, pagine) = self.docs.iter().find(|d| t.ids.first() == Some(&d.id))
                .map(|d| (d.name.clone(), pages_for(&t.st, d.cur, d.sizes.len()).len())).unwrap_or((String::new(), 0));
            let c = t.st.copies.max(1);
            let fogli = t.total / c as usize;
            let sec = (t.start - now_q).as_secs_f32().ceil() as u64;
            if !self.dlg_open() && !ctx.memory(|m| m.any_popup_open())
                && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { cancel_quick = Some(k); }
            let r = self.quick_rect;
            let pos = if r.width() > 1.0 {
                egui::pos2((r.right() - 320.0).max(8.0), r.bottom() + 6.0)
            } else { egui::pos2(ctx.screen_rect().right() - 336.0, 46.0) };
            egui::Area::new(egui::Id::new("quick_pending")).order(egui::Order::Foreground).fixed_pos(pos).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).fill(Color32::from_gray(255)).stroke(egui::Stroke::new(1.5_f32, ACCENT)).inner_margin(egui::Margin::symmetric(12.0, 10.0)).show(ui, |ui| {
                    ui.set_width(308.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(20.0));
                        ui.vertical(|ui| {
                            ui.label(RichText::new("STAMPA SUBITO").strong().size(14.5).color(ACCENT));
                            ui.label(RichText::new(if sec > 1 { format!("Puoi annullare tra {sec} secondi") } else { "Puoi annullare ancora per un istante".to_string() }).size(13.0));
                        });
                    });
                    ui.add_space(2.0);
                    ui.label(RichText::new(short(&nome, 40)).size(12.5));
                    ui.label(RichText::new(format!("{pagine} pagine · {fogli} fogli per copia × {c} {} = {} fogli", if c == 1 { "copia" } else { "copie" }, t.total)).small());
                    ui.label(RichText::new(format!("Sta inviando a «{}»", short(&t.st.printer, 36))).weak().small());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.add(Button::new(RichText::new("ANNULLA").strong().size(14.0).color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(110.0, 32.0)))
                            .on_hover_text("Annulla la stampa: se il tasto è stato premuto per sbaglio").clicked() { cancel_quick = Some(k); }
                        if ui.add(Button::new(RichText::new("Non mostrare più").size(12.0)).min_size(Vec2::new(150.0, 24.0)))
                            .on_hover_text("La stampa subito partirà senza questa attesa (si riattiva in Impostazioni > Conferme)").clicked() { skip_quick = true; }
                    });
                });
            });
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some(k) = cancel_quick { if let Some(t) = self.task.get_mut(k) { t.cancel = true; } }
        if skip_quick {
            self.st.quick_wait = false;
            self.st.save();
            for t in self.task.iter_mut() { if t.quick && Instant::now() < t.start { t.start = Instant::now(); } } // i lavori in attesa partono subito
            self.toast("L'avviso della stampa subito non verrà più mostrato (si riattiva in Impostazioni > Conferme)".into());
        }
        if !self.task.is_empty() { self.print_step(ctx); }
        if let Some(rx) = &self.upd_rx {
            match rx.try_recv() {
                Ok(Ok(v)) => { self.upd = Upd::Ver(v); self.upd_rx = None; }
                Ok(Err(e)) => { self.upd = Upd::Err(e); self.upd_rx = None; }
                Err(std::sync::mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(250)); }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.upd = Upd::Err("Controllo non riuscito".into()); self.upd_rx = None; }
            }
        }
        if let Some(rx) = &self.inst_rx {
            match rx.try_recv() {
                Ok(Ok(ver)) => {
                    self.inst_rx = None; self.inst = Inst::None;
                    self.toast(format!("Installer della versione {ver} avviato"));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close); // l'installer aggiorna il programma
                }
                Ok(Err(e)) => { self.inst = Inst::Err(e); self.inst_rx = None; }
                Err(std::sync::mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(Duration::from_millis(250)); }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.inst = Inst::Err("Download non riuscito".into()); self.inst_rx = None; }
            }
        }
        if self.pending_text.is_some() { self.pending_text_window(ctx); }
        if self.form_edit.is_some() { self.form_window(ctx); }
        self.sign_window(ctx);
        if self.confirm_close.is_some() { self.confirm_close_window(ctx); }
        if self.pwd_req.is_some() { self.pwd_window(ctx); }
        if self.show_pall { self.pall_window(ctx); }
        if self.show_cfg { self.settings_window(ctx); }
        if !self.show_print { self.pa_mode = false; }
        if self.show_print { if let Tab::Doc(i) = self.tab { self.print_dialog(ctx, i); } else { self.show_print = false; } }
        if self.show_info {
            let keys = self.dlg_keys(ctx, Dlg::Info);
            let (mut open, mut check, mut install) = (true, false, false);
            let mut close_info = keys.enter || keys.esc;
            let (mut id_first, mut id_last) = (None, None);
            egui::Window::new("Informazioni").open(&mut open).collapsible(false).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.screen_rect().center()).show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.image(egui::load::SizedTexture::new(self.logo.id(), Vec2::splat(72.0)));
                    ui.heading("PDF Pro CP");
                    ui.label("Programma opensource progettato da Peppe CP con l'aiuto della IA.");
                    ui.label(RichText::new("Prototipo con editor semplice: le modifiche si salvano in una copia, l'originale non viene toccato.").weak().small());
                    ui.label(RichText::new(format!("Versione {VERSION}")).weak());
                    ui.add_space(8.0);
                    ui.separator();
                    ui.scope(|ui| {
                        ui.set_max_width(430.0);
                        ui.label("Se vuoi contribuire al mio lavoro ti lascio in basso il pulsante per contribuire anche con una piccola donazione simbolica visto il tempo che ti farò risparmiare per stampare grossi quantitativi di pdf ;-)");
                    });
                    ui.add_space(6.0);
                    let r = ui.add(Button::new(RichText::new("Dona con PayPal").strong().color(Color32::WHITE)).fill(Color32::from_rgb(0, 112, 186)).min_size(Vec2::new(220.0, 38.0)));
                    id_first = Some(r.id);
                    if r.on_hover_text(DONATE_URL).clicked() {
                        ctx.output_mut(|o| o.open_url = Some(egui::OpenUrl::new_tab(DONATE_URL)));
                    }
                    ui.add_space(4.0);
                    ui.hyperlink_to("github.com/gsepp86/Pdf-Pro-CP", GITHUB_URL);
                    ui.add_space(6.0);
                    let busy = matches!(self.inst, Inst::Wait);
                    let label = if busy { "Download dell'installer…" } else { "Installa l'ultima versione" };
                    if ui.add_enabled(!busy, Button::new(RichText::new(label).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(250.0, 36.0)))
                        .on_hover_text("Scarica l'installer dell'ultima versione e lo avvia: non serve aprire il sito GitHub")
                        .clicked() { install = true; }
                    if let Inst::Err(e) = &self.inst { ui.label(RichText::new(e.clone()).color(ACCENT)); }
                    ui.add_space(8.0);
                    match &self.upd {
                        Upd::None => {}
                        Upd::Wait => { ui.label(RichText::new("Controllo aggiornamenti…").weak()); }
                        Upd::Err(e) => { ui.label(RichText::new(e.clone()).color(ACCENT)); }
                        Upd::Ver(v) => {
                            if version_tuple(v) > version_tuple(VERSION) {
                                ui.label(RichText::new(format!("È disponibile la versione {v}")).strong().color(ACCENT));
                                if ui.add(Button::new(RichText::new(format!("Installa la versione {v}")).strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(240.0, 34.0))).clicked() {
                                    install = true;
                                }
                            } else {
                                ui.label(RichText::new("Hai già l'ultima versione.").weak());
                            }
                        }
                    }
                    ui.add_space(6.0);
                    if ui.add(Button::new("Cerca aggiornamenti").min_size(Vec2::new(220.0, 34.0))).clicked() { check = true; }
                    ui.add_space(6.0);
                    let r = ui.add(Button::new("Chiudi").min_size(Vec2::new(220.0, 34.0)));
                    id_last = Some(r.id);
                    if r.clicked() { close_info = true; }
                });
            });
            self.dlg_finish(ctx, Dlg::Info, &keys, id_first, id_last, id_last);
            if check { self.check_updates(ctx); }
            if install { self.install_update(ctx); }
            if close_info || !open { self.show_info = false; }
        }
        // contorno nero attorno alla finestra (la finestra non ha la cornice di Windows)
        ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("window_outline")))
            .rect_stroke(ctx.screen_rect().shrink(0.75), 0.0, egui::Stroke::new(1.5_f32, Color32::from_gray(75)));
        // la vista delle pagine scelta dal menu File resta memorizzata (serve con "Come al precedente avvio")
        if self.st.thumb_on != self.thumb_panel || self.st.facing != self.facing { self.st.thumb_on = self.thumb_panel; self.st.facing = self.facing; }
        if self.st != before { self.st.save(); } // stampante / "N su 1" scelti nella barra restano per "Stampa subito"
        self.protect_window(ctx); // sopra gli altri dialoghi: decide il salvataggio in attesa
        if !self.dlg_open() { self.dlg_focus.seen = None; self.dlg_focus.pending = None; }
    }
}

// ---------- istanza unica: un secondo avvio passa i PDF al programma gia' aperto ----------
const IPC_ADDR: &str = "127.0.0.1:47654"; // diversa da PDF Reader CP: i due programmi possono stare aperti insieme // solo localhost
const IPC_HELLO: &str = "PDFProCP/1";
enum Ipc { Open(PathBuf), Focus }

/// Ok(Some(listener)) = siamo la prima istanza. Err(()) = c'e' gia' un'istanza e le abbiamo passato i file: uscire.
fn single_instance(args: &[PathBuf]) -> Result<Option<std::net::TcpListener>, ()> {
    match std::net::TcpListener::bind(IPC_ADDR) {
        Ok(l) => Ok(Some(l)),
        Err(_) => if forward(args) { Err(()) } else { Ok(None) }, // porta occupata da altro: si parte comunque
    }
}

fn forward(args: &[PathBuf]) -> bool {
    let Ok(addr) = IPC_ADDR.parse::<std::net::SocketAddr>() else { return false };
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(800)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(2000)));
    #[cfg(windows)]
    unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX); } // permette all'altra finestra di portarsi in primo piano
    let mut msg = format!("{IPC_HELLO}\n");
    if args.is_empty() { msg.push_str("FOCUS\n"); }
    for a in args { msg.push_str(&format!("OPEN\t{}\n", a.to_string_lossy())); }
    msg.push_str("END\n");
    if s.write_all(msg.as_bytes()).is_err() { return false; }
    let mut r = String::new();
    BufReader::new(s).read_line(&mut r).is_ok() && r.trim() == IPC_HELLO
}

fn serve(lst: std::net::TcpListener, tx: std::sync::mpsc::Sender<Ipc>, ctx: egui::Context) {
    std::thread::spawn(move || {
        for s in lst.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut rd = BufReader::new(&s);
            let mut line = String::new();
            if rd.read_line(&mut line).is_err() || line.trim() != IPC_HELLO { continue; }
            loop {
                line.clear();
                if rd.read_line(&mut line).unwrap_or(0) == 0 { break; }
                let l = line.trim_end_matches(['\r', '\n']);
                if l == "END" { break; }
                if l == "FOCUS" { let _ = tx.send(Ipc::Focus); }
                else if let Some(p) = l.strip_prefix("OPEN\t") {
                    let p = PathBuf::from(p);
                    if p.is_file() { let _ = tx.send(Ipc::Open(p)); }
                }
            }
            let _ = (&s).write_all(format!("{IPC_HELLO}\n").as_bytes());
            ctx.request_repaint();
        }
    });
}

fn main() -> eframe::Result<()> {
    let args: Vec<PathBuf> = std::env::args().skip(1).map(|a| { let p = PathBuf::from(a); std::path::absolute(&p).unwrap_or(p) }).collect();
    // se il programma e' gia' aperto, i PDF si aprono li' (in nuove schede) e questo processo termina
    let listener = match single_instance(&args) { Ok(l) => l, Err(()) => return Ok(()) };
    let cfg0 = Settings::load();
    let icon = eframe::icon_data::from_png_bytes(ICON).expect("icona");
    // Finestra ingrandita fin dall'apertura: su Windows with_inner_size (e anche la dimensione
    // minima) insieme a with_maximized puo' far aprire la finestra ridotta e spostata in basso,
    // pur risultando "ingrandita" (bug di eframe/winit, peggio con with_active(false) per il
    // secondo piano e con le decorazioni disattivate). Quindi dimensione iniziale e minima si
    // impostano solo quando NON deve partire ingrandita; la minima viene poi applicata nei
    // primi fotogrammi, a finestra assestata (vedi `boot` in update).
    // Se invece parte ridotta deve nascere centrata: senza `centered` Windows la mette nella
    // posizione a cascata predefinita, cioe' piu' in basso a destra, mai al centro.
    let mut viewport = egui::ViewportBuilder::default()
        .with_maximized(cfg0.start_max)
        .with_active(!cfg0.background)
        .with_decorations(false)
        .with_icon(icon)
        .with_title("PDF Pro CP");
    if !cfg0.start_max {
        viewport = viewport.with_inner_size([1200.0, 760.0]).with_min_inner_size([800.0, 500.0]);
    }
    let opts = eframe::NativeOptions {
        viewport,
        // centrata solo da ridotta: con la finestra ingrandita eframe calcolerebbe comunque una
        // posizione (su una dimensione presunta 800x600) che puo' spostare il rettangolo ingrandito
        centered: !cfg0.start_max,
        // se eframe ripristina la dimensione salvata ignora with_maximized: la finestra deve sempre
        // rispettare la scelta "Avvia sempre ingrandita".
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native("PDF Pro CP", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, listener, args)))))
}

#[cfg(test)]
mod tests_20261224 {
    use super::*;
    #[test]
    fn spec_pagine_gruppo() {
        let mut st = Settings::default();
        st.sel = PageSel::Custom;
        st.custom = "1".into(); assert_eq!(pages_for(&st, 0, 3), vec![0]);
        st.custom = "4".into(); assert_eq!(pages_for(&st, 0, 5), vec![3]);
        st.custom = "1-3,5".into(); assert_eq!(pages_for(&st, 0, 5), vec![0, 1, 2, 4]);
        st.custom = "2x3".into(); assert_eq!(pages_for(&st, 0, 5), vec![1, 1, 1]);
        st.custom = "".into(); assert!(pages_for(&st, 0, 5).is_empty());
    }
    #[test]
    fn fogli_gruppo_e_copie() {
        let mut st = Settings::default();
        st.nup = 2; st.poster = 0; st.copies = 3;
        let items = vec![(1u64, 0usize), (2u64, 3usize)]; // pag.1 scheda A + pag.4 scheda B
        let sheets = sheets_for_items(&st, &items);
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets.len() * st.copies as usize, 3);
        st.nup = 1;
        assert_eq!(sheets_for_items(&st, &items).len(), 2);
    }
    #[test]
    fn blit_scalato_ritaglia_fuori_foglio() {
        // pagina ingrandita al 300% e spostata: ritaglio ai bordi, niente panic
        let (dw, dh) = (100usize, 140usize);
        let mut dst = vec![255u8; dw * dh * 4];
        let src = vec![200u8; 50 * 70 * 4];
        blit_scaled(&mut dst, dw, dh, &src, 50, 70, -80, -100, 300, 420);
        assert!(dst.iter().any(|&b| b == 200));
        blit_scaled(&mut dst, dw, dh, &src, 50, 70, 500, 500, 300, 420); // tutto fuori
        blit_scaled(&mut dst, dw, dh, &src, 50, 70, 0, 0, 0, 0);
    }
    #[test]
    fn scrittura_atomica() {
        let dir = std::env::temp_dir().join("pdfcp-test-atomic");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("prova.pdf");
        atomic_write(&path, b"%PDF-1.4 prova").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.4 prova");
        atomic_write(&path, b"%PDF-1.4 nuovo").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.4 nuovo");
        assert!(!path.with_extension("pdf.tmp").exists());
    }
    #[test]
    fn anteprima_orientamento_foglio() {
        // foglio composto orizzontale: 2/6 su 1 pagine verticali, pagina orizzontale
        assert!(sheet_landscape((595.0, 842.0), 2, false, true));
        assert!(sheet_landscape((595.0, 842.0), 6, false, true));
        assert!(sheet_landscape((842.0, 595.0), 1, false, true));
        assert!(sheet_landscape((842.0, 595.0), 4, false, true));
        assert!(sheet_landscape((842.0, 595.0), 2, true, true)); // poster orizzontale
        assert!(!sheet_landscape((595.0, 842.0), 1, false, true));
        assert!(!sheet_landscape((595.0, 842.0), 4, false, true));
        assert!(!sheet_landscape((842.0, 595.0), 2, false, true)); // pagine orizzontali impilate
        assert!(!sheet_landscape((595.0, 842.0), 2, false, false)); // Ruota spento
        // anteprima: orizzontale dritta per il foglio orizzontale, verticale altrimenti
        assert_eq!(preview_transform(true, (595.0, 842.0), false), (true, -1));
        assert_eq!(preview_transform(true, (842.0, 595.0), false), (true, 0));
        assert_eq!(preview_transform(false, (842.0, 595.0), false), (true, 0));
        assert_eq!(preview_transform(false, (595.0, 842.0), true), (true, 1));
        assert_eq!(preview_transform(false, (595.0, 842.0), false), (false, 0));
        // trascinamento: diretto sull'anteprima dritta, assi scambiati se ruotata
        assert!(!preview_drag_swapped(true, (595.0, 842.0), false));
        assert!(preview_drag_swapped(false, (595.0, 842.0), true));
        assert!(preview_drag_swapped(false, (842.0, 595.0), false));
        assert!(!preview_drag_swapped(false, (595.0, 842.0), false));
        // rot90_inv annulla esattamente rot90 (foglio dritto senza specchiature)
        let src: Vec<u8> = (0..2 * 3 * 4).collect();
        let (w, h, r) = rot90(2, 3, &src);
        assert_eq!((w, h), (3, 2));
        let (w, h, back) = rot90_inv(w, h, &r);
        assert_eq!((w, h), (2, 3));
        assert_eq!(back, src);
    }
}

#[cfg(test)]
mod tests_dlg_keys {
    use super::*;
    fn key(k: egui::Key, m: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }
    }
    #[test]
    fn invio_senza_fuoco_conferma() {
        assert_eq!(dlg_decide(&[key(egui::Key::Enter, egui::Modifiers::NONE)], None, false), (true, false, 0));
    }
    #[test]
    fn invio_con_fuoco_non_e_doppio() {
        // fuoco su un pulsante/campo: lo attiva egui, l'azione principale non deve partire anche lei
        let id = egui::Id::new("x");
        assert_eq!(dlg_decide(&[key(egui::Key::Enter, egui::Modifiers::NONE)], Some(id), false), (false, false, 0));
    }
    #[test]
    fn elenco_aperto_inv_e_esc_sono_suoi() {
        assert_eq!(dlg_decide(&[key(egui::Key::Enter, egui::Modifiers::NONE)], None, true), (false, false, 0));
        assert_eq!(dlg_decide(&[key(egui::Key::Escape, egui::Modifiers::NONE)], None, true), (false, false, 0));
        assert_eq!(dlg_decide(&[key(egui::Key::Tab, egui::Modifiers::NONE)], None, true), (false, false, 0));
    }
    #[test]
    fn esc_annulla_e_tab_gira() {
        assert_eq!(dlg_decide(&[key(egui::Key::Escape, egui::Modifiers::NONE)], None, false), (false, true, 0));
        assert_eq!(dlg_decide(&[key(egui::Key::Tab, egui::Modifiers::NONE)], None, false), (false, false, 1));
        assert_eq!(dlg_decide(&[key(egui::Key::Tab, egui::Modifiers::SHIFT)], None, false), (false, false, -1));
    }
    #[test]
    fn modificatori_non_confermano() {
        // Ctrl+Invio (editor multilinea) e Ctrl+Tab (cambia scheda) non sono Invio/Tab del dialogo
        assert_eq!(dlg_decide(&[key(egui::Key::Enter, egui::Modifiers::COMMAND)], None, false), (false, false, 0));
        assert_eq!(dlg_decide(&[key(egui::Key::Enter, egui::Modifiers::SHIFT)], None, false), (false, false, 0));
        assert_eq!(dlg_decide(&[key(egui::Key::Tab, egui::Modifiers::COMMAND)], None, false), (false, false, 0));
    }
}

#[cfg(test)]
mod tests_editor_guard {
    use super::*;
    #[test]
    fn set_text_solo_se_i_caratteri_esistono_gia() {
        // importo con cifre gia' presenti nel rigo: via diretta ok
        assert!(can_set_text_in_place("Totale 100,00", "100,00"));
        assert!(can_set_text_in_place("Totale 100,00", "010"));
        // cifra nuova non presente nel font incorporato parziale: niente via diretta
        assert!(!can_set_text_in_place("Totale 100,00", "250,00"));
        assert!(!can_set_text_in_place("Ciao", "Ciaò"));
        // cancellazione: nessun carattere nuovo, via diretta ok
        assert!(can_set_text_in_place("Totale 100,00", ""));
    }
}
