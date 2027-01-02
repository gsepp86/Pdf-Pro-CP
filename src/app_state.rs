use crate::*;
use crate::{settings::*,render::*,save_share_update::*,spooler::*,editor::*,forms::*,dialogs::*,app_open::*,app_editor::*,app_print::*,app_extra::*,app_frame::*};

pub(crate) struct App {
    pub(crate) pdfium: &'static Pdfium, pub(crate) docs: Vec<Doc>, pub(crate) tab: Tab,
    pub(crate) st: Settings, pub(crate) draft: Settings, pub(crate) printers: Vec<String>,
    pub(crate) show_print: bool, pub(crate) prev: usize, pub(crate) pv: Option<(PvKey, egui::TextureHandle)>,
    pub(crate) msg: String, pub(crate) msg_at: Option<Instant>, pub(crate) logo: egui::TextureHandle, pub(crate) fs: bool, pub(crate) show_info: bool, pub(crate) scroll_tab: bool,
    pub(crate) ipc: Option<std::sync::mpsc::Receiver<Ipc>>, pub(crate) boot: u8, pub(crate) boot_frames: u8, pub(crate) sel: Option<Sel>, pub(crate) paper: (f32, f32), pub(crate) paper_key: (String, String),
    pub(crate) pv_raw: Option<(RawKey, usize, usize, Vec<u8>)>, pub(crate) pv_gen: u64, pub(crate) last_size: (i32, i32), pub(crate) last_change: Instant,
    pub(crate) pan: bool, pub(crate) search: String, pub(crate) search_hit: Option<(usize, usize)>, pub(crate) search_focus: bool, pub(crate) jump: bool,
    pub(crate) show_cfg: bool, pub(crate) cfg: Settings, pub(crate) cfg_tab: usize,
    pub(crate) show_pall: bool, pub(crate) pa_mode: bool, pub(crate) dlg_focus: DlgFocus,
    pub(crate) over_acc: f32, pub(crate) over_at: Instant, pub(crate) edge: (bool, bool), pub(crate) scroll_reset: Option<bool>, pub(crate) tabs_overflow: bool,
    pub(crate) task: Vec<PrintTask>, pub(crate) tab_drag: Option<usize>, pub(crate) next_id: u64, pub(crate) quick_rect: egui::Rect,
    pub(crate) pwd_req: Option<PwdReq>, pub(crate) form_edit: Option<(usize, usize, String, bool)>, pub(crate) pwd_queue: Vec<PathBuf>,
    pub(crate) pending_save: Vec<pdfprotect::PendingSave>, pub(crate) close_after_save: Option<ConfirmClose>,
    pub(crate) upd: Upd, pub(crate) upd_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    pub(crate) inst: Inst, pub(crate) inst_rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    pub(crate) drv_key: String, pub(crate) drv_info: Option<spool::DriverPrefs>, pub(crate) drv_sync: bool,
    pub(crate) grp_use: bool, pub(crate) grp_pages: Vec<(u64, String)>, pub(crate) thumb_panel: bool, pub(crate) facing: bool, pub(crate) thumbs: HashMap<(u64, usize), egui::TextureHandle>,
    pub(crate) edited_cache: HashMap<u64, PdfDocument<'static>>, pub(crate) edited_rev: HashMap<u64, u64>, // copie con modifiche per stampa/anteprima
    pub(crate) editor: bool, pub(crate) tool: EditTool, pub(crate) edit_color: [u8; 3], pub(crate) edit_size: f32, pub(crate) edit_width: f32,
    pub(crate) sel_edit: Option<(usize, usize)>, pub(crate) allow_close: bool, pub(crate) edit_drag: Option<EditDrag>, pub(crate) pending_text: Option<PendingText>, pub(crate) confirm_close: Option<ConfirmClose>,
    pub(crate) reading: bool, pub(crate) read_size: f32, pub(crate) stamp_text: String, pub(crate) sign_open: bool, pub(crate) sign_strokes: Vec<Vec<(f32, f32)>>, pub(crate) sign_cur: Vec<(f32, f32)>,
    pub(crate) clip_img: Option<(u32, u32, Vec<u8>, f32, f32)>, pub(crate) clip_tex: Option<egui::TextureHandle>,
}

