//! Componentes visuais do painel: paleta, tipografia e widgets reutilizáveis.
//! Tudo é desenhado com egui puro, sem dependências extras.
use eframe::egui::*;

// Paleta
pub const BG: Color32 = Color32::from_rgb(15, 17, 24);
pub const SIDEBAR: Color32 = Color32::from_rgb(20, 23, 32);
pub const CARD: Color32 = Color32::from_rgb(24, 27, 37);
pub const RAISED: Color32 = Color32::from_rgb(42, 46, 62);
pub const LINE: Color32 = Color32::from_rgb(45, 49, 64);
pub const FIELD: Color32 = Color32::from_rgb(13, 15, 22);
pub const INK: Color32 = Color32::from_rgb(241, 243, 250);
pub const BODY: Color32 = Color32::from_rgb(208, 212, 226);
pub const MUTED: Color32 = Color32::from_rgb(166, 173, 190);
pub const PLACEHOLDER: Color32 = Color32::from_rgb(124, 131, 150);
pub const PURPLE: Color32 = Color32::from_rgb(155, 130, 255);
pub const BRAND: Color32 = Color32::from_rgb(112, 88, 230);
pub const GREEN: Color32 = Color32::from_rgb(76, 221, 166);
pub const RED: Color32 = Color32::from_rgb(255, 128, 142);
pub const DANGER: Color32 = Color32::from_rgb(128, 48, 74);
pub const AMBER: Color32 = Color32::from_rgb(245, 190, 92);
pub const BLUE: Color32 = Color32::from_rgb(128, 186, 255);

// Escala tipográfica
pub const TITLE: f32 = 28.;
pub const H2: f32 = 18.;
pub const TEXT: f32 = 14.;
pub const SMALL: f32 = 13.;
pub const CAPTION: f32 = 12.;

/// Mistura duas cores (t = 0 devolve `a`, t = 1 devolve `b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn text(ui: &mut Ui, s: impl Into<String>, size: f32, color: Color32) -> Response {
    ui.label(RichText::new(s.into()).size(size).color(color))
}

/// Texto que corta com "…" quando falta espaço (o texto completo aparece ao passar o mouse).
pub fn text_truncated(ui: &mut Ui, s: &str, size: f32, color: Color32) {
    ui.add(Label::new(RichText::new(s).size(size).color(color)).truncate());
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    text(ui, title, TITLE, INK);
    ui.add_space(2.);
    text(ui, subtitle, TEXT, MUTED);
    ui.add_space(22.);
}

/// Título de seção com ações alinhadas à direita.
pub fn section(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            text(ui, title, H2, INK);
            text(ui, subtitle, SMALL, MUTED);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), actions);
    });
    ui.add_space(10.);
}

pub fn card(ui: &mut Ui, f: impl FnOnce(&mut Ui)) -> Rect {
    let w = ui.available_width();
    Frame::new()
        .fill(CARD)
        .corner_radius(14)
        .inner_margin(20)
        .stroke(Stroke::new(1_f32, LINE))
        .show(ui, |ui| {
            ui.set_width((w - 42.).max(100.));
            f(ui);
        })
        .response
        .rect
}

/// Cartão com uma faixa colorida à esquerda indicando o estado.
pub fn card_accent(ui: &mut Ui, accent: Color32, f: impl FnOnce(&mut Ui)) {
    let r = card(ui, f);
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(r.left() + 1., r.top() + 16.), pos2(r.left() + 4., r.bottom() - 16.)),
        2,
        accent,
    );
}

/// Título de cartão com um selo opcional à direita.
pub fn card_title(ui: &mut Ui, title: &str, badge_: Option<(&str, Color32)>) {
    ui.horizontal(|ui| {
        text(ui, title, H2, INK);
        if let Some((s, c)) = badge_ {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| badge(ui, s, c));
        }
    });
}

pub fn stat_card(ui: &mut Ui, label: &str, value: &str, caption: &str, color: Color32) {
    card(ui, |ui| {
        text(ui, label, CAPTION, MUTED);
        ui.add_space(4.);
        text(ui, value, 30., color);
        text_truncated(ui, caption, CAPTION, MUTED);
    });
}

/// Caixa de aviso colorida, ocupando a largura disponível.
pub fn callout(ui: &mut Ui, title: &str, body: &str, color: Color32) {
    let w = ui.available_width();
    Frame::new()
        .fill(mix(CARD, color, 0.10))
        .stroke(Stroke::new(1_f32, mix(CARD, color, 0.35)))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width((w - 30.).max(100.));
            text(ui, title, SMALL, color);
            ui.add(Label::new(RichText::new(body).size(SMALL).color(BODY)).wrap());
        });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Secondary,
    Danger,
}

pub fn button(ui: &mut Ui, label: &str, tone: Tone) -> Response {
    button_ex(ui, label, tone, 0., None)
}

/// Botão com estados de hover, clique, foco e desabilitado.
/// `disabled` traz o motivo, exibido ao passar o mouse.
pub fn button_ex(
    ui: &mut Ui,
    label: &str,
    tone: Tone,
    min_width: f32,
    disabled: Option<&str>,
) -> Response {
    let enabled = disabled.is_none();
    let color = if enabled { INK } else { PLACEHOLDER };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(TEXT), color);
    let size = vec2((galley.size().x + 32.).max(min_width), 38.);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let base = match tone {
            Tone::Primary => BRAND,
            Tone::Secondary => RAISED,
            Tone::Danger => DANGER,
        };
        let fill = if !enabled {
            mix(base, CARD, 0.6)
        } else if response.is_pointer_button_down_on() {
            mix(base, Color32::BLACK, 0.15)
        } else if response.hovered() {
            mix(base, Color32::WHITE, 0.12)
        } else {
            base
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 9, fill);
        if response.has_focus() {
            painter.rect_stroke(rect, 9, Stroke::new(2_f32, PURPLE), StrokeKind::Outside);
        }
        painter.galley(rect.center() - galley.size() / 2., galley, color);
    }
    match disabled {
        None => response = response.on_hover_cursor(CursorIcon::PointingHand),
        Some(reason) => response = response.on_hover_text(reason),
    }
    response
}

/// Opção grande e selecionável (escolha de plataforma).
pub fn option_tile(ui: &mut Ui, title: &str, subtitle: &str, selected: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::RadioButton, true, selected, format!("{title} {subtitle}"))
    });
    let hovered = response.hovered();
    let fill = if selected {
        Color32::from_rgb(40, 34, 72)
    } else if hovered {
        Color32::from_rgb(22, 25, 36)
    } else {
        FIELD
    };
    let stroke = if selected || response.has_focus() {
        PURPLE
    } else if hovered {
        Color32::from_rgb(78, 84, 106)
    } else {
        LINE
    };
    let p = ui.painter();
    p.rect_filled(rect, 12, fill);
    p.rect_stroke(rect, 12, Stroke::new(1.5_f32, stroke), StrokeKind::Inside);
    let dot = pos2(rect.left() + 26., rect.center().y);
    p.circle_stroke(dot, 8., Stroke::new(1.5_f32, if selected { PURPLE } else { MUTED }));
    if selected {
        p.circle_filled(dot, 4., PURPLE);
    }
    let x = rect.left() + 48.;
    p.text(pos2(x, rect.center().y - 10.), Align2::LEFT_CENTER, title, FontId::proportional(16.), INK);
    p.text(pos2(x, rect.center().y + 11.), Align2::LEFT_CENTER, subtitle, FontId::proportional(SMALL), MUTED);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn badge(ui: &mut Ui, s: &str, c: Color32) {
    Frame::new()
        .fill(mix(CARD, c, 0.14))
        .corner_radius(20)
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(7., 7.), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, c);
                text(ui, s, CAPTION, c);
            });
        });
}

/// Contador pequeno, desenhado na borda direita de `r`. Texto vazio vira um ponto.
fn pill(ui: &Ui, r: Rect, s: &str, c: Color32) {
    let p = ui.painter();
    if s.is_empty() {
        p.circle_filled(pos2(r.right() - 8., r.center().y), 4., c);
        return;
    }
    let galley = p.layout_no_wrap(s.to_owned(), FontId::proportional(CAPTION), c);
    let size = galley.size() + vec2(16., 6.);
    let rect = Rect::from_center_size(pos2(r.right() - size.x / 2., r.center().y), size);
    p.rect_filled(rect, 10, mix(SIDEBAR, c, 0.18));
    p.galley(rect.center() - galley.size() / 2., galley, c);
}

pub fn field_label(ui: &mut Ui, s: &str) {
    text(ui, s, SMALL, INK);
}

pub fn field_note(ui: &mut Ui, s: &str, c: Color32) {
    ui.add(Label::new(RichText::new(s).size(CAPTION).color(c)).wrap());
}

pub fn input(ui: &mut Ui, value: &mut String, hint: &str, password: bool) -> Response {
    let w = ui.available_width();
    input_w(ui, value, hint, password, w)
}

pub fn input_w(ui: &mut Ui, value: &mut String, hint: &str, password: bool, width: f32) -> Response {
    ui.add_sized(
        [width, 40.],
        TextEdit::singleline(value)
            .hint_text(RichText::new(hint).color(PLACEHOLDER))
            .password(password)
            .text_color(INK)
            .background_color(FIELD)
            .margin(vec2(12., 10.)),
    )
}

#[derive(Clone, Copy)]
pub enum Icon {
    Grid,
    Tv,
    Package,
    User,
    Gear,
    List,
    Stack,
}

pub fn icon(ui: &mut Ui, kind: Icon, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(22., 22.), Sense::hover());
    let p = ui.painter();
    let st = Stroke::new(1.7_f32, color);
    let pt = |a: f32, b: f32| pos2(r.min.x + a, r.min.y + b);
    match kind {
        Icon::Grid => {
            for (a, b) in [(2., 2.), (12., 2.), (2., 12.), (12., 12.)] {
                p.rect_stroke(Rect::from_min_size(pt(a, b), vec2(7., 7.)), 2, st, StrokeKind::Inside);
            }
        }
        Icon::Tv => {
            p.rect_stroke(Rect::from_min_size(pt(2., 3.), vec2(18., 13.)), 3, st, StrokeKind::Inside);
            p.line_segment([pt(7., 20.), pt(15., 20.)], st);
            p.line_segment([pt(11., 16.), pt(11., 20.)], st);
        }
        Icon::Package => {
            p.rect_stroke(Rect::from_min_size(pt(3., 4.), vec2(16., 15.)), 2, st, StrokeKind::Inside);
            p.line_segment([pt(3., 8.), pt(19., 8.)], st);
            p.line_segment([pt(11., 9.), pt(11., 15.)], st);
            p.line_segment([pt(8., 12.), pt(11., 15.)], st);
            p.line_segment([pt(14., 12.), pt(11., 15.)], st);
        }
        Icon::User => {
            p.circle_stroke(pt(11., 7.5), 4., st);
            let arc: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let t = std::f32::consts::PI * (1. + i as f32 / 16.);
                    pt(11., 20.) + vec2(t.cos(), t.sin()) * 7.5
                })
                .collect();
            p.add(Shape::line(arc, st));
        }
        Icon::Gear => {
            p.circle_stroke(pt(11., 11.), 7., st);
            p.circle_stroke(pt(11., 11.), 3., st);
            for a in 0..8 {
                let t = a as f32 * std::f32::consts::TAU / 8.;
                let d = vec2(t.cos(), t.sin());
                p.line_segment([pt(11., 11.) + d * 7., pt(11., 11.) + d * 10.], st);
            }
        }
        Icon::Stack => {
            // Três camadas empilhadas (dependências).
            for (i, y) in [5., 11., 17.].into_iter().enumerate() {
                let pts = vec![pt(11., y - 4.), pt(20., y), pt(11., y + 4.), pt(2., y)];
                if i == 0 {
                    p.add(Shape::closed_line(pts, st));
                } else {
                    p.add(Shape::line(vec![pt(2., y), pt(11., y + 4.), pt(20., y)], st));
                }
            }
        }
        Icon::List => {
            for i in 0..3 {
                let a = 5. + i as f32 * 6.;
                p.line_segment([pt(7., a), pt(20., a)], st);
                p.circle_filled(pt(3., a), 1.5, color);
            }
        }
    }
}

pub fn nav_item(
    ui: &mut Ui,
    kind: Icon,
    title: &str,
    selected: bool,
    trailing: Option<(String, Color32)>,
) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, title));
    let bg = if selected {
        Color32::from_rgb(54, 44, 96)
    } else if response.hovered() {
        Color32::from_rgb(33, 37, 50)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, 9, bg);
    if selected {
        ui.painter()
            .rect_filled(Rect::from_min_size(r.min + vec2(0., 9.), vec2(3., 26.)), 2, PURPLE);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(r, 9, Stroke::new(1.5_f32, PURPLE), StrokeKind::Inside);
    }
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(r.shrink2(vec2(13., 0.)))
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            icon(ui, kind, if selected { PURPLE } else { MUTED });
            ui.add_space(6.);
            text(ui, title, 15., if selected { INK } else { MUTED });
        },
    );
    if let Some((s, c)) = trailing {
        pill(ui, r.shrink2(vec2(10., 0.)), &s, c);
    }
    // A área externa mantém texto, ícone e contador clicáveis.
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Cor de destaque para uma linha de log, a partir do conteúdo.
pub fn log_color(line: &str) -> Color32 {
    let l = line.to_lowercase();
    if ["error", "erro", "falh", "fail", "exception", "inválid", "invalid", "not found"]
        .iter()
        .any(|k| l.contains(k))
    {
        RED
    } else if ["warn", "aviso"].iter().any(|k| l.contains(k)) {
        AMBER
    } else {
        BODY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn log_colors_follow_severity() {
        assert_eq!(log_color("[Subgen] ERROR: torch"), RED);
        assert_eq!(log_color("[tv] Falha ao criar grupo"), RED);
        assert_eq!(log_color("[apk] WARNING: deprecated"), AMBER);
        assert_eq!(log_color("[Dublantio] Servidor pronto"), BODY);
    }
    #[test]
    fn mix_interpolates() {
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 0.), Color32::BLACK);
        assert_eq!(mix(Color32::BLACK, Color32::WHITE, 1.), Color32::WHITE);
    }
}
