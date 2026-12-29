//! Root GPUI view: sidebar navigation, 5 live circuit calculators, schematic preview,
//! command palette (`Ctrl+K`), settings modal, and toast notifications.

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths, FocusHandle, Focusable,
    KeyBinding, MouseButton, Window, actions, div, prelude::*, px,
};

use crate::app_meta::{APP_NAME, APP_VERSION, IS_OFFLINE_BUILD};
use crate::bom::inventory::{InventoryDb, InventoryPart, load_inventory, save_inventory};
use crate::bom::matcher::{
    BomRow, BomSummary, MatchedBomRow, export_akizuki_csv, export_jlcpcb_csv, export_lcsc_csv,
    match_bom, parse_bom_csv,
};
use crate::bom::sample::{SAMPLE_KICAD_BOM_CSV, write_sample_bom_file};
use crate::calc::circuits::{
    DividerResult, DividerSolveTarget, FilterResult, FilterSolveTarget, FilterTopology, LedResult,
    LedSolveTarget, OpAmpResult, OpAmpSolveTarget, OpAmpTopology, PcbLayer, SaturationState,
    TraceWidthResult, calc_filter, calc_led_resistor, calc_opamp, calc_pcb_trace_width,
    calc_voltage_divider,
};
use crate::calc::e_series::{
    ESeries, ESeriesCandidate, MatchTopology, RatioKind, find_best_ratio, find_best_resistance,
};
use crate::calc::si::{format_resistor_input, format_si, parse_si};
use crate::i18n::Language;
use crate::sendto;
use crate::settings::{
    ActiveTool, AppSettings, StoredWindowBounds, save_settings, settings_dir,
};
use crate::ui::command_palette::{
    CommandPaletteState, PaletteItem, PaletteLabels, PaletteSelectNext, PaletteSelectPrev,
    filter_items, render_command_palette,
};
use crate::ui::schematic::{SchematicModel, render_schematic_canvas};
use crate::ui::text_input::{TextInput, TextInputEvent};
use crate::ui::theme::{Theme, ThemeMode};
#[cfg(not(feature = "offline"))]
use crate::updater::{self, CheckOutcome, UpdateInfo, UpdateProgress};
use crate::win32::{HwndHandle, extract_hwnd};

actions!(
    hd_main_actions,
    [
        ToggleCommandPalette,
        OpenBomFileAction,
        CopySummaryAction,
        CloseOverlayAction,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-k", ToggleCommandPalette, Some("HandaDeskRoot")),
        KeyBinding::new("ctrl-o", OpenBomFileAction, Some("HandaDeskRoot")),
        KeyBinding::new("ctrl-shift-c", CopySummaryAction, Some("HandaDeskRoot")),
        KeyBinding::new("escape", CloseOverlayAction, Some("HandaDeskRoot")),
    ]);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DividerSubMode {
    Divider,
    Led,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ESeriesMode {
    Resistance,
    RatioDivider,
    RatioDirect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BomExportKind {
    Jlcpcb,
    Akizuki,
    Lcsc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub enum PaletteAction {
    SwitchTool(ActiveTool),
    OpenBomFile,
    LoadSampleBom,
    ExportBom(BomExportKind),
    CopyCurrentResult,
    ToggleTheme,
    ToggleLanguage,
    ToggleSendTo,
    #[cfg(not(feature = "offline"))]
    CheckUpdates,
    OpenSettings,
}

#[cfg(not(feature = "offline"))]
#[derive(Debug, Clone)]
pub enum UpdateUiState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading {
        info: UpdateInfo,
        downloaded: u64,
        total: Option<u64>,
    },
    Verifying(UpdateInfo),
    Error(String),
}

pub struct MainView {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) main_hwnd: Option<HwndHandle>,
    pub(crate) settings: AppSettings,
    pub(crate) theme: Theme,
    pub(crate) lang: Language,
    pub(crate) active_tool: ActiveTool,

    // Overlays & modals
    pub(crate) palette: CommandPaletteState,
    pub(crate) settings_open: bool,
    pub(crate) is_dialog_open: bool,
    pub(crate) is_drag_over: bool,
    pub(crate) sendto_registered: bool,
    pub(crate) toast: Option<(String, ToastKind, u64)>,
    pub(crate) toast_seq: u64,
    #[cfg(not(feature = "offline"))]
    pub(crate) update_state: UpdateUiState,
    #[cfg(not(feature = "offline"))]
    pub(crate) update_banner_dismissed: bool,

    // Tool 1: Divider & LED
    pub(crate) div_submode: DividerSubMode,
    pub(crate) div_solve: DividerSolveTarget,
    pub(crate) in_div_vin: Entity<TextInput>,
    pub(crate) in_div_vout: Entity<TextInput>,
    pub(crate) in_div_r1: Entity<TextInput>,
    pub(crate) in_div_r2: Entity<TextInput>,

    pub(crate) led_solve: LedSolveTarget,
    pub(crate) in_led_vs: Entity<TextInput>,
    pub(crate) in_led_vf: Entity<TextInput>,
    pub(crate) in_led_count: Entity<TextInput>,
    pub(crate) in_led_if: Entity<TextInput>,
    pub(crate) in_led_r: Entity<TextInput>,

    // Tool 2: RC / LC Filter
    pub(crate) flt_topo: FilterTopology,
    pub(crate) flt_solve: FilterSolveTarget,
    pub(crate) in_flt_a: Entity<TextInput>,
    pub(crate) in_flt_b: Entity<TextInput>,
    pub(crate) in_flt_f: Entity<TextInput>,
    pub(crate) in_flt_eval_f: Entity<TextInput>,

    // Tool 3: PCB Trace Width (IPC-2221)
    pub(crate) pcb_layer: PcbLayer,
    pub(crate) in_pcb_current: Entity<TextInput>,
    pub(crate) in_pcb_dt: Entity<TextInput>,
    pub(crate) in_pcb_oz: Entity<TextInput>,
    pub(crate) in_pcb_len: Entity<TextInput>,
    pub(crate) in_pcb_ambient: Entity<TextInput>,

    // Tool 4: Op-Amp
    pub(crate) op_topo: OpAmpTopology,
    pub(crate) op_solve: OpAmpSolveTarget,
    pub(crate) in_op_rin: Entity<TextInput>,
    pub(crate) in_op_rf: Entity<TextInput>,
    pub(crate) in_op_gain: Entity<TextInput>,
    pub(crate) in_op_vin: Entity<TextInput>,
    pub(crate) in_op_vcc: Entity<TextInput>,
    pub(crate) in_op_vee: Entity<TextInput>,

    // Tool 5: E-Series Finder
    pub(crate) es_mode: ESeriesMode,
    pub(crate) es_series: ESeries,
    pub(crate) in_es_target: Entity<TextInput>,
    pub(crate) es_selected_idx: usize,

    // Tool 6 & 7: BOM Matcher & Local Inventory DB
    pub(crate) inventory: InventoryDb,
    pub(crate) bom_source_name: Option<String>,
    pub(crate) bom_rows: Vec<BomRow>,
    pub(crate) bom_board_qty: u32,
    pub(crate) bom_export_shortage_only: bool,
    pub(crate) inv_search: Entity<TextInput>,
    pub(crate) inv_editing_id: Option<u64>,
    pub(crate) inv_form_open: bool,
    pub(crate) in_inv_name: Entity<TextInput>,
    pub(crate) in_inv_value: Entity<TextInput>,
    pub(crate) in_inv_fp: Entity<TextInput>,
    pub(crate) in_inv_stock: Entity<TextInput>,
    pub(crate) in_inv_jpy: Entity<TextInput>,
    pub(crate) in_inv_usd: Entity<TextInput>,
    pub(crate) in_inv_akizuki: Entity<TextInput>,
    pub(crate) in_inv_lcsc: Entity<TextInput>,
    pub(crate) in_inv_mpn: Entity<TextInput>,
    pub(crate) in_inv_notes: Entity<TextInput>,
}

impl Focusable for MainView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl MainView {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        settings: AppSettings,
        initial_import_paths: Vec<PathBuf>,
    ) -> Self {
        let theme = settings.theme.to_theme();
        let lang = settings.language;
        let active_tool = settings.active_tool;
        let bom_board_qty = settings.bom_board_qty.max(1);
        let focus_handle = cx.focus_handle();
        let main_hwnd = extract_hwnd(window);

        let make_input = |id: &'static str, ph: &'static str, init: &'static str, cx: &mut Context<Self>| {
            let ent = cx.new(|cx| TextInput::new(id, ph, init, 30.0, theme, cx));
            cx.subscribe_in(&ent, window, |this, _, ev: &TextInputEvent, window, cx| {
                match ev {
                    TextInputEvent::Changed => {
                        this.es_selected_idx = 0;
                        cx.notify();
                    }
                    TextInputEvent::Escape => {
                        window.focus(&this.focus_handle, cx);
                        cx.notify();
                    }
                    TextInputEvent::Submit => {
                        cx.notify();
                    }
                }
            })
            .detach();
            ent
        };

        let palette_ph = lang.pick("コマンドを検索... (例: 分圧, BOM, テーマ)", "Search commands... (e.g. divider, bom, theme)");
        let palette = CommandPaletteState::new(palette_ph, theme, cx);
        cx.subscribe_in(&palette.input, window, |this, _, ev: &TextInputEvent, window, cx| {
            match ev {
                TextInputEvent::Changed => {
                    this.palette.selected_index = 0;
                    cx.notify();
                }
                TextInputEvent::Submit => {
                    let items = this.build_palette_items();
                    let filtered = filter_items(&items, this.palette.query(cx));
                    if let Some(&item_idx) = filtered.get(this.palette.selected_index)
                        && items[item_idx].enabled
                    {
                        let action = items[item_idx].action.clone();
                        this.execute_palette_action(action, window, cx);
                    }
                }
                TextInputEvent::Escape => {
                    let fh = this.focus_handle.clone();
                    this.palette.close(&fh, window, cx);
                    cx.notify();
                }
            }
        })
        .detach();

        let mut view = Self {
            focus_handle,
            main_hwnd,
            settings,
            theme,
            lang,
            active_tool,
            palette,
            settings_open: false,
            is_dialog_open: false,
            is_drag_over: false,
            sendto_registered: sendto::is_registered(),
            toast: None,
            toast_seq: 0,
            #[cfg(not(feature = "offline"))]
            update_state: UpdateUiState::Idle,
            #[cfg(not(feature = "offline"))]
            update_banner_dismissed: false,

            div_submode: DividerSubMode::Divider,
            div_solve: DividerSolveTarget::Vout,
            in_div_vin: make_input("div-vin", "5V", "5", cx),
            in_div_vout: make_input("div-vout", "3.3V", "3.3", cx),
            in_div_r1: make_input("div-r1", "10k", "10k", cx),
            in_div_r2: make_input("div-r2", "20k", "20k", cx),

            led_solve: LedSolveTarget::Resistor,
            in_led_vs: make_input("led-vs", "5V", "5", cx),
            in_led_vf: make_input("led-vf", "2.0V", "2.0", cx),
            in_led_count: make_input("led-cnt", "1", "1", cx),
            in_led_if: make_input("led-if", "15m", "15m", cx),
            in_led_r: make_input("led-r", "220", "220", cx),

            flt_topo: FilterTopology::RcLowPass,
            flt_solve: FilterSolveTarget::Frequency,
            in_flt_a: make_input("flt-a", "1k / 10u", "1k", cx),
            in_flt_b: make_input("flt-b", "100n", "100n", cx),
            in_flt_f: make_input("flt-f", "1k", "1k", cx),
            in_flt_eval_f: make_input("flt-ef", "auto (fc/f0)", "", cx),

            pcb_layer: PcbLayer::External,
            in_pcb_current: make_input("pcb-i", "2A", "2", cx),
            in_pcb_dt: make_input("pcb-dt", "10°C", "10", cx),
            in_pcb_oz: make_input("pcb-oz", "1", "1", cx),
            in_pcb_len: make_input("pcb-len", "50mm", "50", cx),
            in_pcb_ambient: make_input("pcb-ta", "25°C", "25", cx),

            op_topo: OpAmpTopology::NonInverting,
            op_solve: OpAmpSolveTarget::Gain,
            in_op_rin: make_input("op-rin", "10k", "10k", cx),
            in_op_rf: make_input("op-rf", "90k", "90k", cx),
            in_op_gain: make_input("op-gain", "10", "10", cx),
            in_op_vin: make_input("op-vin", "0.3", "0.3", cx),
            in_op_vcc: make_input("op-vcc", "5", "5", cx),
            in_op_vee: make_input("op-vee", "0", "0", cx),

            es_mode: ESeriesMode::Resistance,
            es_series: ESeries::E24,
            in_es_target: make_input("es-target", "3.75k", "3.75k", cx),
            es_selected_idx: 0,

            inventory: load_inventory(),
            bom_source_name: None,
            bom_rows: Vec::new(),
            bom_board_qty,
            bom_export_shortage_only: true,
            inv_search: make_input("inv-search", "10k / C25804 / 116398 ...", "", cx),
            inv_editing_id: None,
            inv_form_open: false,
            in_inv_name: make_input("inv-name", "Chip Resistor 10kΩ", "", cx),
            in_inv_value: make_input("inv-val", "10k", "", cx),
            in_inv_fp: make_input("inv-fp", "0603", "", cx),
            in_inv_stock: make_input("inv-stk", "0", "0", cx),
            in_inv_jpy: make_input("inv-jpy", "10", "", cx),
            in_inv_usd: make_input("inv-usd", "0.02", "", cx),
            in_inv_akizuki: make_input("inv-aki", "116398", "", cx),
            in_inv_lcsc: make_input("inv-lcsc", "C25804", "", cx),
            in_inv_mpn: make_input("inv-mpn", "MPN", "", cx),
            in_inv_notes: make_input("inv-notes", "Notes", "", cx),
        };

        if let Some(first_csv) = initial_import_paths.into_iter().next() {
            view.load_bom_from_path(first_csv, cx);
        }

        #[cfg(not(feature = "offline"))]
        if updater::should_auto_check(
            view.settings.auto_check_updates,
            view.settings.last_update_check_epoch,
            updater::current_epoch_secs(),
        ) {
            view.check_for_updates(false, cx);
        }

        window.focus(&view.focus_handle, cx);
        view
    }

    pub fn shutdown_and_save(&mut self, bounds: StoredWindowBounds) {
        self.settings.theme = if self.theme.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        self.settings.language = self.lang;
        self.settings.active_tool = self.active_tool;
        self.settings.bom_board_qty = self.bom_board_qty;
        self.settings.window_bounds = Some(bounds);
        save_settings(&self.settings);
    }

    pub(crate) fn show_toast(
        &mut self,
        msg: impl Into<String>,
        kind: ToastKind,
        cx: &mut Context<Self>,
    ) {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        self.toast = Some((msg.into(), kind, seq));
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(3200))
                .await;
            let _ = this.update(cx, |v, cx| {
                if v.toast.as_ref().is_some_and(|(_, _, s)| *s == seq) {
                    v.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn all_inputs(&self) -> [&Entity<TextInput>; 36] {
        [
            &self.in_div_vin,
            &self.in_div_vout,
            &self.in_div_r1,
            &self.in_div_r2,
            &self.in_led_vs,
            &self.in_led_vf,
            &self.in_led_count,
            &self.in_led_if,
            &self.in_led_r,
            &self.in_flt_a,
            &self.in_flt_b,
            &self.in_flt_f,
            &self.in_flt_eval_f,
            &self.in_pcb_current,
            &self.in_pcb_dt,
            &self.in_pcb_oz,
            &self.in_pcb_len,
            &self.in_pcb_ambient,
            &self.in_op_rin,
            &self.in_op_rf,
            &self.in_op_gain,
            &self.in_op_vin,
            &self.in_op_vcc,
            &self.in_op_vee,
            &self.in_es_target,
            &self.inv_search,
            &self.in_inv_name,
            &self.in_inv_value,
            &self.in_inv_fp,
            &self.in_inv_stock,
            &self.in_inv_jpy,
            &self.in_inv_usd,
            &self.in_inv_akizuki,
            &self.in_inv_lcsc,
            &self.in_inv_mpn,
            &self.in_inv_notes,
        ]
    }

    pub(crate) fn set_theme_mode(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.settings.theme = mode;
        self.theme = mode.to_theme();
        self.palette.set_theme(self.theme, cx);
        for inp in self.all_inputs() {
            inp.update(cx, |i, cx| i.set_theme(self.theme, cx));
        }
        save_settings(&self.settings);
        cx.notify();
    }

    pub(crate) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = self.settings.theme.toggle();
        self.set_theme_mode(next, cx);
        let msg = self.lang.pick(
            if next == ThemeMode::Dark { "ダークテーマに切替" } else { "ライトテーマに切替" },
            if next == ThemeMode::Dark { "Switched to Dark Theme" } else { "Switched to Light Theme" },
        );
        self.show_toast(msg, ToastKind::Info, cx);
    }

    pub(crate) fn toggle_language(&mut self, cx: &mut Context<Self>) {
        self.lang = self.lang.toggle();
        self.settings.language = self.lang;
        let ph = self.lang.pick(
            "コマンドを検索... (例: 分圧, BOM, テーマ)",
            "Search commands... (e.g. divider, bom, theme)",
        );
        self.palette.set_placeholder(ph, cx);
        save_settings(&self.settings);
        let msg = self
            .lang
            .pick("UI 言語を日本語に切替ました", "Switched UI language to English");
        self.show_toast(msg, ToastKind::Info, cx);
    }

    pub(crate) fn toggle_sendto(&mut self, cx: &mut Context<Self>) {
        if self.sendto_registered {
            match sendto::unregister() {
                Ok(_) => {
                    self.sendto_registered = false;
                    let msg = self.lang.pick(
                        "エクスプローラー「送る」から解除しました",
                        "Removed from Windows SendTo menu",
                    );
                    self.show_toast(msg, ToastKind::Success, cx);
                }
                Err(e) => self.show_toast(e, ToastKind::Error, cx),
            }
        } else {
            match sendto::register() {
                Ok(_) => {
                    self.sendto_registered = true;
                    let msg = self.lang.pick(
                        "エクスプローラー「送る」に登録しました",
                        "Registered in Windows SendTo menu",
                    );
                    self.show_toast(msg, ToastKind::Success, cx);
                }
                Err(e) => self.show_toast(e, ToastKind::Error, cx),
            }
        }
    }

    pub(crate) fn copy_text(&mut self, text: impl Into<String>, label: &str, cx: &mut Context<Self>) {
        let content = text.into();
        cx.write_to_clipboard(ClipboardItem::new_string(content));
        let msg = match self.lang {
            Language::Ja => format!("コピーしました: {label}"),
            Language::En => format!("Copied: {label}"),
        };
        self.show_toast(msg, ToastKind::Success, cx);
    }

    pub(crate) fn jump_to_eseries_resistance(&mut self, ohm: f64, cx: &mut Context<Self>) {
        self.es_mode = ESeriesMode::Resistance;
        self.es_selected_idx = 0;
        let formatted = format_resistor_input(ohm);
        self.in_es_target
            .update(cx, |i, cx| i.set_text_silent(formatted.clone(), cx));
        self.active_tool = ActiveTool::ESeries;
        let msg = match self.lang {
            Language::Ja => format!("E系列ファインダーへ連携: {}Ω", formatted),
            Language::En => format!("Sent {}Ω to E-Series Finder", formatted),
        };
        self.show_toast(msg, ToastKind::Info, cx);
    }

    pub(crate) fn jump_to_eseries_ratio(&mut self, ratio: f64, mode: ESeriesMode, cx: &mut Context<Self>) {
        self.es_mode = mode;
        self.es_selected_idx = 0;
        let formatted = format!("{ratio:.5}");
        self.in_es_target
            .update(cx, |i, cx| i.set_text_silent(formatted.clone(), cx));
        self.active_tool = ActiveTool::ESeries;
        let msg = match self.lang {
            Language::Ja => format!("E系列比探索へ連携: {formatted}"),
            Language::En => format!("Sent ratio {formatted} to E-Series Finder"),
        };
        self.show_toast(msg, ToastKind::Info, cx);
    }

    // -----------------------------------------------------------------------
    // BOM & Async File Dialogs (gpui-windows-dev compliant)
    // -----------------------------------------------------------------------

    pub(crate) fn open_bom_dialog(&mut self, cx: &mut Context<Self>) {
        if self.is_dialog_open {
            return;
        }
        self.is_dialog_open = true;
        cx.notify();

        let title = self
            .lang
            .pick("BOM CSV ファイルを選択", "Select BOM CSV File")
            .to_string();
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(title)
            .add_filter("BOM CSV / TSV", &["csv", "tsv", "txt"]);
        if let Some(hwnd) = self.main_hwnd.as_ref() {
            dialog = dialog.set_parent(hwnd);
        }

        cx.spawn(async move |this, cx| {
            let picked = dialog.pick_file().await.map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |view, cx| {
                view.is_dialog_open = false;
                if let Some(path) = picked {
                    view.load_bom_from_path(path, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn load_bom_from_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        match fs::read_to_string(&path) {
            Ok(text) => match parse_bom_csv(&text) {
                Ok(rows) => {
                    let count = rows.len();
                    let fname = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| path.display().to_string());
                    self.bom_rows = rows;
                    self.bom_source_name = Some(fname.clone());
                    self.active_tool = ActiveTool::BomMatcher;
                    let msg = match self.lang {
                        Language::Ja => format!("BOM を読込ました: {fname} ({count} 行)"),
                        Language::En => format!("Loaded BOM: {fname} ({count} lines)"),
                    };
                    self.show_toast(msg, ToastKind::Success, cx);
                }
                Err(e) => self.show_toast(e, ToastKind::Error, cx),
            },
            Err(e) => self.show_toast(format!("Failed to read CSV: {e}"), ToastKind::Error, cx),
        }
    }

    pub(crate) fn load_sample_bom(&mut self, cx: &mut Context<Self>) {
        let _ = write_sample_bom_file();
        match parse_bom_csv(SAMPLE_KICAD_BOM_CSV) {
            Ok(rows) => {
                let count = rows.len();
                self.bom_rows = rows;
                self.bom_source_name = Some("sample-kicad-bom.csv".into());
                self.active_tool = ActiveTool::BomMatcher;
                let msg = match self.lang {
                    Language::Ja => format!("サンプル KiCad BOM を読込ました ({count} 行)"),
                    Language::En => format!("Loaded sample KiCad BOM ({count} lines)"),
                };
                self.show_toast(msg, ToastKind::Success, cx);
            }
            Err(e) => self.show_toast(e, ToastKind::Error, cx),
        }
    }

    pub(crate) fn export_bom_dialog(&mut self, kind: BomExportKind, cx: &mut Context<Self>) {
        if self.is_dialog_open || self.bom_rows.is_empty() {
            return;
        }
        let (matched, _) = self.current_bom_match();
        let (default_name, csv_content) = match kind {
            BomExportKind::Jlcpcb => ("jlcpcb_pcba_bom.csv", export_jlcpcb_csv(&matched)),
            BomExportKind::Akizuki => (
                "akizuki_order.csv",
                export_akizuki_csv(&matched, self.bom_export_shortage_only),
            ),
            BomExportKind::Lcsc => (
                "lcsc_order.csv",
                export_lcsc_csv(&matched, self.bom_export_shortage_only),
            ),
        };

        self.is_dialog_open = true;
        cx.notify();

        let title = self
            .lang
            .pick("発注用 CSV を保存", "Save Order CSV")
            .to_string();
        let mut dialog = rfd::AsyncFileDialog::new()
            .set_title(title)
            .set_file_name(default_name)
            .add_filter("CSV", &["csv"]);
        if let Some(hwnd) = self.main_hwnd.as_ref() {
            dialog = dialog.set_parent(hwnd);
        }

        cx.spawn(async move |this, cx| {
            let dest = dialog.save_file().await.map(|h| h.path().to_path_buf());
            let _ = this.update(cx, |view, cx| {
                view.is_dialog_open = false;
                if let Some(path) = dest {
                    // Add UTF-8 BOM for Akizuki CSV so Excel opens cleanly; standard UTF-8 for JLCPCB/LCSC.
                    let payload = if kind == BomExportKind::Akizuki {
                        format!("\u{feff}{csv_content}")
                    } else {
                        csv_content
                    };
                    match fs::write(&path, payload.as_bytes()) {
                        Ok(_) => {
                            let fname = path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.display().to_string());
                            let msg = match view.lang {
                                Language::Ja => format!("CSV を書き出しました: {fname}"),
                                Language::En => format!("Exported CSV: {fname}"),
                            };
                            view.show_toast(msg, ToastKind::Success, cx);
                        }
                        Err(e) => view.show_toast(
                            format!("Failed to write CSV: {e}"),
                            ToastKind::Error,
                            cx,
                        ),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn current_bom_match(&self) -> (Vec<MatchedBomRow>, BomSummary) {
        match_bom(&self.bom_rows, &self.inventory, self.bom_board_qty)
    }

    pub(crate) fn persist_inventory(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = save_inventory(&self.inventory) {
            self.show_toast(e, ToastKind::Error, cx);
        }
    }

    pub(crate) fn quick_add_bom_row_to_inventory(&mut self, row: &BomRow, cx: &mut Context<Self>) {
        let part = InventoryPart {
            id: 0,
            name: format!("{} ({})", row.value, crate::bom::matcher::short_footprint(&row.footprint)),
            value: row.value.clone(),
            footprint: crate::bom::matcher::short_footprint(&row.footprint),
            stock_qty: 0,
            unit_price_jpy: None,
            unit_price_usd: None,
            akizuki_code: row.akizuki_code.clone(),
            lcsc_part: row.lcsc_part.clone(),
            mpn: row.mpn.clone(),
            notes: format!("Added from BOM ({})", row.designator),
        };
        self.inventory.add_part(part);
        self.persist_inventory(cx);
        let msg = match self.lang {
            Language::Ja => format!("在庫 DB に追加しました: {}", row.value),
            Language::En => format!("Added to Inventory DB: {}", row.value),
        };
        self.show_toast(msg, ToastKind::Success, cx);
    }

    // -----------------------------------------------------------------------
    // Computation Evaluators
    // -----------------------------------------------------------------------

    fn eval_divider(&self, cx: &App) -> Result<DividerResult, String> {
        let vin = parse_si(self.in_div_vin.read(cx).text())?;
        let vout = parse_si(self.in_div_vout.read(cx).text()).unwrap_or(0.0);
        let r1 = parse_si(self.in_div_r1.read(cx).text()).unwrap_or(0.0);
        let r2 = parse_si(self.in_div_r2.read(cx).text()).unwrap_or(0.0);
        calc_voltage_divider(self.div_solve, vin, vout, r1, r2)
    }

    fn eval_led(&self, cx: &App) -> Result<LedResult, String> {
        let vs = parse_si(self.in_led_vs.read(cx).text())?;
        let vf = parse_si(self.in_led_vf.read(cx).text())?;
        let count = self
            .in_led_count
            .read(cx)
            .text()
            .trim()
            .parse::<u32>()
            .unwrap_or(1)
            .max(1);
        let if_a = parse_si(self.in_led_if.read(cx).text()).unwrap_or(0.0);
        let r = parse_si(self.in_led_r.read(cx).text()).unwrap_or(0.0);
        calc_led_resistor(self.led_solve, vs, vf, count, if_a, r)
    }

    fn eval_filter(&self, cx: &App) -> Result<FilterResult, String> {
        let a = parse_si(self.in_flt_a.read(cx).text()).unwrap_or(0.0);
        let b = parse_si(self.in_flt_b.read(cx).text()).unwrap_or(0.0);
        let f = parse_si(self.in_flt_f.read(cx).text()).unwrap_or(0.0);
        let eval_f_raw = self.in_flt_eval_f.read(cx).text().trim();
        let eval_f = if eval_f_raw.is_empty() {
            None
        } else {
            parse_si(eval_f_raw).ok()
        };
        calc_filter(self.flt_topo, self.flt_solve, a, b, f, eval_f)
    }

    fn eval_pcb(&self, cx: &App) -> Result<TraceWidthResult, String> {
        let i = parse_si(self.in_pcb_current.read(cx).text())?;
        let dt = parse_si(self.in_pcb_dt.read(cx).text())?;
        let oz = parse_si(self.in_pcb_oz.read(cx).text())?;
        let len = parse_si(self.in_pcb_len.read(cx).text())?;
        let ta = parse_si(self.in_pcb_ambient.read(cx).text())?;
        calc_pcb_trace_width(self.pcb_layer, i, dt, oz, len, ta)
    }

    fn eval_opamp(&self, cx: &App) -> Result<OpAmpResult, String> {
        let rin = parse_si(self.in_op_rin.read(cx).text()).unwrap_or(0.0);
        let rf = parse_si(self.in_op_rf.read(cx).text()).unwrap_or(0.0);
        let gain = parse_si(self.in_op_gain.read(cx).text()).unwrap_or(0.0);
        let vin = parse_si(self.in_op_vin.read(cx).text())?;
        let vcc = parse_si(self.in_op_vcc.read(cx).text())?;
        let vee = parse_si(self.in_op_vee.read(cx).text())?;
        calc_opamp(self.op_topo, self.op_solve, rin, rf, gain, vin, vcc, vee)
    }

    fn eval_eseries(&self, cx: &App) -> Result<(f64, Vec<ESeriesCandidate>), String> {
        let target = parse_si(self.in_es_target.read(cx).text())?;
        let list = match self.es_mode {
            ESeriesMode::Resistance => find_best_resistance(target, self.es_series, 12)?,
            ESeriesMode::RatioDivider => {
                find_best_ratio(target, RatioKind::Divider, self.es_series, 12)?
            }
            ESeriesMode::RatioDirect => {
                find_best_ratio(target, RatioKind::Direct, self.es_series, 12)?
            }
        };
        Ok((target, list))
    }

    fn current_copy_summary(&self, cx: &App) -> Option<(String, &'static str)> {
        match self.active_tool {
            ActiveTool::DividerLed => match self.div_submode {
                DividerSubMode::Divider => self.eval_divider(cx).ok().map(|d| {
                    (
                        format!(
                            "Voltage Divider: Vin={}, R1={}, R2={} => Vout={}, I={}, P1={} ({}), P2={} ({})",
                            format_si(d.vin, "V"),
                            format_si(d.r1, "Ω"),
                            format_si(d.r2, "Ω"),
                            format_si(d.vout, "V"),
                            format_si(d.current_a, "A"),
                            format_si(d.p_r1_w, "W"),
                            d.r1_advice.label,
                            format_si(d.p_r2_w, "W"),
                            d.r2_advice.label,
                        ),
                        "Divider Result",
                    )
                }),
                DividerSubMode::Led => self.eval_led(cx).ok().map(|l| {
                    (
                        format!(
                            "LED Limiter: Vs={}, {}×Vf={}V, If={} => R={} (E24: {}, If_act={}), Pr={} ({})",
                            format_si(l.vs, "V"),
                            l.led_count,
                            l.vf_each,
                            format_si(l.current_a, "A"),
                            format_si(l.resistance_ohm, "Ω"),
                            format_si(l.e24_resistor_ohm, "Ω"),
                            format_si(l.e24_actual_current_a, "A"),
                            format_si(l.p_resistor_w, "W"),
                            l.advice.label,
                        ),
                        "LED Result",
                    )
                }),
            },
            ActiveTool::RcLcFilter => self.eval_filter(cx).ok().map(|f| {
                let s = match f.topology {
                    FilterTopology::RcLowPass | FilterTopology::RcHighPass => format!(
                        "{:?}: R={}, C={} => fc={}, tau={}",
                        f.topology,
                        format_si(f.comp_a, "Ω"),
                        format_si(f.comp_b, "F"),
                        format_si(f.freq_hz, "Hz"),
                        format_si(f.tau_s.unwrap_or(0.0), "s"),
                    ),
                    FilterTopology::LcResonance => format!(
                        "LC Resonance: L={}, C={} => f0={}, Z0={}, XL={}, XC={}",
                        format_si(f.comp_a, "H"),
                        format_si(f.comp_b, "F"),
                        format_si(f.freq_hz, "Hz"),
                        format_si(f.z0_ohm.unwrap_or(0.0), "Ω"),
                        format_si(f.xl_ohm.unwrap_or(0.0), "Ω"),
                        format_si(f.xc_ohm, "Ω"),
                    ),
                };
                (s, "Filter Result")
            }),
            ActiveTool::PcbTrace => self.eval_pcb(cx).ok().map(|tr| {
                (
                    format!(
                        "IPC-2221 ({:?}, {:.1}oz, I={}, dT={}°C): W={:.3} mm ({:.1} mil), L={}mm R={}, Vdrop={}, Ploss={}",
                        tr.layer,
                        tr.copper_oz,
                        format_si(tr.current_a, "A"),
                        tr.temp_rise_c,
                        tr.width_mm,
                        tr.width_mil,
                        tr.length_mm,
                        format_si(tr.resistance_ohm, "Ω"),
                        format_si(tr.voltage_drop_v, "V"),
                        format_si(tr.power_loss_w, "W"),
                    ),
                    "Trace Width",
                )
            }),
            ActiveTool::OpAmp => self.eval_opamp(cx).ok().map(|op| {
                (
                    format!(
                        "Op-Amp ({:?}): Rin={}, Rf={}, Gain={:+.3}× ({:+.1} dB), Vin={}V => Vout={}V [{:?}]",
                        op.topology,
                        format_si(op.rin, "Ω"),
                        format_si(op.rf, "Ω"),
                        op.gain,
                        op.gain_db,
                        op.vin,
                        op.vout_clamped,
                        op.saturation,
                    ),
                    "Op-Amp Result",
                )
            }),
            ActiveTool::ESeries => self.eval_eseries(cx).ok().and_then(|(_, list)| {
                let c = list.get(self.es_selected_idx).or_else(|| list.first())?;
                let txt = match c.r2 {
                    Some(r2) => format!(
                        "{} {:?}: R1={}, R2={}, Eff={:.4} (Err {:+.3}%)",
                        self.es_series.label(),
                        c.topology,
                        format_si(c.r1, "Ω"),
                        format_si(r2, "Ω"),
                        c.effective,
                        c.error_pct
                    ),
                    None => format!(
                        "{} Single: R={} (Err {:+.3}%)",
                        self.es_series.label(),
                        format_si(c.r1, "Ω"),
                        c.error_pct
                    ),
                };
                Some((txt, "E-Series Candidate"))
            }),
            ActiveTool::BomMatcher => {
                if self.bom_rows.is_empty() {
                    None
                } else {
                    let (matched, _) = self.current_bom_match();
                    Some((export_jlcpcb_csv(&matched), "JLCPCB BOM CSV"))
                }
            }
            ActiveTool::InventoryDb => None,
        }
    }

    // -----------------------------------------------------------------------
    // Command Palette (Ctrl+K)
    // -----------------------------------------------------------------------

    fn build_palette_items(&self) -> Vec<PaletteItem<PaletteAction>> {
        let l = self.lang;
        let has_bom = !self.bom_rows.is_empty();
        vec![
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::DividerLed),
                title: l.pick("1. 抵抗分圧 & LED 制限抵抗", "1. Voltage Divider & LED Resistor").into(),
                subtitle: Some(l.pick("Vin/Vout/R1/R2 順逆算・消費電力・LED 計算", "Forward/reverse divider, power rating & LED calc").into()),
                shortcut: None,
                keywords: "divider led resistor voltage 分圧 抵抗 電力".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::RcLcFilter),
                title: l.pick("2. RC / LC フィルタ & 共振", "2. RC / LC Filter & Resonance").into(),
                subtitle: Some(l.pick("LPF/HPF 遮断周波数 fc・時定数 τ・LC 共振 f0", "LPF/HPF cutoff fc, tau, LC resonance f0 & XL/XC").into()),
                shortcut: None,
                keywords: "rc lc filter lpf hpf resonance cutoff フィルタ 共振 遮断周波数".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::PcbTrace),
                title: l.pick("3. PCB トレース幅 (IPC-2221)", "3. PCB Trace Width (IPC-2221)").into(),
                subtitle: Some(l.pick("電流・温度上昇・銅箔厚からパターン幅/電圧降下/発熱を計算", "Current, temp rise, oz copper -> trace width, Vdrop, Ploss").into()),
                shortcut: None,
                keywords: "pcb trace width ipc2221 copper current パターン幅 基板 銅箔".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::OpAmp),
                title: l.pick("4. オペアンプ定数計算", "4. Op-Amp Gain & Resistors").into(),
                subtitle: Some(l.pick("非反転・反転・差動増幅＆電源飽和チェック", "Non-inverting, inverting, differential + rail clip check").into()),
                shortcut: None,
                keywords: "opamp gain amplifier inverting differential saturation オペアンプ 増幅 飽和".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::ESeries),
                title: l.pick("5. E系列最適値ファインダー", "5. E-Series Optimal Finder").into(),
                subtitle: Some(l.pick("E12/E24/E96 単体・直列・並列・分圧比の最適組合せ", "E12/E24/E96 single, series, parallel & ratio finder").into()),
                shortcut: None,
                keywords: "e12 e24 e96 series parallel resistor finder E系列 最適 並列 直列".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::BomMatcher),
                title: l.pick("BOM 突合 & 発注 CSV 出力", "BOM Matcher & Order Export").into(),
                subtitle: Some(l.pick("KiCad BOM CSV 読込・在庫照合・JLCPCB/秋月/LCSC 出力", "Import KiCad CSV, match stock, export JLCPCB/Akizuki/LCSC").into()),
                shortcut: None,
                keywords: "bom kicad jlcpcb akizuki lcsc csv 部品表 発注".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::SwitchTool(ActiveTool::InventoryDb),
                title: l.pick("ローカル在庫・単価 DB", "Local Inventory & Price DB").into(),
                subtitle: Some(l.pick("手持ち部品・秋月コード・LCSC 番号・単価の編集", "Manage local stock, Akizuki codes, LCSC # and prices").into()),
                shortcut: None,
                keywords: "inventory stock database parts price 在庫 部品 単価".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::OpenBomFile,
                title: l.pick("BOM CSV ファイルを開く", "Open BOM CSV File").into(),
                subtitle: None,
                shortcut: Some("Ctrl+O"),
                keywords: "open bom csv file kicad 開く 読込".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::LoadSampleBom,
                title: l.pick("サンプル KiCad BOM で試す", "Try Sample KiCad BOM").into(),
                subtitle: Some(l.pick("内蔵サンプル BOM を即座に読込・在庫突合", "Load built-in KiCad BOM sample for instant testing").into()),
                shortcut: None,
                keywords: "sample demo try bom サンプル 試す".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ExportBom(BomExportKind::Jlcpcb),
                title: l.pick("JLCPCB PCBA 用 CSV を出力", "Export JLCPCB PCBA CSV").into(),
                subtitle: None,
                shortcut: None,
                keywords: "export jlcpcb pcba csv 出力".into(),
                enabled: has_bom,
            },
            PaletteItem {
                action: PaletteAction::ExportBom(BomExportKind::Akizuki),
                title: l.pick("秋月電子 発注用 CSV を出力", "Export Akizuki Order CSV").into(),
                subtitle: None,
                shortcut: None,
                keywords: "export akizuki csv 秋月 発注 出力".into(),
                enabled: has_bom,
            },
            PaletteItem {
                action: PaletteAction::ExportBom(BomExportKind::Lcsc),
                title: l.pick("LCSC 発注用 CSV を出力", "Export LCSC Order CSV").into(),
                subtitle: None,
                shortcut: None,
                keywords: "export lcsc csv 発注 出力".into(),
                enabled: has_bom,
            },
            PaletteItem {
                action: PaletteAction::CopyCurrentResult,
                title: l.pick("現在の計算結果をコピー", "Copy Current Calculation Result").into(),
                subtitle: None,
                shortcut: Some("Ctrl+Shift+C"),
                keywords: "copy clipboard result コピー 結果".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleTheme,
                title: l.pick("テーマ切替 (Dark / Light)", "Toggle Theme (Dark / Light)").into(),
                subtitle: None,
                shortcut: None,
                keywords: "theme dark light appearance テーマ ダーク ライト".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleLanguage,
                title: l.pick("言語切替 (日本語 / English)", "Toggle Language (JA / EN)").into(),
                subtitle: None,
                shortcut: None,
                keywords: "language ja en japanese english 言語 日本語 英語".into(),
                enabled: true,
            },
            PaletteItem {
                action: PaletteAction::ToggleSendTo,
                title: if self.sendto_registered {
                    l.pick("エクスプローラー「送る」から解除", "Remove from Explorer SendTo")
                } else {
                    l.pick("エクスプローラー「送る」に登録", "Register in Explorer SendTo")
                }
                .into(),
                subtitle: Some(l.pick("BOM CSV を右クリック→送る で直接開く", "Right-click BOM CSV -> SendTo").into()),
                shortcut: None,
                keywords: "sendto explorer shortcut 送る 登録 解除".into(),
                enabled: true,
            },
            #[cfg(not(feature = "offline"))]
            PaletteItem {
                action: PaletteAction::CheckUpdates,
                title: l.pick("更新を確認 (GitHub Releases)", "Check for Updates (GitHub Releases)").into(),
                subtitle: Some(l.pick("SHA-256 検証付きワンクリック更新を確認", "Check for SHA-256 verified update").into()),
                shortcut: None,
                keywords: "update check version release github 更新 確認".into(),
                enabled: !matches!(
                    self.update_state,
                    UpdateUiState::Checking | UpdateUiState::Downloading { .. } | UpdateUiState::Verifying(_)
                ),
            },
            PaletteItem {
                action: PaletteAction::OpenSettings,
                title: l.pick("設定を開く", "Open Settings").into(),
                subtitle: None,
                shortcut: None,
                keywords: "settings preferences config 設定".into(),
                enabled: true,
            },
        ]
    }

    fn execute_palette_action(
        &mut self,
        action: PaletteAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let fh = self.focus_handle.clone();
        self.palette.close(&fh, window, cx);
        match action {
            PaletteAction::SwitchTool(tool) => {
                self.active_tool = tool;
                cx.notify();
            }
            PaletteAction::OpenBomFile => self.open_bom_dialog(cx),
            PaletteAction::LoadSampleBom => self.load_sample_bom(cx),
            PaletteAction::ExportBom(kind) => self.export_bom_dialog(kind, cx),
            PaletteAction::CopyCurrentResult => {
                if let Some((txt, label)) = self.current_copy_summary(cx) {
                    self.copy_text(txt, label, cx);
                }
            }
            PaletteAction::ToggleTheme => self.toggle_theme(cx),
            PaletteAction::ToggleLanguage => self.toggle_language(cx),
            PaletteAction::ToggleSendTo => self.toggle_sendto(cx),
            #[cfg(not(feature = "offline"))]
            PaletteAction::CheckUpdates => self.check_for_updates(true, cx),
            PaletteAction::OpenSettings => {
                self.sendto_registered = sendto::is_registered();
                self.settings_open = true;
                cx.notify();
            }
        }
    }

    #[cfg(not(feature = "offline"))]
    pub(crate) fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_state,
            UpdateUiState::Checking
                | UpdateUiState::Downloading { .. }
                | UpdateUiState::Verifying(_)
        ) {
            return;
        }
        self.update_state = UpdateUiState::Checking;
        if manual {
            self.update_banner_dismissed = false;
        }
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("handadesk-update-check".into())
            .spawn(move || {
                let _ = tx.send(updater::check_latest_release());
            });

        cx.spawn(async move |this, cx| {
            let outcome = loop {
                match rx.try_recv() {
                    Ok(res) => break res,
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(80))
                            .await;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        break Err("Update check worker stopped unexpectedly".to_string());
                    }
                }
            };

            let _ = this.update(cx, |view, cx| {
                match outcome {
                    Ok(CheckOutcome::UpToDate) => {
                        view.settings.last_update_check_epoch = updater::current_epoch_secs();
                        save_settings(&view.settings);
                        view.update_state = UpdateUiState::UpToDate;
                        if manual {
                            let msg = view.lang.pick(
                                "最新バージョンです",
                                "You are already on the latest version",
                            );
                            view.show_toast(msg, ToastKind::Success, cx);
                        }
                    }
                    Ok(CheckOutcome::UpdateAvailable(info)) => {
                        view.settings.last_update_check_epoch = updater::current_epoch_secs();
                        save_settings(&view.settings);
                        let ver = info.version.clone();
                        view.update_state = UpdateUiState::Available(info);
                        view.update_banner_dismissed = false;
                        if manual {
                            let msg = match view.lang {
                                Language::Ja => format!("新しいバージョン v{ver} が利用可能です"),
                                Language::En => format!("New version v{ver} is available"),
                            };
                            view.show_toast(msg, ToastKind::Info, cx);
                        }
                    }
                    Err(err) => {
                        if manual {
                            view.update_state = UpdateUiState::Error(err.clone());
                            view.show_toast(err, ToastKind::Error, cx);
                        } else {
                            view.update_state = UpdateUiState::Idle;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(not(feature = "offline"))]
    pub(crate) fn start_self_update(&mut self, cx: &mut Context<Self>) {
        let info = match &self.update_state {
            UpdateUiState::Available(info) => info.clone(),
            _ => return,
        };
        if !info.can_self_update() {
            if let Err(e) = updater::open_fallback_url() {
                self.show_toast(e, ToastKind::Error, cx);
            }
            return;
        }

        self.update_state = UpdateUiState::Downloading {
            info: info.clone(),
            downloaded: 0,
            total: info.asset_size,
        };
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel::<UpdateProgress>();
        let info_bg = info.clone();
        let _ = std::thread::Builder::new()
            .name("handadesk-self-update".into())
            .spawn(move || {
                let tx_prog = tx.clone();
                match updater::download_and_verify_update(&info_bg, |p| {
                    let _ = tx_prog.send(p);
                }) {
                    Ok(verified) => {
                        let _ = tx.send(UpdateProgress::Ready(verified));
                    }
                    Err(err) => {
                        let _ = tx.send(UpdateProgress::Failed(err));
                    }
                }
            });

        cx.spawn(async move |this, cx| {
            loop {
                let mut terminal = false;
                let mut latest: Option<UpdateProgress> = None;
                loop {
                    match rx.try_recv() {
                        Ok(msg) => {
                            let is_end = matches!(
                                msg,
                                UpdateProgress::Ready(_) | UpdateProgress::Failed(_)
                            );
                            latest = Some(msg);
                            if is_end {
                                terminal = true;
                                break;
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            if latest.is_none() {
                                latest = Some(UpdateProgress::Failed(
                                    "Update worker exited unexpectedly".into(),
                                ));
                            }
                            terminal = true;
                            break;
                        }
                    }
                }

                if let Some(progress) = latest {
                    let info_clone = info.clone();
                    let _ = this.update(cx, |view, cx| match progress {
                        UpdateProgress::Downloading { downloaded, total } => {
                            view.update_state = UpdateUiState::Downloading {
                                info: info_clone,
                                downloaded,
                                total,
                            };
                            cx.notify();
                        }
                        UpdateProgress::Verifying => {
                            view.update_state = UpdateUiState::Verifying(info_clone);
                            cx.notify();
                        }
                        UpdateProgress::Ready(verified) => {
                            match updater::swap_executable(
                                &verified.exe_path,
                                &verified.part_path,
                                &verified.old_path,
                            ) {
                                Ok(()) => {
                                    save_settings(&view.settings);
                                    match updater::launch_updated_executable(&verified.exe_path) {
                                        Ok(()) => cx.quit(),
                                        Err(e) => {
                                            view.update_state = UpdateUiState::Error(e.clone());
                                            view.show_toast(e, ToastKind::Error, cx);
                                        }
                                    }
                                }
                                Err(e) => {
                                    view.update_state = UpdateUiState::Error(e.clone());
                                    view.show_toast(e, ToastKind::Error, cx);
                                }
                            }
                            cx.notify();
                        }
                        UpdateProgress::Failed(err) => {
                            view.update_state = UpdateUiState::Error(err.clone());
                            view.show_toast(err, ToastKind::Error, cx);
                            cx.notify();
                        }
                    });
                }

                if terminal {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
            }
        })
        .detach();
    }

    #[cfg(not(feature = "offline"))]
    fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.update_banner_dismissed {
            return None;
        }
        let t = self.theme;
        let l = self.lang;
        match &self.update_state {
            UpdateUiState::Available(info) => {
                let ver = info.version.clone();
                let can_self = info.can_self_update();
                Some(
                    div()
                        .w_full()
                        .px(px(14.0))
                        .py(px(6.0))
                        .bg(t.accent_soft)
                        .border_b_1()
                        .border_color(t.accent_border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.accent)
                                .child(match l {
                                    Language::Ja => format!("新バージョン v{ver} が公開されています（SHA-256 検証付き更新）"),
                                    Language::En => format!("New version v{ver} available (SHA-256 verified update)"),
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(self.action_btn(
                                    "banner-upd-now",
                                    if can_self {
                                        l.pick("今すぐ更新", "Update Now")
                                    } else {
                                        l.pick("リリースページを開く", "Open Releases")
                                    },
                                    true,
                                    |this, _, cx| this.start_self_update(cx),
                                    cx,
                                ))
                                .child(self.action_btn(
                                    "banner-upd-dismiss",
                                    "×",
                                    false,
                                    |this, _, cx| {
                                        this.update_banner_dismissed = true;
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        ),
                )
            }
            UpdateUiState::Downloading {
                info,
                downloaded,
                total,
            } => {
                let pct = total
                    .filter(|&tot| tot > 0)
                    .map(|tot| format!(" ({:.0}%)", (*downloaded as f64 / tot as f64 * 100.0).min(100.0)))
                    .unwrap_or_default();
                Some(
                    div()
                        .w_full()
                        .px(px(14.0))
                        .py(px(6.0))
                        .bg(t.accent_soft)
                        .border_b_1()
                        .border_color(t.accent_border)
                        .text_size(px(12.0))
                        .text_color(t.accent)
                        .child(match l {
                            Language::Ja => format!("v{} をダウンロード中...{pct}", info.version),
                            Language::En => format!("Downloading v{}...{pct}", info.version),
                        }),
                )
            }
            UpdateUiState::Verifying(info) => Some(
                div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(6.0))
                    .bg(t.accent_soft)
                    .border_b_1()
                    .border_color(t.accent_border)
                    .text_size(px(12.0))
                    .text_color(t.accent)
                    .child(match l {
                        Language::Ja => format!("v{} の SHA-256 チェックサムを検証中...", info.version),
                        Language::En => format!("Verifying SHA-256 checksum for v{}...", info.version),
                    }),
            ),
            _ => None,
        }
    }

    fn on_toggle_palette(
        &mut self,
        _: &ToggleCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dialog_open {
            return;
        }
        if self.palette.open {
            let fh = self.focus_handle.clone();
            self.palette.close(&fh, window, cx);
        } else {
            self.settings_open = false;
            self.palette.open(window, cx);
        }
        cx.notify();
    }

    fn on_open_bom_action(
        &mut self,
        _: &OpenBomFileAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_bom_dialog(cx);
    }

    fn on_copy_summary_action(
        &mut self,
        _: &CopySummaryAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((txt, label)) = self.current_copy_summary(cx) {
            self.copy_text(txt, label, cx);
        }
    }

    fn on_close_overlay(
        &mut self,
        _: &CloseOverlayAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette.open {
            let fh = self.focus_handle.clone();
            self.palette.close(&fh, window, cx);
            cx.notify();
        } else if self.settings_open {
            self.settings_open = false;
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    // -----------------------------------------------------------------------
    // Shared UI Helpers
    // -----------------------------------------------------------------------

    pub(crate) fn pill_btn(
        &self,
        id: impl Into<gpui::ElementId>,
        label: impl Into<String>,
        active: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let lbl = label.into();
        div()
            .id(id)
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(if active { t.accent } else { t.border })
            .bg(if active { t.accent_soft } else { t.card_bg })
            .text_size(px(12.0))
            .font_weight(if active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::MEDIUM
            })
            .text_color(if active { t.accent } else { t.text_secondary })
            .cursor(CursorStyle::PointingHand)
            .hover(|s| s.bg(if active { t.accent_soft } else { t.card_hover }))
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
            .child(lbl)
    }

    pub(crate) fn action_btn(
        &self,
        id: impl Into<gpui::ElementId>,
        label: impl Into<String>,
        primary: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let lbl = label.into();
        div()
            .id(id)
            .flex_shrink_0()
            .px(px(11.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(if primary { t.accent } else { t.border_subtle })
            .bg(if primary { t.accent } else { t.card_bg })
            .text_size(px(12.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(if primary { t.accent_text } else { t.text_primary })
            .cursor(CursorStyle::PointingHand)
            .hover(|s| s.bg(if primary { t.accent_hover } else { t.card_hover }))
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
            .child(lbl)
    }

    fn field_row(
        &self,
        label: &str,
        hint: &str,
        input: &Entity<TextInput>,
        computed: bool,
    ) -> impl IntoElement {
        let t = self.theme;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if computed { t.accent } else { t.text_secondary })
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(hint.to_string()),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .when(computed, |el| el.opacity(0.55))
                    .child(input.clone()),
            )
    }

    fn metric_card(&self, title: &str, value: String, sub: Option<String>, accent: bool) -> impl IntoElement {
        let t = self.theme;
        div()
            .flex_1()
            .min_w(px(140.0))
            .p(px(10.0))
            .rounded(px(8.0))
            .bg(if accent { t.accent_soft } else { t.card_bg })
            .border_1()
            .border_color(if accent { t.accent_border } else { t.border })
            .flex()
            .flex_col()
            .gap(px(3.0))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .child(title.to_string()),
            )
            .child(
                div()
                    .font_family("Consolas")
                    .text_size(px(16.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(if accent { t.accent } else { t.text_primary })
                    .child(value),
            )
            .when_some(sub, |el, s| {
                el.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(t.text_secondary)
                        .child(s),
                )
            })
    }

    // -----------------------------------------------------------------------
    // Chrome: Top Toolbar, Toast Banner, Sidebar
    // -----------------------------------------------------------------------

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        div()
            .w_full()
            .h(px(44.0))
            .px(px(14.0))
            .bg(t.bar_bg)
            .border_b_1()
            .border_color(t.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(t.accent_soft)
                            .border_1()
                            .border_color(t.accent_border)
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.accent)
                            .child(APP_NAME),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(l.pick(
                                "オフライン電子工作設計コンパニオン",
                                "Offline Electronics Design Companion",
                            )),
                    )
                    .when(IS_OFFLINE_BUILD, |el| {
                        el.child(
                            div()
                                .flex_shrink_0()
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(t.success_bg)
                                .border_1()
                                .border_color(t.success_border)
                                .text_size(px(10.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(t.success)
                                .child("OFFLINE"),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.action_btn(
                        "btn-copy-cur",
                        l.pick("結果コピー", "Copy Result"),
                        false,
                        |this, _, cx| {
                            if let Some((txt, lbl)) = this.current_copy_summary(cx) {
                                this.copy_text(txt, lbl, cx);
                            }
                        },
                        cx,
                    ))
                    .child(self.action_btn(
                        "btn-palette",
                        ">_ Ctrl+K",
                        false,
                        |this, window, cx| {
                            this.settings_open = false;
                            this.palette.open(window, cx);
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(self.action_btn(
                        "btn-theme",
                        self.settings.theme.label(),
                        false,
                        |this, _, cx| this.toggle_theme(cx),
                        cx,
                    ))
                    .child(self.action_btn(
                        "btn-lang",
                        self.lang.code(),
                        false,
                        |this, _, cx| this.toggle_language(cx),
                        cx,
                    ))
                    .child(self.action_btn(
                        "btn-settings",
                        l.pick("設定", "Settings"),
                        false,
                        |this, _, cx| {
                            this.sendto_registered = sendto::is_registered();
                            this.settings_open = !this.settings_open;
                            cx.notify();
                        },
                        cx,
                    )),
            )
    }

    fn render_toast(&self) -> Option<impl IntoElement> {
        let (msg, kind, _) = self.toast.as_ref()?;
        let t = self.theme;
        let (bg, border, fg) = match kind {
            ToastKind::Success => (t.success_bg, t.success_border, t.success),
            ToastKind::Error => (t.danger_bg, t.danger, t.danger),
            ToastKind::Info => (t.accent_soft, t.accent_border, t.accent),
        };
        Some(
            div()
                .w_full()
                .px(px(14.0))
                .py(px(6.0))
                .bg(bg)
                .border_b_1()
                .border_color(border)
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(fg)
                .child(msg.clone()),
        )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        let bom_count = self.bom_rows.len();
        let inv_count = self.inventory.parts.len();

        let nav_item = |id: &'static str,
                        tool: ActiveTool,
                        title: String,
                        badge: Option<String>,
                        cx: &mut Context<Self>| {
            let active = self.active_tool == tool;
            div()
                .id(id)
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(6.0))
                .bg(if active {
                    t.card_selected_bg
                } else {
                    gpui::transparent_black()
                })
                .border_1()
                .border_color(if active {
                    t.accent_border
                } else {
                    gpui::transparent_black()
                })
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(if active { t.card_selected_bg } else { t.card_hover }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.active_tool = tool;
                    cx.notify();
                }))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.5))
                        .font_weight(if active {
                            gpui::FontWeight::SEMIBOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(if active { t.accent } else { t.text_primary })
                        .truncate()
                        .child(title),
                )
                .when_some(badge, |el, b| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded(px(10.0))
                            .bg(t.badge_neutral_bg)
                            .text_size(px(10.5))
                            .text_color(t.text_secondary)
                            .child(b),
                    )
                })
        };

        div()
            .w(px(228.0))
            .flex_shrink_0()
            .h_full()
            .bg(t.panel_bg)
            .border_r_1()
            .border_color(t.border)
            .p(px(10.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .px(px(8.0))
                            .pt(px(2.0))
                            .pb(px(4.0))
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_muted)
                            .child(l.pick("回路計算ツール (5)", "CALCULATORS (5)")),
                    )
                    .child(nav_item(
                        "nav-div",
                        ActiveTool::DividerLed,
                        l.pick("1. 抵抗分圧 & LED", "1. Divider & LED").into(),
                        None,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-flt",
                        ActiveTool::RcLcFilter,
                        l.pick("2. RC / LC フィルタ", "2. RC / LC Filter").into(),
                        None,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-pcb",
                        ActiveTool::PcbTrace,
                        l.pick("3. PCB トレース幅", "3. PCB Trace Width").into(),
                        None,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-opamp",
                        ActiveTool::OpAmp,
                        l.pick("4. オペアンプ定数", "4. Op-Amp Gain").into(),
                        None,
                        cx,
                    ))
                    .child(nav_item(
                        "nav-eseries",
                        ActiveTool::ESeries,
                        l.pick("5. E系列最適値", "5. E-Series Finder").into(),
                        None,
                        cx,
                    ))
                    .child(
                        div()
                            .mt(px(12.0))
                            .px(px(8.0))
                            .pb(px(4.0))
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_muted)
                            .child(l.pick("BOM & ローカル在庫", "BOM & INVENTORY")),
                    )
                    .child(nav_item(
                        "nav-bom",
                        ActiveTool::BomMatcher,
                        l.pick("BOM 突合 & 出力", "BOM Matcher").into(),
                        (bom_count > 0).then(|| bom_count.to_string()),
                        cx,
                    ))
                    .child(nav_item(
                        "nav-inv",
                        ActiveTool::InventoryDb,
                        l.pick("ローカル在庫 DB", "Inventory DB").into(),
                        Some(inv_count.to_string()),
                        cx,
                    )),
            )
            .child(
                div()
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(t.card_bg)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(l.pick("SI 接頭辞対応: p n u m k M G", "SI Prefixes: p n u m k M G"))
                    .child(l.pick("短縮入力: 4k7 / 2u2 / 100n", "Shorthand: 4k7 / 2u2 / 100n"))
                    .child(format!("v{APP_VERSION} · Ctrl+K / Ctrl+O")),
            )
    }

    // -----------------------------------------------------------------------
    // Tool 1: Voltage Divider & LED Limiter
    // -----------------------------------------------------------------------

    fn render_divider_led(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;

        let schematic_model = match self.div_submode {
            DividerSubMode::Divider => match self.eval_divider(cx) {
                Ok(r) => SchematicModel::Divider(r),
                Err(e) => SchematicModel::Error(e),
            },
            DividerSubMode::Led => match self.eval_led(cx) {
                Ok(r) => SchematicModel::Led(r),
                Err(e) => SchematicModel::Error(e),
            },
        };

        let left_panel = match self.div_submode {
            DividerSubMode::Divider => {
                let res = self.eval_divider(cx);
                div()
                    .flex_1()
                    .min_w(px(320.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    // Solve-for & Presets
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(l.pick("計算対象:", "Solve:")),
                            )
                            .child(self.pill_btn(
                                "div-solve-vout",
                                "Vout",
                                self.div_solve == DividerSolveTarget::Vout,
                                |this, _, cx| {
                                    this.div_solve = DividerSolveTarget::Vout;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "div-solve-r2",
                                "R2",
                                self.div_solve == DividerSolveTarget::R2,
                                |this, _, cx| {
                                    this.div_solve = DividerSolveTarget::R2;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "div-solve-r1",
                                "R1",
                                self.div_solve == DividerSolveTarget::R1,
                                |this, _, cx| {
                                    this.div_solve = DividerSolveTarget::R1;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(div().w(px(8.0)))
                            .child(self.pill_btn(
                                "div-pre-5to33",
                                "5V→3.3V",
                                false,
                                |this, _, cx| {
                                    this.div_solve = DividerSolveTarget::R2;
                                    this.in_div_vin.update(cx, |i, cx| i.set_text_silent("5", cx));
                                    this.in_div_vout.update(cx, |i, cx| i.set_text_silent("3.3", cx));
                                    this.in_div_r1.update(cx, |i, cx| i.set_text_silent("10k", cx));
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "div-pre-12to5",
                                "12V→5V",
                                false,
                                |this, _, cx| {
                                    this.div_solve = DividerSolveTarget::R1;
                                    this.in_div_vin.update(cx, |i, cx| i.set_text_silent("12", cx));
                                    this.in_div_vout.update(cx, |i, cx| i.set_text_silent("5", cx));
                                    this.in_div_r2.update(cx, |i, cx| i.set_text_silent("10k", cx));
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    // Input grid
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(10.0))
                                    .child(div().flex_1().child(self.field_row("Vin (V)", "e.g. 5, 12", &self.in_div_vin, false)))
                                    .child(div().flex_1().child(self.field_row(
                                        "Vout (V)",
                                        if self.div_solve == DividerSolveTarget::Vout { l.pick("計算値", "Computed") } else { "e.g. 3.3" },
                                        &self.in_div_vout,
                                        self.div_solve == DividerSolveTarget::Vout,
                                    ))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(10.0))
                                    .child(div().flex_1().child(self.field_row(
                                        "R1 (Ω)",
                                        if self.div_solve == DividerSolveTarget::R1 { l.pick("計算値", "Computed") } else { "e.g. 10k, 4k7" },
                                        &self.in_div_r1,
                                        self.div_solve == DividerSolveTarget::R1,
                                    )))
                                    .child(div().flex_1().child(self.field_row(
                                        "R2 (Ω)",
                                        if self.div_solve == DividerSolveTarget::R2 { l.pick("計算値", "Computed") } else { "e.g. 20k" },
                                        &self.in_div_r2,
                                        self.div_solve == DividerSolveTarget::R2,
                                    ))),
                            ),
                    )
                    // Results
                    .child(match res {
                        Ok(d) => div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(self.metric_card(
                                        match self.div_solve {
                                            DividerSolveTarget::Vout => "Vout",
                                            DividerSolveTarget::R2 => "R2 (Ideal)",
                                            DividerSolveTarget::R1 => "R1 (Ideal)",
                                        },
                                        match self.div_solve {
                                            DividerSolveTarget::Vout => format_si(d.vout, "V"),
                                            DividerSolveTarget::R2 => format_si(d.r2, "Ω"),
                                            DividerSolveTarget::R1 => format_si(d.r1, "Ω"),
                                        },
                                        Some(format!("Ratio Vout/Vin = {:.4}", d.ratio)),
                                        true,
                                    ))
                                    .child(self.metric_card(
                                        l.pick("分圧電流 / 出力インピーダンス", "Current / R_th"),
                                        format_si(d.current_a, "A"),
                                        Some(format!("Rth = {}", format_si(d.r_thevenin, "Ω"))),
                                        false,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(self.metric_card(
                                        "R1 Power & Rating",
                                        format_si(d.p_r1_w, "W"),
                                        Some(format!("{} ({:.1}%)", d.r1_advice.label, d.r1_advice.utilization_pct)),
                                        false,
                                    ))
                                    .child(self.metric_card(
                                        "R2 Power & Rating",
                                        format_si(d.p_r2_w, "W"),
                                        Some(format!("{} ({:.1}%)", d.r2_advice.label, d.r2_advice.utilization_pct)),
                                        false,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(self.action_btn(
                                        "div-to-es-ratio",
                                        l.pick("分圧比を E系列で探す →", "Find Ratio in E-Series →"),
                                        true,
                                        move |this, _, cx| {
                                            this.jump_to_eseries_ratio(
                                                d.ratio,
                                                ESeriesMode::RatioDivider,
                                                cx,
                                            );
                                        },
                                        cx,
                                    ))
                                    .child(self.action_btn(
                                        "div-to-es-r",
                                        l.pick("計算抵抗を E系列で探す →", "Find Solved R in E-Series →"),
                                        false,
                                        move |this, _, cx| {
                                            let target_r = match this.div_solve {
                                                DividerSolveTarget::R1 => d.r1,
                                                _ => d.r2,
                                            };
                                            this.jump_to_eseries_resistance(target_r, cx);
                                        },
                                        cx,
                                    )),
                            )
                            .into_any_element(),
                        Err(err) => div()
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(t.warning_bg)
                            .border_1()
                            .border_color(t.warning_border)
                            .text_size(px(12.0))
                            .text_color(t.warning)
                            .child(err)
                            .into_any_element(),
                    })
                    .into_any_element()
            }
            DividerSubMode::Led => {
                let res = self.eval_led(cx);
                div()
                    .flex_1()
                    .min_w(px(320.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(l.pick("計算対象:", "Solve:")),
                            )
                            .child(self.pill_btn(
                                "led-solve-r",
                                l.pick("制限抵抗 R", "Resistor R"),
                                self.led_solve == LedSolveTarget::Resistor,
                                |this, _, cx| {
                                    this.led_solve = LedSolveTarget::Resistor;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "led-solve-if",
                                l.pick("順電流 If", "Current If"),
                                self.led_solve == LedSolveTarget::Current,
                                |this, _, cx| {
                                    this.led_solve = LedSolveTarget::Current;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(div().w(px(8.0)))
                            .child(self.pill_btn(
                                "led-pre-5v",
                                "5V Red 15mA",
                                false,
                                |this, _, cx| {
                                    this.led_solve = LedSolveTarget::Resistor;
                                    this.in_led_vs.update(cx, |i, cx| i.set_text_silent("5", cx));
                                    this.in_led_vf.update(cx, |i, cx| i.set_text_silent("2.0", cx));
                                    this.in_led_count.update(cx, |i, cx| i.set_text_silent("1", cx));
                                    this.in_led_if.update(cx, |i, cx| i.set_text_silent("15m", cx));
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "led-pre-12v",
                                "12V 3×White",
                                false,
                                |this, _, cx| {
                                    this.led_solve = LedSolveTarget::Resistor;
                                    this.in_led_vs.update(cx, |i, cx| i.set_text_silent("12", cx));
                                    this.in_led_vf.update(cx, |i, cx| i.set_text_silent("3.1", cx));
                                    this.in_led_count.update(cx, |i, cx| i.set_text_silent("3", cx));
                                    this.in_led_if.update(cx, |i, cx| i.set_text_silent("20m", cx));
                                    cx.notify();
                                },
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(10.0))
                                    .child(div().flex_1().child(self.field_row("Vs (V)", "5, 3.3, 12", &self.in_led_vs, false)))
                                    .child(div().flex_1().child(self.field_row("Vf / LED (V)", "Red~2.0, Blue~3.1", &self.in_led_vf, false)))
                                    .child(div().w(px(80.0)).child(self.field_row("Qty", "Series", &self.in_led_count, false))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(10.0))
                                    .child(div().flex_1().child(self.field_row(
                                        "If (A)",
                                        if self.led_solve == LedSolveTarget::Current { l.pick("計算値", "Computed") } else { "e.g. 15m" },
                                        &self.in_led_if,
                                        self.led_solve == LedSolveTarget::Current,
                                    )))
                                    .child(div().flex_1().child(self.field_row(
                                        "R (Ω)",
                                        if self.led_solve == LedSolveTarget::Resistor { l.pick("計算値", "Computed") } else { "e.g. 330" },
                                        &self.in_led_r,
                                        self.led_solve == LedSolveTarget::Resistor,
                                    ))),
                            ),
                    )
                    .child(match res {
                        Ok(lr) => div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.0))
                                    .child(self.metric_card(
                                        l.pick("理想制限抵抗 R", "Ideal Resistor R"),
                                        format_si(lr.resistance_ohm, "Ω"),
                                        Some(format!(
                                            "E24: {} → If={}",
                                            format_si(lr.e24_resistor_ohm, "Ω"),
                                            format_si(lr.e24_actual_current_a, "A")
                                        )),
                                        true,
                                    ))
                                    .child(self.metric_card(
                                        l.pick("抵抗消費電力 & 推奨定格", "Resistor Power"),
                                        format_si(lr.p_resistor_w, "W"),
                                        Some(format!("{} ({:.1}%)", lr.advice.label, lr.advice.utilization_pct)),
                                        false,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(self.action_btn(
                                        "led-to-es",
                                        l.pick("抵抗値を E系列で探す →", "Find R in E-Series →"),
                                        true,
                                        move |this, _, cx| {
                                            this.jump_to_eseries_resistance(lr.resistance_ohm, cx);
                                        },
                                        cx,
                                    )),
                            )
                            .into_any_element(),
                        Err(err) => div()
                            .p(px(10.0))
                            .rounded(px(8.0))
                            .bg(t.warning_bg)
                            .border_1()
                            .border_color(t.warning_border)
                            .text_size(px(12.0))
                            .text_color(t.warning)
                            .child(err)
                            .into_any_element(),
                    })
                    .into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(l.pick("抵抗分圧 & LED 制限抵抗", "Voltage Divider & LED Limiter")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.pill_btn(
                                "sub-div",
                                l.pick("抵抗分圧", "Voltage Divider"),
                                self.div_submode == DividerSubMode::Divider,
                                |this, _, cx| {
                                    this.div_submode = DividerSubMode::Divider;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "sub-led",
                                l.pick("LED 制限抵抗", "LED Resistor"),
                                self.div_submode == DividerSubMode::Led,
                                |this, _, cx| {
                                    this.div_submode = DividerSubMode::Led;
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .items_start()
                    .child(left_panel)
                    .child(self.render_schematic_panel(schematic_model)),
            )
    }

    // -----------------------------------------------------------------------
    // Tool 2: RC / LC Filter & Resonance
    // -----------------------------------------------------------------------

    fn render_rc_lc_filter(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        let res = self.eval_filter(cx);
        let schematic_model = match &res {
            Ok(f) => SchematicModel::Filter(*f),
            Err(e) => SchematicModel::Error(e.clone()),
        };

        let is_lc = self.flt_topo == FilterTopology::LcResonance;
        let lbl_a = if is_lc { "L (H)" } else { "R (Ω)" };
        let lbl_f = if is_lc { "f0 (Hz)" } else { "fc (Hz)" };

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(l.pick("RC / LC フィルタ & 共振計算", "RC / LC Filter & Resonance")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.pill_btn(
                                "flt-lpf",
                                "RC LPF",
                                self.flt_topo == FilterTopology::RcLowPass,
                                |this, _, cx| {
                                    this.flt_topo = FilterTopology::RcLowPass;
                                    if this.in_flt_a.read(cx).text().ends_with('u') {
                                        this.in_flt_a.update(cx, |i, cx| i.set_text_silent("1k", cx));
                                    }
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "flt-hpf",
                                "RC HPF",
                                self.flt_topo == FilterTopology::RcHighPass,
                                |this, _, cx| {
                                    this.flt_topo = FilterTopology::RcHighPass;
                                    if this.in_flt_a.read(cx).text().ends_with('u') {
                                        this.in_flt_a.update(cx, |i, cx| i.set_text_silent("1k", cx));
                                    }
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "flt-lc",
                                l.pick("LC 共振", "LC Resonance"),
                                self.flt_topo == FilterTopology::LcResonance,
                                |this, _, cx| {
                                    this.flt_topo = FilterTopology::LcResonance;
                                    this.in_flt_a.update(cx, |i, cx| i.set_text_silent("10u", cx));
                                    this.in_flt_b.update(cx, |i, cx| i.set_text_silent("100n", cx));
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(320.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child(l.pick("計算対象:", "Solve:")),
                                    )
                                    .child(self.pill_btn(
                                        "flt-solve-f",
                                        if is_lc { "f0" } else { "fc" },
                                        self.flt_solve == FilterSolveTarget::Frequency,
                                        |this, _, cx| {
                                            this.flt_solve = FilterSolveTarget::Frequency;
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(self.pill_btn(
                                        "flt-solve-a",
                                        if is_lc { "L" } else { "R" },
                                        self.flt_solve == FilterSolveTarget::ComponentA,
                                        |this, _, cx| {
                                            this.flt_solve = FilterSolveTarget::ComponentA;
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(self.pill_btn(
                                        "flt-solve-b",
                                        "C",
                                        self.flt_solve == FilterSolveTarget::ComponentB,
                                        |this, _, cx| {
                                            this.flt_solve = FilterSolveTarget::ComponentB;
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(div().w(px(6.0)))
                                    .child(self.pill_btn(
                                        "flt-pre-1khz",
                                        "1kHz RC",
                                        false,
                                        |this, _, cx| {
                                            this.flt_topo = FilterTopology::RcLowPass;
                                            this.flt_solve = FilterSolveTarget::ComponentA;
                                            this.in_flt_f.update(cx, |i, cx| i.set_text_silent("1k", cx));
                                            this.in_flt_b.update(cx, |i, cx| i.set_text_silent("100n", cx));
                                            cx.notify();
                                        },
                                        cx,
                                    ))
                                    .child(self.pill_btn(
                                        "flt-pre-lc",
                                        "10uH+100nF",
                                        false,
                                        |this, _, cx| {
                                            this.flt_topo = FilterTopology::LcResonance;
                                            this.flt_solve = FilterSolveTarget::Frequency;
                                            this.in_flt_a.update(cx, |i, cx| i.set_text_silent("10u", cx));
                                            this.in_flt_b.update(cx, |i, cx| i.set_text_silent("100n", cx));
                                            cx.notify();
                                        },
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .p(px(12.0))
                                    .rounded(px(8.0))
                                    .bg(t.card_bg)
                                    .border_1()
                                    .border_color(t.border)
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(div().flex_1().child(self.field_row(
                                                lbl_a,
                                                if is_lc { "e.g. 10u, 100n" } else { "e.g. 1k, 4k7" },
                                                &self.in_flt_a,
                                                self.flt_solve == FilterSolveTarget::ComponentA,
                                            )))
                                            .child(div().flex_1().child(self.field_row(
                                                "C (F)",
                                                "e.g. 100n, 10p, 1u",
                                                &self.in_flt_b,
                                                self.flt_solve == FilterSolveTarget::ComponentB,
                                            ))),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(div().flex_1().child(self.field_row(
                                                lbl_f,
                                                "e.g. 1k, 100k, 1M",
                                                &self.in_flt_f,
                                                self.flt_solve == FilterSolveTarget::Frequency,
                                            )))
                                            .child(div().flex_1().child(self.field_row(
                                                l.pick("リアクタンス評価周波数 (任意)", "Eval Freq for XL/XC (opt)"),
                                                "blank = fc/f0",
                                                &self.in_flt_eval_f,
                                                false,
                                            ))),
                                    ),
                            )
                            .child(match res {
                                Ok(f) => div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(8.0))
                                            .child(self.metric_card(
                                                if is_lc { l.pick("共振周波数 f0", "Resonance f0") } else { l.pick("遮断周波数 fc (-3dB)", "Cutoff fc (-3dB)") },
                                                format_si(f.freq_hz, "Hz"),
                                                Some(if is_lc {
                                                    format!("L={}  C={}", format_si(f.comp_a, "H"), format_si(f.comp_b, "F"))
                                                } else {
                                                    format!("R={}  C={}", format_si(f.comp_a, "Ω"), format_si(f.comp_b, "F"))
                                                }),
                                                true,
                                            ))
                                            .child(if let Some(tau) = f.tau_s {
                                                self.metric_card(
                                                    l.pick("時定数 τ = RC", "Time Constant τ"),
                                                    format_si(tau, "s"),
                                                    Some(format!("5τ (99.3%) = {}", format_si(tau * 5.0, "s"))),
                                                    false,
                                                )
                                            } else {
                                                self.metric_card(
                                                    l.pick("特性インピーダンス Z0", "Impedance Z0"),
                                                    format_si(f.z0_ohm.unwrap_or(0.0), "Ω"),
                                                    Some(format!("@ {}", format_si(f.eval_freq_hz, "Hz"))),
                                                    false,
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(8.0))
                                            .child(self.metric_card(
                                                &format!("XC @ {}", format_si(f.eval_freq_hz, "Hz")),
                                                format_si(f.xc_ohm, "Ω"),
                                                None,
                                                false,
                                            ))
                                            .when_some(f.xl_ohm, |el, xl| {
                                                el.child(self.metric_card(
                                                    &format!("XL @ {}", format_si(f.eval_freq_hz, "Hz")),
                                                    format_si(xl, "Ω"),
                                                    None,
                                                    false,
                                                ))
                                            }),
                                    )
                                    .when(!is_lc, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .gap(px(6.0))
                                                .child(self.action_btn(
                                                    "flt-to-es",
                                                    l.pick("R を E系列で探す →", "Find R in E-Series →"),
                                                    true,
                                                    move |this, _, cx| {
                                                        this.jump_to_eseries_resistance(f.comp_a, cx);
                                                    },
                                                    cx,
                                                )),
                                        )
                                    })
                                    .into_any_element(),
                                Err(err) => div()
                                    .p(px(10.0))
                                    .rounded(px(8.0))
                                    .bg(t.warning_bg)
                                    .border_1()
                                    .border_color(t.warning_border)
                                    .text_size(px(12.0))
                                    .text_color(t.warning)
                                    .child(err)
                                    .into_any_element(),
                            }),
                    )
                    .child(self.render_schematic_panel(schematic_model)),
            )
    }

    // -----------------------------------------------------------------------
    // Tool 3: PCB Trace Width (IPC-2221)
    // -----------------------------------------------------------------------

    fn render_pcb_trace(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        let res = self.eval_pcb(cx);
        let schematic_model = match &res {
            Ok(tr) => SchematicModel::PcbTrace(*tr),
            Err(e) => SchematicModel::Error(e.clone()),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(l.pick("PCB トレース幅計算 (IPC-2221)", "PCB Trace Width (IPC-2221)")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.pill_btn(
                                "pcb-ext",
                                l.pick("外層 (External)", "External Layer"),
                                self.pcb_layer == PcbLayer::External,
                                |this, _, cx| {
                                    this.pcb_layer = PcbLayer::External;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "pcb-int",
                                l.pick("内層 (Internal)", "Internal Layer"),
                                self.pcb_layer == PcbLayer::Internal,
                                |this, _, cx| {
                                    this.pcb_layer = PcbLayer::Internal;
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(320.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child(l.pick("銅箔厚:", "Copper:")),
                                    )
                                    .child(self.pill_btn("oz-05", "0.5 oz", self.in_pcb_oz.read(cx).text().trim() == "0.5", |this, _, cx| {
                                        this.in_pcb_oz.update(cx, |i, cx| i.set_text_silent("0.5", cx));
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("oz-1", "1 oz", self.in_pcb_oz.read(cx).text().trim() == "1", |this, _, cx| {
                                        this.in_pcb_oz.update(cx, |i, cx| i.set_text_silent("1", cx));
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("oz-2", "2 oz", self.in_pcb_oz.read(cx).text().trim() == "2", |this, _, cx| {
                                        this.in_pcb_oz.update(cx, |i, cx| i.set_text_silent("2", cx));
                                        cx.notify();
                                    }, cx))
                                    .child(div().w(px(6.0)))
                                    .child(self.pill_btn("pcb-pre-3a", "3A Power", false, |this, _, cx| {
                                        this.in_pcb_current.update(cx, |i, cx| i.set_text_silent("3", cx));
                                        this.in_pcb_dt.update(cx, |i, cx| i.set_text_silent("10", cx));
                                        this.in_pcb_oz.update(cx, |i, cx| i.set_text_silent("1", cx));
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("pcb-pre-5a", "5A 2oz", false, |this, _, cx| {
                                        this.in_pcb_current.update(cx, |i, cx| i.set_text_silent("5", cx));
                                        this.in_pcb_dt.update(cx, |i, cx| i.set_text_silent("15", cx));
                                        this.in_pcb_oz.update(cx, |i, cx| i.set_text_silent("2", cx));
                                        cx.notify();
                                    }, cx)),
                            )
                            .child(
                                div()
                                    .p(px(12.0))
                                    .rounded(px(8.0))
                                    .bg(t.card_bg)
                                    .border_1()
                                    .border_color(t.border)
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(div().flex_1().child(self.field_row(l.pick("電流 I (A)", "Current I (A)"), "e.g. 2, 500m", &self.in_pcb_current, false)))
                                            .child(div().flex_1().child(self.field_row(l.pick("許容温度上昇 ΔT (°C)", "Temp Rise ΔT (°C)"), "e.g. 10, 20", &self.in_pcb_dt, false))),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(div().flex_1().child(self.field_row(l.pick("銅箔厚 (oz/ft²)", "Copper (oz/ft²)"), "1oz = 35µm", &self.in_pcb_oz, false)))
                                            .child(div().flex_1().child(self.field_row(l.pick("配線長 L (mm)", "Trace Length (mm)"), "e.g. 50", &self.in_pcb_len, false)))
                                            .child(div().w(px(90.0)).child(self.field_row("Ta (°C)", "25", &self.in_pcb_ambient, false))),
                                    ),
                            )
                            .child(match res {
                                Ok(tr) => div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(8.0))
                                            .child(self.metric_card(
                                                l.pick("必要トレース幅", "Required Trace Width"),
                                                format!("{:.3} mm", tr.width_mm),
                                                Some(format!("{:.2} mil  (Area {:.1} mil²)", tr.width_mil, tr.area_mil2)),
                                                true,
                                            ))
                                            .child(self.metric_card(
                                                l.pick("導体抵抗 R", "Trace Resistance"),
                                                format_si(tr.resistance_ohm, "Ω"),
                                                Some(format!("@ {:.0}°C ({:.0}mm)", tr.ambient_c + tr.temp_rise_c, tr.length_mm)),
                                                false,
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(8.0))
                                            .child(self.metric_card(
                                                l.pick("電圧降下 Vdrop", "Voltage Drop"),
                                                format_si(tr.voltage_drop_v, "V"),
                                                None,
                                                false,
                                            ))
                                            .child(self.metric_card(
                                                l.pick("導体発熱 Ploss", "Power Dissipation"),
                                                format_si(tr.power_loss_w, "W"),
                                                None,
                                                false,
                                            )),
                                    )
                                    .into_any_element(),
                                Err(err) => div()
                                    .p(px(10.0))
                                    .rounded(px(8.0))
                                    .bg(t.warning_bg)
                                    .border_1()
                                    .border_color(t.warning_border)
                                    .text_size(px(12.0))
                                    .text_color(t.warning)
                                    .child(err)
                                    .into_any_element(),
                            }),
                    )
                    .child(self.render_schematic_panel(schematic_model)),
            )
    }

    // -----------------------------------------------------------------------
    // Tool 4: Op-Amp Gain & Resistor Calculator
    // -----------------------------------------------------------------------

    fn render_opamp(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        let res = self.eval_opamp(cx);
        let schematic_model = match &res {
            Ok(op) => SchematicModel::OpAmp(*op),
            Err(e) => SchematicModel::Error(e.clone()),
        };

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(l.pick("オペアンプ定数計算", "Op-Amp Gain & Resistors")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.pill_btn(
                                "op-noninv",
                                l.pick("非反転増幅", "Non-Inverting"),
                                self.op_topo == OpAmpTopology::NonInverting,
                                |this, _, cx| {
                                    this.op_topo = OpAmpTopology::NonInverting;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "op-inv",
                                l.pick("反転増幅", "Inverting"),
                                self.op_topo == OpAmpTopology::Inverting,
                                |this, _, cx| {
                                    this.op_topo = OpAmpTopology::Inverting;
                                    cx.notify();
                                },
                                cx,
                            ))
                            .child(self.pill_btn(
                                "op-diff",
                                l.pick("差動増幅", "Differential"),
                                self.op_topo == OpAmpTopology::Differential,
                                |this, _, cx| {
                                    this.op_topo = OpAmpTopology::Differential;
                                    cx.notify();
                                },
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(320.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child(l.pick("計算対象:", "Solve:")),
                                    )
                                    .child(self.pill_btn("op-s-gain", "Gain", self.op_solve == OpAmpSolveTarget::Gain, |this, _, cx| {
                                        this.op_solve = OpAmpSolveTarget::Gain;
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("op-s-rf", "Rf", self.op_solve == OpAmpSolveTarget::Rf, |this, _, cx| {
                                        this.op_solve = OpAmpSolveTarget::Rf;
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("op-s-rin", "Rin", self.op_solve == OpAmpSolveTarget::Rin, |this, _, cx| {
                                        this.op_solve = OpAmpSolveTarget::Rin;
                                        cx.notify();
                                    }, cx))
                                    .child(div().w(px(6.0)))
                                    .child(self.pill_btn("op-pre-10x", "×10 (5V)", false, |this, _, cx| {
                                        this.op_topo = OpAmpTopology::NonInverting;
                                        this.op_solve = OpAmpSolveTarget::Gain;
                                        this.in_op_rin.update(cx, |i, cx| i.set_text_silent("10k", cx));
                                        this.in_op_rf.update(cx, |i, cx| i.set_text_silent("90k", cx));
                                        this.in_op_vin.update(cx, |i, cx| i.set_text_silent("0.3", cx));
                                        this.in_op_vcc.update(cx, |i, cx| i.set_text_silent("5", cx));
                                        this.in_op_vee.update(cx, |i, cx| i.set_text_silent("0", cx));
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("op-pre-sat", "×20 Clip", false, |this, _, cx| {
                                        this.op_topo = OpAmpTopology::NonInverting;
                                        this.op_solve = OpAmpSolveTarget::Rf;
                                        this.in_op_rin.update(cx, |i, cx| i.set_text_silent("10k", cx));
                                        this.in_op_gain.update(cx, |i, cx| i.set_text_silent("20", cx));
                                        this.in_op_vin.update(cx, |i, cx| i.set_text_silent("0.4", cx));
                                        this.in_op_vcc.update(cx, |i, cx| i.set_text_silent("5", cx));
                                        this.in_op_vee.update(cx, |i, cx| i.set_text_silent("0", cx));
                                        cx.notify();
                                    }, cx)),
                            )
                            .child(
                                div()
                                    .p(px(12.0))
                                    .rounded(px(8.0))
                                    .bg(t.card_bg)
                                    .border_1()
                                    .border_color(t.border)
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(div().flex_1().child(self.field_row("Rin (Ω)", "e.g. 10k", &self.in_op_rin, self.op_solve == OpAmpSolveTarget::Rin)))
                                            .child(div().flex_1().child(self.field_row("Rf (Ω)", "e.g. 90k", &self.in_op_rf, self.op_solve == OpAmpSolveTarget::Rf)))
                                            .child(div().flex_1().child(self.field_row("Gain (×)", "e.g. 10, -5", &self.in_op_gain, self.op_solve == OpAmpSolveTarget::Gain))),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(div().flex_1().child(self.field_row("Vin / ΔVin (V)", "e.g. 0.3", &self.in_op_vin, false)))
                                            .child(div().flex_1().child(self.field_row("V+ / Vcc (V)", "5, 12", &self.in_op_vcc, false)))
                                            .child(div().flex_1().child(self.field_row("V- / Vee (V)", "0, -12", &self.in_op_vee, false))),
                                    ),
                            )
                            .child(match res {
                                Ok(op) => {
                                    let is_sat = op.saturation != SaturationState::Normal;
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(8.0))
                                                .child(self.metric_card(
                                                    l.pick("電圧利得 Gain", "Voltage Gain"),
                                                    format!("{:+.3}×", op.gain),
                                                    Some(format!("{:+.2} dB  (Rf/Rin = {:.3})", op.gain_db, op.rf_over_rin)),
                                                    true,
                                                ))
                                                .child(self.metric_card(
                                                    l.pick("出力電圧 Vout", "Output Vout"),
                                                    format!("{:.3} V", op.vout_clamped),
                                                    Some(if is_sat {
                                                        format!("Ideal: {:.2}V (CLIPPED!)", op.vout_ideal)
                                                    } else {
                                                        format!("Rail margin: {:.2} V", op.rail_headroom_v)
                                                    }),
                                                    false,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .p(px(8.0))
                                                .rounded(px(6.0))
                                                .bg(if is_sat { t.danger_bg } else { t.success_bg })
                                                .border_1()
                                                .border_color(if is_sat { t.danger } else { t.success_border })
                                                .text_size(px(12.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(if is_sat { t.danger } else { t.success })
                                                .child(match op.saturation {
                                                    SaturationState::Normal => l.pick(
                                                        "電源レール内: 正常動作 (飽和なし)",
                                                        "Within Supply Rails: Normal (No Clipping)",
                                                    ),
                                                    SaturationState::ClippedHigh => l.pick(
                                                        "警告: 正電源 V+ で出力が飽和しています！",
                                                        "WARNING: Output saturated at positive rail V+!",
                                                    ),
                                                    SaturationState::ClippedLow => l.pick(
                                                        "警告: 負電源 V- で出力が飽和しています！",
                                                        "WARNING: Output saturated at negative rail V-!",
                                                    ),
                                                }),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_wrap()
                                                .gap(px(6.0))
                                                .child(self.action_btn(
                                                    "op-to-es-ratio",
                                                    l.pick("Rf/Rin 比を E系列で探す →", "Find Rf/Rin Ratio in E-Series →"),
                                                    true,
                                                    move |this, _, cx| {
                                                        this.jump_to_eseries_ratio(
                                                            op.rf_over_rin,
                                                            ESeriesMode::RatioDirect,
                                                            cx,
                                                        );
                                                    },
                                                    cx,
                                                ))
                                                .child(self.action_btn(
                                                    "op-to-es-rf",
                                                    l.pick("Rf を E系列で探す →", "Find Rf in E-Series →"),
                                                    false,
                                                    move |this, _, cx| {
                                                        this.jump_to_eseries_resistance(op.rf, cx);
                                                    },
                                                    cx,
                                                )),
                                        )
                                        .into_any_element()
                                }
                                Err(err) => div()
                                    .p(px(10.0))
                                    .rounded(px(8.0))
                                    .bg(t.warning_bg)
                                    .border_1()
                                    .border_color(t.warning_border)
                                    .text_size(px(12.0))
                                    .text_color(t.warning)
                                    .child(err)
                                    .into_any_element(),
                            }),
                    )
                    .child(self.render_schematic_panel(schematic_model)),
            )
    }

    // -----------------------------------------------------------------------
    // Tool 5: E-Series Optimal Value Finder
    // -----------------------------------------------------------------------

    fn render_eseries(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        let eval = self.eval_eseries(cx);
        let (target_label, candidates, err_msg) = match eval {
            Ok((val, list)) => {
                let lbl = match self.es_mode {
                    ESeriesMode::Resistance => format_si(val, "Ω"),
                    ESeriesMode::RatioDivider => format!("Divider Ratio {val:.5}"),
                    ESeriesMode::RatioDirect => format!("R2/R1 Ratio {val:.5}"),
                };
                (lbl, list, None)
            }
            Err(e) => ("—".to_string(), Vec::new(), Some(e)),
        };

        let sel_idx = if candidates.is_empty() {
            0
        } else {
            self.es_selected_idx.min(candidates.len() - 1)
        };
        let schematic_model = match err_msg.as_ref() {
            Some(e) => SchematicModel::Error(e.clone()),
            None => SchematicModel::ESeries {
                target_label: target_label.clone(),
                candidate: candidates.get(sel_idx).copied(),
            },
        };

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(l.pick("E系列最適値ファインダー (E12 / E24 / E96)", "E-Series Optimal Value Finder")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.pill_btn("es-e12", "E12", self.es_series == ESeries::E12, |this, _, cx| {
                                this.es_series = ESeries::E12;
                                this.es_selected_idx = 0;
                                cx.notify();
                            }, cx))
                            .child(self.pill_btn("es-e24", "E24", self.es_series == ESeries::E24, |this, _, cx| {
                                this.es_series = ESeries::E24;
                                this.es_selected_idx = 0;
                                cx.notify();
                            }, cx))
                            .child(self.pill_btn("es-e96", "E96", self.es_series == ESeries::E96, |this, _, cx| {
                                this.es_series = ESeries::E96;
                                this.es_selected_idx = 0;
                                cx.notify();
                            }, cx)),
                    ),
            )
            // Controls + Live Schematic Top Row
            .child(
                div()
                    .flex()
                    .gap(px(14.0))
                    .items_start()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(300.0))
                            .p(px(12.0))
                            .rounded(px(8.0))
                            .bg(t.card_bg)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(self.pill_btn("es-m-res", l.pick("抵抗値 (単体/直列/並列)", "Resistance (1x/Ser/Par)"), self.es_mode == ESeriesMode::Resistance, |this, _, cx| {
                                        this.es_mode = ESeriesMode::Resistance;
                                        this.in_es_target.update(cx, |i, cx| i.set_text_silent("3.75k", cx));
                                        this.es_selected_idx = 0;
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("es-m-div", l.pick("分圧比 R2/(R1+R2)", "Divider Ratio"), self.es_mode == ESeriesMode::RatioDivider, |this, _, cx| {
                                        this.es_mode = ESeriesMode::RatioDivider;
                                        this.in_es_target.update(cx, |i, cx| i.set_text_silent("0.66", cx));
                                        this.es_selected_idx = 0;
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("es-m-dir", l.pick("抵抗比 R2/R1", "Direct Ratio R2/R1"), self.es_mode == ESeriesMode::RatioDirect, |this, _, cx| {
                                        this.es_mode = ESeriesMode::RatioDirect;
                                        this.in_es_target.update(cx, |i, cx| i.set_text_silent("4.2", cx));
                                        this.es_selected_idx = 0;
                                        cx.notify();
                                    }, cx)),
                            )
                            .child(self.field_row(
                                match self.es_mode {
                                    ESeriesMode::Resistance => l.pick("目標抵抗値 (Ω)", "Target Resistance (Ω)"),
                                    ESeriesMode::RatioDivider => l.pick("目標分圧比 Vout/Vin (0..1)", "Target Ratio Vout/Vin (0..1)"),
                                    ESeriesMode::RatioDirect => l.pick("目標抵抗比 R2/R1 (>0)", "Target Ratio R2/R1 (>0)"),
                                },
                                "e.g. 3.75k, 4k7, 0.66",
                                &self.in_es_target,
                                false,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(6.0))
                                    .child(self.pill_btn("es-p-1", "3.75kΩ", false, |this, _, cx| {
                                        this.es_mode = ESeriesMode::Resistance;
                                        this.in_es_target.update(cx, |i, cx| i.set_text_silent("3.75k", cx));
                                        this.es_selected_idx = 0;
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("es-p-2", "1.59kΩ (1kHz RC)", false, |this, _, cx| {
                                        this.es_mode = ESeriesMode::Resistance;
                                        this.in_es_target.update(cx, |i, cx| i.set_text_silent("1.592k", cx));
                                        this.es_selected_idx = 0;
                                        cx.notify();
                                    }, cx))
                                    .child(self.pill_btn("es-p-3", "5V→3.3V (0.66)", false, |this, _, cx| {
                                        this.es_mode = ESeriesMode::RatioDivider;
                                        this.in_es_target.update(cx, |i, cx| i.set_text_silent("0.66", cx));
                                        this.es_selected_idx = 0;
                                        cx.notify();
                                    }, cx)),
                            ),
                    )
                    .child(self.render_schematic_panel(schematic_model)),
            )
            // Top N Candidate Table
            .child(
                div()
                    .w_full()
                    .rounded(px(8.0))
                    .bg(t.card_bg)
                    .border_1()
                    .border_color(t.border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(7.0))
                            .bg(t.bar_bg)
                            .border_b_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_muted)
                            .child(div().w(px(34.0)).child("#"))
                            .child(div().w(px(90.0)).child(l.pick("構成", "Topology")))
                            .child(div().w(px(110.0)).child("R1"))
                            .child(div().w(px(110.0)).child("R2"))
                            .child(div().flex_1().child(l.pick("合成値 / 比", "Effective")))
                            .child(div().w(px(96.0)).child(l.pick("誤差 (%)", "Error (%)")))
                            .child(div().w(px(68.0)).child("")),
                    )
                    .children(candidates.into_iter().enumerate().map(|(idx, c)| {
                        let is_sel = idx == sel_idx;
                        let topo_str = match c.topology {
                            MatchTopology::Single => l.pick("単体 1×", "Single"),
                            MatchTopology::Series => l.pick("直列 R1+R2", "Series"),
                            MatchTopology::Parallel => l.pick("並列 R1||R2", "Parallel"),
                            MatchTopology::RatioDivider => "R2/(R1+R2)",
                            MatchTopology::RatioDirect => "R2 / R1",
                        };
                        let err_col = if c.error_pct.abs() < 0.5 {
                            t.success
                        } else if c.error_pct.abs() < 2.0 {
                            t.warning
                        } else {
                            t.danger
                        };
                        let eff_str = match c.topology {
                            MatchTopology::RatioDivider | MatchTopology::RatioDirect => {
                                format!("{:.5}", c.effective)
                            }
                            _ => format_si(c.effective, "Ω"),
                        };
                        let r1_s = format_si(c.r1, "Ω");
                        let r2_s = c.r2.map(|v| format_si(v, "Ω")).unwrap_or_else(|| "—".into());
                        let copy_payload = match c.r2 {
                            Some(_) => format!("{topo_str}: R1={r1_s}, R2={r2_s} => {eff_str} ({:+.3}%)", c.error_pct),
                            None => format!("R={r1_s} ({:+.3}%)", c.error_pct),
                        };

                        div()
                            .id(("es-row", idx))
                            .px(px(12.0))
                            .py(px(6.0))
                            .bg(if is_sel { t.card_selected_bg } else { gpui::transparent_black() })
                            .border_b_1()
                            .border_color(t.border)
                            .cursor(CursorStyle::PointingHand)
                            .hover(|s| s.bg(if is_sel { t.card_selected_bg } else { t.card_hover }))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.es_selected_idx = idx;
                                cx.notify();
                            }))
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .child(div().w(px(34.0)).text_color(t.text_muted).child(format!("{}", idx + 1)))
                            .child(
                                div()
                                    .w(px(90.0))
                                    .text_color(t.accent)
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(topo_str),
                            )
                            .child(div().w(px(110.0)).text_color(t.text_primary).child(r1_s))
                            .child(div().w(px(110.0)).text_color(t.text_primary).child(r2_s))
                            .child(div().flex_1().text_color(t.text_primary).child(eff_str))
                            .child(
                                div()
                                    .w(px(96.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(err_col)
                                    .child(format!("{:+.3}%", c.error_pct)),
                            )
                            .child(
                                div()
                                    .id(("es-copy", idx))
                                    .w(px(64.0))
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .rounded(px(4.0))
                                    .bg(t.bar_bg)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .text_center()
                                    .hover(|s| s.bg(t.accent_soft).text_color(t.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.copy_text(copy_payload.clone(), "E-Series", cx);
                                    }))
                                    .child(l.pick("コピー", "Copy")),
                            )
                    })),
            )
    }

    fn render_schematic_panel(&self, model: SchematicModel) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        div()
            .w(px(420.0))
            .flex_shrink_0()
            .rounded(px(8.0))
            .bg(t.card_bg)
            .border_1()
            .border_color(t.border)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .bg(t.bar_bg)
                    .border_b_1()
                    .border_color(t.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_secondary)
                            .child(l.pick("ライブ簡易回路図", "LIVE SCHEMATIC PREVIEW")),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(t.success)
                            .child("● LIVE"),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(268.0))
                    .child(render_schematic_canvas(model, t)),
            )
    }

    // -----------------------------------------------------------------------
    // Settings Modal (.occlude() protected)
    // -----------------------------------------------------------------------

    fn render_settings_modal(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.settings_open {
            return None;
        }
        let t = self.theme;
        let l = self.lang;
        let data_dir = settings_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "%APPDATA%\\HandaDesk".into());

        Some(
            div()
                .id("settings-modal-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .bg(t.overlay_bg)
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.settings_open = false;
                        window.focus(&this.focus_handle, cx);
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("settings-modal-card")
                        .w(px(470.0))
                        .rounded(px(10.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .shadow_lg()
                        .overflow_hidden()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .bg(t.bar_bg)
                                .border_b_1()
                                .border_color(t.border)
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(t.text_primary)
                                        .child(l.pick("設定 — HandaDesk", "Settings — HandaDesk")),
                                )
                                .child(self.action_btn(
                                    "btn-close-settings",
                                    "Esc",
                                    false,
                                    |this, window, cx| {
                                        this.settings_open = false;
                                        window.focus(&this.focus_handle, cx);
                                        cx.notify();
                                    },
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .p(px(16.0))
                                .flex()
                                .flex_col()
                                .gap(px(14.0))
                                // Theme & Language
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(l.pick("テーマ", "Theme")))
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(6.0))
                                                .child(self.pill_btn("set-dark", "Dark", self.settings.theme == ThemeMode::Dark, |this, _, cx| {
                                                    this.set_theme_mode(ThemeMode::Dark, cx);
                                                }, cx))
                                                .child(self.pill_btn("set-light", "Light", self.settings.theme == ThemeMode::Light, |this, _, cx| {
                                                    this.set_theme_mode(ThemeMode::Light, cx);
                                                }, cx)),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(div().text_size(px(12.5)).text_color(t.text_primary).child(l.pick("表示言語", "Language")))
                                        .child(
                                            div()
                                                .flex()
                                                .gap(px(6.0))
                                                .child(self.pill_btn("set-ja", "日本語", self.lang == Language::Ja, |this, _, cx| {
                                                    if this.lang != Language::Ja {
                                                        this.toggle_language(cx);
                                                    }
                                                }, cx))
                                                .child(self.pill_btn("set-en", "English", self.lang == Language::En, |this, _, cx| {
                                                    if this.lang != Language::En {
                                                        this.toggle_language(cx);
                                                    }
                                                }, cx)),
                                        ),
                                )
                                // SendTo integration (deku-ux-kit)
                                .child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(px(8.0))
                                        .bg(t.panel_bg)
                                        .border_1()
                                        .border_color(t.border)
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(t.text_primary)
                                                        .child(l.pick("エクスプローラー「送る (SendTo)」連携", "Explorer 'SendTo' Integration")),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(if self.sendto_registered { t.success } else { t.text_muted })
                                                        .child(if self.sendto_registered {
                                                            l.pick("登録済み", "Registered")
                                                        } else {
                                                            l.pick("未登録", "Not Registered")
                                                        }),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(t.text_muted)
                                                .child(l.pick(
                                                    "KiCad BOM CSV を右クリック → 送る → HandaDesk で即座に突合できます。",
                                                    "Right-click any KiCad BOM CSV → Send to → HandaDesk.",
                                                )),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .child(self.action_btn(
                                                    "btn-toggle-sendto",
                                                    if self.sendto_registered {
                                                        l.pick("SendTo から解除", "Unregister SendTo")
                                                    } else {
                                                        l.pick("SendTo に登録", "Register in SendTo")
                                                    },
                                                    !self.sendto_registered,
                                                    |this, _, cx| this.toggle_sendto(cx),
                                                    cx,
                                                )),
                                        ),
                                )
                                // Update check & SHA-256 self-update (standard build only)
                                .when(cfg!(not(feature = "offline")), |el| {
                                    #[cfg(not(feature = "offline"))]
                                    {
                                        let status_text = match &self.update_state {
                                            UpdateUiState::Idle => format!(
                                                "{}: v{APP_VERSION}",
                                                l.pick("現在バージョン", "Current Version")
                                            ),
                                            UpdateUiState::Checking => l.pick("更新を確認中...", "Checking for updates...").into(),
                                            UpdateUiState::UpToDate => format!(
                                                "v{APP_VERSION} ({})",
                                                l.pick("最新です", "Up to date")
                                            ),
                                            UpdateUiState::Available(info) => match l {
                                                Language::Ja => format!("新バージョン v{} が利用可能です", info.version),
                                                Language::En => format!("New version v{} available", info.version),
                                            },
                                            UpdateUiState::Downloading { info, downloaded, total } => {
                                                let pct = total
                                                    .filter(|&tot| tot > 0)
                                                    .map(|tot| format!(" {:.0}%", (*downloaded as f64 / tot as f64 * 100.0).min(100.0)))
                                                    .unwrap_or_default();
                                                format!("v{} downloading...{pct}", info.version)
                                            }
                                            UpdateUiState::Verifying(info) => format!(
                                                "v{} SHA-256 verifying...",
                                                info.version
                                            ),
                                            UpdateUiState::Error(err) => err.clone(),
                                        };
                                        let has_available = matches!(self.update_state, UpdateUiState::Available(_));
                                        let auto_on = self.settings.auto_check_updates;

                                        el.child(
                                            div()
                                                .p(px(10.0))
                                                .rounded(px(8.0))
                                                .bg(t.panel_bg)
                                                .border_1()
                                                .border_color(t.border)
                                                .flex()
                                                .flex_col()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_size(px(12.5))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(t.text_primary)
                                                                .child(l.pick("ソフトウェア更新 (GitHub Releases)", "Software Updates (GitHub Releases)")),
                                                        )
                                                        .child(self.pill_btn(
                                                            "set-auto-upd",
                                                            if auto_on {
                                                                l.pick("起動時自動確認: ON", "Auto-Check: ON")
                                                            } else {
                                                                l.pick("起動時自動確認: OFF", "Auto-Check: OFF")
                                                            },
                                                            auto_on,
                                                            |this, _, cx| {
                                                                this.settings.auto_check_updates = !this.settings.auto_check_updates;
                                                                save_settings(&this.settings);
                                                                cx.notify();
                                                            },
                                                            cx,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(t.text_muted)
                                                        .child(status_text),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_wrap()
                                                        .gap(px(6.0))
                                                        .child(self.action_btn(
                                                            "btn-check-updates",
                                                            l.pick("更新を確認", "Check for Updates"),
                                                            !has_available,
                                                            |this, _, cx| this.check_for_updates(true, cx),
                                                            cx,
                                                        ))
                                                        .when(has_available, |b| {
                                                            b.child(self.action_btn(
                                                                "btn-apply-update",
                                                                l.pick("今すぐ更新 (SHA-256検証)", "Update Now (SHA-256)"),
                                                                true,
                                                                |this, _, cx| this.start_self_update(cx),
                                                                cx,
                                                            ))
                                                        }),
                                                ),
                                        )
                                    }
                                    #[cfg(feature = "offline")]
                                    {
                                        el
                                    }
                                })
                                // Local Storage & Build Info
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(t.text_muted)
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.0))
                                        .child(format!(
                                            "{}: {data_dir}",
                                            l.pick("ローカルデータ保存先", "Local Data Path")
                                        ))
                                        .child(format!(
                                            "{}: v{APP_VERSION} ({})",
                                            l.pick("ビルド種別", "Build Mode"),
                                            if IS_OFFLINE_BUILD {
                                                "Offline Stealth — Local Tools"
                                            } else {
                                                "Standard Offline-First"
                                            }
                                        )),
                                ),
                        ),
                ),
        )
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;

        let palette_items = self.build_palette_items();
        let palette_len = filter_items(&palette_items, self.palette.query(cx)).len();
        let palette_overlay = render_command_palette(
            &self.palette,
            &palette_items,
            t,
            PaletteLabels {
                empty_message: l.pick("一致するコマンドがありません", "No matching commands").into(),
                hint_navigate: l.pick("↑↓ 選択", "↑↓ Navigate").into(),
                hint_run: l.pick("Enter 実行", "Enter Run").into(),
                hint_close: l.pick("Esc 閉じる", "Esc Close").into(),
            },
            |this, window, cx| {
                let fh = this.focus_handle.clone();
                this.palette.close(&fh, window, cx);
                cx.notify();
            },
            move |this, _: &PaletteSelectPrev, _, cx| {
                this.palette.move_selection(-1, palette_len);
                cx.notify();
            },
            move |this, _: &PaletteSelectNext, _, cx| {
                this.palette.move_selection(1, palette_len);
                cx.notify();
            },
            |this, idx, cx| {
                if this.palette.selected_index != idx {
                    this.palette.selected_index = idx;
                    cx.notify();
                }
            },
            |this, action, window, cx| {
                this.execute_palette_action(action, window, cx);
            },
            cx,
        );

        let main_content = match self.active_tool {
            ActiveTool::DividerLed => self.render_divider_led(cx).into_any_element(),
            ActiveTool::RcLcFilter => self.render_rc_lc_filter(cx).into_any_element(),
            ActiveTool::PcbTrace => self.render_pcb_trace(cx).into_any_element(),
            ActiveTool::OpAmp => self.render_opamp(cx).into_any_element(),
            ActiveTool::ESeries => self.render_eseries(cx).into_any_element(),
            ActiveTool::BomMatcher => self.render_bom_matcher(cx).into_any_element(),
            ActiveTool::InventoryDb => self.render_inventory_db(cx).into_any_element(),
        };

        div()
            .id("handadesk-root")
            .key_context("HandaDeskRoot")
            .track_focus(&self.focus_handle)
            .font_family("Segoe UI")
            .size_full()
            .relative()
            .bg(t.bg)
            .text_color(t.text_primary)
            .flex()
            .flex_col()
            .on_action(cx.listener(Self::on_toggle_palette))
            .on_action(cx.listener(Self::on_open_bom_action))
            .on_action(cx.listener(Self::on_copy_summary_action))
            .on_action(cx.listener(Self::on_close_overlay))
            .on_drag_move::<ExternalPaths>(cx.listener(|this, _, _, cx| {
                if !this.is_drag_over {
                    this.is_drag_over = true;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.is_drag_over = false;
                if let Some(first) = paths.paths().first().cloned() {
                    this.load_bom_from_path(first, cx);
                }
                cx.notify();
            }))
            .child(self.render_toolbar(cx))
            .when(cfg!(not(feature = "offline")), |el| {
                #[cfg(not(feature = "offline"))]
                {
                    el.children(self.render_update_banner(cx))
                }
                #[cfg(feature = "offline")]
                {
                    el
                }
            })
            .children(self.render_toast())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .overflow_hidden()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .id("main-workspace-scroll")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .p(px(16.0))
                            .child(main_content),
                    ),
            )
            // Drag & Drop CSV overlay (.occlude() protected)
            .when(self.is_drag_over, |el| {
                el.child(
                    div()
                        .id("drag-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(t.overlay_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            this.is_drag_over = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .px(px(28.0))
                                .py(px(20.0))
                                .rounded(px(12.0))
                                .bg(t.card_bg)
                                .border_2()
                                .border_color(t.accent)
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(t.accent)
                                .child(l.pick("BOM CSV をドロップして読込", "Drop BOM CSV to Import")),
                        ),
                )
            })
            // Settings Modal (.occlude() protected)
            .children(self.render_settings_modal(cx))
            // Command Palette (.occlude() protected)
            .children(palette_overlay)
            // Native AsyncFileDialog shield (.occlude() protected)
            .when(self.is_dialog_open, |el| {
                el.child(
                    div()
                        .id("native-dialog-shield")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(t.overlay_bg)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
            })
    }
}
