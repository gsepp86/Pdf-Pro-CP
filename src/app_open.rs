use crate::*;
use crate::{settings::*,render::*,save_share_update::*,spooler::*,editor::*,forms::*,dialogs::*,app_state::*,app_editor::*,app_print::*,app_extra::*,app_frame::*};

impl App {
    pub(crate) fn new(cc: &eframe::CreationContext, listener: Option<std::net::TcpListener>, init: Vec<PathBuf>) -> Self {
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
    pub(crate) fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.docs.len() || to >= self.docs.len() { return; }
        let cur_id = if let Tab::Doc(i) = self.tab { self.docs.get(i).map(|d| d.id) } else { None };
        let d = self.docs.remove(from);
        self.docs.insert(to, d);
        if let Some(id) = cur_id { if let Some(i) = self.docs.iter().position(|d| d.id == id) { self.tab = Tab::Doc(i); } }
        self.sel = None; self.pv = None; self.pv_raw = None; self.show_print = false; self.scroll_tab = true;
    }

    pub(crate) fn toast(&mut self, s: String) { self.msg = s; self.msg_at = Some(Instant::now()); }

    /// Mette in coda un PDF gia' scritto sul temporaneo: la finestra con la spunta
    /// «Proteggi con password» decide poi salvataggio normale o cifrato.
    pub(crate) fn queue_save(&mut self, tmp: PathBuf, dest: PathBuf, success: String, after: pdfprotect::AfterSave) {
        self.pending_save.push(pdfprotect::PendingSave::new(tmp, dest, success, after, self.st.lang == Lang::En));
    }

    /// Piccola finestra discreta al salvataggio: spunta «Proteggi con password»
    /// non attiva di partenza, password solo se la si attiva.
    pub(crate) fn protect_window(&mut self, ctx: &egui::Context) {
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

    pub(crate) fn ensure_chars(&mut self, di: usize, page: usize) {
        if di >= self.docs.len() || self.docs[di].text.contains_key(&page) { return; }
        let v = load_chars(&self.docs[di].pdf, page);
        let d = &mut self.docs[di];
        if d.text.len() >= 20 { d.text.clear(); }
        d.text.insert(page, v);
    }

    /// Testo (minuscolo) di una pagina, per la ricerca.
    pub(crate) fn ensure_ptext(&mut self, di: usize, page: usize) {
        if di >= self.docs.len() || self.docs[di].ptext.contains_key(&page) { return; }
        let v: Vec<char> = self.docs[di].pdf.pages().get(page as u16).ok()
            .and_then(|p| p.text().ok().map(|t| t.all().chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<char>>()))
            .unwrap_or_default();
        self.docs[di].ptext.insert(page, v);
    }

    /// Cerca il risultato successivo/precedente (anche in altre pagine) e porta li' la vista.
    pub(crate) fn search_step(&mut self, di: usize, forward: bool) {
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

    pub(crate) fn selected_text(&self) -> Option<String> {
        let s = self.sel.as_ref()?;
        let ch = self.docs.get(s.doc)?.text.get(&s.page)?;
        let (lo, hi) = (s.a.min(s.b), s.a.max(s.b));
        let t: String = ch.get(lo..=hi)?.iter().map(|c| c.c).filter(|c| *c >= ' ' || matches!(*c, '\n' | '\r' | '\t')).collect();
        if t.trim().is_empty() { None } else { Some(t) }
    }

    /// Apre un PDF (con la password, se serve). Se e' protetto da password e non e' stata data, restituisce Load::NeedPwd.
    pub(crate) fn open_with(&mut self, path: PathBuf, pwd: Option<&'static str>) -> Load { // pdfium-render lega la vita del documento a quella della password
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

    pub(crate) fn open(&mut self, path: PathBuf) {
        match self.open_with(path.clone(), None) {
            Load::Ok => {}
            Load::NeedPwd => { // chiede la password (se ce ne sono piu' di una, in coda)
                if self.pwd_req.is_some() { self.pwd_queue.push(path); }
                else { self.pwd_req = Some(PwdReq { path, text: String::new(), wrong: false, first: true }); }
            }
            Load::Fail(e) => err(&format!("Impossibile aprire il file:\n{}\n\nDettaglio: {e}", path.display())),
        }
    }

    pub(crate) fn next_pwd(&mut self) {
        self.pwd_req = if self.pwd_queue.is_empty() { None } else { Some(PwdReq { path: self.pwd_queue.remove(0), text: String::new(), wrong: false, first: true }) };
    }

    /// Finestra "PDF protetto da password".
    pub(crate) fn pwd_window(&mut self, ctx: &egui::Context) {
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

    pub(crate) fn pick(&mut self) {
        if let Some(v) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_title("Apri PDF").pick_files() {
            for p in v { self.open(p); }
        }
    }

    pub(crate) fn get_tex(&mut self, ctx: &egui::Context, di: usize, page: usize, width: i32) -> Option<egui::TextureHandle> {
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
    pub(crate) fn page_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, i: usize, page: usize, w: f32, h: f32, centered: bool) -> (bool, bool) {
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
}
