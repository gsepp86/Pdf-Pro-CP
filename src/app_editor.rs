use crate::*;
use crate::{settings::*,render::*,save_share_update::*,spooler::*,editor::*,forms::*,dialogs::*,app_state::*,app_open::*,app_print::*,app_extra::*,app_frame::*};

impl App {
    pub(crate) fn push_undo(&mut self, di: usize) {
        if let Some(d) = self.docs.get_mut(di) {
            let cur = d.edits.clone();
            d.undo.push(cur);
            if d.undo.len() > 50 { d.undo.remove(0); }
            d.redo.clear();
        }
    }
    pub(crate) fn add_edit(&mut self, di: usize, e: Edit) {
        self.push_undo(di);
        if let Some(d) = self.docs.get_mut(di) {
            d.edits.push(e);
            d.dirty = true; d.edits_rev += 1;
            self.sel_edit = Some((di, d.edits.len() - 1));
        }
    }
    pub(crate) fn undo_edit(&mut self, di: usize) {
        if let Some(d) = self.docs.get_mut(di) {
            if let Some(prev) = d.undo.pop() {
                let cur = std::mem::replace(&mut d.edits, prev);
                d.redo.push(cur);
                d.dirty = true; d.edits_rev += 1;
                self.sel_edit = None;
            }
        }
    }
    pub(crate) fn redo_edit(&mut self, di: usize) {
        if let Some(d) = self.docs.get_mut(di) {
            if let Some(next) = d.redo.pop() {
                let cur = std::mem::replace(&mut d.edits, next);
                d.undo.push(cur);
                d.dirty = true; d.edits_rev += 1;
                self.sel_edit = None;
            }
        }
    }
    pub(crate) fn delete_sel_edit(&mut self, di: usize) {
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
    pub(crate) fn apply_markup_to_selection(&mut self) {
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
    pub(crate) fn copy_area(&mut self, ctx: &egui::Context, di: usize, page: usize, r: [f32; 4]) {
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
    pub(crate) fn pick_image(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn sign_window(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn editor_bar(&mut self, ctx: &egui::Context, di: usize) {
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
    pub(crate) fn pending_text_window(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn confirm_close_window(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn build_edited_doc(&self, di: usize) -> Result<PdfDocument<'static>, String> { self.build_edited_doc_ex(di, false) }
    pub(crate) fn build_edited_doc_ex(&self, di: usize, skip_choice_stamp: bool) -> Result<PdfDocument<'static>, String> {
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
    pub(crate) fn refresh_edited(&mut self, ids: &[u64]) {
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
    pub(crate) fn save_edited_copy(&mut self, di: usize) -> bool {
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
    pub(crate) fn thumb_tex(&mut self, ctx: &egui::Context, di: usize, page: usize) -> Option<egui::TextureHandle> {
        let id = self.docs.get(di)?.id;
        if let Some(t) = self.thumbs.get(&(id, page)) { return Some(t.clone()); }
        let (w, h, b) = render(&self.docs[di].pdf, page, 120)?;
        let t = ctx.load_texture("thumb", egui::ColorImage::from_rgba_unmultiplied([w, h], &b), egui::TextureOptions::LINEAR);
        if self.thumbs.len() > 240 { self.thumbs.clear(); }
        self.thumbs.insert((id, page), t.clone());
        Some(t)
    }

    /// Mini anteprime delle pagine accanto al documento: clic su una miniatura per saltare a quella pagina.
    pub(crate) fn thumbs_panel(&mut self, ctx: &egui::Context, di: usize) {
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
    pub(crate) fn print_docs(&mut self, idx: &[usize], all_pages: bool, quick: bool) {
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
    pub(crate) fn save_pdf(&mut self, idx: &[usize], all_pages: bool) {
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
    pub(crate) fn save_pdf_vector(&self, idx: &[usize], st: &Settings, path: &std::path::Path) -> Result<usize, String> {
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
    pub(crate) fn save_group_pdf(&mut self, items: Vec<(u64, usize)>) {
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
    pub(crate) fn save_group_pdf_vector(&self, items: &[(u64, usize)], st: &Settings, path: &std::path::Path) -> Result<usize, String> {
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
    pub(crate) fn share_target(&mut self, di: usize) -> Result<(PathBuf, String), String> {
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
    pub(crate) fn share_current(&mut self, act: share::Act, ctx: &egui::Context) {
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
    pub(crate) fn print_group(&mut self, items: Vec<(u64, usize)>) {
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
    pub(crate) fn group_items(&self) -> Vec<(u64, usize)> {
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
    pub(crate) fn group_sync(&mut self) {
        let gp: Vec<(u64, String)> = self.docs.iter().map(|d| {
            let spec = self.grp_pages.iter().find(|(id, _)| *id == d.id).map(|x| x.1.clone()).unwrap_or_else(|| format!("1-{}", d.sizes.len()));
            (d.id, spec)
        }).collect();
        self.grp_pages = gp;
    }

    /// Sezione «Pagine da unire tra schede» della finestra Stampa normale: pagine scelte
    /// scheda per scheda (anche da file diversi) impaginate insieme in un unico lavoro.
    pub(crate) fn group_ui(&mut self, ui: &mut egui::Ui) {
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
    pub(crate) fn send_sheet(&self, t: &mut PrintTask, s: usize) -> Result<(), String> {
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
            t.pdf_pages.push(SavedPdfPage { jpeg, w: w as u32, h: h as u32, pw: t.area.0, ph: t.area.1 });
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
    pub(crate) fn print_step(&mut self, ctx: &egui::Context) {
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
    pub(crate) fn advance(&self, t: &mut PrintTask) -> Result<bool, String> {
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
    pub(crate) fn advance_pdf(&self, t: &mut PrintTask) -> Result<bool, String> {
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
    pub(crate) fn print_all(&mut self) {
        if !self.docs.is_empty() { self.show_pall = true; }
    }

}
