#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console in the exe

use global_hotkey::{hotkey::{Code, HotKey}, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use eframe::egui::{self, epaint::EllipseShape, vec2, Align2, Color32, FontId, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke};

#[derive(Clone, Copy, PartialEq)]
enum Tool { Pencil, Highlighter, Line, Arrow, Rectangle, Ellipse, Triangle, Text, Move, Eraser }

const TOOLS: [(Tool, &str, Key); 10] = [
    (Tool::Pencil, "Pen (P)", Key::P), (Tool::Highlighter, "Highlighter (H)", Key::H),
    (Tool::Line, "Line (L)", Key::L), (Tool::Arrow, "Arrow (A)", Key::A),
    (Tool::Rectangle, "Rectangle (R)", Key::R), (Tool::Ellipse, "Ellipse (E)", Key::E),
    (Tool::Triangle, "Triangle (G)", Key::G), (Tool::Text, "Text (T)", Key::T),
    (Tool::Move, "Move (M)", Key::M), (Tool::Eraser, "Eraser (X)", Key::X),
];

const COLORS: [Color32; 6] = [Color32::RED, Color32::YELLOW, Color32::GREEN, Color32::BLUE, Color32::BLACK, Color32::WHITE];

#[derive(Clone)]
struct Item {
    tool: Tool,
    points: Vec<Pos2>, // canvas coordinates
    stroke: Stroke,
    fill: Color32,
    text: String,
    size: f32,
    born: Option<f64>, // set for disappearing ink
}

impl Item {
    fn bounds(&self) -> Rect {
        let r = Rect::from_points(&self.points);
        if self.tool == Tool::Text {
            let width = self.text.chars().count() as f32 * self.size * 0.55;
            Rect::from_min_size(r.min, vec2(width, self.size))
        } else {
            r.expand(self.stroke.width.max(6.0))
        }
    }

    fn draw(&self, p: &egui::Painter, origin: Vec2) {
        let pts: Vec<Pos2> = self.points.iter().map(|q| *q + origin).collect();
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let r = Rect::from_two_pos(a, b);
        match self.tool {
            Tool::Pencil | Tool::Highlighter => { p.add(Shape::line(pts, self.stroke)); }
            Tool::Line => { p.line_segment([a, b], self.stroke); }
            Tool::Arrow => {
                p.line_segment([a, b], self.stroke);
                let back = (a - b).normalized() * (10.0 + self.stroke.width * 2.0);
                let side = back.rot90() * 0.5;
                p.line_segment([b, b + back + side], self.stroke);
                p.line_segment([b, b + back - side], self.stroke);
            }
            Tool::Rectangle => { p.rect(r, 0.0, self.fill, self.stroke); }
            Tool::Ellipse => {
                p.add(EllipseShape { center: r.center(), radius: r.size() / 2.0, fill: self.fill, stroke: self.stroke });
            }
            Tool::Triangle => {
                let corners = vec![r.center_top(), r.right_bottom(), r.left_bottom()];
                p.add(Shape::convex_polygon(corners, self.fill, self.stroke));
            }
            Tool::Text => {
                p.text(a, Align2::LEFT_TOP, &self.text, FontId::proportional(self.size), self.stroke.color);
            }
            Tool::Move | Tool::Eraser => {}
        }
    }
}

use eframe::egui::Vec2;

struct App {
    hotkeys: Option<GlobalHotKeyManager>, // must stay alive for F9 to work
    passthrough: bool,
    board: bool,
    fade: bool,
    hide: bool,
    placed: bool,
    tool: Tool,
    items: Vec<Item>,
    draft: Option<Item>,
    undo: Vec<Vec<Item>>,
    redo: Vec<Vec<Item>>,
    moving: Option<usize>,
    color: Color32,
    fill: Color32,
    use_fill: bool,
    background: Color32,
    width: f32,
    text: String,
    size: f32,
}

impl Default for App {
    fn default() -> Self {
        Self {
            hotkeys: None, passthrough: false, board: false, fade: false, hide: false, placed: false,
            tool: Tool::Pencil, items: vec![], draft: None, undo: vec![], redo: vec![], moving: None,
            color: Color32::BLACK, fill: Color32::from_rgb(120, 180, 255), use_fill: false,
            background: Color32::WHITE, width: 3.0, text: "Hello".into(), size: 24.0,
        }
    }
}

impl App {
    /// Call before any change so it can be undone.
    fn save(&mut self) {
        self.undo.push(self.items.clone());
        if self.undo.len() > 100 { self.undo.remove(0); }
        self.redo.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.items, prev));
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.items, next));
        }
    }

    /// Topmost item under the point (uses its bounding box).
    fn hit(&self, pos: Pos2) -> Option<usize> {
        self.items.iter().rposition(|i| i.bounds().contains(pos))
    }

    fn new_item(&self, pos: Pos2) -> Item {
        let stroke = if self.tool == Tool::Highlighter {
            let c = self.color;
            Stroke::new(self.width * 5.0, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 90))
        } else {
            Stroke::new(self.width, self.color)
        };
        Item {
            born: None,
            tool: self.tool,
            points: vec![pos],
            stroke,
            fill: if self.use_fill { self.fill } else { Color32::TRANSPARENT },
            text: self.text.clone(),
            size: self.size,
        }
    }

    fn add(&mut self, mut item: Item, now: f64) {
        if self.fade {
            item.born = Some(now); // temporary ink stays out of undo history
        } else {
            self.save();
        }
        self.items.push(item);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        for (tool, name, _) in TOOLS {
            ui.selectable_value(&mut self.tool, tool, name);
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            for c in COLORS {
                if ui.add(egui::Button::new("  ").fill(c)).clicked() { self.color = c; }
            }
        });
        ui.horizontal(|ui| {
            ui.color_edit_button_srgba(&mut self.color);
            ui.label("Custom color");
        });
        ui.horizontal(|ui| {
            ui.color_edit_button_srgba(&mut self.fill);
            ui.checkbox(&mut self.use_fill, "Fill shapes");
        });
        ui.add(egui::Slider::new(&mut self.width, 1.0..=30.0).text("Size"));
        if self.tool == Tool::Text {
            ui.text_edit_singleline(&mut self.text);
            ui.add(egui::Slider::new(&mut self.size, 10.0..=96.0).text("Text"));
        }
        ui.separator();
        ui.checkbox(&mut self.fade, "Disappearing ink");
        ui.checkbox(&mut self.board, "Whiteboard");
        if self.board {
            ui.color_edit_button_srgba(&mut self.background);
        }
        ui.checkbox(&mut self.hide, "Hide ink");
        ui.horizontal(|ui| {
            if ui.button("Undo").clicked() { self.undo(); }
            if ui.button("Redo").clicked() { self.redo(); }
            if ui.button("Clear").clicked() && !self.items.is_empty() {
                self.save();
                self.items.clear();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Minimize").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            if ui.button("Exit").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.label(if self.hotkeys.is_some() { "F9: draw / use PC" } else { "F9 not available" });
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let origin = response.rect.min.to_vec2();
        let bg = if self.board { self.background } else { Color32::from_black_alpha(1) };
        painter.rect_filled(response.rect, 0.0, bg);

        let pointer = response.interact_pointer_pos().map(|p| p - origin);
        let start = ui.input(|i| i.pointer.press_origin()).map(|p| p - origin);

        if response.clicked() {
            if let Some(pos) = pointer {
                if self.tool == Tool::Text && !self.text.is_empty() {
                    let item = self.new_item(pos);
                    self.add(item, ui.input(|i| i.time));
                } else if self.tool == Tool::Eraser {
                    if let Some(i) = self.hit(pos) {
                        self.save();
                        self.items.remove(i);
                    }
                }
            }
        }

        if response.drag_started() {
            if let Some(pos) = start {
                match self.tool {
                    Tool::Move => {
                        self.moving = self.hit(pos);
                        if self.moving.is_some() { self.save(); }
                    }
                    Tool::Eraser | Tool::Text => {}
                    _ => self.draft = Some(self.new_item(pos)),
                }
            }
        }

        if response.dragged() {
            if let Some(pos) = pointer {
                if let Some(d) = &mut self.draft {
                    if matches!(d.tool, Tool::Pencil | Tool::Highlighter) || d.points.len() == 1 {
                        d.points.push(pos);
                    } else {
                        d.points[1] = pos;
                    }
                }
                if let Some(i) = self.moving {
                    let delta = response.drag_delta();
                    for p in &mut self.items[i].points { *p += delta; }
                }
                if self.tool == Tool::Eraser {
                    if let Some(i) = self.hit(pos) {
                        self.save();
                        self.items.remove(i);
                    }
                }
            }
        }

        if response.drag_stopped() {
            self.moving = None;
            if let Some(item) = self.draft.take() {
                self.add(item, ui.input(|i| i.time));
            }
        }

        for item in self.items.iter().filter(|_| !self.hide).chain(self.draft.iter()) {
            item.draw(&painter, origin);
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // transparent window
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = GlobalHotKeyEvent::receiver().try_recv() {
            if event.state == HotKeyState::Pressed {
                self.passthrough = !self.passthrough;
                self.draft = None;
                self.moving = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(self.passthrough));
                if !self.passthrough {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
        }
        // Keep checking for F9 even while another app has focus.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));

        if !self.placed {
            if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::ZERO));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(m.x, m.y - 1.0)));
                self.placed = true;
            }
        }

        let now = ctx.input(|i| i.time);
        if self.moving.is_none() {
            self.items.retain(|i| i.born.map_or(true, |t| now - t < 4.0));
        }

        if self.passthrough {
            // Drawings stay visible; the mouse goes to the apps underneath.
            let painter = ctx.layer_painter(egui::LayerId::background());
            let origin = ctx.screen_rect().min.to_vec2();
            for item in self.items.iter().filter(|_| !self.hide) {
                item.draw(&painter, origin);
            }
            return;
        }

        if !ctx.wants_keyboard_input() && self.draft.is_none() && self.moving.is_none() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Y)) { self.redo(); }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) { self.undo(); }
            for (tool, _, key) in TOOLS {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) { self.tool = tool; }
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| self.canvas(ui));
        egui::Window::new("Tools")
            .default_pos([20.0, 20.0])
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(180.0);
                self.toolbar(ui);
            });
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_position([0.0, 0.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native("ScreenInk Pro", options, Box::new(|_cc| {
        let hotkeys = GlobalHotKeyManager::new()
            .ok()
            .filter(|m| m.register(HotKey::new(None, Code::F9)).is_ok());
        Ok(Box::new(App { hotkeys, ..Default::default() }))
    }))
}
