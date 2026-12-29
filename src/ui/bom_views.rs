//! BOM Matcher & Export view + Local Inventory DB editor view.

use gpui::{Context, CursorStyle, div, prelude::*, px};

use crate::bom::inventory::{InventoryPart, starter_inventory};
use crate::bom::matcher::{MatchStatus, short_footprint};
use crate::ui::command_palette::keycap;
use crate::ui::main_view::{BomExportKind, MainView, ToastKind};

impl MainView {
    // -----------------------------------------------------------------------
    // BOM Matcher & Exporter View
    // -----------------------------------------------------------------------

    pub(crate) fn render_bom_matcher(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;

        if self.bom_rows.is_empty() {
            // deku-ux-kit 3-second zero-learning onboarding empty state
            return div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div()
                        .text_size(px(17.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(t.text_primary)
                        .child(l.pick(
                            "BOM 自動突合 & 発注 CSV 出力 (JLCPCB / 秋月 / LCSC)",
                            "Local BOM Matcher & Order Export (JLCPCB / Akizuki / LCSC)",
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .py(px(36.0))
                        .px(px(24.0))
                        .rounded(px(10.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.border_subtle)
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(t.text_primary)
                                .child(l.pick(
                                    "KiCad BOM CSV をここにドラッグ＆ドロップ",
                                    "Drag & Drop a KiCad BOM CSV Here",
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(t.text_muted)
                                .child(l.pick(
                                    "ローカル在庫 DB と自動照合し、不足部品・概算金額・JLCPCB/秋月/LCSC 発注 CSV を生成します（完全オフライン）。",
                                    "Matches against your local inventory DB to compute shortages, costs, and JLCPCB / Akizuki / LCSC order CSVs.",
                                )),
                        )
                        .child(
                            div()
                                .mt(px(4.0))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(self.action_btn(
                                    "bom-empty-sample",
                                    l.pick("サンプル KiCad BOM で試す", "Try Sample KiCad BOM"),
                                    true,
                                    |this, _, cx| this.load_sample_bom(cx),
                                    cx,
                                ))
                                .child(self.action_btn(
                                    "bom-empty-open",
                                    l.pick("CSV ファイルを開く (Ctrl+O)", "Open CSV File (Ctrl+O)"),
                                    false,
                                    |this, _, cx| this.open_bom_dialog(cx),
                                    cx,
                                )),
                        )
                        // 3 shortcut keycaps (deku-ux-kit)
                        .child(
                            div()
                                .mt(px(8.0))
                                .flex()
                                .items_center()
                                .gap(px(14.0))
                                .text_size(px(11.0))
                                .text_color(t.text_muted)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(keycap("Ctrl+O", t))
                                        .child(l.pick("BOM を開く", "Open BOM")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(keycap("Ctrl+K", t))
                                        .child(l.pick("コマンドパレット", "Command Palette")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(5.0))
                                        .child(keycap("Ctrl+Shift+C", t))
                                        .child(l.pick("結果コピー", "Copy Result")),
                                ),
                        ),
                )
                .into_any_element();
        }

        let (matched, summary) = self.current_bom_match();
        let src_name = self
            .bom_source_name
            .clone()
            .unwrap_or_else(|| "BOM.csv".into());

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // Header & Export Controls
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(16.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child(format!("BOM: {src_name}")),
                            )
                            .child(self.pill_btn("bom-qty-1", "1×", self.bom_board_qty == 1, |this, _, cx| {
                                this.bom_board_qty = 1;
                                cx.notify();
                            }, cx))
                            .child(self.pill_btn("bom-qty-5", "5×", self.bom_board_qty == 5, |this, _, cx| {
                                this.bom_board_qty = 5;
                                cx.notify();
                            }, cx))
                            .child(self.pill_btn("bom-qty-10", "10×", self.bom_board_qty == 10, |this, _, cx| {
                                this.bom_board_qty = 10;
                                cx.notify();
                            }, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(self.action_btn("bom-open-btn", l.pick("別の CSV", "Open CSV"), false, |this, _, cx| {
                                this.open_bom_dialog(cx);
                            }, cx))
                            .child(self.action_btn("bom-clear-btn", l.pick("クリア", "Clear"), false, |this, _, cx| {
                                this.bom_rows.clear();
                                this.bom_source_name = None;
                                cx.notify();
                            }, cx)),
                    ),
            )
            // Export Bar
            .child(
                div()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(t.card_bg)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(self.action_btn(
                                "exp-jlcpcb",
                                l.pick("JLCPCB PCBA CSV 出力", "Export JLCPCB CSV"),
                                true,
                                |this, _, cx| this.export_bom_dialog(BomExportKind::Jlcpcb, cx),
                                cx,
                            ))
                            .child(self.action_btn(
                                "exp-akizuki",
                                l.pick("秋月 発注 CSV 出力", "Export Akizuki CSV"),
                                false,
                                |this, _, cx| this.export_bom_dialog(BomExportKind::Akizuki, cx),
                                cx,
                            ))
                            .child(self.action_btn(
                                "exp-lcsc",
                                l.pick("LCSC 発注 CSV 出力", "Export LCSC CSV"),
                                false,
                                |this, _, cx| this.export_bom_dialog(BomExportKind::Lcsc, cx),
                                cx,
                            )),
                    )
                    .child(self.pill_btn(
                        "bom-shortage-toggle",
                        if self.bom_export_shortage_only {
                            l.pick("秋月/LCSC: 不足分のみ出力", "Akizuki/LCSC: Shortage Only")
                        } else {
                            l.pick("秋月/LCSC: 全行出力", "Akizuki/LCSC: All Rows")
                        },
                        self.bom_export_shortage_only,
                        |this, _, cx| {
                            this.bom_export_shortage_only = !this.bom_export_shortage_only;
                            cx.notify();
                        },
                        cx,
                    )),
            )
            // Summary KPI Row
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(self.bom_kpi(
                        l.pick("BOM 行 / 総部品数", "Lines / Total Qty"),
                        format!("{} / {} pcs", summary.unique_lines, summary.total_components),
                        t.accent,
                    ))
                    .child(self.bom_kpi(
                        l.pick("在庫不足行", "Shortage Lines"),
                        format!("{}", summary.shortage_lines),
                        if summary.shortage_lines > 0 { t.warning } else { t.success },
                    ))
                    .child(self.bom_kpi(
                        l.pick("未登録行", "Unregistered"),
                        format!("{}", summary.unregistered_lines),
                        if summary.unregistered_lines > 0 { t.danger } else { t.success },
                    ))
                    .child(self.bom_kpi(
                        l.pick("概算不足発注額 (JPY / USD)", "Est. Shortage Cost"),
                        format!("¥{:.0} / ${:.2}", summary.shortage_jpy, summary.shortage_usd),
                        t.text_primary,
                    ))
                    .child(self.bom_kpi(
                        l.pick("BOM 全体概算 (JPY / USD)", "Est. Full BOM Cost"),
                        format!("¥{:.0} / ${:.2}", summary.total_jpy, summary.total_usd),
                        t.text_secondary,
                    )),
            )
            // Matched BOM Table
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
                            .px(px(10.0))
                            .py(px(7.0))
                            .bg(t.bar_bg)
                            .border_b_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_muted)
                            .child(div().w(px(76.0)).child(l.pick("状態", "Status")))
                            .child(div().w(px(90.0)).child("Designator"))
                            .child(div().w(px(115.0)).child("Value"))
                            .child(div().w(px(78.0)).child("Pkg"))
                            .child(div().w(px(88.0)).child(l.pick("必要/在庫/不足", "Req/Stk/Def")))
                            .child(div().w(px(136.0)).child("LCSC / Akizuki"))
                            .child(div().flex_1().child(l.pick("操作", "Actions"))),
                    )
                    .children(matched.into_iter().enumerate().map(|(idx, row)| {
                        let (badge_txt, badge_bg, badge_fg) = match row.status {
                            MatchStatus::InStock => (l.pick("在庫OK", "OK"), t.success_bg, t.success),
                            MatchStatus::Shortage => (l.pick("不足", "Short"), t.warning_bg, t.warning),
                            MatchStatus::MissingCode => (l.pick("型番なし", "No Code"), t.warning_bg, t.warning),
                            MatchStatus::Unregistered => (l.pick("未登録", "New"), t.danger_bg, t.danger),
                        };
                        let pkg = short_footprint(&row.bom.footprint);
                        let code_str = format!(
                            "{} / {}",
                            if row.resolved_lcsc.is_empty() { "-" } else { &row.resolved_lcsc },
                            if row.resolved_akizuki.is_empty() { "-" } else { &row.resolved_akizuki },
                        );
                        let bom_clone = row.bom.clone();
                        #[cfg(not(feature = "offline"))]
                        let search_q = if !row.resolved_mpn.is_empty() {
                            row.resolved_mpn.clone()
                        } else {
                            format!("{} {}", row.bom.value, pkg)
                        };

                        div()
                            .id(("bom-row", idx))
                            .px(px(10.0))
                            .py(px(6.0))
                            .border_b_1()
                            .border_color(t.border)
                            .bg(if row.status == MatchStatus::Unregistered {
                                t.danger_bg
                            } else if row.status == MatchStatus::Shortage {
                                t.warning_bg
                            } else {
                                gpui::transparent_black()
                            })
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(11.5))
                            .child(
                                div()
                                    .w(px(76.0))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .px(px(6.0))
                                            .py(px(2.0))
                                            .rounded(px(4.0))
                                            .bg(badge_bg)
                                            .text_size(px(10.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(badge_fg)
                                            .child(badge_txt),
                                    ),
                            )
                            .child(div().w(px(90.0)).truncate().text_color(t.text_secondary).child(row.bom.designator.clone()))
                            .child(div().w(px(115.0)).truncate().font_weight(gpui::FontWeight::SEMIBOLD).text_color(t.text_primary).child(row.bom.value.clone()))
                            .child(div().w(px(78.0)).truncate().text_color(t.text_muted).child(pkg))
                            .child(
                                div()
                                    .w(px(88.0))
                                    .text_color(if row.shortage_qty > 0 { t.warning } else { t.text_primary })
                                    .child(format!("{}/{}/{}", row.required_qty, row.stock_qty, row.shortage_qty)),
                            )
                            .child(div().w(px(136.0)).truncate().text_color(t.text_secondary).child(code_str))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .when(row.status == MatchStatus::Unregistered, |el| {
                                        el.child(
                                            div()
                                                .id(("bom-add-inv", idx))
                                                .px(px(7.0))
                                                .py(px(3.0))
                                                .rounded(px(4.0))
                                                .bg(t.accent_soft)
                                                .border_1()
                                                .border_color(t.accent_border)
                                                .text_size(px(10.5))
                                                .text_color(t.accent)
                                                .cursor(CursorStyle::PointingHand)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.quick_add_bom_row_to_inventory(&bom_clone, cx);
                                                }))
                                                .child(l.pick("+ DB登録", "+ Add DB")),
                                        )
                                    })
                                    .when(cfg!(not(feature = "offline")), |el| {
                                        #[cfg(not(feature = "offline"))]
                                        {
                                            let q_aki = search_q.clone();
                                            let q_lcsc = search_q;
                                            el.child(
                                                div()
                                                    .id(("bom-url-aki", idx))
                                                    .px(px(6.0))
                                                    .py(px(3.0))
                                                    .rounded(px(4.0))
                                                    .bg(t.bar_bg)
                                                    .border_1()
                                                    .border_color(t.border_subtle)
                                                    .text_size(px(10.0))
                                                    .text_color(t.text_secondary)
                                                    .cursor(CursorStyle::PointingHand)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        let url = crate::bom::matcher::akizuki_search_url(&q_aki);
                                                        this.copy_text(url, "Akizuki URL", cx);
                                                    }))
                                                    .child(l.pick("秋月URL", "Akizuki URL")),
                                            )
                                            .child(
                                                div()
                                                    .id(("bom-url-lcsc", idx))
                                                    .px(px(6.0))
                                                    .py(px(3.0))
                                                    .rounded(px(4.0))
                                                    .bg(t.bar_bg)
                                                    .border_1()
                                                    .border_color(t.border_subtle)
                                                    .text_size(px(10.0))
                                                    .text_color(t.text_secondary)
                                                    .cursor(CursorStyle::PointingHand)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        let url = crate::bom::matcher::lcsc_search_url(&q_lcsc);
                                                        this.copy_text(url, "LCSC URL", cx);
                                                    }))
                                                    .child("LCSC URL"),
                                            )
                                        }
                                        #[cfg(feature = "offline")]
                                        {
                                            el
                                        }
                                    }),
                            )
                    })),
            )
            .into_any_element()
    }

    fn bom_kpi(&self, title: &str, value: String, color: gpui::Hsla) -> impl IntoElement {
        let t = self.theme;
        div()
            .flex_1()
            .min_w(px(135.0))
            .p(px(9.0))
            .rounded(px(7.0))
            .bg(t.card_bg)
            .border_1()
            .border_color(t.border)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(div().text_size(px(10.5)).text_color(t.text_muted).child(title.to_string()))
            .child(
                div()
                    .text_size(px(14.5))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(color)
                    .child(value),
            )
    }

    // -----------------------------------------------------------------------
    // Local Inventory DB Editor View
    // -----------------------------------------------------------------------

    fn begin_edit_part(&mut self, part: Option<&InventoryPart>, cx: &mut Context<Self>) {
        self.inv_form_open = true;
        if let Some(p) = part {
            self.inv_editing_id = Some(p.id);
            self.in_inv_name.update(cx, |i, cx| i.set_text_silent(p.name.clone(), cx));
            self.in_inv_value.update(cx, |i, cx| i.set_text_silent(p.value.clone(), cx));
            self.in_inv_fp.update(cx, |i, cx| i.set_text_silent(p.footprint.clone(), cx));
            self.in_inv_stock.update(cx, |i, cx| i.set_text_silent(p.stock_qty.to_string(), cx));
            self.in_inv_jpy.update(cx, |i, cx| {
                i.set_text_silent(p.unit_price_jpy.map(|v| format!("{v}")).unwrap_or_default(), cx)
            });
            self.in_inv_usd.update(cx, |i, cx| {
                i.set_text_silent(p.unit_price_usd.map(|v| format!("{v}")).unwrap_or_default(), cx)
            });
            self.in_inv_akizuki.update(cx, |i, cx| i.set_text_silent(p.akizuki_code.clone(), cx));
            self.in_inv_lcsc.update(cx, |i, cx| i.set_text_silent(p.lcsc_part.clone(), cx));
            self.in_inv_mpn.update(cx, |i, cx| i.set_text_silent(p.mpn.clone(), cx));
            self.in_inv_notes.update(cx, |i, cx| i.set_text_silent(p.notes.clone(), cx));
        } else {
            self.inv_editing_id = None;
            for inp in [
                &self.in_inv_name,
                &self.in_inv_value,
                &self.in_inv_fp,
                &self.in_inv_jpy,
                &self.in_inv_usd,
                &self.in_inv_akizuki,
                &self.in_inv_lcsc,
                &self.in_inv_mpn,
                &self.in_inv_notes,
            ] {
                inp.update(cx, |i, cx| i.set_text_silent("", cx));
            }
            self.in_inv_stock.update(cx, |i, cx| i.set_text_silent("0", cx));
        }
        cx.notify();
    }

    fn save_inventory_form(&mut self, cx: &mut Context<Self>) {
        let name = self.in_inv_name.read(cx).text().trim().to_string();
        let value = self.in_inv_value.read(cx).text().trim().to_string();
        if name.is_empty() && value.is_empty() {
            let msg = self.lang.pick("部品名または定数(Value)を入力してください", "Enter a part name or value");
            self.show_toast(msg, ToastKind::Error, cx);
            return;
        }
        let part = InventoryPart {
            id: self.inv_editing_id.unwrap_or(0),
            name: if name.is_empty() { value.clone() } else { name },
            value,
            footprint: self.in_inv_fp.read(cx).text().trim().to_string(),
            stock_qty: self.in_inv_stock.read(cx).text().trim().parse::<u32>().unwrap_or(0),
            unit_price_jpy: self.in_inv_jpy.read(cx).text().trim().parse::<f64>().ok(),
            unit_price_usd: self.in_inv_usd.read(cx).text().trim().parse::<f64>().ok(),
            akizuki_code: self.in_inv_akizuki.read(cx).text().trim().to_string(),
            lcsc_part: self.in_inv_lcsc.read(cx).text().trim().to_string(),
            mpn: self.in_inv_mpn.read(cx).text().trim().to_string(),
            notes: self.in_inv_notes.read(cx).text().trim().to_string(),
        };

        if self.inv_editing_id.is_some() {
            self.inventory.update_part(part);
        } else {
            self.inventory.add_part(part);
        }
        self.inv_form_open = false;
        self.inv_editing_id = None;
        self.persist_inventory(cx);
        let msg = self.lang.pick("ローカル在庫 DB を保存しました", "Saved to Local Inventory DB");
        self.show_toast(msg, ToastKind::Success, cx);
    }

    pub(crate) fn render_inventory_db(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let l = self.lang;
        let query = self.inv_search.read(cx).text();
        let indices = self.inventory.filter_indices(query);

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            // Header
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child(l.pick(
                                "ローカル在庫・単価 DB (JSON 永続保存)",
                                "Local Inventory & Unit Price DB",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(self.action_btn(
                                "inv-new-btn",
                                l.pick("+ 新規部品登録", "+ Add Part"),
                                true,
                                |this, _, cx| this.begin_edit_part(None, cx),
                                cx,
                            ))
                            .child(self.action_btn(
                                "inv-reset-starter",
                                l.pick("初期サンプル復元", "Reset Starter DB"),
                                false,
                                |this, _, cx| {
                                    this.inventory = starter_inventory();
                                    this.persist_inventory(cx);
                                    let msg = this.lang.pick("初期サンプル在庫を復元しました", "Restored starter inventory");
                                    this.show_toast(msg, ToastKind::Info, cx);
                                },
                                cx,
                            )),
                    ),
            )
            // Search Bar
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().child(self.inv_search.clone()))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(format!("{} / {}", indices.len(), self.inventory.parts.len())),
                    ),
            )
            // Add / Edit Form
            .when(self.inv_form_open, |el| {
                el.child(
                    div()
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .bg(t.card_bg)
                        .border_1()
                        .border_color(t.accent_border)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(t.accent)
                                .child(if self.inv_editing_id.is_some() {
                                    l.pick("部品情報を編集", "Edit Inventory Part")
                                } else {
                                    l.pick("新規部品を追加", "Add New Inventory Part")
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(div().flex_1().child(self.small_field("Name", &self.in_inv_name)))
                                .child(div().w(px(120.0)).child(self.small_field("Value", &self.in_inv_value)))
                                .child(div().w(px(110.0)).child(self.small_field("Footprint", &self.in_inv_fp)))
                                .child(div().w(px(80.0)).child(self.small_field("Stock", &self.in_inv_stock))),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(div().w(px(90.0)).child(self.small_field("JPY (¥)", &self.in_inv_jpy)))
                                .child(div().w(px(90.0)).child(self.small_field("USD ($)", &self.in_inv_usd)))
                                .child(div().w(px(110.0)).child(self.small_field("Akizuki Code", &self.in_inv_akizuki)))
                                .child(div().w(px(110.0)).child(self.small_field("LCSC Part #", &self.in_inv_lcsc)))
                                .child(div().flex_1().child(self.small_field("MPN", &self.in_inv_mpn))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap(px(8.0))
                                .child(div().flex_1().child(self.small_field("Notes", &self.in_inv_notes)))
                                .child(self.action_btn("inv-save-btn", l.pick("保存", "Save"), true, |this, _, cx| {
                                    this.save_inventory_form(cx);
                                }, cx))
                                .child(self.action_btn("inv-cancel-btn", l.pick("キャンセル", "Cancel"), false, |this, _, cx| {
                                    this.inv_form_open = false;
                                    this.inv_editing_id = None;
                                    cx.notify();
                                }, cx)),
                        ),
                )
            })
            // Inventory Table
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
                            .px(px(10.0))
                            .py(px(7.0))
                            .bg(t.bar_bg)
                            .border_b_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(t.text_muted)
                            .child(div().w(px(160.0)).child(l.pick("部品名", "Part Name")))
                            .child(div().w(px(90.0)).child("Value"))
                            .child(div().w(px(70.0)).child("Pkg"))
                            .child(div().w(px(124.0)).child(l.pick("在庫数", "Stock")))
                            .child(div().w(px(96.0)).child("JPY / USD"))
                            .child(div().w(px(128.0)).child("LCSC / Akizuki"))
                            .child(div().flex_1().child(l.pick("操作", "Actions"))),
                    )
                    .children(indices.into_iter().map(|i| {
                        let p = self.inventory.parts[i].clone();
                        let pid = p.id;
                        let p_for_edit = p.clone();
                        let price_str = format!(
                            "{} / {}",
                            p.unit_price_jpy.map(|v| format!("¥{v:.0}")).unwrap_or_else(|| "-".into()),
                            p.unit_price_usd.map(|v| format!("${v:.3}")).unwrap_or_else(|| "-".into()),
                        );
                        let code_str = format!(
                            "{} / {}",
                            if p.lcsc_part.is_empty() { "-" } else { &p.lcsc_part },
                            if p.akizuki_code.is_empty() { "-" } else { &p.akizuki_code },
                        );

                        div()
                            .id(("inv-row", pid as usize))
                            .px(px(10.0))
                            .py(px(6.0))
                            .border_b_1()
                            .border_color(t.border)
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(11.5))
                            .child(div().w(px(160.0)).truncate().font_weight(gpui::FontWeight::MEDIUM).text_color(t.text_primary).child(p.name))
                            .child(div().w(px(90.0)).truncate().text_color(t.accent).child(p.value))
                            .child(div().w(px(70.0)).truncate().text_color(t.text_muted).child(p.footprint))
                            .child(
                                div()
                                    .w(px(124.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(self.tiny_qty_btn(("inv-dec", pid as usize), "-1", move |this, cx| {
                                        this.inventory.adjust_stock(pid, -1);
                                        this.persist_inventory(cx);
                                        cx.notify();
                                    }, cx))
                                    .child(
                                        div()
                                            .w(px(34.0))
                                            .text_center()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(if p.stock_qty <= 3 { t.warning } else { t.text_primary })
                                            .child(p.stock_qty.to_string()),
                                    )
                                    .child(self.tiny_qty_btn(("inv-inc", pid as usize), "+1", move |this, cx| {
                                        this.inventory.adjust_stock(pid, 1);
                                        this.persist_inventory(cx);
                                        cx.notify();
                                    }, cx))
                                    .child(self.tiny_qty_btn(("inv-inc10", pid as usize), "+10", move |this, cx| {
                                        this.inventory.adjust_stock(pid, 10);
                                        this.persist_inventory(cx);
                                        cx.notify();
                                    }, cx)),
                            )
                            .child(div().w(px(96.0)).truncate().text_color(t.text_secondary).child(price_str))
                            .child(div().w(px(128.0)).truncate().text_color(t.text_secondary).child(code_str))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(self.tiny_qty_btn(("inv-edit", pid as usize), l.pick("編集", "Edit"), move |this, cx| {
                                        this.begin_edit_part(Some(&p_for_edit), cx);
                                    }, cx))
                                    .child(self.tiny_qty_btn(("inv-del", pid as usize), l.pick("削除", "Del"), move |this, cx| {
                                        this.inventory.delete_part(pid);
                                        this.persist_inventory(cx);
                                        cx.notify();
                                    }, cx)),
                            )
                    })),
            )
    }

    fn small_field(&self, label: &str, input: &gpui::Entity<crate::ui::text_input::TextInput>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(self.theme.text_muted)
                    .child(label.to_string()),
            )
            .child(input.clone())
    }

    fn tiny_qty_btn(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &str,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme;
        let lbl = label.to_string();
        div()
            .id(id)
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(t.bar_bg)
            .border_1()
            .border_color(t.border_subtle)
            .text_size(px(10.0))
            .text_color(t.text_secondary)
            .cursor(CursorStyle::PointingHand)
            .hover(|s| s.bg(t.accent_soft).text_color(t.accent))
            .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
            .child(lbl)
    }
}
