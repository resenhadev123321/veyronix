use crate::icons::{IconId, LetsIconSet};
use crate::session::{IncomingDecision, SharedAppState, UiCommand};
use crate::updater::{self, UpdateState};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use veyronix_platform::current_platform_name;
use veyronix_proto::{AccessLevel, MouseBtn, RemoteInputEvent};

const LOGO_LIGHT_PNG: &[u8] = include_bytes!("../assets/logo_light.png");
const LOGO_WATERMARK_PNG: &[u8] = include_bytes!("../assets/logo_watermark.png");
const BG_MINIMAL_PNG: &[u8] = include_bytes!("../assets/bg_minimal.png");
const SECURITY_SHIELD_PNG: &[u8] = include_bytes!("../assets/security_shield.png");

const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");

const BG_SIDEBAR: Color32 = Color32::from_rgb(11, 14, 20);
const BG_MAIN: Color32 = Color32::from_rgb(13, 16, 23);
const BG_CARD: Color32 = Color32::from_rgb(18, 22, 31);
const BG_CARD_INNER: Color32 = Color32::from_rgb(23, 28, 40);
const BG_INPUT: Color32 = Color32::from_rgb(14, 18, 26);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(31, 38, 54);
const BORDER_INPUT: Color32 = Color32::from_rgb(39, 48, 68);
const ACCENT_BLUE: Color32 = Color32::from_rgb(46, 116, 255);
const ACCENT_BLUE_HOVER: Color32 = Color32::from_rgb(66, 134, 255);
const ACCENT_BLUE_TEXT: Color32 = Color32::from_rgb(78, 145, 255);
const NAV_ACTIVE_BG: Color32 = Color32::from_rgb(22, 35, 62);
const NAV_HOVER_BG: Color32 = Color32::from_rgb(18, 24, 36);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 245, 250);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 158, 178);
const TEXT_MUTED: Color32 = Color32::from_rgb(98, 109, 130);
const STATUS_ONLINE: Color32 = Color32::from_rgb(34, 197, 94);
const STATUS_OFFLINE: Color32 = Color32::from_rgb(107, 114, 128);
const DANGER_RED: Color32 = Color32::from_rgb(239, 68, 68);
const DANGER_DARK: Color32 = Color32::from_rgb(200, 42, 52);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Inicio,
    Recentes,
    Contatos,
    Configuracoes,
    Sobre,
}

pub struct VeyronixApp {
    state: Arc<Mutex<SharedAppState>>,
    tx: mpsc::UnboundedSender<UiCommand>,
    active_tab: NavTab,
    tab_switch_id: u64,
    icons: LetsIconSet,
    logo_light: Option<egui::TextureHandle>,
    logo_watermark: Option<egui::TextureHandle>,
    bg_minimal: Option<egui::TextureHandle>,
    security_shield: Option<egui::TextureHandle>,
    remote_texture: Option<egui::TextureHandle>,

    connect_input: String,
    connect_password: String,
    show_password_input: bool,
    reveal_connect_pw: bool,
    copied_id_until: Option<std::time::Instant>,

    show_security_modal: bool,
    last_seen_request_id: u64,

    recent_search: String,

    contact_search: String,
    new_contact_name: String,
    new_contact_target: String,
    new_contact_tag: String,
    new_contact_notes: String,
    new_contact_auto_accept: bool,
    show_add_contact: bool,

    settings_device_name: String,
    settings_port: String,
    settings_relay: String,
    settings_unattended_pw: String,
    reveal_settings_pw: bool,
    settings_saved_feedback: Option<String>,
    send_file_path: String,
    show_send_file_bar: bool,
    remote_zoom: f32,
    remote_fullscreen: bool,
    remote_mouse_down: [bool; 3],
    update_state: Arc<Mutex<UpdateState>>,
    shots: Option<crate::shot::Shots>,
}

impl VeyronixApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        state: Arc<Mutex<SharedAppState>>,
        tx: mpsc::UnboundedSender<UiCommand>,
    ) -> Self {
        install_inter_fonts(&cc.egui_ctx);

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_MAIN;
        visuals.window_fill = BG_CARD;
        visuals.extreme_bg_color = BG_INPUT;
        visuals.widgets.noninteractive.bg_fill = BG_CARD;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        visuals.widgets.inactive.bg_fill = BG_CARD_INNER;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(30, 38, 56);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_BLUE);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
        visuals.widgets.active.bg_fill = ACCENT_BLUE;
        visuals.widgets.active.corner_radius = CornerRadius::same(8);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(46, 116, 255, 90);
        visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_BLUE);
        cc.egui_ctx.set_visuals(visuals);

        let icons = LetsIconSet::load(&cc.egui_ctx);
        let logo_light = load_png_texture(&cc.egui_ctx, "veyronix_logo_light", LOGO_LIGHT_PNG);
        let logo_watermark =
            load_png_texture(&cc.egui_ctx, "veyronix_logo_watermark", LOGO_WATERMARK_PNG);
        let bg_minimal = load_png_texture(&cc.egui_ctx, "veyronix_bg_minimal", BG_MINIMAL_PNG);
        let security_shield =
            load_png_texture(&cc.egui_ctx, "veyronix_security_shield", SECURITY_SHIELD_PNG);

        let (dev_name, port, relay) = {
            let s = state.lock().unwrap();
            (
                s.persisted.settings.device_name.clone(),
                s.persisted.settings.listen_port.to_string(),
                s.persisted.settings.relay_server.clone(),
            )
        };

        Self {
            state,
            tx,
            active_tab: NavTab::Inicio,
            tab_switch_id: 0,
            icons,
            logo_light,
            logo_watermark,
            bg_minimal,
            security_shield,
            remote_texture: None,
            connect_input: String::new(),
            connect_password: String::new(),
            show_password_input: false,
            reveal_connect_pw: false,
            copied_id_until: None,
            show_security_modal: false,
            last_seen_request_id: 0,
            recent_search: String::new(),
            contact_search: String::new(),
            new_contact_name: String::new(),
            new_contact_target: String::new(),
            new_contact_tag: String::new(),
            new_contact_notes: String::new(),
            new_contact_auto_accept: false,
            show_add_contact: false,
            settings_device_name: dev_name,
            settings_port: port,
            settings_relay: relay,
            settings_unattended_pw: String::new(),
            reveal_settings_pw: false,
            settings_saved_feedback: None,
            send_file_path: String::new(),
            show_send_file_bar: false,
            remote_zoom: 1.0,
            remote_fullscreen: false,
            remote_mouse_down: [false; 3],
            update_state: {
                let slot = Arc::new(Mutex::new(UpdateState::Idle));
                if std::env::var("VEYRONIX_SHOT_DIR").is_err()
                    && std::env::var("VEYRONIX_DEMO").is_err()
                {
                    updater::spawn_check_updates(slot.clone(), true);
                }
                slot
            },
            shots: crate::shot::Shots::from_env(),
        }
    }

    fn switch_tab(&mut self, tab: NavTab) {
        if self.active_tab != tab {
            self.active_tab = tab;
            self.tab_switch_id = self.tab_switch_id.wrapping_add(1);
        }
    }

    fn trigger_connect(&mut self, target: String) {
        let trimmed = target.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let pw = if self.connect_password.is_empty() {
            None
        } else {
            Some(self.connect_password.clone())
        };
        let _ = self.tx.send(UiCommand::Connect {
            target: trimmed,
            password: pw,
        });
    }

    fn paint_custom_titlebar_and_resize(&mut self, ctx: &egui::Context) {
        let top_rect = ctx.screen_rect();
        let bar_h = 34.0_f32;
        let bar_rect = Rect::from_min_size(top_rect.min, Vec2::new(top_rect.width(), bar_h));

        // Window controls (Minimize, Maximize, Close)
        egui::Area::new(egui::Id::new("veyronix_window_controls"))
            .fixed_pos(Pos2::new(top_rect.right() - 126.0, top_rect.top() + 5.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                    if window_ctrl_button(ui, WinCtrl::Minimize).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    if window_ctrl_button(ui, WinCtrl::Maximize(is_max)).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                    }
                    if window_ctrl_button(ui, WinCtrl::Close).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });

        // Drag strip
        let drag_rect = Rect::from_min_max(
            Pos2::new(bar_rect.left() + 226.0, bar_rect.top()),
            Pos2::new(
                (bar_rect.right() - 135.0).max(bar_rect.left() + 226.0),
                bar_rect.bottom(),
            ),
        );
        egui::Area::new(egui::Id::new("veyronix_drag_strip"))
            .fixed_pos(drag_rect.min)
            .order(egui::Order::Background)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(drag_rect, Sense::drag());
                if resp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
            });

        // Bottom-right resize grip for frameless window
        let grip = Rect::from_min_size(
            Pos2::new(top_rect.right() - 14.0, top_rect.bottom() - 14.0),
            Vec2::new(14.0, 14.0),
        );
        egui::Area::new(egui::Id::new("veyronix_resize_se"))
            .fixed_pos(grip.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(grip, Sense::drag());
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeSouthEast);
                }
                if resp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                        egui::ResizeDirection::SouthEast,
                    ));
                }
            });
    }

    fn render_sidebar(&mut self, ctx: &egui::Context, online: bool, formatted_id: &str, pulse: f32) {
        let mut next_tab: Option<NavTab> = None;
        egui::SidePanel::left("veyronix_sidebar")
            .resizable(false)
            .exact_width(226.0)
            .frame(
                egui::Frame::NONE
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(24, 29, 41)))
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(ctx, |ui| {
                ui.add_space(18.0);
                let brand_resp = ui
                    .horizontal(|ui| {
                        ui.add_space(16.0);
                        if let Some(tex) = &self.logo_light {
                            ui.add(egui::Image::new((tex.id(), Vec2::new(42.0, 42.0))));
                        }
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new("Veyronix")
                                    .size(19.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Conecte. Controle. Faça mais.")
                                    .size(9.5)
                                    .color(TEXT_MUTED),
                            );
                        });
                    })
                    .response
                    .interact(Sense::drag());
                if brand_resp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.add_space(26.0);

                let items = [
                    (NavTab::Inicio, "Início"),
                    (NavTab::Recentes, "Conexões Recentes"),
                    (NavTab::Contatos, "Contatos"),
                    (NavTab::Configuracoes, "Configurações"),
                    (NavTab::Sobre, "Sobre"),
                ];

                for (tab, label) in items {
                    let active = self.active_tab == tab;
                    if sidebar_nav_item(ctx, ui, &self.icons, tab, label, active) {
                        next_tab = Some(tab);
                    }
                    ui.add_space(4.0);
                }

                // Fixed non-overlapping bottom footer in sidebar
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.vertical(|ui| {
                        let copied = self
                            .copied_id_until
                            .is_some_and(|t| t > std::time::Instant::now());
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            let id_btn = egui::Frame::NONE
                                .fill(BG_CARD)
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if copied { STATUS_ONLINE } else { BORDER_SUBTLE },
                                ))
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(178.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 3.0;
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("SEU ID").size(9.5).color(TEXT_MUTED),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    let hint =
                                                        if copied { "Copiado!" } else { "Copiar" };
                                                    let col = if copied {
                                                        STATUS_ONLINE
                                                    } else {
                                                        ACCENT_BLUE_TEXT
                                                    };
                                                    ui.label(RichText::new(hint).size(9.5).color(col));
                                                    self.icons.ui_icon(ui, IconId::Copy, 12.0, col);
                                                },
                                            );
                                        });
                                        ui.label(
                                            RichText::new(formatted_id)
                                                .size(15.0)
                                                .strong()
                                                .color(TEXT_PRIMARY),
                                        );
                                    });
                                })
                                .response
                                .interact(Sense::click());
                            if id_btn.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if id_btn.clicked() {
                                ctx.copy_text(formatted_id.replace(' ', ""));
                                self.copied_id_until = Some(
                                    std::time::Instant::now() + std::time::Duration::from_secs(2),
                                );
                            }
                        });

                        ui.add_space(12.0);

                        // Online / Ready block at the very bottom (matches mockup!)
                        ui.horizontal(|ui| {
                            ui.add_space(18.0);
                            let (dot_col, title_txt, sub_txt) = if online {
                                (STATUS_ONLINE, "Online", "Pronto para conectar")
                            } else {
                                (
                                    Color32::from_rgb(245, 158, 11),
                                    "Offline",
                                    "Porta indisponível",
                                )
                            };
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::new(16.0, 28.0), Sense::hover());
                            let dot_c = Pos2::new(dot_rect.center().x, dot_rect.top() + 10.0);
                            if online {
                                let halo_a = (45.0 * (1.0 - pulse)) as u8;
                                ui.painter().circle_filled(
                                    dot_c,
                                    4.5 + 4.0 * pulse,
                                    Color32::from_rgba_unmultiplied(34, 197, 94, halo_a),
                                );
                            }
                            ui.painter().circle_filled(dot_c, 4.5, dot_col);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(title_txt)
                                        .size(13.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.label(RichText::new(sub_txt).size(10.5).color(TEXT_MUTED));
                            });
                        });

                        ui.add_space(14.0);
                    });
                });
            });

        if let Some(t) = next_tab {
            self.switch_tab(t);
        }
    }

    fn render_home_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pulse: f32) {
        let panel_rect = ui.max_rect();

        if let Some(wm) = &self.logo_watermark {
            let wm_size = Vec2::new(290.0, 290.0);
            let wm_pos = Pos2::new(panel_rect.right() - wm_size.x - 16.0, panel_rect.top() + 8.0);
            let wm_rect = Rect::from_min_size(wm_pos, wm_size);
            ui.painter().image(
                wm.id(),
                wm_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        let gear_pos = Pos2::new(panel_rect.right() - 46.0, panel_rect.top() + 38.0);
        let gear_rect = Rect::from_min_size(gear_pos, Vec2::new(28.0, 28.0));
        let gear_resp = ui.interact(gear_rect, egui::Id::new("top_right_gear"), Sense::click());
        let gear_col = if gear_resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        self.icons
            .paint(ui.painter(), IconId::Setting, gear_rect.shrink(3.0), gear_col);
        if gear_resp.clicked() {
            self.switch_tab(NavTab::Configuracoes);
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(26.0);
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                let content_w = (panel_rect.width() - 60.0).max(520.0);
                ui.vertical(|ui| {
                    ui.set_width(content_w);

                    ui.label(
                        RichText::new("Acesso remoto")
                            .size(32.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            RichText::new("de forma")
                                .size(32.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("simples.")
                                .size(32.0)
                                .strong()
                                .color(ACCENT_BLUE_TEXT),
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Conecte-se a outros dispositivos ou permita\nque alguém acesse o seu, com segurança.",
                        )
                        .size(13.5)
                        .color(TEXT_SECONDARY),
                    );

                    ui.add_space(18.0);

                    // PRIMARY ACTION CARD
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(12.0)
                        .inner_margin(egui::Margin::same(20))
                        .show(ui, |ui| {
                            ui.set_width((content_w - 40.0).max(300.0));
                            ui.horizontal(|ui| {
                                let (icon_box, _) =
                                    ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::hover());
                                ui.painter().rect(
                                    icon_box,
                                    10.0,
                                    BG_CARD_INNER,
                                    Stroke::new(1.0_f32, Color32::from_rgb(38, 46, 66)),
                                    egui::StrokeKind::Inside,
                                );
                                self.icons.paint(
                                    ui.painter(),
                                    IconId::Desktop,
                                    icon_box.shrink(12.0),
                                    TEXT_PRIMARY,
                                );

                                ui.add_space(14.0);

                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Conectar a outro dispositivo")
                                            .size(16.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(
                                            "Digite o ID do dispositivo que deseja acessar:",
                                        )
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                    );
                                    ui.add_space(12.0);

                                    ui.horizontal(|ui| {
                                        let input_w = (ui.available_width() - 146.0).max(200.0);
                                        let input_resp = egui::Frame::NONE
                                            .fill(BG_INPUT)
                                            .stroke(Stroke::new(1.0_f32, BORDER_INPUT))
                                            .corner_radius(8.0)
                                            .inner_margin(egui::Margin::symmetric(12, 9))
                                            .show(ui, |ui| {
                                                ui.add_sized(
                                                    Vec2::new(input_w - 24.0, 22.0),
                                                    egui::TextEdit::singleline(
                                                        &mut self.connect_input,
                                                    )
                                                    .frame(false)
                                                    .hint_text(
                                                        RichText::new("Digite o ID ou IP:porta...")
                                                            .color(TEXT_MUTED),
                                                    ),
                                                )
                                            })
                                            .inner;

                                        if input_resp.lost_focus()
                                            && ctx.input(|i| i.key_pressed(egui::Key::Enter))
                                        {
                                            let tgt = self.connect_input.clone();
                                            self.trigger_connect(tgt);
                                        }

                                        ui.add_space(10.0);

                                        let connecting_tgt = self
                                            .state
                                            .lock()
                                            .unwrap()
                                            .connecting_target
                                            .clone();
                                        if connecting_tgt.is_some() {
                                            if icon_action_button(
                                                ui,
                                                &self.icons,
                                                IconId::Close,
                                                "Cancelar",
                                                DANGER_DARK,
                                                DANGER_RED,
                                                Vec2::new(132.0, 40.0),
                                            ) {
                                                let _ = self.tx.send(UiCommand::Disconnect);
                                            }
                                        } else if primary_connect_button(
                                            ui,
                                            &self.icons,
                                            "Conectar",
                                            Vec2::new(132.0, 40.0),
                                        ) {
                                            let tgt = self.connect_input.clone();
                                            self.trigger_connect(tgt);
                                        }
                                    });

                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(if self.show_password_input {
                                                        "Ocultar senha"
                                                    } else {
                                                        "+ Usar senha de acesso"
                                                    })
                                                    .size(11.0)
                                                    .color(TEXT_MUTED),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            self.show_password_input = !self.show_password_input;
                                        }
                                        if self.show_password_input {
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.connect_password,
                                                )
                                                .password(!self.reveal_connect_pw)
                                                .hint_text("Senha do host remoto")
                                                .desired_width(170.0),
                                            );
                                            let eye_ic = if self.reveal_connect_pw {
                                                IconId::EyeOff
                                            } else {
                                                IconId::Eye
                                            };
                                            let (er, eresp) = ui.allocate_exact_size(
                                                Vec2::new(22.0, 22.0),
                                                Sense::click(),
                                            );
                                            self.icons.paint(
                                                ui.painter(),
                                                eye_ic,
                                                er.shrink(2.0),
                                                TEXT_SECONDARY,
                                            );
                                            if eresp.clicked() {
                                                self.reveal_connect_pw = !self.reveal_connect_pw;
                                            }
                                        }
                                    });
                                });
                            });
                        });

                    ui.add_space(18.0);

                    let (recents, lan_peers, status_msg) = {
                        let s = self.state.lock().unwrap();
                        (
                            s.recents().to_vec(),
                            s.discovered_peers.clone(),
                            s.status_message.clone(),
                        )
                    };

                    struct PreviewRow {
                        label: String,
                        target: String,
                        veyronix_id: Option<String>,
                        platform: String,
                        online: bool,
                    }
                    let mut rows: Vec<PreviewRow> = Vec::new();
                    for r in recents.iter().take(3) {
                        let online = self
                            .state
                            .lock()
                            .unwrap()
                            .is_peer_online(&r.target, r.veyronix_id.as_deref());
                        rows.push(PreviewRow {
                            label: r.label.clone(),
                            target: r.target.clone(),
                            veyronix_id: r.veyronix_id.clone(),
                            platform: r.platform.clone(),
                            online,
                        });
                    }
                    for p in &lan_peers {
                        if rows.len() >= 3 {
                            break;
                        }
                        if !rows
                            .iter()
                            .any(|r| r.veyronix_id.as_deref() == Some(&p.veyronix_id))
                        {
                            rows.push(PreviewRow {
                                label: p.device_name.clone(),
                                target: p.addr.to_string(),
                                veyronix_id: Some(p.veyronix_id.clone()),
                                platform: p.platform.clone(),
                                online: true,
                            });
                        }
                    }

                    // Clean 2-column grid so both bottom cards align side-by-side cleanly!
                    let col_gap = 16.0_f32;
                    let col_w = ((content_w - col_gap) * 0.5).max(240.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = col_gap;

                        // LEFT CARD: Conexões Recentes
                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(12.0)
                            .inner_margin(egui::Margin::same(18))
                            .show(ui, |ui| {
                                let inner_w = (col_w - 36.0).max(200.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(196.0);
                                ui.vertical(|ui| {
                                    // Header row
                                    ui.allocate_ui(Vec2::new(inner_w, 22.0), |ui| {
                                    ui.horizontal(|ui| {
                                        self.icons.ui_icon(ui, IconId::Time, 18.0, TEXT_SECONDARY);
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Conexões Recentes")
                                                .size(14.5)
                                                .strong()
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let (ar, aresp) = ui.allocate_exact_size(
                                                    Vec2::new(14.0, 14.0),
                                                    Sense::click(),
                                                );
                                                self.icons.paint(
                                                    ui.painter(),
                                                    IconId::ArrowRight,
                                                    ar,
                                                    ACCENT_BLUE_TEXT,
                                                );
                                                if blue_link_button(ui, "Ver todas") || aresp.clicked() {
                                                    self.switch_tab(NavTab::Recentes);
                                                }
                                            },
                                        );
                                    });
                                });

                                ui.add_space(12.0);

                                if rows.is_empty() {
                                    ui.add_space(26.0);
                                    ui.label(
                                        RichText::new("Nenhuma conexão recente ainda.")
                                            .size(12.5)
                                            .color(TEXT_SECONDARY),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(
                                            "Dispositivos conectados ou descobertos na LAN (UDP 6568) aparecerão aqui.",
                                        )
                                        .size(11.5)
                                        .color(TEXT_MUTED),
                                    );
                                } else {
                                    let mut connect_to: Option<String> = None;
                                    let mut save_contact: Option<(String, String)> = None;
                                    let mut remove_recent: Option<String> = None;

                                    for (idx, row) in rows.iter().enumerate() {
                                        let dev_icon = if row.platform.contains("android") {
                                            IconId::Mobile
                                        } else {
                                            IconId::Desktop
                                        };
                                        let row_id = egui::Id::new(("recent_row_menu", idx));
                                        let text_w = (inner_w - 76.0).max(110.0);

                                        ui.allocate_ui(Vec2::new(inner_w, 40.0), |ui| {
                                            ui.horizontal(|ui| {
                                                // Device icon badge
                                                let (mb, _) = ui.allocate_exact_size(
                                                    Vec2::new(34.0, 34.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect(
                                                    mb,
                                                    7.0,
                                                    BG_CARD_INNER,
                                                    Stroke::new(1.0_f32, BORDER_SUBTLE),
                                                    egui::StrokeKind::Inside,
                                                );
                                                self.icons.paint(
                                                    ui.painter(),
                                                    dev_icon,
                                                    mb.shrink(7.0),
                                                    TEXT_SECONDARY,
                                                );

                                                ui.add_space(6.0);

                                                // Explicit-width text column so names NEVER wrap vertically and right-edge menu stays aligned!
                                                let info_resp = ui
                                                    .allocate_ui(Vec2::new(text_w, 34.0), |ui| {
                                                        ui.set_min_width(text_w);
                                                        ui.set_max_width(text_w);
                                                        ui.vertical(|ui| {
                                                            ui.spacing_mut().item_spacing.y = 1.0;
                                                            ui.add(
                                                                egui::Label::new(
                                                                    RichText::new(&row.label)
                                                                        .size(13.0)
                                                                        .strong()
                                                                        .color(TEXT_PRIMARY),
                                                                )
                                                                .truncate(),
                                                            );
                                                            ui.horizontal(|ui| {
                                                                let (dr, _) = ui.allocate_exact_size(
                                                                    Vec2::new(8.0, 12.0),
                                                                    Sense::hover(),
                                                                );
                                                                let col = if row.online {
                                                                    STATUS_ONLINE
                                                                } else {
                                                                    STATUS_OFFLINE
                                                                };
                                                                ui.painter().circle_filled(
                                                                    dr.center(),
                                                                    3.0,
                                                                    col,
                                                                );
                                                                ui.label(
                                                                    RichText::new(if row.online {
                                                                        "Online"
                                                                    } else {
                                                                        "Offline"
                                                                    })
                                                                    .size(11.0)
                                                                    .color(col),
                                                                );
                                                            });
                                                        });
                                                    })
                                                    .response
                                                    .interact(Sense::click());
                                                if info_resp.hovered() {
                                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                                }
                                                if info_resp.clicked() {
                                                    connect_to = Some(row.target.clone());
                                                }

                                                // Three-dots menu button (opens popup on click!)
                                                let (mr, mresp) = ui.allocate_exact_size(
                                                    Vec2::new(26.0, 26.0),
                                                    Sense::click(),
                                                );
                                                let mcol = if mresp.hovered() {
                                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                                    ui.painter().rect_filled(mr, 6.0, NAV_HOVER_BG);
                                                    TEXT_PRIMARY
                                                } else {
                                                    TEXT_MUTED
                                                };
                                                self.icons.paint(
                                                    ui.painter(),
                                                    IconId::More,
                                                    mr.shrink(4.0),
                                                    mcol,
                                                );
                                                if mresp.clicked() {
                                                    ui.memory_mut(|m| m.toggle_popup(row_id));
                                                }
                                                egui::popup_below_widget(
                                                    ui,
                                                    row_id,
                                                    &mresp,
                                                    egui::popup::PopupCloseBehavior::CloseOnClickOutside,
                                                    |ui| {
                                                        ui.set_min_width(155.0);
                                                        if ui.button("Conectar").clicked() {
                                                            connect_to = Some(row.target.clone());
                                                            ui.memory_mut(|m| m.close_popup());
                                                        }
                                                        if ui.button("Salvar nos Contatos").clicked() {
                                                            save_contact = Some((
                                                                row.label.clone(),
                                                                row.target.clone(),
                                                            ));
                                                            ui.memory_mut(|m| m.close_popup());
                                                        }
                                                        if ui
                                                            .button(
                                                                RichText::new("Remover")
                                                                    .color(DANGER_RED),
                                                            )
                                                            .clicked()
                                                        {
                                                            remove_recent =
                                                                Some(row.target.clone());
                                                            ui.memory_mut(|m| m.close_popup());
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                        if idx + 1 < rows.len() {
                                            ui.add_space(6.0);
                                        }
                                    }

                                    if let Some(t) = connect_to {
                                        self.trigger_connect(t);
                                    }
                                    if let Some((n, t)) = save_contact {
                                        self.state.lock().unwrap().persisted.add_contact(
                                            n,
                                            t,
                                            "Recente".into(),
                                            String::new(),
                                            false,
                                        );
                                    }
                                    if let Some(t) = remove_recent {
                                        self.state.lock().unwrap().persisted.remove_recent(&t);
                                    }
                                }
                                });
                            });

                        // RIGHT CARD: Segurança em primeiro lugar
                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(12.0)
                            .inner_margin(egui::Margin::same(18))
                            .show(ui, |ui| {
                                let inner_w = (col_w - 36.0).max(200.0);
                                ui.set_width(inner_w);
                                ui.set_min_height(196.0);
                                ui.vertical(|ui| {

                                let card_rect = ui.max_rect();
                                let shield_rect = Rect::from_min_size(
                                    Pos2::new(
                                        card_rect.right() - 112.0,
                                        card_rect.center().y - 52.0,
                                    ),
                                    Vec2::new(104.0, 104.0),
                                );
                                if let Some(sh_tex) = &self.security_shield {
                                    ui.painter().image(
                                        sh_tex.id(),
                                        shield_rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                } else {
                                    self.icons
                                        .paint_security_emblem(ui.painter(), shield_rect, pulse);
                                }

                                ui.horizontal(|ui| {
                                    self.icons.ui_icon(
                                        ui,
                                        IconId::ShieldFill,
                                        19.0,
                                        ACCENT_BLUE_TEXT,
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Segurança em primeiro lugar")
                                            .size(14.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                });

                                ui.add_space(10.0);
                                ui.allocate_ui(Vec2::new((inner_w - 104.0).max(130.0), 92.0), |ui| {
                                    ui.label(
                                        RichText::new(
                                            "Suas conexões são protegidas com criptografia de ponta a ponta.",
                                        )
                                        .size(12.5)
                                        .color(TEXT_SECONDARY),
                                    );
                                });

                                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                                    ui.horizontal(|ui| {
                                        if blue_link_button(ui, "Saiba mais") {
                                            self.show_security_modal = true;
                                        }
                                        let (ar, aresp) = ui.allocate_exact_size(
                                            Vec2::new(14.0, 14.0),
                                            Sense::click(),
                                        );
                                        self.icons.paint(
                                            ui.painter(),
                                            IconId::ArrowRight,
                                            ar,
                                            ACCENT_BLUE_TEXT,
                                        );
                                        if aresp.clicked() {
                                            self.show_security_modal = true;
                                        }
                                    });
                                });
                                });
                            });
                    });

                    ui.add_space(10.0);
                    ui.label(RichText::new(status_msg).size(11.5).color(TEXT_MUTED));
                    ui.add_space(16.0);
                });
            });
        });
    }

    fn render_recents_tab(&mut self, ui: &mut egui::Ui) {
        let (recents, lan_peers) = {
            let s = self.state.lock().unwrap();
            (s.recents().to_vec(), s.discovered_peers.clone())
        };

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(42.0);
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 30.0).max(480.0));
                    ui.horizontal(|ui| {
                        self.icons.ui_icon(ui, IconId::Time, 26.0, ACCENT_BLUE_TEXT);
                        ui.label(
                            RichText::new("Conexões Recentes")
                                .size(26.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                    });
                    ui.label(
                        RichText::new("Histórico de sessões e dispositivos descobertos na rede local.")
                            .size(13.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(16.0);

                    search_box(ui, &self.icons, &mut self.recent_search, "Filtrar por nome, ID ou endereço...");
                    ui.add_space(16.0);

                    let q = self.recent_search.to_lowercase();
                    let mut connect_to: Option<String> = None;
                    let mut remove_target: Option<String> = None;
                    let mut add_contact_req: Option<(String, String)> = None;

                    if !lan_peers.is_empty() {
                        ui.label(
                            RichText::new("DESCOBERTOS NA LAN (ONLINE)")
                                .size(11.0)
                                .strong()
                                .color(STATUS_ONLINE),
                        );
                        ui.add_space(8.0);
                        for p in &lan_peers {
                            if !q.is_empty()
                                && !p.device_name.to_lowercase().contains(&q)
                                && !p.veyronix_id.contains(&q)
                            {
                                continue;
                            }
                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .corner_radius(10.0)
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        self.icons.ui_icon(
                                            ui,
                                            if p.platform.contains("android") {
                                                IconId::Mobile
                                            } else {
                                                IconId::Desktop
                                            },
                                            24.0,
                                            STATUS_ONLINE,
                                        );
                                        ui.add_space(6.0);
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&p.device_name)
                                                    .size(14.0)
                                                    .strong()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "ID {} · {} · {}",
                                                    crate::session::format_veyronix_id(
                                                        &p.veyronix_id
                                                    ),
                                                    p.addr,
                                                    p.platform
                                                ))
                                                .size(11.5)
                                                .color(TEXT_SECONDARY),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if primary_connect_button(
                                                    ui,
                                                    &self.icons,
                                                    "Conectar",
                                                    Vec2::new(112.0, 32.0),
                                                ) {
                                                    connect_to = Some(p.addr.to_string());
                                                }
                                                if icon_action_button(
                                                    ui,
                                                    &self.icons,
                                                    IconId::UserAdd,
                                                    "Contato",
                                                    BG_CARD_INNER,
                                                    NAV_ACTIVE_BG,
                                                    Vec2::new(98.0, 32.0),
                                                ) {
                                                    add_contact_req = Some((
                                                        p.device_name.clone(),
                                                        p.addr.to_string(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                        ui.add_space(10.0);
                    }

                    ui.label(
                        RichText::new("HISTÓRICO SALVO")
                            .size(11.0)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.add_space(8.0);

                    let filtered: Vec<_> = recents
                        .iter()
                        .filter(|r| {
                            q.is_empty()
                                || r.label.to_lowercase().contains(&q)
                                || r.target.to_lowercase().contains(&q)
                                || r.veyronix_id.as_deref().unwrap_or("").contains(&q)
                        })
                        .collect();

                    if filtered.is_empty() {
                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(10.0)
                            .inner_margin(20.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Nenhum registro encontrado no histórico.")
                                        .color(TEXT_SECONDARY),
                                );
                            });
                    } else {
                        for r in filtered {
                            let online = self
                                .state
                                .lock()
                                .unwrap()
                                .is_peer_online(&r.target, r.veyronix_id.as_deref());
                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .corner_radius(10.0)
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        self.icons.ui_icon(
                                            ui,
                                            if r.platform.contains("android") {
                                                IconId::Mobile
                                            } else {
                                                IconId::Desktop
                                            },
                                            24.0,
                                            if online { STATUS_ONLINE } else { TEXT_SECONDARY },
                                        );
                                        ui.add_space(6.0);
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&r.label)
                                                    .size(14.0)
                                                    .strong()
                                                    .color(TEXT_PRIMARY),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {} · {}",
                                                    r.target,
                                                    r.platform,
                                                    if online { "Online" } else { "Offline" }
                                                ))
                                                .size(11.5)
                                                .color(if online {
                                                    STATUS_ONLINE
                                                } else {
                                                    TEXT_SECONDARY
                                                }),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_action_button(
                                                    ui,
                                                    &self.icons,
                                                    IconId::Trash,
                                                    "Remover",
                                                    Color32::from_rgb(45, 22, 28),
                                                    DANGER_DARK,
                                                    Vec2::new(98.0, 32.0),
                                                ) {
                                                    remove_target = Some(r.target.clone());
                                                }
                                                if icon_action_button(
                                                    ui,
                                                    &self.icons,
                                                    IconId::UserAdd,
                                                    "Contato",
                                                    BG_CARD_INNER,
                                                    NAV_ACTIVE_BG,
                                                    Vec2::new(98.0, 32.0),
                                                ) {
                                                    add_contact_req =
                                                        Some((r.label.clone(), r.target.clone()));
                                                }
                                                if primary_connect_button(
                                                    ui,
                                                    &self.icons,
                                                    "Conectar",
                                                    Vec2::new(112.0, 32.0),
                                                ) {
                                                    connect_to = Some(r.target.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                    }

                    if let Some(t) = connect_to {
                        self.trigger_connect(t);
                    }
                    if let Some(t) = remove_target {
                        self.state.lock().unwrap().persisted.remove_recent(&t);
                    }
                    if let Some((n, t)) = add_contact_req {
                        self.state.lock().unwrap().persisted.add_contact(
                            n,
                            t,
                            "Recente".into(),
                            String::new(),
                            false,
                        );
                    }
                });
            });
        });
    }

    fn render_contacts_tab(&mut self, ui: &mut egui::Ui) {
        let contacts = self.state.lock().unwrap().contacts().to_vec();

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(42.0);
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 30.0).max(480.0));

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                self.icons.ui_icon(ui, IconId::Group, 26.0, ACCENT_BLUE_TEXT);
                                ui.label(
                                    RichText::new("Contatos")
                                        .size(26.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                            });
                            ui.label(
                                RichText::new("Catálogo persistente de dispositivos confiáveis.")
                                    .size(13.0)
                                    .color(TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_action_button(
                                ui,
                                &self.icons,
                                if self.show_add_contact {
                                    IconId::Close
                                } else {
                                    IconId::Plus
                                },
                                if self.show_add_contact {
                                    "Fechar"
                                } else {
                                    "Novo Contato"
                                },
                                ACCENT_BLUE,
                                ACCENT_BLUE_HOVER,
                                Vec2::new(136.0, 36.0),
                            ) {
                                self.show_add_contact = !self.show_add_contact;
                            }
                        });
                    });

                    ui.add_space(14.0);

                    if self.show_add_contact {
                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, ACCENT_BLUE))
                            .corner_radius(12.0)
                            .inner_margin(16.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("Adicionar Contato")
                                        .size(15.0)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_contact_name)
                                            .hint_text("Nome (ex: PC-GAMER)")
                                            .desired_width(180.0),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_contact_target)
                                            .hint_text("ID ou IP:porta (ex: 192.168.1.20:7070)")
                                            .desired_width(240.0),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_contact_tag)
                                            .hint_text("Tag (ex: Trabalho)")
                                            .desired_width(120.0),
                                    );
                                });
                                ui.add_space(8.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_contact_notes)
                                        .hint_text("Observações (opcional)")
                                        .desired_width(555.0),
                                );
                                ui.add_space(6.0);
                                ui.checkbox(
                                    &mut self.new_contact_auto_accept,
                                    "Conectar sem pedir permissão (Acesso Normal, sem direitos de Adm)",
                                );
                                ui.add_space(10.0);
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Check,
                                    "Salvar Contato",
                                    ACCENT_BLUE,
                                    ACCENT_BLUE_HOVER,
                                    Vec2::new(146.0, 34.0),
                                ) && !self.new_contact_name.trim().is_empty()
                                    && !self.new_contact_target.trim().is_empty()
                                {
                                    self.state.lock().unwrap().persisted.add_contact(
                                        self.new_contact_name.trim().to_string(),
                                        self.new_contact_target.trim().to_string(),
                                        self.new_contact_tag.trim().to_string(),
                                        self.new_contact_notes.trim().to_string(),
                                        self.new_contact_auto_accept,
                                    );
                                    self.new_contact_name.clear();
                                    self.new_contact_target.clear();
                                    self.new_contact_tag.clear();
                                    self.new_contact_notes.clear();
                                    self.new_contact_auto_accept = false;
                                    self.show_add_contact = false;
                                }
                            });
                        ui.add_space(14.0);
                    }

                    search_box(ui, &self.icons, &mut self.contact_search, "Buscar contatos...");
                    ui.add_space(14.0);

                    let q = self.contact_search.to_lowercase();
                    let filtered: Vec<_> = contacts
                        .iter()
                        .filter(|c| {
                            q.is_empty()
                                || c.name.to_lowercase().contains(&q)
                                || c.target.to_lowercase().contains(&q)
                                || c.tag.to_lowercase().contains(&q)
                        })
                        .collect();

                    let mut connect_to: Option<String> = None;
                    let mut remove_id: Option<u64> = None;
                    let mut toggle_auto: Option<(u64, bool)> = None;

                    if filtered.is_empty() {
                        egui::Frame::NONE
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(10.0)
                            .inner_margin(20.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(
                                        "Nenhum contato salvo. Clique em \"Novo Contato\" para adicionar.",
                                    )
                                    .color(TEXT_SECONDARY),
                                );
                            });
                    } else {
                        for c in filtered {
                            let online = self
                                .state
                                .lock()
                                .unwrap()
                                .is_peer_online(&c.target, Some(&c.target));
                            egui::Frame::NONE
                                .fill(BG_CARD)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .corner_radius(10.0)
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        self.icons.ui_icon(
                                            ui,
                                            IconId::Desktop,
                                            24.0,
                                            if online { STATUS_ONLINE } else { TEXT_SECONDARY },
                                        );
                                        ui.add_space(6.0);
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(&c.name)
                                                        .size(14.5)
                                                        .strong()
                                                        .color(TEXT_PRIMARY),
                                                );
                                                if !c.tag.is_empty() {
                                                    ui.label(
                                                        RichText::new(format!("[{}]", c.tag))
                                                            .size(11.0)
                                                            .color(ACCENT_BLUE_TEXT),
                                                    );
                                                }
                                                if c.pinned_pubkey.is_some() {
                                                    self.icons.ui_icon(
                                                        ui,
                                                        IconId::ShieldFill,
                                                        13.0,
                                                        STATUS_ONLINE,
                                                    );
                                                    ui.label(
                                                        RichText::new("Chave fixada")
                                                            .size(10.5)
                                                            .color(STATUS_ONLINE),
                                                    );
                                                }
                                            });
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · {}",
                                                    c.target,
                                                    if online { "Online" } else { "Offline" }
                                                ))
                                                .size(11.5)
                                                .color(if online {
                                                    STATUS_ONLINE
                                                } else {
                                                    TEXT_SECONDARY
                                                }),
                                            );
                                            if !c.notes.is_empty() {
                                                ui.label(
                                                    RichText::new(&c.notes)
                                                        .size(11.0)
                                                        .color(TEXT_MUTED),
                                                );
                                            }
                                            let mut auto_flag = c.trusted_auto_accept;
                                            let auto_lbl = if c.trusted_auto_accept {
                                                "Acesso automático ativo (Normal · sem Adm)"
                                            } else {
                                                "Permitir conectar sem pedir permissão (sem Adm)"
                                            };
                                            let auto_col = if c.trusted_auto_accept {
                                                STATUS_ONLINE
                                            } else {
                                                TEXT_MUTED
                                            };
                                            if ui
                                                .checkbox(
                                                    &mut auto_flag,
                                                    RichText::new(auto_lbl)
                                                        .size(11.5)
                                                        .color(auto_col),
                                                )
                                                .changed()
                                            {
                                                toggle_auto = Some((c.id, auto_flag));
                                            }
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if icon_action_button(
                                                    ui,
                                                    &self.icons,
                                                    IconId::Trash,
                                                    "Excluir",
                                                    Color32::from_rgb(45, 22, 28),
                                                    DANGER_DARK,
                                                    Vec2::new(92.0, 32.0),
                                                ) {
                                                    remove_id = Some(c.id);
                                                }
                                                if primary_connect_button(
                                                    ui,
                                                    &self.icons,
                                                    "Conectar",
                                                    Vec2::new(112.0, 32.0),
                                                ) {
                                                    connect_to = Some(c.target.clone());
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                    }

                    if let Some(t) = connect_to {
                        self.trigger_connect(t);
                    }
                    if let Some(id) = remove_id {
                        self.state.lock().unwrap().persisted.remove_contact(id);
                    }
                    if let Some((id, en)) = toggle_auto {
                        self.state
                            .lock()
                            .unwrap()
                            .persisted
                            .set_contact_auto_accept(id, en);
                    }
                });
            });
        });
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (formatted_id, fingerprint, mut perms, has_pw, mut lan_disc) = {
            let s = self.state.lock().unwrap();
            (
                s.identity.formatted_id(),
                s.identity.fingerprint.clone(),
                s.permissions(),
                s.persisted.settings.unattended_hash.is_some(),
                s.persisted.settings.lan_discovery,
            )
        };

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(42.0);
            ui.horizontal(|ui| {
                ui.add_space(30.0);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 30.0).max(480.0));
                    ui.horizontal(|ui| {
                        self.icons.ui_icon(ui, IconId::Setting, 26.0, ACCENT_BLUE_TEXT);
                        ui.label(
                            RichText::new("Configurações")
                                .size(26.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                    });
                    ui.label(
                        RichText::new("Identidade, segurança, permissões de sessão e rede.")
                            .size(13.0)
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(18.0);

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(12.0)
                        .inner_margin(18.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Identidade deste dispositivo")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Seu ID Veyronix:").color(TEXT_SECONDARY));
                                ui.label(
                                    RichText::new(&formatted_id)
                                        .size(16.0)
                                        .strong()
                                        .color(ACCENT_BLUE_TEXT),
                                );
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Copy,
                                    "Copiar",
                                    BG_CARD_INNER,
                                    NAV_ACTIVE_BG,
                                    Vec2::new(88.0, 26.0),
                                ) {
                                    ctx.copy_text(formatted_id.replace(' ', ""));
                                }
                            });
                            ui.label(
                                RichText::new(format!("Fingerprint Ed25519: {fingerprint}"))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Nome do dispositivo:").color(TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.settings_device_name)
                                        .desired_width(240.0),
                                );
                            });
                        });

                    ui.add_space(14.0);

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(12.0)
                        .inner_margin(18.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Segurança e Permissões Padrão")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(10.0);

                            let mut changed = false;
                            changed |= perm_row(
                                ui,
                                &self.icons,
                                IconId::Desktop,
                                &mut perms.allow_control,
                                "Permitir controle de mouse e teclado",
                            );
                            changed |= perm_row(
                                ui,
                                &self.icons,
                                IconId::Sound,
                                &mut perms.allow_audio,
                                "Permitir ouvir som",
                            );
                            changed |= perm_row(
                                ui,
                                &self.icons,
                                IconId::Copy,
                                &mut perms.allow_clipboard,
                                "Permitir copiar e colar (Clipboard)",
                            );
                            changed |= perm_row(
                                ui,
                                &self.icons,
                                IconId::Widget,
                                &mut perms.allow_window_mgmt,
                                "Permitir abrir/fechar janelas",
                            );
                            changed |= perm_row(
                                ui,
                                &self.icons,
                                IconId::Folder,
                                &mut perms.allow_file_transfer,
                                "Permitir transferência de arquivos",
                            );
                            if changed {
                                self.state.lock().unwrap().set_permissions(perms);
                            }

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(if has_pw {
                                    "Acesso não supervisionado: Ativado (Argon2id)"
                                } else {
                                    "Acesso não supervisionado: Sem senha (exige aprovação no pop-up)"
                                })
                                .size(12.5)
                                .color(if has_pw { STATUS_ONLINE } else { TEXT_SECONDARY }),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.settings_unattended_pw)
                                        .password(!self.reveal_settings_pw)
                                        .hint_text("Nova senha de acesso...")
                                        .desired_width(210.0),
                                );
                                let eye_ic = if self.reveal_settings_pw {
                                    IconId::EyeOff
                                } else {
                                    IconId::Eye
                                };
                                let (er, eresp) =
                                    ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
                                self.icons
                                    .paint(ui.painter(), eye_ic, er.shrink(3.0), TEXT_SECONDARY);
                                if eresp.clicked() {
                                    self.reveal_settings_pw = !self.reveal_settings_pw;
                                }
                                if ui.button("Definir senha").clicked()
                                    && !self.settings_unattended_pw.is_empty()
                                {
                                    let pw = self.settings_unattended_pw.clone();
                                    if self
                                        .state
                                        .lock()
                                        .unwrap()
                                        .set_unattended_password(&pw)
                                        .is_ok()
                                    {
                                        self.settings_unattended_pw.clear();
                                        self.settings_saved_feedback =
                                            Some("Senha Argon2id atualizada.".into());
                                    }
                                }
                                if has_pw && ui.button("Remover senha").clicked() {
                                    let _ = self.state.lock().unwrap().set_unattended_password("");
                                    self.settings_saved_feedback = Some("Senha removida.".into());
                                }
                            });
                        });

                    ui.add_space(14.0);

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(12.0)
                        .inner_margin(18.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Rede e Transporte")
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Porta TCP local:").color(TEXT_SECONDARY));
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.settings_port)
                                        .desired_width(90.0),
                                );
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Servidor Relay (opcional):")
                                        .color(TEXT_SECONDARY),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.settings_relay)
                                        .hint_text("ex: relay.exemplo.com:7071")
                                        .desired_width(240.0),
                                );
                            });
                            ui.add_space(6.0);
                            ui.checkbox(
                                &mut lan_disc,
                                "Descoberta automática na rede local (UDP 6568)",
                            );

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Check,
                                    "Salvar",
                                    ACCENT_BLUE,
                                    ACCENT_BLUE_HOVER,
                                    Vec2::new(112.0, 34.0),
                                ) {
                                    let mut s = self.state.lock().unwrap();
                                    let prev_port = s.persisted.settings.listen_port;
                                    if !self.settings_device_name.trim().is_empty() {
                                        s.persisted.settings.device_name =
                                            self.settings_device_name.trim().to_string();
                                    }
                                    if let Ok(p) = self.settings_port.trim().parse::<u16>() {
                                        if p > 0 {
                                            s.persisted.settings.listen_port = p;
                                        }
                                    }
                                    s.persisted.settings.relay_server =
                                        self.settings_relay.trim().to_string();
                                    s.persisted.settings.lan_discovery = lan_disc;
                                    let port_changed =
                                        s.persisted.settings.listen_port != prev_port;
                                    s.persisted.save();
                                    self.settings_saved_feedback = Some(if port_changed {
                                        "Salvo! A nova porta TCP entra em vigor ao reiniciar o app."
                                            .into()
                                    } else {
                                        "Configurações salvas com sucesso.".into()
                                    });
                                }
                                if let Some(msg) = &self.settings_saved_feedback {
                                    ui.add_space(8.0);
                                    ui.label(RichText::new(msg).color(STATUS_ONLINE));
                                }
                            });
                        });
                });
            });
        });
    }

    fn render_about_tab(&mut self, ui: &mut egui::Ui) {
        let fingerprint = self.state.lock().unwrap().identity.fingerprint.clone();

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(46.0);
            ui.horizontal(|ui| {
                ui.add_space(34.0);
                ui.vertical(|ui| {
                    ui.set_max_width((ui.available_width() - 40.0).max(460.0));
                    ui.horizontal(|ui| {
                        if let Some(tex) = &self.logo_light {
                            ui.add(egui::Image::new((tex.id(), Vec2::new(72.0, 72.0))));
                        }
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Veyronix")
                                    .size(30.0)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Conecte. Controle. Faça mais.")
                                    .size(13.5)
                                    .color(ACCENT_BLUE_TEXT),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Versão 0.1.0 · MIT + No Capture License (MITNC-1.1) · {}",
                                    current_platform_name()
                                ))
                                .size(12.0)
                                .color(TEXT_MUTED),
                            );
                        });
                    });

                    ui.add_space(22.0);

                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(12.0)
                        .inner_margin(20.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Arquitetura, Segurança e Créditos")
                                    .size(15.5)
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.add_space(10.0);
                            for (k, v) in [
                                ("Autoria", "Assinado por resenhadev"),
                                ("Identidade", "Chave assimétrica Ed25519 + ID de 9 dígitos (BLAKE3)"),
                                ("Troca de chaves", "X25519 efêmero com assinatura Ed25519"),
                                ("Cifra de sessão", "ChaCha20-Poly1305 AEAD ponta a ponta"),
                                ("Autenticação", "Hash Argon2id para acesso não supervisionado"),
                                ("Vídeo & Delta", "XOR-delta + compressão LZ4 em Rust puro"),
                                ("Tipografia", "Inter v4.1 (SIL Open Font License)"),
                                ("Ícones", "Lets Icons (Free Icon Pack 1800+) por Leonid Tsvetkov · CC BY 4.0"),
                                ("Fingerprint local", fingerprint.as_str()),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{k}: "))
                                            .size(12.5)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(v).size(12.5).color(TEXT_SECONDARY),
                                    );
                                });
                                ui.add_space(4.0);
                            }

                            ui.add_space(12.0);
                            let upd = self.update_state.lock().unwrap().clone();
                            ui.horizontal(|ui| {
                                match &upd {
                                    UpdateState::Checking => {
                                        ui.label(
                                            RichText::new("Verificando atualizações no GitHub...")
                                                .size(12.0)
                                                .color(ACCENT_BLUE_TEXT),
                                        );
                                    }
                                    UpdateState::UpToDate(v) => {
                                        ui.label(
                                            RichText::new(format!("Você já está na versão mais recente ({v})."))
                                                .size(12.0)
                                                .color(STATUS_ONLINE),
                                        );
                                    }
                                    UpdateState::Available { tag, .. } => {
                                        ui.label(
                                            RichText::new(format!("Nova versão disponível: {tag}"))
                                                .size(12.5)
                                                .strong()
                                                .color(ACCENT_BLUE_TEXT),
                                        );
                                    }
                                    UpdateState::Downloading(pct) => {
                                        ui.label(
                                            RichText::new(format!("Baixando atualização... {pct}%"))
                                                .size(12.0)
                                                .color(ACCENT_BLUE_TEXT),
                                        );
                                    }
                                    UpdateState::ReadyToRestart(_) => {
                                        ui.label(
                                            RichText::new("Atualização pronta para reiniciar!")
                                                .size(12.0)
                                                .color(STATUS_ONLINE),
                                        );
                                    }
                                    UpdateState::Error(e) => {
                                        ui.label(
                                            RichText::new(e).size(11.5).color(DANGER_RED),
                                        );
                                    }
                                    UpdateState::Idle => {}
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if let UpdateState::Available { download_url, .. } = &upd {
                                            if icon_action_button(
                                                ui,
                                                &self.icons,
                                                IconId::Refresh,
                                                "Atualizar",
                                                ACCENT_BLUE,
                                                ACCENT_BLUE_HOVER,
                                                Vec2::new(112.0, 32.0),
                                            ) {
                                                updater::spawn_download_and_apply(
                                                    self.update_state.clone(),
                                                    download_url.clone(),
                                                );
                                            }
                                        } else if let UpdateState::ReadyToRestart(exe) = &upd {
                                            if icon_action_button(
                                                ui,
                                                &self.icons,
                                                IconId::Refresh,
                                                "Reiniciar",
                                                STATUS_ONLINE,
                                                ACCENT_BLUE,
                                                Vec2::new(112.0, 32.0),
                                            ) {
                                                updater::restart_into(exe);
                                            }
                                        } else if !matches!(
                                            upd,
                                            UpdateState::Checking | UpdateState::Downloading(_)
                                        ) && icon_action_button(
                                            ui,
                                            &self.icons,
                                            IconId::Refresh,
                                            "Atualizações",
                                            BG_CARD_INNER,
                                            NAV_ACTIVE_BG,
                                            Vec2::new(126.0, 32.0),
                                        ) {
                                            updater::spawn_check_updates(
                                                self.update_state.clone(),
                                                false,
                                            );
                                        }
                                    },
                                );
                            });
                        });
                });
            });
        });
    }

    fn render_incoming_request_popup(&mut self, ctx: &egui::Context) {
        let pending = {
            let s = self.state.lock().unwrap();
            s.pending_requests.first().map(|r| {
                (
                    r.request_id,
                    r.device_name.clone(),
                    r.remote_ip.clone(),
                    r.veyronix_id.clone(),
                    r.platform.clone(),
                    r.permissions,
                    60u64.saturating_sub(r.created.elapsed().as_secs()),
                )
            })
        };

        let Some((req_id, device_name, remote_ip, veyronix_id, platform, mut perms, rem_secs)) =
            pending
        else {
            return;
        };

        if req_id != self.last_seen_request_id {
            self.last_seen_request_id = req_id;
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }

        // Smooth entrance animation
        let anim = ctx.animate_bool_with_time_and_easing(
            egui::Id::new(("popup_open", req_id)),
            true,
            0.22,
            eframe::emath::easing::cubic_out,
        );
        let slide_y = (1.0 - anim) * 14.0;

        let mut decision: Option<IncomingDecision> = None;
        let mut perms_changed = false;

        // Subtle backdrop dim
        let sr = ctx.screen_rect();
        egui::Area::new(egui::Id::new("popup_backdrop"))
            .fixed_pos(sr.min)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    sr,
                    0.0,
                    Color32::from_black_alpha((130.0 * anim) as u8),
                );
            });

        egui::Window::new("Solicitação de Conexão")
            .id(egui::Id::new("veyronix_incoming_popup"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, slide_y))
            .frame(
                egui::Frame::NONE
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.5_f32, ACCENT_BLUE))
                    .corner_radius(12.0)
                    .shadow(egui::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 2,
                        color: Color32::from_black_alpha(180),
                    })
                    .inner_margin(20.0),
            )
            .show(ctx, |ui| {
                ui.set_opacity(anim);
                ui.set_width(436.0);

                ui.horizontal(|ui| {
                    if let Some(tex) = &self.logo_light {
                        ui.add(egui::Image::new((tex.id(), Vec2::new(34.0, 34.0))));
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(
                            RichText::new("Solicitação de Acesso Recebida")
                                .size(15.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Um dispositivo deseja controlar este computador")
                                .size(11.5)
                                .color(TEXT_SECONDARY),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        egui::Frame::NONE
                            .fill(NAV_ACTIVE_BG)
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&platform)
                                        .size(10.5)
                                        .color(ACCENT_BLUE_TEXT),
                                );
                            });
                    });
                });

                ui.add_space(12.0);

                egui::Frame::NONE
                    .fill(BG_CARD_INNER)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(10.0)
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (mb, _) =
                                ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
                            ui.painter().rect(
                                mb,
                                8.0,
                                BG_INPUT,
                                Stroke::new(1.0_f32, BORDER_INPUT),
                                egui::StrokeKind::Inside,
                            );
                            let dev_ic = if platform.contains("android") {
                                IconId::Mobile
                            } else {
                                IconId::Desktop
                            };
                            self.icons
                                .paint(ui.painter(), dev_ic, mb.shrink(8.0), ACCENT_BLUE_TEXT);
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&device_name)
                                            .size(15.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    )
                                    .truncate(),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("ID:").size(11.5).color(TEXT_MUTED));
                                    ui.label(
                                        RichText::new(&veyronix_id)
                                            .size(12.0)
                                            .strong()
                                            .color(ACCENT_BLUE_TEXT),
                                    );
                                    ui.label(RichText::new("·").color(TEXT_MUTED));
                                    ui.label(RichText::new("IP:").size(11.5).color(TEXT_MUTED));
                                    ui.label(
                                        RichText::new(&remote_ip)
                                            .size(12.0)
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                            });
                        });
                    });

                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("PERMISSÕES DESTA SESSÃO")
                            .size(10.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Expira em {rem_secs}s"))
                                .size(10.5)
                                .color(ACCENT_BLUE_TEXT),
                        );
                    });
                });
                ui.add_space(6.0);

                egui::Frame::NONE
                    .fill(BG_INPUT)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        perms_changed |= perm_row(
                            ui,
                            &self.icons,
                            IconId::Desktop,
                            &mut perms.allow_control,
                            "Controlar mouse e teclado",
                        );
                        perms_changed |= perm_row(
                            ui,
                            &self.icons,
                            IconId::Sound,
                            &mut perms.allow_audio,
                            "Permitir ouvir som",
                        );
                        perms_changed |= perm_row(
                            ui,
                            &self.icons,
                            IconId::Copy,
                            &mut perms.allow_clipboard,
                            "Permitir copiar e colar (Clipboard)",
                        );
                        perms_changed |= perm_row(
                            ui,
                            &self.icons,
                            IconId::Widget,
                            &mut perms.allow_window_mgmt,
                            "Permitir abrir/fechar janelas",
                        );
                        perms_changed |= perm_row(
                            ui,
                            &self.icons,
                            IconId::Folder,
                            &mut perms.allow_file_transfer,
                            "Permitir transferência de arquivos",
                        );
                    });

                ui.add_space(16.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if icon_action_button(
                        ui,
                        &self.icons,
                        IconId::Key,
                        "Acesso de Adm",
                        Color32::from_rgb(99, 102, 241),
                        Color32::from_rgb(118, 121, 255),
                        Vec2::new(140.0, 36.0),
                    ) {
                        decision = Some(IncomingDecision::Admin(perms));
                    }
                    if icon_action_button(
                        ui,
                        &self.icons,
                        IconId::Check,
                        "Acesso Normal",
                        ACCENT_BLUE,
                        ACCENT_BLUE_HOVER,
                        Vec2::new(140.0, 36.0),
                    ) {
                        decision = Some(IncomingDecision::Normal(perms));
                    }
                    if icon_action_button(
                        ui,
                        &self.icons,
                        IconId::Close,
                        "Negar Acesso",
                        DANGER_DARK,
                        DANGER_RED,
                        Vec2::new(140.0, 36.0),
                    ) {
                        decision = Some(IncomingDecision::Deny);
                    }
                });
            });

        if perms_changed {
            let mut s = self.state.lock().unwrap();
            if let Some(req) = s.pending_requests.iter_mut().find(|r| r.request_id == req_id) {
                req.permissions = perms;
            }
        }
        if let Some(dec) = decision {
            self.state.lock().unwrap().respond_to_request(req_id, dec);
        }
    }

    fn render_connection_notices(&mut self, ctx: &egui::Context) {
        let now = std::time::Instant::now();
        let notices = {
            let mut s = self.state.lock().unwrap();
            s.connection_notices.retain(|n| n.expires_at > now);
            s.connection_notices.clone()
        };
        if notices.is_empty() {
            return;
        }
        let mut dismiss_id: Option<u64> = None;
        egui::Area::new(egui::Id::new("veyronix_connection_notices"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -48.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(370.0);
                for n in &notices {
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.2_f32, STATUS_ONLINE))
                        .corner_radius(10.0)
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 1,
                            color: Color32::from_black_alpha(150),
                        })
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                self.icons
                                    .ui_icon(ui, IconId::ShieldFill, 18.0, STATUS_ONLINE);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.label(
                                        RichText::new("Dispositivo confiável conectado")
                                            .size(13.0)
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} (ID {} · IP {})",
                                            n.device_name, n.veyronix_id, n.remote_ip
                                        ))
                                        .size(11.5)
                                        .color(ACCENT_BLUE_TEXT),
                                    );
                                    ui.label(
                                        RichText::new("Acesso Normal · Sem direitos de Adm")
                                            .size(11.0)
                                            .color(STATUS_ONLINE),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::TOP),
                                    |ui| {
                                        let (cr, cresp) = ui.allocate_exact_size(
                                            Vec2::new(20.0, 20.0),
                                            Sense::click(),
                                        );
                                        self.icons.paint(
                                            ui.painter(),
                                            IconId::Close,
                                            cr.shrink(3.0),
                                            TEXT_MUTED,
                                        );
                                        if cresp.clicked() {
                                            dismiss_id = Some(n.id);
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                }
            });
        if let Some(id) = dismiss_id {
            self.state.lock().unwrap().dismiss_notice(id);
        }
    }

    fn render_update_banner(&mut self, ctx: &egui::Context) {
        let upd = self.update_state.lock().unwrap().clone();
        match upd {
            UpdateState::Available {
                tag,
                asset_name,
                download_url,
                ..
            } => {
                let mut dismiss = false;
                let mut start_dl = false;
                egui::TopBottomPanel::bottom("veyronix_update_bar")
                    .frame(
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(18, 30, 52))
                            .stroke(Stroke::new(1.0_f32, ACCENT_BLUE))
                            .inner_margin(egui::Margin::symmetric(16, 8)),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            self.icons
                                .ui_icon(ui, IconId::Refresh, 16.0, ACCENT_BLUE_TEXT);
                            ui.label(
                                RichText::new(format!(
                                    "Nova versão disponível no GitHub: {tag} ({asset_name})"
                                ))
                                .size(12.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("Depois").clicked() {
                                        dismiss = true;
                                    }
                                    if icon_action_button(
                                        ui,
                                        &self.icons,
                                        IconId::Refresh,
                                        "Atualizar agora",
                                        ACCENT_BLUE,
                                        ACCENT_BLUE_HOVER,
                                        Vec2::new(136.0, 26.0),
                                    ) {
                                        start_dl = true;
                                    }
                                },
                            );
                        });
                    });
                if dismiss {
                    *self.update_state.lock().unwrap() = UpdateState::Idle;
                } else if start_dl {
                    updater::spawn_download_and_apply(self.update_state.clone(), download_url);
                }
            }
            UpdateState::Downloading(pct) => {
                egui::TopBottomPanel::bottom("veyronix_update_bar")
                    .frame(
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(18, 30, 52))
                            .stroke(Stroke::new(1.0_f32, ACCENT_BLUE))
                            .inner_margin(egui::Margin::symmetric(16, 8)),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Baixando atualização do GitHub... {pct}%"
                                ))
                                .size(12.5)
                                .color(ACCENT_BLUE_TEXT),
                            );
                            ui.add(egui::ProgressBar::new(pct as f32 / 100.0).desired_width(180.0));
                        });
                    });
            }
            UpdateState::ReadyToRestart(exe) => {
                let mut restart = false;
                egui::TopBottomPanel::bottom("veyronix_update_bar")
                    .frame(
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(16, 42, 28))
                            .stroke(Stroke::new(1.0_f32, STATUS_ONLINE))
                            .inner_margin(egui::Margin::symmetric(16, 8)),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Atualização instalada com sucesso!")
                                    .size(12.5)
                                    .strong()
                                    .color(STATUS_ONLINE),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_action_button(
                                        ui,
                                        &self.icons,
                                        IconId::Check,
                                        "Reiniciar agora",
                                        STATUS_ONLINE,
                                        ACCENT_BLUE,
                                        Vec2::new(138.0, 26.0),
                                    ) {
                                        restart = true;
                                    }
                                },
                            );
                        });
                    });
                if restart {
                    updater::restart_into(&exe);
                }
            }
            _ => {}
        }
    }

    fn render_active_host_banner(&mut self, ctx: &egui::Context) {
        let host_sess = self.state.lock().unwrap().active_host_session.clone();
        let Some(sess) = host_sess else {
            return;
        };

        let level_txt = match sess.access_level {
            AccessLevel::Admin => "Acesso de Adm",
            AccessLevel::Normal => "Acesso Normal",
            AccessLevel::Denied => "Negado",
        };
        let p = sess.permissions;
        let mut perm_tags = Vec::new();
        if p.allow_control {
            perm_tags.push("Controle");
        }
        if p.allow_audio {
            perm_tags.push("Som");
        }
        if p.allow_clipboard {
            perm_tags.push("Clipboard");
        }
        if p.allow_file_transfer {
            perm_tags.push("Arquivos");
        }
        if p.allow_window_mgmt {
            perm_tags.push("Janelas");
        }
        let perms_summary = if perm_tags.is_empty() {
            "Somente visualização".to_string()
        } else {
            perm_tags.join(", ")
        };
        let mut disconnect_clicked = false;
        egui::TopBottomPanel::bottom("veyronix_host_session_bar")
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(20, 32, 54))
                    .stroke(Stroke::new(1.0_f32, ACCENT_BLUE))
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("●").color(STATUS_ONLINE));
                    ui.label(
                        RichText::new(format!(
                            "Acesso ativo neste PC: {} (ID {} · IP {}) · {} [{}]",
                            sess.device_name,
                            sess.veyronix_id,
                            sess.remote_ip,
                            level_txt,
                            perms_summary
                        ))
                        .size(12.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_action_button(
                            ui,
                            &self.icons,
                            IconId::Close,
                            "Encerrar",
                            DANGER_DARK,
                            DANGER_RED,
                            Vec2::new(108.0, 26.0),
                        ) {
                            disconnect_clicked = true;
                        }
                    });
                });
            });
        if disconnect_clicked {
            self.state.lock().unwrap().disconnect_host_session();
        }
    }

    fn render_active_session(
        &mut self,
        ctx: &egui::Context,
        peer_label: &str,
        remote_frame: Option<crate::session::RemoteFrame>,
        fps: f32,
    ) {
        let file_status = self.state.lock().unwrap().file_transfer_status.clone();

        // Accept drag-and-drop files onto the active session window
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            if let Some(path) = f.path {
                let _ = self.tx.send(UiCommand::SendFile(path));
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_MAIN).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.add_space(26.0);
                egui::Frame::NONE
                    .fill(BG_CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(14, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            self.icons
                                .ui_icon(ui, IconId::Desktop, 18.0, ACCENT_BLUE_TEXT);
                            ui.label(
                                RichText::new(format!("Sessão ativa: {peer_label}"))
                                    .strong()
                                    .color(TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!("· {fps:.1} FPS · E2E ChaCha20-Poly1305"))
                                    .size(12.0)
                                    .color(ACCENT_BLUE_TEXT),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Close,
                                    "Desconectar",
                                    DANGER_DARK,
                                    DANGER_RED,
                                    Vec2::new(118.0, 28.0),
                                ) {
                                    if self.remote_fullscreen {
                                        self.remote_fullscreen = false;
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                                            false,
                                        ));
                                    }
                                    self.remote_mouse_down = [false; 3];
                                    let _ = self.tx.send(UiCommand::Disconnect);
                                }
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Widget,
                                    if self.remote_fullscreen {
                                        "Janela"
                                    } else {
                                        "Tela Cheia"
                                    },
                                    if self.remote_fullscreen {
                                        ACCENT_BLUE
                                    } else {
                                        BG_CARD_INNER
                                    },
                                    NAV_ACTIVE_BG,
                                    Vec2::new(102.0, 28.0),
                                ) {
                                    self.remote_fullscreen = !self.remote_fullscreen;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                                        self.remote_fullscreen,
                                    ));
                                }
                                let zoom_lbl = format!("{:.1}x", self.remote_zoom);
                                if ui
                                    .add_sized(
                                        Vec2::new(52.0, 28.0),
                                        egui::Button::new(
                                            RichText::new(zoom_lbl)
                                                .size(12.0)
                                                .color(TEXT_PRIMARY),
                                        )
                                        .fill(BG_CARD_INNER),
                                    )
                                    .clicked()
                                {
                                    self.remote_zoom = if self.remote_zoom < 1.4 {
                                        1.5
                                    } else if self.remote_zoom < 1.9 {
                                        2.0
                                    } else {
                                        1.0
                                    };
                                }
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Copy,
                                    "Clipboard",
                                    BG_CARD_INNER,
                                    NAV_ACTIVE_BG,
                                    Vec2::new(100.0, 28.0),
                                ) {
                                    let _ = self.tx.send(UiCommand::SyncClipboard);
                                }
                                if icon_action_button(
                                    ui,
                                    &self.icons,
                                    IconId::Folder,
                                    "Arquivo",
                                    if self.show_send_file_bar {
                                        ACCENT_BLUE
                                    } else {
                                        BG_CARD_INNER
                                    },
                                    NAV_ACTIVE_BG,
                                    Vec2::new(92.0, 28.0),
                                ) {
                                    self.show_send_file_bar = !self.show_send_file_bar;
                                }
                            });
                        });

                        if self.show_send_file_bar {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Enviar arquivo (ou arraste para a janela):")
                                        .size(11.5)
                                        .color(TEXT_SECONDARY),
                                );
                                let edit = ui.add(
                                    egui::TextEdit::singleline(&mut self.send_file_path)
                                        .hint_text("/caminho/do/arquivo.pdf")
                                        .desired_width(300.0),
                                );
                                let send_now = (edit.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                    || icon_action_button(
                                        ui,
                                        &self.icons,
                                        IconId::ArrowRight,
                                        "Enviar",
                                        ACCENT_BLUE,
                                        ACCENT_BLUE_HOVER,
                                        Vec2::new(88.0, 26.0),
                                    );
                                if send_now && !self.send_file_path.trim().is_empty() {
                                    let p = std::path::PathBuf::from(self.send_file_path.trim());
                                    let _ = self.tx.send(UiCommand::SendFile(p));
                                    self.send_file_path.clear();
                                    self.show_send_file_bar = false;
                                }
                            });
                        }

                        if let Some(st) = &file_status {
                            ui.add_space(4.0);
                            ui.label(RichText::new(st).size(11.0).color(STATUS_ONLINE));
                        }
                    });

                ui.add_space(8.0);

                if let Some(frame) = remote_frame {
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [frame.width as usize, frame.height as usize],
                        &frame.rgba,
                    );
                    let tex = self.remote_texture.insert(ctx.load_texture(
                        "remote_screen",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                    let avail = ui.available_size();
                    let fw = (frame.width.max(1)) as f32;
                    let fh = (frame.height.max(1)) as f32;
                    let base_scale = (avail.x / fw).min(avail.y / fh).max(0.05);
                    let draw_size =
                        Vec2::new(fw * base_scale, fh * base_scale) * self.remote_zoom;

                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let (outer_rect, _) = ui.allocate_exact_size(
                                Vec2::new(avail.x.max(draw_size.x), avail.y.max(draw_size.y)),
                                Sense::hover(),
                            );
                            let img_rect = Rect::from_center_size(outer_rect.center(), draw_size);
                            ui.painter().rect_filled(outer_rect, 6.0, Color32::BLACK);
                            ui.painter().image(
                                tex.id(),
                                img_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            let resp = ui.interact(
                                img_rect,
                                egui::Id::new("veyronix_remote_canvas"),
                                Sense::click_and_drag(),
                            );

                            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                                if resp.hovered() || self.remote_mouse_down.iter().any(|&b| b) {
                                    let nx = ((pos.x - img_rect.min.x) / img_rect.width())
                                        .clamp(0.0, 1.0);
                                    let ny = ((pos.y - img_rect.min.y) / img_rect.height())
                                        .clamp(0.0, 1.0);
                                    let _ = self.tx.send(UiCommand::SendInput(
                                        RemoteInputEvent::MouseMove {
                                            norm_x: nx,
                                            norm_y: ny,
                                        },
                                    ));
                                }
                            }

                            // Track real button press/release transitions so click-and-drag works!
                            let (p_down, s_down, m_down) = ctx.input(|i| {
                                (
                                    i.pointer.primary_down(),
                                    i.pointer.secondary_down(),
                                    i.pointer.middle_down(),
                                )
                            });
                            for (idx, (now_down, btn)) in [
                                (p_down, MouseBtn::Left),
                                (s_down, MouseBtn::Right),
                                (m_down, MouseBtn::Middle),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let prev = self.remote_mouse_down[idx];
                                if now_down && !prev && resp.hovered() {
                                    self.remote_mouse_down[idx] = true;
                                    let _ = self.tx.send(UiCommand::SendInput(
                                        RemoteInputEvent::MouseButton {
                                            button: btn,
                                            pressed: true,
                                        },
                                    ));
                                } else if !now_down && prev {
                                    self.remote_mouse_down[idx] = false;
                                    let _ = self.tx.send(UiCommand::SendInput(
                                        RemoteInputEvent::MouseButton {
                                            button: btn,
                                            pressed: false,
                                        },
                                    ));
                                }
                            }

                            // Forward mouse wheel & full text/special keyboard events to the remote host
                            let events = ctx.input(|i| i.events.clone());
                            for ev in events {
                                match ev {
                                    egui::Event::MouseWheel { delta, .. } if resp.hovered() => {
                                        let dx = delta.x.round() as i32;
                                        let dy = delta.y.round() as i32;
                                        if dx != 0 || dy != 0 {
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::MouseScroll {
                                                    delta_x: dx.signum(),
                                                    delta_y: dy.signum(),
                                                },
                                            ));
                                        }
                                    }
                                    egui::Event::Text(txt) if !self.show_send_file_bar => {
                                        for ch in txt.chars() {
                                            if ch.is_control() {
                                                continue;
                                            }
                                            let k = if ch == ' ' {
                                                "Space".to_string()
                                            } else {
                                                ch.to_string()
                                            };
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: k.clone(),
                                                    pressed: true,
                                                },
                                            ));
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: k,
                                                    pressed: false,
                                                },
                                            ));
                                        }
                                    }
                                    egui::Event::Paste(txt) if !self.show_send_file_bar => {
                                        for ch in txt.chars() {
                                            let k = match ch {
                                                '\n' => "Enter".to_string(),
                                                '\t' => "Tab".to_string(),
                                                ' ' => "Space".to_string(),
                                                c if !c.is_control() => c.to_string(),
                                                _ => continue,
                                            };
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: k.clone(),
                                                    pressed: true,
                                                },
                                            ));
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: k,
                                                    pressed: false,
                                                },
                                            ));
                                        }
                                    }
                                    egui::Event::Key {
                                        key,
                                        pressed,
                                        repeat: false,
                                        modifiers,
                                        ..
                                    } if !self.show_send_file_bar => {
                                        let key_str = format!("{key:?}");
                                        let is_printable = (key_str.len() == 1
                                            || key_str.starts_with("Num")
                                            || matches!(
                                                key,
                                                egui::Key::Space
                                                    | egui::Key::Minus
                                                    | egui::Key::Plus
                                                    | egui::Key::Equals
                                                    | egui::Key::Comma
                                                    | egui::Key::Period
                                                    | egui::Key::Slash
                                                    | egui::Key::Semicolon
                                                    | egui::Key::Quote
                                                    | egui::Key::OpenBracket
                                                    | egui::Key::CloseBracket
                                                    | egui::Key::Backslash
                                                    | egui::Key::Backtick
                                            ))
                                            && !modifiers.ctrl
                                            && !modifiers.alt
                                            && !modifiers.command;
                                        // Printable chars without Ctrl/Alt are already handled accurately by Event::Text
                                        if is_printable {
                                            continue;
                                        }
                                        if pressed && (modifiers.ctrl || modifiers.command) {
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: "Control".into(),
                                                    pressed: true,
                                                },
                                            ));
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: key_str.clone(),
                                                    pressed: true,
                                                },
                                            ));
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: key_str,
                                                    pressed: false,
                                                },
                                            ));
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: "Control".into(),
                                                    pressed: false,
                                                },
                                            ));
                                        } else {
                                            let _ = self.tx.send(UiCommand::SendInput(
                                                RemoteInputEvent::Key {
                                                    key_name: key_str,
                                                    pressed,
                                                },
                                            ));
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        });
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("Aguardando stream de vídeo criptografado...")
                                .color(TEXT_SECONDARY),
                        );
                    });
                }
            });
    }

    /// Visual-QA driver: only active when VEYRONIX_SHOT_DIR is set.
    fn drive_shots(&mut self, ctx: &egui::Context) {
        let Some(sh) = self.shots.as_mut() else {
            return;
        };
        sh.collect(ctx);
        sh.frame += 1;
        let f = sh.frame;
        const PER: u32 = 50;
        let names = ["01_home", "02_recents", "03_contacts", "04_settings", "05_about", "06_popup"];
        let step = (f / PER) as usize;
        let phase = f % PER;
        if step >= names.len() + 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if step < names.len() && phase == 2 {
            let t = match step {
                1 => NavTab::Recentes,
                2 => NavTab::Contatos,
                3 => NavTab::Configuracoes,
                4 => NavTab::Sobre,
                _ => NavTab::Inicio,
            };
            self.switch_tab(t);
            if step == 5 {
                let mut s = self.state.lock().unwrap();
                let id = s.next_request_id;
                s.next_request_id += 1;
                let perms = s.permissions();
                s.pending_requests.push(crate::session::IncomingRequest {
                    request_id: id,
                    device_name: "PC-ESCRITORIO".into(),
                    remote_ip: "192.168.1.42".into(),
                    veyronix_id: "418 902 331".into(),
                    platform: "windows".into(),
                    permissions: perms,
                    responder: None,
                    created: std::time::Instant::now(),
                });
            }
        }
        if step < names.len() && phase == 40 {
            crate::shot::Shots::request(ctx, names[step]);
        }
    }
}

impl eframe::App for VeyronixApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        self.drive_shots(ctx);

        let pulse = ((ctx.input(|i| i.time) as f32) * 2.2).sin() * 0.5 + 0.5;

        let (formatted_id, online, active_peer, remote_frame, fps, fingerprint) = {
            let s = self.state.lock().unwrap();
            (
                s.identity.formatted_id(),
                s.service_online,
                s.active_peer_label.clone(),
                s.remote_frame.clone(),
                s.fps,
                s.identity.fingerprint.clone(),
            )
        };

        self.paint_custom_titlebar_and_resize(ctx);
        self.render_update_banner(ctx);
        self.render_active_host_banner(ctx);
        self.render_connection_notices(ctx);
        self.render_incoming_request_popup(ctx);

        if let Some(peer_label) = active_peer {
            self.render_active_session(ctx, &peer_label, remote_frame, fps);
            return;
        }

        self.render_sidebar(ctx, online, &formatted_id, pulse);

        let tab_opacity = ctx.animate_bool_with_time_and_easing(
            egui::Id::new(("tab_fade", self.tab_switch_id)),
            true,
            0.18,
            eframe::emath::easing::cubic_out,
        );

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG_MAIN).inner_margin(egui::Margin::ZERO))
            .show(ctx, |ui| {
                if let Some(bg_tex) = &self.bg_minimal {
                    let r = ui.max_rect();
                    ui.painter().image(
                        bg_tex.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.set_opacity(tab_opacity);
                match self.active_tab {
                    NavTab::Inicio => self.render_home_tab(ui, ctx, pulse),
                    NavTab::Recentes => self.render_recents_tab(ui),
                    NavTab::Contatos => self.render_contacts_tab(ui),
                    NavTab::Configuracoes => self.render_settings_tab(ui, ctx),
                    NavTab::Sobre => self.render_about_tab(ui),
                }
            });

        if self.show_security_modal {
            let modal_anim = ctx.animate_bool_with_time_and_easing(
                egui::Id::new("sec_modal_anim"),
                true,
                0.20,
                eframe::emath::easing::cubic_out,
            );
            egui::Window::new("Segurança de Ponta a Ponta — Veyronix")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, (1.0 - modal_anim) * 10.0))
                .frame(
                    egui::Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, ACCENT_BLUE))
                        .corner_radius(12.0)
                        .inner_margin(20.0),
                )
                .show(ctx, |ui| {
                    ui.set_opacity(modal_anim);
                    ui.set_width(400.0);
                    ui.horizontal(|ui| {
                        self.icons
                            .ui_icon(ui, IconId::ShieldFill, 20.0, ACCENT_BLUE_TEXT);
                        ui.label(
                            RichText::new("Todas as sessões Veyronix são cifradas de ponta a ponta:")
                                .color(TEXT_PRIMARY)
                                .strong(),
                        );
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "• Handshake assinado com Ed25519 (impede MITM)\n\
                             • Troca efêmera X25519 com sigilo perfeito (Forward Secrecy)\n\
                             • Transporte autenticado ChaCha20-Poly1305 AEAD\n\
                             • Senhas não supervisionadas protegidas com Argon2id",
                        )
                        .size(12.5)
                        .color(TEXT_SECONDARY),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("Seu Fingerprint: {fingerprint}"))
                            .size(11.5)
                            .color(ACCENT_BLUE_TEXT),
                    );
                    ui.add_space(14.0);
                    if primary_connect_button(ui, &self.icons, "Entendi", Vec2::new(110.0, 34.0)) {
                        self.show_security_modal = false;
                    }
                });
        }
    }
}

fn install_inter_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "inter_regular".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(INTER_REGULAR)),
    );
    fonts.font_data.insert(
        "inter_bold".to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(INTER_BOLD)),
    );
    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        prop.insert(0, "inter_regular".to_owned());
        prop.insert(1, "inter_bold".to_owned());
    }
    ctx.set_fonts(fonts);
}

fn search_box(ui: &mut egui::Ui, icons: &LetsIconSet, query: &mut String, hint: &str) {
    egui::Frame::NONE
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0_f32, BORDER_INPUT))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(320.0);
            ui.horizontal(|ui| {
                icons.ui_icon(ui, IconId::Search, 16.0, TEXT_MUTED);
                ui.add_space(4.0);
                ui.add_sized(
                    Vec2::new(280.0, 20.0),
                    egui::TextEdit::singleline(query)
                        .frame(false)
                        .hint_text(RichText::new(hint).color(TEXT_MUTED)),
                );
            });
        });
}

fn perm_row(
    ui: &mut egui::Ui,
    icons: &LetsIconSet,
    icon: IconId,
    checked: &mut bool,
    label: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let tint = if *checked {
            ACCENT_BLUE_TEXT
        } else {
            TEXT_MUTED
        };
        icons.ui_icon(ui, icon, 16.0, tint);
        changed = ui.checkbox(checked, label).changed();
    });
    changed
}

fn sidebar_nav_item(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    icons: &LetsIconSet,
    tab: NavTab,
    label: &str,
    active: bool,
) -> bool {
    let desired = Vec2::new(ui.available_width() - 16.0, 40.0);
    let (full_rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
    let pill_rect = Rect::from_min_size(Pos2::new(full_rect.left() + 8.0, full_rect.top()), desired);

    let active_t = ctx.animate_bool_with_time_and_easing(
        egui::Id::new(("nav_active", tab as u8)),
        active,
        0.18,
        eframe::emath::easing::cubic_out,
    );
    let hover_t = ctx.animate_bool_with_time_and_easing(
        egui::Id::new(("nav_hover", tab as u8)),
        resp.hovered(),
        0.14,
        eframe::emath::easing::cubic_out,
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let bg = BG_SIDEBAR
        .lerp_to_gamma(NAV_HOVER_BG, hover_t * (1.0 - active_t))
        .lerp_to_gamma(NAV_ACTIVE_BG, active_t);
    if active_t > 0.01 || hover_t > 0.01 {
        ui.painter().rect_filled(pill_rect, 8.0, bg);
    }

    if active_t > 0.02 {
        let bar_h = (full_rect.height() - 10.0) * active_t;
        let bar_y = full_rect.center().y - bar_h * 0.5;
        let bar = Rect::from_min_size(
            Pos2::new(full_rect.left(), bar_y),
            Vec2::new(3.5, bar_h),
        );
        ui.painter()
            .rect_filled(bar, 2.0, ACCENT_BLUE.linear_multiply(active_t));
    }

    let fg = TEXT_SECONDARY
        .lerp_to_gamma(TEXT_PRIMARY, hover_t * (1.0 - active_t))
        .lerp_to_gamma(ACCENT_BLUE_TEXT, active_t);

    let icon_rect = Rect::from_center_size(
        Pos2::new(pill_rect.left() + 24.0, pill_rect.center().y),
        Vec2::new(19.0, 19.0),
    );
    let icon_id = match tab {
        NavTab::Inicio => {
            if active {
                IconId::HomeFill
            } else {
                IconId::HomeLight
            }
        }
        NavTab::Recentes => IconId::Time,
        NavTab::Contatos => IconId::Group,
        NavTab::Configuracoes => IconId::Setting,
        NavTab::Sobre => IconId::Info,
    };
    icons.paint(ui.painter(), icon_id, icon_rect, fg);

    ui.painter().text(
        Pos2::new(pill_rect.left() + 44.0, pill_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5),
        fg,
    );

    resp.clicked()
}

fn primary_connect_button(
    ui: &mut egui::Ui,
    icons: &LetsIconSet,
    label: &str,
    size: Vec2,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        resp.id,
        resp.hovered(),
        0.14,
        eframe::emath::easing::cubic_out,
    );
    let bg = if resp.is_pointer_button_down_on() {
        Color32::from_rgb(35, 95, 220)
    } else {
        ACCENT_BLUE.lerp_to_gamma(ACCENT_BLUE_HOVER, hover_t)
    };
    ui.painter().rect_filled(rect, 8.0, bg);

    if label == "Conectar" {
        let arrow_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 24.0, rect.center().y),
            Vec2::new(17.0, 17.0),
        );
        icons.paint(ui.painter(), IconId::ArrowRight, arrow_rect, Color32::WHITE);
        ui.painter().text(
            Pos2::new(rect.center().x + 9.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(14.0),
            Color32::WHITE,
        );
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(13.5),
            Color32::WHITE,
        );
    }

    resp.clicked()
}

fn icon_action_button(
    ui: &mut egui::Ui,
    icons: &LetsIconSet,
    icon: IconId,
    label: &str,
    bg_normal: Color32,
    bg_hover: Color32,
    size: Vec2,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hover_t = ui.ctx().animate_bool_with_time_and_easing(
        resp.id,
        resp.hovered(),
        0.14,
        eframe::emath::easing::cubic_out,
    );
    let bg = bg_normal.lerp_to_gamma(bg_hover, hover_t);
    ui.painter().rect_filled(rect, 8.0, bg);
    let ic_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Vec2::new(15.0, 15.0),
    );
    icons.paint(ui.painter(), icon, ic_rect, Color32::WHITE);
    ui.painter().text(
        Pos2::new(rect.center().x + 8.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.2),
        Color32::WHITE,
    );
    resp.clicked()
}

fn blue_link_button(ui: &mut egui::Ui, text: &str) -> bool {
    let resp = ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(ACCENT_BLUE_TEXT)).frame(false),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

#[derive(Clone, Copy)]
enum WinCtrl {
    Minimize,
    Maximize(bool),
    Close,
}

fn window_ctrl_button(ui: &mut egui::Ui, kind: WinCtrl) -> egui::Response {
    let is_close = matches!(kind, WinCtrl::Close);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let bg = if is_close {
            Color32::from_rgb(200, 45, 55)
        } else {
            Color32::from_rgb(30, 38, 54)
        };
        ui.painter().rect_filled(rect, 6.0, bg);
    }
    let fg = if resp.hovered() {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let stroke = Stroke::new(1.35_f32, fg);
    let c = rect.center();
    match kind {
        WinCtrl::Minimize => {
            ui.painter()
                .line_segment([Pos2::new(c.x - 5.0, c.y), Pos2::new(c.x + 5.0, c.y)], stroke);
        }
        WinCtrl::Maximize(is_max) => {
            if is_max {
                let back = Rect::from_center_size(Pos2::new(c.x + 1.5, c.y - 1.5), Vec2::new(7.5, 7.5));
                let front = Rect::from_center_size(Pos2::new(c.x - 1.5, c.y + 1.5), Vec2::new(7.5, 7.5));
                ui.painter().rect_stroke(back, 1.0, stroke, egui::StrokeKind::Inside);
                ui.painter().rect_filled(front, 1.0, BG_MAIN);
                ui.painter().rect_stroke(front, 1.0, stroke, egui::StrokeKind::Inside);
            } else {
                let sq = Rect::from_center_size(c, Vec2::new(9.5, 9.5));
                ui.painter().rect_stroke(sq, 1.2, stroke, egui::StrokeKind::Inside);
            }
        }
        WinCtrl::Close => {
            ui.painter().line_segment(
                [Pos2::new(c.x - 4.5, c.y - 4.5), Pos2::new(c.x + 4.5, c.y + 4.5)],
                stroke,
            );
            ui.painter().line_segment(
                [Pos2::new(c.x + 4.5, c.y - 4.5), Pos2::new(c.x - 4.5, c.y + 4.5)],
                stroke,
            );
        }
    }
    resp
}

fn load_png_texture(
    ctx: &egui::Context,
    name: &str,
    png_bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(png_bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(name, color_image, egui::TextureOptions::LINEAR))
}
