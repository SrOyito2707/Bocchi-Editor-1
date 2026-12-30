#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;

use eframe::egui;
use engine::*;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

enum Msg {
    Opened(Result<Clip, String>),
    Preview(Result<Vec<u8>, String>),
    Progress(usize, usize),
    Done(Result<String, String>),
}

/// Lee una imagen que este junto al programa y la ajusta a un cuadrado transparente.
fn load_image(name: &str, size: usize) -> Option<Vec<u8>> {
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    if !path.exists() { return None; }
    let vf = format!("scale={size}:{size}:force_original_aspect_ratio=decrease,format=rgba,\
pad={size}:{size}:(ow-iw)/2:(oh-ih)/2:color=black@0");
    let out = tool("ffmpeg").args(["-v", "error", "-i"]).arg(path)
        .args(["-frames:v", "1", "-vf", &vf, "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        .output().ok()?;
    (out.stdout.len() == size * size * 4).then_some(out.stdout)
}

/// Icono: usa icon.png junto al programa; si no existe, un triangulo de "play".
fn icon() -> egui::IconData {
    const S: usize = 64;
    let rgba = load_image("icon.png", S).unwrap_or_else(|| {
        let mut v = Vec::with_capacity(S * S * 4);
        for y in 0..S as i32 {
            for x in 0..S as i32 {
                let play = x >= 22 && x <= 48 && (y - 32).abs() * 26 <= (48 - x) * 16;
                v.extend_from_slice(if play { &[255, 255, 255, 255] } else { &[236, 112, 160, 255] });
            }
        }
        v
    });
    egui::IconData { rgba, width: S as u32, height: S as u32 }
}

fn star(p: &egui::Painter, c: egui::Pos2, r: f32, color: egui::Color32) {
    let points: Vec<egui::Pos2> = (0..10).map(|i| {
        let angle = i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2;
        let len = if i % 2 == 0 { r } else { r * 0.45 };
        c + egui::vec2(angle.cos(), angle.sin()) * len
    }).collect();
    for i in 0..10 {
        p.line_segment([points[i], points[(i + 1) % 10]], egui::Stroke::new(2.5, color));
    }
}

fn note(p: &egui::Painter, c: egui::Pos2, color: egui::Color32) {
    let stroke = egui::Stroke::new(3.0, color);
    let top = c + egui::vec2(8.0, -30.0);
    p.circle_filled(c, 9.0, color);
    p.line_segment([c + egui::vec2(8.0, 0.0), top], stroke);
    p.line_segment([top, top + egui::vec2(12.0, 10.0)], stroke);
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 600.0])
            .with_min_inner_size([760.0, 480.0])
            .with_icon(std::sync::Arc::new(icon())),
        ..Default::default()
    };
    eframe::run_native("Bocchi", options, Box::new(|cc| {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        Ok(Box::new(App::new(&cc.egui_ctx)))
    }))
}

struct App {
    welcome: bool,
    art: Option<egui::TextureHandle>,
    clips: Vec<Clip>,
    selected: usize,
    position: f64,
    dark: bool,
    height: usize,
    status: String,
    busy: bool,
    previewing: bool,
    shown: String, // estado al que corresponde la vista previa
    texture: Option<egui::TextureHandle>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    work: PathBuf,
}

impl App {
    fn new(ctx: &egui::Context) -> App {
        // Imagen opcional del usuario para la pantalla de bienvenida
        let art = load_image("welcome.png", 320).map(|data| {
            let img = egui::ColorImage::from_rgba_unmultiplied([320, 320], &data);
            ctx.load_texture("welcome", img, egui::TextureOptions::LINEAR)
        });
        let (tx, rx) = channel();
        App { welcome: true, art, clips: Vec::new(), selected: 0, position: 0.0, dark: true, height: 480,
            status: "Agrega o arrastra videos e imagenes".into(), busy: false, previewing: false,
            shown: String::new(), texture: None, tx, rx,
            work: std::env::temp_dir().join(format!("bocchi-{}", std::process::id())) }
    }

    fn open_files(&self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            for p in paths {
                let _ = tx.send(Msg::Opened(open(&p)));
                ctx.request_repaint();
            }
        });
    }

    fn export_to(&mut self, ctx: &egui::Context, out: PathBuf) {
        self.busy = true;
        let (tx, ctx, clips, h) = (self.tx.clone(), ctx.clone(), self.clips.clone(), self.height);
        let work = self.work.join("export");
        thread::spawn(move || {
            let total = clips.len();
            let result = export(&clips, &out, h, &work, &|i| {
                let _ = tx.send(Msg::Progress(i, total));
                ctx.request_repaint();
            });
            let _ = tx.send(Msg::Done(result.map(|_| format!("Video guardado en {}", out.display()))));
            ctx.request_repaint();
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Opened(Ok(c)) => { self.clips.push(c); self.select(self.clips.len() - 1); }
                Msg::Opened(Err(e)) => self.status = e,
                Msg::Preview(r) => {
                    self.previewing = false;
                    match r {
                        Ok(data) => {
                            let img = egui::ColorImage::from_rgba_unmultiplied([PREVIEW_W, PREVIEW_H], &data);
                            self.texture = Some(ctx.load_texture("preview", img, egui::TextureOptions::LINEAR));
                        }
                        Err(e) => { self.texture = None; self.status = e; }
                    }
                }
                Msg::Progress(i, n) => self.status = if i < n {
                    format!("Exportando clip {} de {n}...", i + 1)
                } else {
                    "Uniendo clips...".into()
                },
                Msg::Done(r) => { self.busy = false; self.status = r.unwrap_or_else(|e| e); }
            }
        }
    }

    fn select(&mut self, i: usize) {
        self.selected = i;
        self.position = self.clips.get(i).map_or(0.0, |c| c.start);
    }

    /// Pide un cuadro solo cuando algo cambio y no hay otro en camino.
    fn refresh_preview(&mut self, ctx: &egui::Context) {
        let Some(c) = self.clips.get(self.selected).cloned() else { self.texture = None; return; };
        let key = format!("{c:?}{:.2}", self.position);
        if self.previewing || key == self.shown || ctx.input(|i| i.pointer.any_down()) { return; }
        self.shown = key;
        self.previewing = true;
        let (tx, ctx, at, work) = (self.tx.clone(), ctx.clone(), self.position, self.work.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::Preview(preview(&c, at, &work)));
            ctx.request_repaint();
        });
    }

    fn play(&mut self) {
        let Some(c) = self.clips.get(self.selected) else { return };
        let Source::Video(p) = &c.source else { self.status = "Solo se reproducen videos".into(); return };
        let work = self.work.join("play");
        let result = std::fs::create_dir_all(&work).map_err(|e| e.to_string())
            .and_then(|_| video_filter(c, 640, 360, &work))
            .and_then(|vf| {
                let mut cmd = tool("ffplay");
                cmd.current_dir(&work).args(["-v", "error", "-autoexit", "-window_title", "Bocchi"])
                    .args(["-ss", &format!("{:.3}", c.start), "-t", &format!("{:.3}", c.duration())])
                    .args(["-vf", &vf]);
                if c.mute { cmd.arg("-an"); }
                cmd.arg("-i").arg(p).spawn().map(|_| ()).map_err(|e| format!("No encuentro ffplay: {e}"))
            });
        if let Err(e) = result { self.status = e; }
    }

    fn welcome_screen(&mut self, ctx: &egui::Context) {
        let pink = egui::Color32::from_rgb(244, 154, 190);
        let deep = egui::Color32::from_rgb(190, 55, 115);
        let white = egui::Color32::WHITE;
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pink)).show(ctx, |ui| {
            let r = ui.max_rect();
            let p = ui.painter().clone();
            let at = |x: f32, y: f32| egui::pos2(r.left() + r.width() * x, r.top() + r.height() * y);

            for (x, y, size) in [(0.08, 0.14, 26.0), (0.90, 0.20, 34.0), (0.16, 0.80, 18.0),
                                 (0.84, 0.82, 24.0), (0.24, 0.34, 12.0), (0.76, 0.50, 14.0)] {
                star(&p, at(x, y), size, white);
            }
            for (x, y) in [(0.14, 0.52), (0.87, 0.62), (0.78, 0.12), (0.22, 0.16)] {
                note(&p, at(x, y), deep);
            }

            p.text(egui::pos2(r.center().x, r.top() + 60.0), egui::Align2::CENTER_CENTER,
                "Welcome to Bocchi", egui::FontId::proportional(46.0), white);
            p.text(egui::pos2(r.center().x, r.top() + 105.0), egui::Align2::CENTER_CENTER,
                "A lightweight video editor", egui::FontId::proportional(18.0), deep);

            let side = (r.height() - 250.0).clamp(120.0, 320.0);
            let middle = egui::pos2(r.center().x, r.center().y + 15.0);
            match &self.art {
                Some(t) => {
                    let area = egui::Rect::from_center_size(middle, egui::vec2(side, side));
                    ui.put(area, egui::Image::new((t.id(), area.size())));
                }
                None => {
                    p.circle_filled(middle, side * 0.4, white);
                    note(&p, middle + egui::vec2(-4.0, 12.0), deep);
                }
            }

            let button = egui::Button::new(egui::RichText::new("Start editing").size(22.0).color(white))
                .fill(deep).rounding(24.0);
            let area = egui::Rect::from_center_size(
                egui::pos2(r.center().x, r.bottom() - 60.0), egui::vec2(230.0, 48.0));
            if ui.put(area, button).clicked() { self.welcome = false; }
        });
    }

    fn clip_list(&mut self, ui: &mut egui::Ui) {
        ui.heading("Clips");
        let mut clicked = None;
        egui::ScrollArea::vertical().max_height(ui.available_height() - 70.0).show(ui, |ui| {
            for (i, c) in self.clips.iter().enumerate() {
                let label = format!("{}. {} ({:.1}s)", i + 1, c.name(), c.duration());
                if ui.selectable_label(i == self.selected, label).clicked() { clicked = Some(i); }
            }
        });
        if let Some(i) = clicked { self.select(i); }
        let (i, n) = (self.selected, self.clips.len());
        ui.horizontal(|ui| {
            if ui.button("Subir").clicked() && i > 0 && i < n { self.clips.swap(i, i - 1); self.selected -= 1; }
            if ui.button("Bajar").clicked() && i + 1 < n { self.clips.swap(i, i + 1); self.selected += 1; }
            if ui.button("Quitar").clicked() && i < n {
                self.clips.remove(i);
                self.select(i.min(n.saturating_sub(2)));
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Duplicar").clicked() && i < n { self.clips.insert(i + 1, self.clips[i].clone()); }
            if ui.button("+ Fondo").clicked() {
                self.clips.push(Clip::new(Source::Color, 60.0, false));
                self.select(n);
            }
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui) {
        ui.heading("Editar");
        let Some(c) = self.clips.get_mut(self.selected) else { ui.label("Sin clip"); return };
        if matches!(c.source, Source::Video(_)) {
            let len = c.length;
            ui.label("Inicio y fin (segundos)");
            if ui.add(egui::Slider::new(&mut c.start, 0.0..=len).fixed_decimals(1)).changed() {
                c.start = c.start.min(len - 0.1).max(0.0);
                c.end = c.end.max(c.start + 0.1);
                self.position = c.start;
            }
            if ui.add(egui::Slider::new(&mut c.end, 0.0..=len).fixed_decimals(1)).changed() {
                c.end = c.end.max(0.1);
                c.start = c.start.min(c.end - 0.1);
                self.position = c.end - 0.1;
            }
            ui.checkbox(&mut c.mute, "Silenciar");
        } else {
            ui.add(egui::Slider::new(&mut c.end, 0.5..=60.0).text("segundos"));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Girar izq.").clicked() { c.rotation = (c.rotation + 270) % 360; }
            if ui.button("Girar der.").clicked() { c.rotation = (c.rotation + 90) % 360; }
        });
        ui.checkbox(&mut c.flip_h, "Voltear horizontal");
        ui.checkbox(&mut c.flip_v, "Voltear vertical");
        egui::ComboBox::from_label("Filtro").selected_text(c.filter.name()).show_ui(ui, |ui| {
            for f in Filter::ALL { ui.selectable_value(&mut c.filter, f, f.name()); }
        });
        ui.separator();
        ui.label("Texto");
        ui.text_edit_multiline(&mut c.text);
        ui.add(egui::Slider::new(&mut c.text_size, 4..=20).text("tamaño"));
        ui.horizontal(|ui| {
            for (v, name) in ["Arriba", "Centro", "Abajo"].iter().enumerate() {
                ui.selectable_value(&mut c.text_pos, v as u32, *name);
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.welcome {
            self.welcome_screen(ctx);
            return;
        }
        self.receive(ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() && !self.busy { self.open_files(ctx, dropped); }

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.strong("Bocchi");
                ui.add_enabled_ui(!self.busy, |ui| {
                    if ui.button("+ Agregar").clicked() {
                        let files = rfd::FileDialog::new()
                            .add_filter("Video e imagen", &["mp4", "mkv", "mov", "avi", "webm", "png", "jpg", "jpeg", "bmp"])
                            .pick_files();
                        if let Some(f) = files { self.open_files(ctx, f); }
                    }
                    egui::ComboBox::from_id_salt("res").selected_text(format!("{}p", self.height)).show_ui(ui, |ui| {
                        for h in [360, 480, 720] { ui.selectable_value(&mut self.height, h, format!("{h}p")); }
                    });
                    if ui.button("Exportar").clicked() {
                        let file = rfd::FileDialog::new().add_filter("MP4", &["mp4"])
                            .set_file_name("mi_video.mp4").save_file();
                        if let Some(f) = file { self.export_to(ctx, f); }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if self.dark { "Tema claro" } else { "Tema oscuro" }).clicked() {
                        self.dark = !self.dark;
                        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
                    }
                });
            });
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.busy { ui.spinner(); }
                ui.label(&self.status);
            });
        });
        egui::SidePanel::left("clips").exact_width(210.0).show(ctx, |ui| self.clip_list(ui));
        egui::SidePanel::right("props").exact_width(250.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.properties(ui));
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(t) = &self.texture {
                let w = ui.available_width();
                ui.image((t.id(), egui::vec2(w, w * PREVIEW_H as f32 / PREVIEW_W as f32)));
            }
            let mut play = false;
            if let Some(c) = self.clips.get(self.selected).cloned() {
                if matches!(c.source, Source::Video(_)) {
                    ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(100.0);
                    ui.add(egui::Slider::new(&mut self.position, c.start..=(c.end - 0.1).max(c.start)).fixed_decimals(1));
                    ui.horizontal(|ui| {
                        play = ui.button("Reproducir").clicked();
                        if ui.button("Cortar aqui").clicked() {
                            match c.split(self.position) {
                                Some((a, b)) => {
                                    self.clips[self.selected] = a;
                                    self.clips.insert(self.selected + 1, b);
                                    self.select(self.selected + 1);
                                }
                                None => self.status = "Mueve la barra lejos de los bordes para cortar".into(),
                            }
                        }
                    });
                }
            }
            if play { self.play(); }
        });
        self.refresh_preview(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = std::fs::remove_dir_all(&self.work);
    }
}
