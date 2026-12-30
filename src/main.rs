#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;

use eframe::egui;
use engine::*;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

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

const GIF: usize = 130;

/// Cuadros del GIF que el usuario ponga junto al programa (maximo 60).
fn load_gif(name: &str) -> Option<Vec<u8>> {
    let path = std::env::current_exe().ok()?.parent()?.join(name);
    if !path.exists() { return None; }
    let vf = format!("fps=10,scale={GIF}:{GIF}:force_original_aspect_ratio=decrease,format=rgba,\
pad={GIF}:{GIF}:(ow-iw)/2:(oh-ih)/2:color=black@0");
    let out = tool("ffmpeg").args(["-v", "error", "-i"]).arg(path)
        .args(["-vf", &vf, "-frames:v", "60", "-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        .output().ok()?;
    (!out.stdout.is_empty()).then_some(out.stdout)
}

/// Deja elegir un archivo y lo guarda junto al programa con el nombre `name`.
fn replace_asset(name: &str, types: &[&str]) -> Option<Result<(), String>> {
    let from = rfd::FileDialog::new().add_filter("Imagen", types).pick_file()?;
    let Some(to) = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))) else {
        return Some(Err("No encuentro la carpeta del programa".into()));
    };
    if from == to { return Some(Ok(())); }
    let ok = if name.ends_with(".gif") {
        std::fs::copy(&from, &to).is_ok()
    } else {
        tool("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(&from).args(["-frames:v", "1"]).arg(&to)
            .status().is_ok_and(|s| s.success())
    };
    Some(if ok { Ok(()) } else { Err("No se pudo guardar la imagen".into()) })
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
            .with_inner_size([1220.0, 700.0])
            .with_min_inner_size([1000.0, 600.0])
            .with_icon(std::sync::Arc::new(icon())),
        ..Default::default()
    };
    eframe::run_native("Bocchi", options, Box::new(|cc| {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        Ok(Box::new(App::new(&cc.egui_ctx)))
    }))
}

const ACCENT: egui::Color32 = egui::Color32::from_rgb(226, 90, 145);
const FPS: u32 = 12;

#[derive(Clone, Copy, PartialEq)]
enum LeftTab { Media, Audio, Text, Filters, Effects, Stickers, Transitions }

#[derive(Clone, Copy, PartialEq)]
enum RightTab { Video, Speed, Adjust }

#[derive(Clone, Copy)]
enum Drag { Seek, Left(usize), Right(usize), Move(usize), Box(f32) }

/// Ventana que se muestra mientras se exporta.
#[derive(Default)]
struct ExportView {
    thumb: Option<egui::TextureHandle>,
    gif: Vec<egui::TextureHandle>,
    done: usize,
    total: usize,
    message: Option<String>,
}

enum Msg {
    Opened(Result<Clip, String>),
    Music(Result<Music, String>),
    Frozen(usize, Result<Clip, String>),
    Preview(Result<Vec<u8>, String>),
    Thumb(String, Option<Vec<u8>>),
    Progress(usize, usize),
    ExportThumb(Option<Vec<u8>>),
    Gif(Vec<u8>),
    Done(Result<String, String>),
}

enum Play { Frame(f64, Vec<u8>), End(Option<String>) }

struct Player { rx: Receiver<Play>, stop: Arc<AtomicBool> }

impl Drop for Player {
    fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); }
}

struct Kill(Option<Child>);

impl Drop for Kill {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 { let _ = c.kill(); let _ = c.wait(); }
    }
}

/// Reproduce desde `from`. Solo hay un cuadro en memoria a la vez.
fn play_thread(p: Project, from: f64, work: PathBuf, stop: Arc<AtomicBool>, tx: SyncSender<Play>, ctx: egui::Context) {
    let end = |e: Option<String>| { let _ = tx.send(Play::End(e)); ctx.request_repaint(); };
    let Some((first, mut offset)) = p.locate(from) else { return end(None) };
    let _music = Kill(p.music.as_ref().and_then(|m| play_music(m, from, p.total() - from).spawn().ok()));
    for (i, c) in p.clips.iter().enumerate().skip(first) {
        if stop.load(Ordering::Relaxed) { return; }
        let child = stream(i.checked_sub(1).map(|x| &p.clips[x]), c, offset, FPS, p.aspect.preview(), &work).and_then(|mut cmd| cmd.spawn().map_err(|e| e.to_string()));
        let mut video = match child { Ok(v) => Kill(Some(v)), Err(e) => return end(Some(e)) };
        let Some(mut out) = video.0.as_mut().and_then(|v| v.stdout.take()) else { return end(None) };
        let (pw, ph) = p.aspect.preview();
        let mut buf = vec![0u8; pw * ph * 4];
        if out.read_exact(&mut buf).is_err() { offset = 0.0; continue; }
        let _audio = Kill(play_audio(c, offset).and_then(|mut a| a.spawn().ok()));
        let clock = Instant::now();
        let base = p.start_of(i) + offset;
        let mut n = 0u32;
        loop {
            if stop.load(Ordering::Relaxed) { return; }
            let due = n as f64 / FPS as f64;
            let now = clock.elapsed().as_secs_f64();
            if due > now { thread::sleep(Duration::from_secs_f64(due - now)); }
            // Si la PC va atrasada se saltan cuadros para seguir al audio
            if now - due < 0.25 {
                let _ = tx.try_send(Play::Frame(base + due, buf.clone()));
                ctx.request_repaint();
            }
            n += 1;
            if out.read_exact(&mut buf).is_err() { break; }
        }
        let left = c.duration() - offset - clock.elapsed().as_secs_f64();
        if left > 0.0 { thread::sleep(Duration::from_secs_f64(left.min(1.0))); }
        offset = 0.0;
    }
    end(None);
}

struct App {
    welcome: bool,
    saved: Option<Project>, // lo ultimo que se exporto bien
    pending: Project,
    asking: bool,
    closing: bool,
    art: Option<egui::TextureHandle>,
    project: Project,
    history: History,
    selected: usize,
    time: f64,
    zoom: f32, // pixeles por segundo
    drag: Option<Drag>,
    left: LeftTab,
    right: RightTab,
    dark: bool,
    help: bool,
    marked: BTreeSet<usize>, // clips seleccionados ademas del principal
    decor: Option<egui::TextureHandle>,
    exporting: Option<ExportView>,
    height: usize,
    status: String,
    busy: bool,
    previewing: bool,
    shown: String,
    texture: Option<egui::TextureHandle>,
    thumbs: HashMap<String, Option<egui::TextureHandle>>,
    thumbing: bool,
    player: Option<Player>,
    playing: Project,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    work: PathBuf,
}

fn thumb_key(c: &Clip) -> String { format!("{:?}{:.0}", c.source, c.start) }

fn image_from(ctx: &egui::Context, name: &str, w: usize, h: usize, data: &[u8]) -> egui::TextureHandle {
    let img = egui::ColorImage::from_rgba_unmultiplied([w, h], data);
    ctx.load_texture(name, img, egui::TextureOptions::LINEAR)
}

impl App {
    fn new(ctx: &egui::Context) -> App {
        // Imagen opcional del usuario para la pantalla de bienvenida
        let art = load_image("welcome.png", 320).map(|data| image_from(ctx, "welcome", 320, 320, &data));
        let decor = load_image("decor.png", 200).map(|d| image_from(ctx, "decor", 200, 200, &d));
        for (theme, panel, window) in [
            (egui::Theme::Dark, egui::Color32::from_rgb(25, 20, 29), egui::Color32::from_rgb(36, 29, 42)),
            (egui::Theme::Light, egui::Color32::from_rgb(253, 242, 247), egui::Color32::from_rgb(255, 250, 252)),
        ] {
            ctx.style_mut_of(theme, |s| {
                s.visuals.panel_fill = panel;
                s.visuals.window_fill = window;
            });
        }
        ctx.all_styles_mut(|s| {
            s.visuals.selection.bg_fill = ACCENT;
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            for w in [&mut s.visuals.widgets.inactive, &mut s.visuals.widgets.hovered, &mut s.visuals.widgets.active] {
                w.rounding = 6.0.into();
            }
        });
        let (tx, rx) = channel();
        App { saved: None, pending: Project::default(), asking: false, closing: false, welcome: true, art, project: Project::default(), history: History::default(), selected: 0,
            time: 0.0, zoom: 40.0, drag: None, left: LeftTab::Media, right: RightTab::Video, dark: true, help: false, marked: BTreeSet::new(), decor, exporting: None,
            height: 480, status: "Importa o arrastra videos e imagenes".into(), busy: false,
            previewing: false, shown: String::new(), texture: None, thumbs: HashMap::new(),
            thumbing: false, player: None, playing: Project::default(), tx, rx,
            work: std::env::temp_dir().join(format!("bocchi-{}", std::process::id())) }
    }

    fn job(&self, ctx: &egui::Context, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn import(&self, ctx: &egui::Context) {
        let files = rfd::FileDialog::new()
            .add_filter("Video e imagen", &["mp4", "mkv", "mov", "avi", "webm", "png", "jpg", "jpeg", "bmp"])
            .pick_files();
        for p in files.into_iter().flatten() { self.job(ctx, move || Msg::Opened(open(&p))); }
    }

    fn add_music(&self, ctx: &egui::Context) {
        let file = rfd::FileDialog::new()
            .add_filter("Audio", &["mp3", "wav", "m4a", "aac", "ogg", "flac", "mp4"]).pick_file();
        if let Some(p) = file { self.job(ctx, move || Msg::Music(open_music(&p))); }
    }

    fn export_dialog(&mut self, ctx: &egui::Context) {
        let Some(out) = rfd::FileDialog::new().add_filter("MP4", &["mp4"])
            .set_file_name("mi_video.mp4").save_file() else { return };
        self.stop();
        self.busy = true;
        self.pending = self.project.clone();
        let (tx, ctx2, project, h) = (self.tx.clone(), ctx.clone(), self.project.clone(), self.height);
        let work = self.work.join("export");
        let thumbs = self.work.join("export-thumb");
        self.exporting = Some(ExportView { total: project.clips.len(), ..Default::default() });
        self.job(ctx, move || {
            let total = project.clips.len();
            if let Some(frames) = load_gif("export.gif") { let _ = tx.send(Msg::Gif(frames)); }
            let result = export(&project, &out, h, &work, &|i| {
                if let Some(c) = project.clips.get(i) {
                    let middle = c.source_time(c.duration() / 2.0);
                    let _ = tx.send(Msg::ExportThumb(frame(c, middle, PREVIEW_W, PREVIEW_H, &thumbs).ok()));
                }
                let _ = tx.send(Msg::Progress(i, total));
                ctx2.request_repaint();
            });
            Msg::Done(result.map(|_| format!("Video guardado en {}", out.display())))
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Opened(Ok(c)) => {
                    self.project.clips.push(c);
                    self.select(self.project.clips.len() - 1);
                }
                Msg::Opened(Err(e)) => self.status = e,
                Msg::Music(Ok(m)) => self.project.music = Some(m),
                Msg::Music(Err(e)) => self.status = e,
                Msg::Frozen(i, Ok(c)) => {
                    let i = (i + 1).min(self.project.clips.len());
                    self.project.clips.insert(i, c);
                    self.select(i);
                }
                Msg::Frozen(_, Err(e)) => self.status = e,
                Msg::Preview(r) => {
                    self.previewing = false;
                    match r {
                        Ok(d) => {
                            let (w, h) = self.project.aspect.preview();
                            if d.len() == w * h * 4 { self.texture = Some(image_from(ctx, "preview", w, h, &d)); }
                        }
                        Err(e) => { self.texture = None; self.status = e; }
                    }
                }
                Msg::Thumb(key, data) => {
                    self.thumbing = false;
                    let tex = data.map(|d| image_from(ctx, &key, 80, 46, &d));
                    self.thumbs.insert(key, tex);
                }
                Msg::Progress(i, n) => {
                    if let Some(v) = &mut self.exporting { (v.done, v.total) = (i, n); }
                }
                Msg::ExportThumb(data) => {
                    if let Some(v) = &mut self.exporting {
                        v.thumb = data.map(|d| image_from(ctx, "export-thumb", PREVIEW_W, PREVIEW_H, &d));
                    }
                }
                Msg::Gif(data) => {
                    if let Some(v) = &mut self.exporting {
                        v.gif = data.chunks_exact(GIF * GIF * 4)
                            .map(|f| image_from(ctx, "gif", GIF, GIF, f)).collect();
                    }
                }
                Msg::Done(r) => {
                    self.busy = false;
                    if r.is_ok() { self.saved = Some(self.pending.clone()); }
                    self.status = r.unwrap_or_else(|e| e);
                    if let Some(v) = &mut self.exporting { v.message = Some(self.status.clone()); }
                }
            }
        }
    }

    fn select(&mut self, i: usize) {
        self.marked.clear();
        self.selected = i;
        self.time = self.project.start_of(i);
    }

    fn stop(&mut self) {
        self.player = None;
        self.shown.clear();
    }

    fn toggle_play(&mut self, ctx: &egui::Context) {
        if self.player.is_some() { return self.stop(); }
        if self.project.clips.is_empty() { return; }
        if self.time >= self.project.total() - 0.1 { self.time = 0.0; }
        let (tx, rx) = sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let (p, from, work, flag, ctx) =
            (self.project.clone(), self.time, self.work.join("play"), stop.clone(), ctx.clone());
        thread::spawn(move || play_thread(p, from, work, flag, tx, ctx));
        self.playing = self.project.clone();
        self.player = Some(Player { rx, stop });
    }

    fn follow_player(&mut self, ctx: &egui::Context) {
        if self.player.is_some() && self.playing != self.project { self.stop(); }
        let mut ended = None;
        if let Some(player) = &self.player {
            while let Ok(m) = player.rx.try_recv() {
                match m {
                    Play::Frame(t, d) => {
                        self.time = t;
                        let (w, h) = self.playing.aspect.preview();
                        self.texture = Some(image_from(ctx, "preview", w, h, &d));
                        if let Some((i, _)) = self.project.locate(t) { self.selected = i; }
                    }
                    Play::End(e) => ended = Some(e),
                }
            }
        }
        if let Some(e) = ended {
            self.stop();
            match e {
                Some(e) => self.status = e,
                None => self.time = self.project.total(),
            }
        }
    }

    /// Cuadro quieto y miniaturas: un proceso de cada tipo como maximo.
    fn refresh_images(&mut self, ctx: &egui::Context) {
        if !self.thumbing {
            let next = self.project.clips.iter().find(|c| !self.thumbs.contains_key(&thumb_key(c))).cloned();
            if let Some(c) = next {
                self.thumbing = true;
                let work = self.work.join("thumb");
                self.job(ctx, move || {
                    let key = thumb_key(&c);
                    let plain = Clip::new(c.source.clone(), c.length, false);
                    Msg::Thumb(key, frame(&plain, c.start, 80, 46, &work).ok())
                });
            }
        }
        if self.player.is_some() { return; }
        let Some((i, offset)) = self.project.locate(self.time) else { self.texture = None; return };
        let c = self.project.clips[i].clone();
        let at = c.source_time(offset);
        let (w, h) = self.project.aspect.preview();
        let key = format!("{c:?}{at:.1}{w}");
        if self.previewing || key == self.shown { return; }
        self.shown = key;
        self.previewing = true;
        let work = self.work.join("preview");
        self.job(ctx, move || Msg::Preview(frame(&c, at, w, h, &work)));
    }

    fn split(&mut self) {
        let Some((i, offset)) = self.project.locate(self.time) else { return };
        self.marked.clear();
        let c = &self.project.clips[i];
        match c.split(c.start + offset * c.speed) {
            Some((a, b)) => {
                self.project.clips[i] = a;
                self.project.clips.insert(i + 1, b);
                self.selected = i + 1;
            }
            None => self.status = "Mueve el cursor lejos de los bordes para cortar".into(),
        }
    }

    /// Indices seleccionados, de menor a mayor.
    fn selection(&self) -> Vec<usize> {
        let mut all = self.marked.clone();
        all.insert(self.selected);
        all.into_iter().filter(|&i| i < self.project.clips.len()).collect()
    }

    /// Mueve los clips seleccionados juntos, antes de la posicion `to`.
    fn move_selection(&mut self, to: usize) {
        let chosen = self.selection();
        let to = to - chosen.iter().filter(|&&i| i < to).count();
        let mut block = Vec::new();
        for &i in chosen.iter().rev() { block.insert(0, self.project.clips.remove(i)); }
        let count = block.len();
        for (n, c) in block.into_iter().enumerate() { self.project.clips.insert(to + n, c); }
        self.select(to);
        self.marked.extend(to..to + count);
    }

    fn delete(&mut self) {
        let chosen = self.selection();
        self.marked.clear();
        if !chosen.is_empty() {
            for &i in chosen.iter().rev() { self.project.clips.remove(i); }
            self.selected = self.selected.min(self.project.clips.len().saturating_sub(1));
            self.time = self.time.min(self.project.total());
        }
    }

    fn undo(&mut self, redo: bool) {
        self.stop();
        self.marked.clear();
        if redo { self.history.redo(&mut self.project); } else { self.history.undo(&mut self.project); }
        self.selected = self.selected.min(self.project.clips.len().saturating_sub(1));
        self.time = self.time.min(self.project.total());
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() { return; }
        let key = |m: egui::Modifiers, k: egui::Key| ctx.input_mut(|i| i.consume_key(m, k));
        if key(egui::Modifiers::COMMAND, egui::Key::Z) { self.undo(false); }
        if key(egui::Modifiers::COMMAND, egui::Key::Y) { self.undo(true); }
        if key(egui::Modifiers::NONE, egui::Key::Space) { self.toggle_play(ctx); }
        if key(egui::Modifiers::NONE, egui::Key::S) { self.split(); }
        if key(egui::Modifiers::NONE, egui::Key::Delete) { self.delete(); }
        if key(egui::Modifiers::COMMAND, egui::Key::A) { self.marked.extend(0..self.project.clips.len()); }
    }

    fn duplicate(&mut self) {
        let chosen = self.selection();
        let Some(&last) = chosen.last() else { return };
        let copies: Vec<Clip> = chosen.iter().map(|&i| self.project.clips[i].clone()).collect();
        for (n, c) in copies.into_iter().enumerate() { self.project.clips.insert(last + 1 + n, c); }
        self.select(last + 1);
        self.marked.extend(last + 1..last + 1 + chosen.len());
    }

    fn menus(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("Archivo", |ui| {
                if ui.button("Nuevo proyecto").clicked() {
                    self.stop();
                    self.marked.clear();
                    self.project = Project::default();
                    (self.selected, self.time) = (0, 0.0);
                    ui.close_menu();
                }
                if ui.button("Importar...").clicked() { ui.close_menu(); self.import(ctx); }
                if ui.button("Agregar musica...").clicked() { ui.close_menu(); self.add_music(ctx); }
                if ui.add_enabled(!self.busy, egui::Button::new("Exportar...")).clicked() {
                    ui.close_menu();
                    self.export_dialog(ctx);
                }
            });
            ui.menu_button("Editar", |ui| {
                if ui.button("Deshacer  Ctrl+Z").clicked() { ui.close_menu(); self.undo(false); }
                if ui.button("Rehacer  Ctrl+Y").clicked() { ui.close_menu(); self.undo(true); }
                if ui.button("Cortar  S").clicked() { ui.close_menu(); self.split(); }
                if ui.button("Duplicar").clicked() { ui.close_menu(); self.duplicate(); }
                if ui.button("Borrar  Supr").clicked() { ui.close_menu(); self.delete(); }
            });
            ui.menu_button("Ver", |ui| {
                if ui.button("Tema claro / oscuro").clicked() { ui.close_menu(); self.toggle_theme(ctx); }
                if ui.button("Cambiar GIF de exportacion...").clicked() {
                    ui.close_menu();
                    if let Some(r) = replace_asset("export.gif", &["gif"]) {
                        self.status = r.map_or_else(|e| e, |_| "GIF cambiado".into());
                    }
                }
                if ui.button("Pantalla de inicio").clicked() { ui.close_menu(); self.stop(); self.welcome = true; }
            });
            if ui.button("Atajos").clicked() { self.help = !self.help; }
        });
        egui::Window::new("Atajos de teclado").open(&mut self.help).collapsible(false).resizable(false)
            .show(ctx, |ui| {
                for line in ["Espacio: reproducir o pausar", "S: cortar en el cursor", "Supr: borrar el clip",
                             "Ctrl+Z: deshacer", "Ctrl+Y: rehacer", "Arrastrar bordes: recortar",
                             "Arrastrar el centro de un clip: moverlo",
                             "Arrastrar sobre clips sin elegir: seleccionar varios", "Ctrl+clic o Mayus+clic: elegir varios", "Ctrl+A: elegir todos"] {
                    ui.label(line);
                }
            });
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.dark = !self.dark;
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Bocchi").strong().size(18.0).color(ACCENT));
            if ui.add_enabled(self.history.can_undo(), egui::Button::new("Deshacer")).clicked() { self.undo(false); }
            if ui.add_enabled(self.history.can_redo(), egui::Button::new("Rehacer")).clicked() { self.undo(true); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let export = egui::Button::new(egui::RichText::new("Exportar").color(egui::Color32::WHITE)).fill(ACCENT);
                if ui.add_enabled(!self.busy, export).clicked() { self.export_dialog(ctx); }
                for (a, name) in Aspect::ALL.iter().rev() {
                    ui.selectable_value(&mut self.project.aspect, *a, *name);
                }
                egui::ComboBox::from_id_salt("res").selected_text(format!("{}p", self.height)).show_ui(ui, |ui| {
                    for h in [360, 480, 720, 1080] { ui.selectable_value(&mut self.height, h, format!("{h}p")); }
                });
                if ui.button(if self.dark { "Tema claro" } else { "Tema oscuro" }).clicked() {
                    self.toggle_theme(ctx);
                }
            });
        });
    }

    fn left_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            for (tab, name) in [(LeftTab::Media, "Medios"), (LeftTab::Audio, "Audio"), (LeftTab::Text, "Texto"),
                                (LeftTab::Filters, "Filtros"), (LeftTab::Effects, "Efectos"), (LeftTab::Stickers, "Stickers"), (LeftTab::Transitions, "Transiciones")] {
                ui.selectable_value(&mut self.left, tab, name);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.left {
            LeftTab::Media => self.media_tab(ui, ctx),
            LeftTab::Audio => self.audio_tab(ui, ctx),
            LeftTab::Text => self.text_tab(ui),
            LeftTab::Filters => self.filters_tab(ui, 0..32),
            LeftTab::Effects => self.filters_tab(ui, 32..Filter::ALL.len()),
            LeftTab::Stickers => self.stickers_tab(ui),
            LeftTab::Transitions => self.transitions_tab(ui),
        });
    }

    fn media_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if ui.button("+ Importar").clicked() { self.import(ctx); }
        if ui.button("+ Fondo negro").clicked() {
            self.project.clips.push(Clip::new(Source::Color, 60.0, false));
            self.select(self.project.clips.len() - 1);
        }
        let mut clicked = None;
        for (i, c) in self.project.clips.iter().enumerate() {
            let label = format!("{}. {}", i + 1, c.name());
            if ui.selectable_label(i == self.selected, label).clicked() { clicked = Some(i); }
        }
        if let Some(i) = clicked { self.select(i); }
        ui.horizontal(|ui| {
            let i = self.selected;
            if ui.button("Mover antes").clicked() && i > 0 && i < self.project.clips.len() {
                self.project.clips.swap(i, i - 1);
                self.select(i - 1);
            }
            if ui.button("Mover despues").clicked() && i + 1 < self.project.clips.len() {
                self.project.clips.swap(i, i + 1);
                self.select(i + 1);
            }
        });
    }

    fn audio_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label("Musica de fondo");
        if ui.button("+ Elegir musica").clicked() { self.add_music(ctx); }
        let mut remove = false;
        if let Some(m) = &mut self.project.music {
            ui.label(m.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            ui.add(egui::Slider::new(&mut m.volume, 0..=200).text("%"));
            remove = ui.button("Quitar musica").clicked();
        }
        if remove { self.project.music = None; }
        ui.separator();
        ui.label("Sonido del clip");
        if let Some(c) = self.project.clips.get_mut(self.selected) {
            ui.checkbox(&mut c.mute, "Silenciar");
            ui.add(egui::Slider::new(&mut c.volume, 0..=200).text("%"));
        }
    }

    fn text_tab(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label("Primero agrega un clip"); return };
        ui.label("Texto del clip");
        ui.text_edit_multiline(&mut c.text);
        ui.add(egui::Slider::new(&mut c.text_size, 4..=20).text("tamaño"));
        ui.horizontal(|ui| {
            for (v, name) in ["Arriba", "Centro", "Abajo"].iter().enumerate() {
                ui.selectable_value(&mut c.text_pos, v as u32, *name);
            }
        });
        ui.label("Color");
        ui.horizontal_wrapped(|ui| {
            for (i, (_, name)) in TEXT_COLORS.iter().enumerate() {
                ui.selectable_value(&mut c.text_color, i as u32, *name);
            }
        });
        ui.checkbox(&mut c.text_box, "Fondo detras del texto");
    }

    fn stickers_tab(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label("Primero agrega un clip"); return };
        ui.horizontal_wrapped(|ui| {
            for (i, (symbol, name, _)) in STICKERS.iter().enumerate() {
                let on = c.stickers.contains(&i);
                if ui.selectable_label(on, format!("{symbol} {name}")).clicked() {
                    if on { c.stickers.retain(|&x| x != i); } else { c.stickers.push(i); }
                }
            }
        });
        ui.add(egui::Slider::new(&mut c.sticker_x, 0..=100).text("horizontal"));
        ui.add(egui::Slider::new(&mut c.sticker_y, 0..=100).text("vertical"));
    }

    fn filters_tab(&mut self, ui: &mut egui::Ui, range: std::ops::Range<usize>) {
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label("Primero agrega un clip"); return };
        ui.label("Puedes combinar varios");
        ui.horizontal_wrapped(|ui| {
            for &f in &Filter::ALL[range] {
                let on = if f == Filter::None { c.filters.is_empty() } else { c.filters.contains(&f) };
                if ui.selectable_label(on, f.name()).clicked() {
                    if f == Filter::None { c.filters.clear(); }
                    else if on { c.filters.retain(|&x| x != f); }
                    else { c.filters.push(f); }
                }
            }
        });
        ui.separator();
        ui.label("Intensidad del filtro");
        ui.add(egui::Slider::new(&mut c.strength, 0..=100).text("%"));
        let chosen = (c.filters.clone(), c.strength);
        ui.separator();
        if ui.button("Aplicar a todos").clicked() {
            for c in &mut self.project.clips { (c.filters, c.strength) = chosen.clone(); }
        }
    }

    fn transitions_tab(&mut self, ui: &mut egui::Ui) {
        let index = self.selected;
        let Some(c) = self.project.clips.get_mut(index) else { ui.label("Primero agrega un clip"); return };
        ui.label(egui::RichText::new("Desde el clip anterior").strong());
        if index == 0 {
            ui.label("Elegi el segundo clip o uno posterior");
        } else {
            ui.horizontal_wrapped(|ui| {
                for (id, name) in TRANSITIONS { ui.selectable_value(&mut c.transition, id, name); }
            });
        }
        let chosen = c.transition;
        if index > 0 && ui.button("Aplicar a todos").clicked() {
            for c in self.project.clips.iter_mut().skip(1) { c.transition = chosen; }
        }
        ui.separator();
        let Some(c) = self.project.clips.get_mut(index) else { return };
        let names = [(Fade::None, "Ninguno"), (Fade::Black, "Fundido negro"), (Fade::White, "Destello blanco")];
        ui.label("Al empezar el clip");
        for (f, name) in names { ui.selectable_value(&mut c.fade_in, f, name); }
        ui.label("Al terminar el clip");
        for (f, name) in names { ui.selectable_value(&mut c.fade_out, f, name); }
    }

    fn right_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, name) in [(RightTab::Video, "Video"), (RightTab::Speed, "Velocidad"), (RightTab::Adjust, "Ajustes")] {
                ui.selectable_value(&mut self.right, tab, name);
            }
        });
        ui.separator();
        let tab = self.right;
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label("Sin clip"); return };
        ui.label(egui::RichText::new(c.name()).strong().color(ACCENT));
        ui.label(format!("Duracion: {:.1} s", c.duration()));
        if ui.button("Restablecer clip").clicked() {
            let mut fresh = Clip::new(c.source.clone(), c.length, c.has_audio);
            (fresh.start, fresh.end) = (c.start, c.end);
            *c = fresh;
        }
        ui.separator();
        match tab {
            RightTab::Video => {
                ui.add(egui::Slider::new(&mut c.zoom, 100..=300).text("zoom %"));
                ui.horizontal(|ui| {
                    if ui.button("Girar izq.").clicked() { c.rotation = (c.rotation + 270) % 360; }
                    if ui.button("Girar der.").clicked() { c.rotation = (c.rotation + 90) % 360; }
                });
                ui.checkbox(&mut c.flip_h, "Espejo horizontal");
                ui.checkbox(&mut c.flip_v, "Espejo vertical");
                if !matches!(c.source, Source::Video(_)) {
                    ui.add(egui::Slider::new(&mut c.end, 0.5..=60.0).text("segundos"));
                }
            }
            RightTab::Speed => {
                if matches!(c.source, Source::Video(_)) {
                    ui.add(egui::Slider::new(&mut c.speed, 0.25..=4.0).logarithmic(true).text("x"));
                    ui.horizontal_wrapped(|ui| {
                        for v in [0.5, 1.0, 1.5, 2.0] { ui.selectable_value(&mut c.speed, v, format!("{v}x")); }
                    });
                } else {
                    ui.label("Solo para videos");
                }
            }
            RightTab::Adjust => {
                ui.add(egui::Slider::new(&mut c.brightness, -100..=100).text("brillo"));
                ui.add(egui::Slider::new(&mut c.contrast, -100..=100).text("contraste"));
                ui.add(egui::Slider::new(&mut c.saturation, -100..=100).text("saturacion"));
                ui.add(egui::Slider::new(&mut c.hue, -180..=180).text("tono"));
                ui.add(egui::Slider::new(&mut c.temperature, -100..=100).text("temperatura"));
                ui.add(egui::Slider::new(&mut c.exposure, -100..=100).text("exposicion"));
                ui.add(egui::Slider::new(&mut c.fade, 0..=100).text("desvanecido"));
                ui.add(egui::Slider::new(&mut c.sharpness, 0..=100).text("nitidez"));
                ui.add(egui::Slider::new(&mut c.blur, 0..=100).text("desenfoque"));
                ui.add(egui::Slider::new(&mut c.vignette, 0..=100).text("viñeta"));
                ui.add(egui::Slider::new(&mut c.grain, 0..=100).text("granulado"));
                if ui.button("Restablecer ajustes").clicked() {
                    (c.brightness, c.contrast, c.saturation, c.hue) = (0, 0, 0, 0);
                    (c.temperature, c.exposure, c.fade, c.sharpness) = (0, 0, 0, 0);
                    (c.blur, c.vignette, c.grain) = (0, 0, 0);
                }
            }
        }
    }

    /// Repite en los otros clips seleccionados lo que se cambio en el principal.
    fn spread_changes(&mut self, index: usize, before: Option<Clip>) {
        if index != self.selected || self.marked.is_empty() { return; }
        let (Some(old), Some(new)) = (before, self.project.clips.get(index).cloned()) else { return };
        if old == new || old.source != new.source { return; }
        for i in self.selection() {
            if i != index { spread(&old, &new, &mut self.project.clips[i]); }
        }
    }

    /// Imagen decorativa del costado: decor.png junto al programa.
    fn decor_card(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            let (area, _) = ui.allocate_exact_size(egui::vec2(130.0, 130.0), egui::Sense::hover());
            match &self.decor {
                Some(t) => { ui.put(area, egui::Image::new((t.id(), area.size()))); }
                None => {
                    let p = ui.painter().clone();
                    p.rect_filled(area, 16.0, egui::Color32::from_rgb(244, 154, 190));
                    star(&p, area.center() + egui::vec2(-28.0, -18.0), 22.0, egui::Color32::WHITE);
                    note(&p, area.center() + egui::vec2(20.0, 26.0), egui::Color32::WHITE);
                }
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            if ui.button("Cortar (S)").clicked() { self.split(); }
            if ui.button("Borrar").clicked() { self.delete(); }
            if ui.button("Duplicar").clicked() { self.duplicate(); }
            if ui.button("Congelar cuadro").clicked() {
                if let Some((i, offset)) = self.project.locate(self.time) {
                    let c = self.project.clips[i].clone();
                    let work = self.work.join("freeze");
                    self.job(ctx, move || Msg::Frozen(i, freeze(&c, c.source_time(offset), &work)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Ajustar").clicked() {
                    let width = (ctx.screen_rect().width() - 60.0).max(200.0);
                    self.zoom = (width / self.project.total().max(1.0) as f32).clamp(8.0, 150.0);
                }
                ui.add(egui::Slider::new(&mut self.zoom, 8.0..=150.0).show_value(false).text("Zoom"));
            });
        });
    }

    fn timeline(&mut self, ui: &mut egui::Ui) {
        const PAD: f32 = 8.0;
        let width = (self.project.total() as f32 * self.zoom + 200.0).max(ui.available_width());
        egui::ScrollArea::horizontal().auto_shrink([false, false]).drag_to_scroll(false).show(ui, |ui| {
            let (area, response) = ui.allocate_exact_size(egui::vec2(width, 112.0), egui::Sense::click_and_drag());
            let p = ui.painter().clone();
            let (zoom, left) = (self.zoom, area.left() + PAD);
            let x_of = |t: f64| left + t as f32 * zoom;
            let text = ui.visuals().text_color();
            let font = egui::FontId::proportional(11.0);

            // Regla de tiempo
            let step = if zoom > 60.0 { 1 } else if zoom > 20.0 { 5 } else { 15 };
            let mut s = 0;
            while x_of(s as f64) < area.right() {
                p.text(egui::pos2(x_of(s as f64), area.top()), egui::Align2::LEFT_TOP,
                    format!("{:02}:{:02}", s / 60, s % 60), font.clone(), text);
                s += step;
            }

            // Pista de video
            let mut rects = Vec::new();
            let mut t = 0.0;
            for (i, c) in self.project.clips.iter().enumerate() {
                let r = egui::Rect::from_min_max(egui::pos2(x_of(t), area.top() + 18.0),
                    egui::pos2(x_of(t + c.duration()), area.top() + 80.0));
                t += c.duration();
                rects.push(r);
                if !ui.is_rect_visible(r) { continue; }
                p.rect_filled(r, 4.0, egui::Color32::from_rgb(80, 50, 70));
                let inside = p.with_clip_rect(r.intersect(p.clip_rect()));
                if let Some(Some(tex)) = self.thumbs.get(&thumb_key(c)) {
                    let mut x = r.left();
                    while x < r.right() {
                        let tile = egui::Rect::from_min_size(egui::pos2(x, r.top() + 16.0), egui::vec2(80.0, 46.0));
                        if ui.is_rect_visible(tile) {
                            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                            inside.image(tex.id(), tile, uv, egui::Color32::WHITE);
                        }
                        x += 80.0;
                    }
                }
                inside.text(r.left_top() + egui::vec2(6.0, 2.0), egui::Align2::LEFT_TOP,
                    format!("{}  {:.1}s", c.name(), c.duration()), font.clone(), egui::Color32::WHITE);
                let chosen = i == self.selected || self.marked.contains(&i);
                let border = if chosen { egui::Stroke::new(2.5, ACCENT) }
                    else { egui::Stroke::new(1.0, egui::Color32::GRAY) };
                p.rect_stroke(r, 4.0, border);
                if i > 0 && !c.transition.is_empty() {
                    p.circle_filled(r.left_center(), 8.0, ACCENT);
                    p.text(r.left_center(), egui::Align2::CENTER_CENTER, "T", font.clone(), egui::Color32::WHITE);
                }
                if i == self.selected {
                    for x in [r.left() + 3.0, r.right() - 3.0] {
                        p.line_segment([egui::pos2(x, r.top() + 14.0), egui::pos2(x, r.bottom() - 14.0)],
                            egui::Stroke::new(4.0, egui::Color32::WHITE));
                    }
                }
            }

            // Pista de musica
            if let Some(m) = &self.project.music {
                let r = egui::Rect::from_min_max(egui::pos2(left, area.top() + 86.0),
                    egui::pos2(x_of(self.project.total()).max(left + 120.0), area.top() + 108.0));
                p.rect_filled(r, 4.0, egui::Color32::from_rgb(50, 70, 130));
                let name = m.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                p.text(r.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, name, font, egui::Color32::WHITE);
            }

            // Raton: mover el cursor o recortar desde los bordes de un clip
            let time_at = |x: f32| ((x - left) / zoom).max(0.0) as f64;
            if response.drag_started() {
                let origin = ui.input(|i| i.pointer.press_origin());
                self.drag = origin.map(|pos| {
                    if pos.y < area.top() + 18.0 { return Drag::Seek; }
                    for (i, r) in rects.iter().enumerate() {
                        if pos.y < r.top() || pos.y > r.bottom() || !r.expand(4.0).contains(pos) { continue; }
                        let edge = (r.width() / 4.0).min(9.0);
                        let chosen = i == self.selected || self.marked.contains(&i);
                        let left_edge = pos.x - r.left() < edge;
                        if left_edge || r.right() - pos.x < edge {
                            if chosen { self.marked.insert(self.selected); } else { self.marked.clear(); }
                            self.selected = i;
                            return if left_edge { Drag::Left(i) } else { Drag::Right(i) };
                        }
                        // Un clip ya elegido se mueve; si no, se dibuja el recuadro
                        return if chosen { Drag::Move(i) } else { Drag::Box(pos.x) };
                    }
                    Drag::Box(pos.x)
                });
            }
            if response.dragged() {
                let delta = (response.drag_delta().x / zoom) as f64;
                match self.drag {
                    Some(Drag::Left(i)) | Some(Drag::Right(i)) => {
                        let is_left = matches!(self.drag, Some(Drag::Left(_)));
                        for n in self.selection() { self.project.clips[n].trim(is_left, delta); }
                        let start = self.project.start_of(i);
                        let length = self.project.clips.get(i).map_or(0.0, |c| c.duration());
                        self.time = if is_left { start } else { start + (length - 0.05).max(0.0) };
                    }
                    Some(Drag::Seek) => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            self.time = time_at(pos.x).min(self.project.total());
                            if let Some((i, _)) = self.project.locate(self.time) { self.selected = i; }
                        }
                        if self.player.is_some() { self.stop(); }
                    }
                    Some(Drag::Box(x0)) => {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let (a, b) = (x0.min(pos.x), x0.max(pos.x));
                            let hit: Vec<usize> = (0..rects.len())
                                .filter(|&i| rects[i].right() >= a && rects[i].left() <= b).collect();
                            self.marked = hit.iter().copied().collect();
                            if let Some(&first) = hit.first() { self.selected = first; }
                            let sel = egui::Rect::from_x_y_ranges(a..=b, area.top() + 18.0..=area.top() + 80.0);
                            p.rect_filled(sel, 2.0, ACCENT.gamma_multiply(0.3));
                        }
                    }
                    Some(Drag::Move(_)) | None => {}
                }
            }
            // Mover un clip: la linea blanca marca donde va a quedar
            if let Some(Drag::Move(from)) = self.drag {
                if let Some(pos) = response.interact_pointer_pos() {
                    let to = rects.iter().filter(|r| r.center().x < pos.x).count();
                    let x = rects.get(to).map_or_else(|| x_of(self.project.total()), |r| r.left());
                    p.line_segment([egui::pos2(x, area.top() + 16.0), egui::pos2(x, area.top() + 82.0)],
                        egui::Stroke::new(4.0, egui::Color32::WHITE));
                    if response.drag_stopped() && from < self.project.clips.len() {
                        self.move_selection(to.min(self.project.clips.len()));
                    }
                }
            }
            if response.drag_stopped() { self.drag = None; }
            if response.clicked() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.stop();
                    self.time = time_at(pos.x).min(self.project.total());
                    let (ctrl, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                    if let Some((i, _)) = self.project.locate(self.time) {
                        if shift {
                            self.marked.extend(i.min(self.selected)..=i.max(self.selected));
                        } else if ctrl {
                            self.marked.insert(self.selected);
                            if !self.marked.remove(&i) { self.marked.insert(i); self.selected = i; }
                            else if let Some(&other) = self.marked.iter().next() { self.selected = other; }
                        } else {
                            self.marked.clear();
                            self.selected = i;
                        }
                    }
                }
            }

            let x = x_of(self.time);
            p.line_segment([egui::pos2(x, area.top()), egui::pos2(x, area.bottom())], egui::Stroke::new(2.0, ACCENT));
            p.circle_filled(egui::pos2(x, area.top() + 14.0), 5.0, ACCENT);
        });
    }

    fn player_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let size = ui.available_size();
        let max = egui::vec2(size.x, (size.y - 34.0).max(60.0));
        let (pw, ph) = self.project.aspect.preview();
        let ratio = pw as f32 / ph as f32;
        let w = max.x.min(max.y * ratio);
        let (area, _) = ui.allocate_exact_size(max, egui::Sense::hover());
        let screen = egui::Rect::from_center_size(area.center(), egui::vec2(w, w / ratio));
        ui.painter().rect_filled(screen, 0.0, egui::Color32::BLACK);
        if let Some(t) = &self.texture {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(t.id(), screen, uv, egui::Color32::WHITE);
        }
        ui.horizontal(|ui| {
            let total = self.project.total();
            let mut jump = None;
            if ui.button("|<").clicked() { jump = Some(0.0); }
            if ui.button("-1s").clicked() { jump = Some(self.time - 1.0); }
            if ui.button("+1s").clicked() { jump = Some(self.time + 1.0); }
            if ui.button(">|").clicked() { jump = Some(total); }
            if let Some(t) = jump {
                self.stop();
                self.time = t.clamp(0.0, total);
                if let Some((i, _)) = self.project.locate(self.time) { self.selected = i; }
            }
            if ui.button(if self.player.is_some() { "Pausa" } else { "Reproducir" }).clicked() { self.toggle_play(ctx); }
            let fmt = |t: f64| format!("{:02}:{:04.1}", (t / 60.0) as u32, t % 60.0);
            ui.label(format!("{} / {}", fmt(self.time), fmt(self.project.total())));
        });
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some(v) = &self.exporting else { return };
        let mut close = false;
        egui::Window::new("Exportando video").collapsible(false).resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(340.0);
                if let Some(t) = &v.thumb {
                    ui.add(egui::Image::new((t.id(), egui::vec2(340.0, 191.0))));
                }
                let time = ui.input(|i| i.time);
                let (area, _) = ui.allocate_exact_size(egui::vec2(340.0, 130.0), egui::Sense::hover());
                if v.gif.is_empty() {
                    // Animacion propia si no hay un export.gif
                    for i in 0..5 {
                        let jump = ((time * 5.0 + i as f64 * 0.8).sin() * 18.0) as f32;
                        let at = egui::pos2(area.left() + 40.0 + i as f32 * 65.0, area.center().y + 20.0 + jump);
                        note(&ui.painter().clone(), at, ACCENT);
                    }
                } else {
                    let t = &v.gif[(time * 10.0) as usize % v.gif.len()];
                    let square = egui::Rect::from_center_size(area.center(), egui::vec2(130.0, 130.0));
                    ui.put(square, egui::Image::new((t.id(), square.size())));
                }
                match &v.message {
                    Some(m) => {
                        ui.label(m);
                        close = ui.button("Cerrar").clicked();
                    }
                    None => {
                        let progress = v.done as f32 / (v.total + 1) as f32;
                        ui.add(egui::ProgressBar::new(progress).show_percentage());
                        ui.label(if v.done < v.total {
                            format!("Procesando clip {} de {}", v.done + 1, v.total)
                        } else {
                            "Uniendo clips...".into()
                        });
                    }
                }
            });
        if close { self.exporting = None; }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn welcome_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| ui.vertical_centered(|ui| {
                ui.add_space(32.0);
                ui.label(egui::RichText::new("Bocchi Editor").size(44.0).strong().color(ACCENT));
                ui.label(egui::RichText::new("Editor de video liviano y de codigo abierto").size(16.0));
                ui.add_space(16.0);
                if let Some(t) = &self.art { ui.add(egui::Image::new((t.id(), egui::vec2(160.0, 160.0)))); }
                let big = |text: &str| egui::Button::new(egui::RichText::new(text).size(18.0))
                    .min_size(egui::vec2(280.0, 44.0)).rounding(8.0);
                let start = if self.project.clips.is_empty() { "+ Nuevo proyecto" } else { "Continuar editando" };
                if ui.add(big(start).fill(ACCENT)).clicked() { self.welcome = false; }
                if ui.add(big("Importar videos o imagenes")).clicked() {
                    self.welcome = false;
                    self.import(ctx);
                }
                ui.add_space(24.0);
                ui.columns(3, |cols| {
                    for (col, (title, text)) in cols.iter_mut().zip([
                        ("1. Importa", "Arrastra tus archivos a la ventana."),
                        ("2. Edita", "Corta, combina filtros y efectos, agrega stickers y transiciones."),
                        ("3. Exporta", "Guarda en MP4, de 360p a 1080p."),
                    ]) {
                        col.group(|ui| {
                            ui.set_min_height(70.0);
                            ui.label(egui::RichText::new(title).strong().size(16.0));
                            ui.label(text);
                        });
                    }
                });
            }));
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let unsaved = !self.project.clips.is_empty() && self.saved.as_ref() != Some(&self.project);
        if ctx.input(|i| i.viewport().close_requested()) && unsaved && !self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.asking = true;
        }
        if self.asking {
            egui::Window::new("Video sin guardar").collapsible(false).resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("Todavia no exportaste tus cambios. ¿Seguro que quieres cerrar?");
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() { self.asking = false; }
                        if ui.button("Cerrar sin guardar").clicked() {
                            (self.asking, self.closing) = (false, true);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
        }
        if self.welcome {
            self.welcome_screen(ctx);
            return;
        }
        self.receive(ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped { self.job(ctx, move || Msg::Opened(open(&p))); }
        self.shortcuts(ctx);
        self.follow_player(ctx);

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            self.menus(ui, ctx);
            ui.separator();
            self.top_bar(ui, ctx);
        });
        egui::TopBottomPanel::bottom("timeline").exact_height(178.0).show(ctx, |ui| {
            self.toolbar(ui, ctx);
            self.timeline(ui);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.busy { ui.spinner(); }
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{} clips  |  {:.1} s  |  {}p",
                        self.project.clips.len(), self.project.total(), self.height));
                });
            });
        });
        egui::SidePanel::left("tools").exact_width(250.0).show(ctx, |ui| {
            let index = self.selected;
            let before = self.project.clips.get(index).cloned();
            self.left_panel(ui, ctx);
            self.spread_changes(index, before);
        });
        egui::SidePanel::right("props").exact_width(250.0).show(ctx, |ui| {
            egui::TopBottomPanel::bottom("decor").exact_height(170.0).show_inside(ui, |ui| self.decor_card(ui));
            let index = self.selected;
            let before = self.project.clips.get(index).cloned();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.right_panel(ui));
            self.spread_changes(index, before);
        });
        egui::CentralPanel::default().show(ctx, |ui| self.player_view(ui, ctx));

        // Cada cambio terminado queda como un paso de "Deshacer"
        if !ctx.input(|i| i.pointer.any_down()) && !ctx.wants_keyboard_input() {
            self.history.commit(&self.project);
        }
        self.export_window(ctx);
        self.refresh_images(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.player = None;
        let _ = std::fs::remove_dir_all(&self.work);
    }
}
