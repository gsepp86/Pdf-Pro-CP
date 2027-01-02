use crate::*;
use crate::{settings::*,render::*,save_share_update::*,editor::*,forms::*,dialogs::*,app_state::*,app_open::*,app_editor::*,app_print::*,app_extra::*,app_frame::*};

// ---------- spooler Windows (GDI) ----------
#[cfg(windows)]
pub(crate) mod spool {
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
pub(crate) mod spool {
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
pub(crate) fn replace_changed_span(page: &mut pdfium_render::prelude::PdfPage, doc: &PdfDocument, fonts: &[PdfFontToken; 12], e: &Edit, original: &str, text: &str) -> Result<(), String> {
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
pub(crate) fn edit_fonts(doc: &mut PdfDocument) -> [PdfFontToken; 12] {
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
pub(crate) fn can_set_text_in_place(cur: &str, text: &str) -> bool {
    text.chars().all(|c| cur.contains(c))
}
pub(crate) fn apply_edit_annotation(page: &mut pdfium_render::prelude::PdfPage, doc: &PdfDocument, fonts: [PdfFontToken; 12], e: &Edit) -> Result<(), String> {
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

