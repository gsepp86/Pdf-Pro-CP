use crate::*;
use crate::{settings::*,render::*,save_share_update::*,spooler::*,editor::*,forms::*,dialogs::*,app_state::*,app_open::*,app_editor::*,app_print::*,app_frame::*};

impl App {
    pub(crate) fn form_window(&mut self, ctx: &egui::Context) {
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
