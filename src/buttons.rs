use eframe::egui::{self, Color32, Rect, Stroke, Vec2};

/// Shared states for painted controls. Bounds stay fixed during animation.
pub fn surface(ui: &egui::Ui, r: Rect, response: &egui::Response, selected: bool, radius: f32) {
    let enabled=ui.is_enabled() && response.enabled();
    let duration=ui.style().animation_time;
    let hover=ui.ctx().animate_bool_with_time(response.id.with("hover"),enabled&&response.hovered(),duration);
    let down=ui.ctx().animate_bool_with_time(response.id.with("press"),enabled&&response.is_pointer_button_down_on(),duration*0.6);
    let alpha=if enabled { (if selected{18.}else{0.}) + hover*14. + down*13. }else{0.};
    ui.painter().rect_filled(r.shrink(down*0.5),radius,Color32::from_white_alpha(alpha.min(42.) as u8));
    if enabled&&response.has_focus(){ui.painter().rect_stroke(r.shrink(1.),radius,Stroke::new(1.5_f32,Color32::from_white_alpha(180)),egui::StrokeKind::Inside);}
}

pub fn primary(ui: &mut egui::Ui, label: &str, size: Vec2) -> egui::Response {
    let (r,response)=ui.allocate_exact_size(size,egui::Sense::click());
    let enabled=ui.is_enabled()&&response.enabled();
    let duration=ui.style().animation_time;
    let hover=ui.ctx().animate_bool_with_time(response.id.with("hover"),enabled&&response.hovered(),duration);
    let down=ui.ctx().animate_bool_with_time(response.id.with("press"),enabled&&response.is_pointer_button_down_on(),duration*0.6);
    let fill=if enabled{Color32::from_rgb((255.-down*25.) as u8,(78.+hover*24.-down*14.) as u8,(122.+hover*20.-down*10.) as u8)}else{Color32::from_rgb(49,50,57)};
    let rect=r.shrink(down);
    ui.painter().rect_filled(rect,rect.height()*0.5,fill);
    if enabled&&response.has_focus(){ui.painter().rect_stroke(r.shrink(1.),r.height()*0.5,Stroke::new(1.5_f32,Color32::from_gray(235)),egui::StrokeKind::Inside);}
    ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,label,egui::FontId::new(14.,egui::FontFamily::Name("bold".into())),if enabled{Color32::from_rgb(20,20,25)}else{Color32::from_gray(135)});
    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,enabled,label));
    if enabled{response.on_hover_cursor(egui::CursorIcon::PointingHand)}else{response}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_primary_ignores_pointer_clicks() {
        let ctx=egui::Context::default();
        let mut fonts=egui::FontDefinitions::default();
        fonts.families.insert(egui::FontFamily::Name("bold".into()),fonts.families[&egui::FontFamily::Proportional].clone());
        ctx.set_fonts(fonts);
        let run=|events:Vec<egui::Event>| {
            let mut clicked=false;
            let _=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(400.,200.))),events,..Default::default()},|ctx|{
                egui::CentralPanel::default().show(ctx,|ui|{clicked=ui.add_enabled_ui(false,|ui|primary(ui,"Play",Vec2::new(108.,38.))).inner.clicked();});
            });clicked
        };
        run(vec![egui::Event::PointerMoved(egui::Pos2::new(30.,25.))]);
        assert!(!run(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}]));
        assert!(!run(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}]));
    }
    #[test]
    fn primary_hover_press_release_and_focus_keep_hit_bounds_stable() {
        let ctx=egui::Context::default();
        let mut fonts=egui::FontDefinitions::default();
        fonts.families.insert(egui::FontFamily::Name("bold".into()),fonts.families[&egui::FontFamily::Proportional].clone());
        ctx.set_fonts(fonts);
        let frame=|events:Vec<egui::Event>,focus:bool| {
            let mut state=(Rect::NOTHING,false,false,false,false);
            let _=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(egui::Pos2::ZERO,Vec2::new(400.,200.))),events,..Default::default()},|ctx|{
                egui::CentralPanel::default().show(ctx,|ui|{
                    let response=primary(ui,"Play",Vec2::new(108.,38.));
                    if focus{response.request_focus();}
                    state=(response.rect,response.hovered(),response.is_pointer_button_down_on(),response.clicked(),response.has_focus());
                });
            });state
        };
        let idle=frame(vec![],true);
        let hovered=frame(vec![egui::Event::PointerMoved(egui::Pos2::new(30.,25.))],false);
        assert!(hovered.1);assert!(hovered.4);
        let press=frame(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:true,modifiers:Default::default()}],false);
        assert!(press.2);assert!(!press.3);
        let release=frame(vec![egui::Event::PointerButton{pos:egui::Pos2::new(30.,25.),button:egui::PointerButton::Primary,pressed:false,modifiers:Default::default()}],false);
        assert!(release.3);
        assert_eq!(idle.0,hovered.0);assert_eq!(idle.0,press.0);assert_eq!(idle.0,release.0);
    }
}
