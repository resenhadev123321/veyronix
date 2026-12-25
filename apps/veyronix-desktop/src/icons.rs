use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle, Vec2};
use std::collections::HashMap;

/// Official "Free Icon Pack (1800+ icons) / Lets Icons" by Leonid Tsvetkov (CC BY 4.0)
/// Source: https://www.figma.com/community/file/886554014393250663
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IconId {
    HomeFill,
    HomeLight,
    Time,
    Group,
    Setting,
    Info,
    Desktop,
    ShieldFill,
    ShieldAlt,
    ArrowRight,
    Copy,
    Sound,
    Folder,
    Widget,
    Key,
    Close,
    More,
    Mobile,
    Lock,
    Check,
    Search,
    Plus,
    Trash,
    Eye,
    EyeOff,
    UserAdd,
    Refresh,
}

const SVG_ASSETS: &[(IconId, &str, &[u8])] = &[
    (IconId::HomeFill, "home_fill", include_bytes!("../../../assets/lets-icons/home_fill.svg")),
    (IconId::HomeLight, "home_light", include_bytes!("../../../assets/lets-icons/home_light.svg")),
    (IconId::Time, "time_light", include_bytes!("../../../assets/lets-icons/time_light.svg")),
    (IconId::Group, "group_light", include_bytes!("../../../assets/lets-icons/group_light.svg")),
    (IconId::Setting, "setting_light", include_bytes!("../../../assets/lets-icons/setting_light.svg")),
    (IconId::Info, "info_light", include_bytes!("../../../assets/lets-icons/info_light.svg")),
    (IconId::Desktop, "desktop_light", include_bytes!("../../../assets/lets-icons/desktop_light.svg")),
    (IconId::ShieldFill, "shield_fill", include_bytes!("../../../assets/lets-icons/shield_fill.svg")),
    (IconId::ShieldAlt, "shield_alt", include_bytes!("../../../assets/lets-icons/shield_alt.svg")),
    (IconId::ArrowRight, "arrow_right", include_bytes!("../../../assets/lets-icons/arrow_right.svg")),
    (IconId::Copy, "copy", include_bytes!("../../../assets/lets-icons/copy.svg")),
    (IconId::Sound, "sound", include_bytes!("../../../assets/lets-icons/sound.svg")),
    (IconId::Folder, "folder", include_bytes!("../../../assets/lets-icons/folder.svg")),
    (IconId::Widget, "widget", include_bytes!("../../../assets/lets-icons/widget.svg")),
    (IconId::Key, "key", include_bytes!("../../../assets/lets-icons/key.svg")),
    (IconId::Close, "close", include_bytes!("../../../assets/lets-icons/close.svg")),
    (IconId::More, "more", include_bytes!("../../../assets/lets-icons/more.svg")),
    (IconId::Mobile, "mobile", include_bytes!("../../../assets/lets-icons/mobile.svg")),
    (IconId::Lock, "lock", include_bytes!("../../../assets/lets-icons/lock.svg")),
    (IconId::Check, "check", include_bytes!("../../../assets/lets-icons/check.svg")),
    (IconId::Search, "search", include_bytes!("../../../assets/lets-icons/search.svg")),
    (IconId::Plus, "plus", include_bytes!("../../../assets/lets-icons/plus.svg")),
    (IconId::Trash, "trash", include_bytes!("../../../assets/lets-icons/trash.svg")),
    (IconId::Eye, "eye", include_bytes!("../../../assets/lets-icons/eye.svg")),
    (IconId::EyeOff, "eye_off", include_bytes!("../../../assets/lets-icons/eye_off.svg")),
    (IconId::UserAdd, "user_add", include_bytes!("../../../assets/lets-icons/user_add.svg")),
    (IconId::Refresh, "refresh", include_bytes!("../../../assets/lets-icons/refresh.svg")),
];

pub struct LetsIconSet {
    textures: HashMap<IconId, TextureHandle>,
}

impl LetsIconSet {
    pub fn load(ctx: &egui::Context) -> Self {
        let mut textures = HashMap::new();
        for &(id, name, svg_bytes) in SVG_ASSETS {
            if let Some(tex) = rasterize_svg(ctx, name, svg_bytes, 64) {
                textures.insert(id, tex);
            }
        }
        Self { textures }
    }

    pub fn paint(&self, painter: &egui::Painter, id: IconId, rect: Rect, tint: Color32) {
        if let Some(tex) = self.textures.get(&id) {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
        }
    }

    pub fn ui_icon(&self, ui: &mut egui::Ui, id: IconId, size: f32, tint: Color32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        self.paint(ui.painter(), id, rect, tint);
    }

    /// Renders the glowing blue security shield emblem using official Lets Icons (Shield + Lock).
    pub fn paint_security_emblem(&self, painter: &egui::Painter, rect: Rect, pulse: f32) {
        let c = rect.center();
        let r = rect.width().min(rect.height()) * 0.48;
        let outer_a = (18.0 + 10.0 * pulse) as u8;
        let inner_a = (26.0 + 12.0 * pulse) as u8;
        painter.circle_filled(c, r * (1.10 + 0.05 * pulse), Color32::from_rgba_unmultiplied(46, 116, 255, outer_a));
        painter.circle_filled(c, r * 0.72, Color32::from_rgba_unmultiplied(59, 130, 246, inner_a));
        self.paint(
            painter,
            IconId::ShieldAlt,
            rect,
            Color32::from_rgb(76, 141, 255),
        );
        self.paint(
            painter,
            IconId::Lock,
            rect.shrink(rect.width() * 0.28),
            Color32::from_rgb(232, 240, 255),
        );
    }
}

fn rasterize_svg(
    ctx: &egui::Context,
    name: &str,
    svg_bytes: &[u8],
    size: u32,
) -> Option<TextureHandle> {
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(svg_bytes, &opt).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let tree_size = tree.size();
    let sx = size as f32 / tree_size.width().max(1.0);
    let sy = size as f32 / tree_size.height().max(1.0);
    let transform = resvg::tiny_skia::Transform::from_scale(sx, sy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let raw = pixmap.data();
    let mut rgba = Vec::with_capacity(raw.len());
    for px in raw.chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            rgba.extend_from_slice(&[255, 255, 255, a]);
        }
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([size as usize, size as usize], &rgba);
    Some(ctx.load_texture(
        format!("lets_icon_{name}"),
        img,
        egui::TextureOptions::LINEAR,
    ))
}
