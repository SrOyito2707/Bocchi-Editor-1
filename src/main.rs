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
    let from = rfd::FileDialog::new().add_filter(tr("Imagen"), types).pick_file()?;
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
    Some(if ok { Ok(()) } else { Err(tr("No se pudo guardar la imagen").into()) })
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

static ENGLISH: AtomicBool = AtomicBool::new(false);
fn english() -> bool { ENGLISH.load(Ordering::Relaxed) }
fn language_file() -> PathBuf { drafts_dir().with_file_name("idioma.txt") }
fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
    let _ = std::fs::create_dir_all(drafts_dir());
    let _ = std::fs::write(language_file(), if on { "en" } else { "es" });
}
/// Devuelve el texto en el idioma elegido.
fn tr(es: &'static str) -> &'static str {
    if !english() { return es; }
    TEXTS.iter().find(|t| t.0 == es).map_or(es, |t| t.1)
}
const TEXTS: &[(&str, &str)] = &[("Lomografia", "Lomography"), ("Blanqueado", "Bleach bypass"), ("Cromo", "Chrome"), ("Oscuro dramatico", "Moody"), ("Hielo", "Ice"), ("Fuego", "Fire"), ("Esmeralda", "Emerald"), ("Violeta", "Violet"), ("Luminoso", "High key"), ("Infrarrojo", "Infrared"), ("Solarizado", "Solarized"), ("Estroboscopio", "Strobe"), ("Balanceo", "Sway"), ("Latido", "Heartbeat"), ("Pulso borroso", "Blur pulse"), ("Interferencia", "Static"), ("Doble color", "Color split"), ("Parpadeo antiguo", "Old flicker"), ("Abrir horizontal", "Open horizontal"), ("Abrir vertical", "Open vertical"), ("Cerrar horizontal", "Close horizontal"), ("Cerrar vertical", "Close vertical"), ("Diagonal arriba", "Diagonal up"), ("Diagonal abajo", "Diagonal down"), ("Barrido esquina", "Corner wipe"), ("Tiras horizontales", "Horizontal strips"), ("Tiras verticales", "Vertical strips"), ("Cubrir izq.", "Cover left"), ("Cubrir der.", "Cover right"), ("Revelar izq.", "Reveal left"), ("Revelar der.", "Reveal right"), ("Viento", "Wind"), ("Viento vertical", "Vertical wind"), ("Ordenar", "Sort"), ("Nombre ascendente", "Name ascending"), ("Nombre descendente", "Name descending"), ("Años 70", "70s"), ("Años 80", "80s"), ("Años 90", "90s"), ("Consola portatil", "Handheld console"), ("Camara desechable", "Disposable camera"), ("Plata", "Silver"), ("Daguerrotipo", "Daguerreotype"), ("Cine mudo", "Silent film"), ("Pelicula calida", "Warm film"), ("Pelicula fria", "Cool film"), ("Superproduccion", "Blockbuster"), ("Suspenso", "Thriller"), ("Oeste", "Western"), ("Codigo verde", "Green code"), ("Bosque", "Forest"), ("Oceano", "Ocean"), ("Otoño", "Autumn"), ("Amanecer", "Dawn"), ("Piel suave", "Soft skin"), ("Crema", "Cream"), ("Porcelana", "Porcelain"), ("Durazno", "Peach"), ("Rayos X", "X-ray"), ("Duotono", "Duotone"), ("Clasicos", "Classics"), ("Cine", "Cinema"), ("Paisaje", "Landscape"), ("Retrato", "Portrait"), ("Creativos", "Creative"), ("Basicos", "Basics"), ("Quitar todos", "Remove all"), ("continuar", "continue"), ("nuevo proyecto", "new project"), ("importar", "import"), ("galeria", "gallery"), ("otro proyecto", "new project"), ("Video guardado en", "Video saved to"), ("Duracion", "Duration"), ("Procesando clip", "Processing clip"), ("Ninguno", "None"), ("Blanco y negro", "Black & white"), ("Invertir", "Invert"), ("Mas brillo", "Brighter"), ("Mas oscuro", "Darker"), ("Contraste", "Contrast"), ("Desenfoque", "Blur"), ("Calido", "Warm"), ("Frio", "Cool"), ("Vivo", "Vivid"), ("Vineta", "Vignette"), ("Nitidez", "Sharpen"), ("Grano de cine", "Film grain"), ("Pixelado", "Pixelate"), ("Dibujo", "Sketch"), ("Negativo", "Negative"), ("Revelado cruzado", "Cross process"), ("Barras de cine", "Cinema bars"), ("Atardecer", "Sunset"), ("Menta", "Mint"), ("Rosa Bocchi", "Bocchi pink"), ("Cine azul y naranja", "Teal & orange"), ("Desteñido", "Faded"), ("Noche", "Night"), ("Ensueño", "Dreamy"), ("Dorado", "Golden"), ("Poster", "Poster"), ("Caleidoscopio", "Kaleidoscope"), ("Temblor", "Shake"), ("Destellos", "Flashes"), ("Arcoiris", "Rainbow"), ("Estela", "Trail"), ("TV antigua", "Old TV"), ("Ninguna", "None"), ("Disolver", "Dissolve"), ("Por negro", "Through black"), ("Por blanco", "Through white"), ("Granulado", "Grain"), ("Barrido izq.", "Wipe left"), ("Barrido der.", "Wipe right"), ("Barrido arriba", "Wipe up"), ("Barrido abajo", "Wipe down"), ("Deslizar izq.", "Slide left"), ("Deslizar der.", "Slide right"), ("Deslizar arriba", "Slide up"), ("Deslizar abajo", "Slide down"), ("Suave izq.", "Smooth left"), ("Suave der.", "Smooth right"), ("Circulo abre", "Circle open"), ("Circulo cierra", "Circle close"), ("Reloj", "Clock"), ("Acercar", "Zoom in"), ("Por grises", "Through gray"), ("Circulo negro", "Black circle"), ("Rectangulo", "Rectangle"), ("Distorsion", "Distortion"), ("Diagonal", "Diagonal"), ("Persianas horiz.", "Horizontal blinds"), ("Persianas vert.", "Vertical blinds"), ("Aplastar horiz.", "Squeeze horizontally"), ("Aplastar vert.", "Squeeze vertically"), ("Corazon", "Heart"), ("Musica", "Music"), ("Carita", "Smiley"), ("Sol", "Sun"), ("Diamante", "Diamond"), ("Triangulo", "Triangle"), ("Blanco", "White"), ("Amarillo", "Yellow"), ("Rosa", "Pink"), ("Negro", "Black"), ("Imagen", "Image"), ("Importa o arrastra videos e imagenes", "Import or drag videos and images"), ("Video e imagen", "Video and image"), ("Archivo", "File"), ("Nuevo proyecto", "New project"), ("Importar...", "Import..."), ("Agregar musica...", "Add music..."), ("Exportar...", "Export..."), ("Editar", "Edit"), ("Deshacer  Ctrl+Z", "Undo  Ctrl+Z"), ("Rehacer  Ctrl+Y", "Redo  Ctrl+Y"), ("Cortar  S", "Split  S"), ("Duplicar", "Duplicate"), ("Borrar  Supr", "Delete  Del"), ("Ver", "View"), ("Tema claro / oscuro", "Light / dark theme"), ("Cambiar GIF de exportacion...", "Change export GIF..."), ("GIF cambiado", "GIF changed"), ("Pantalla de inicio", "Home screen"), ("Atajos", "Shortcuts"), ("Atajos de teclado", "Keyboard shortcuts"), ("Espacio: reproducir o pausar", "Space: play or pause"), ("S: cortar en el cursor", "S: split at playhead"), ("Supr: borrar el clip", "Del: delete clip"), ("Ctrl+Z: deshacer", "Ctrl+Z: undo"), ("Ctrl+Y: rehacer", "Ctrl+Y: redo"), ("Arrastrar bordes: recortar", "Drag edges: trim"), ("Arrastrar el centro de un clip: moverlo", "Drag a selected clip: move it"), ("Arrastrar sobre clips sin elegir: seleccionar varios", "Drag over unselected clips: select several"), ("Ctrl+clic o Mayus+clic: elegir varios", "Ctrl or Shift+click: select several"), ("Ctrl+A: elegir todos", "Ctrl+A: select all"), ("Deshacer", "Undo"), ("Rehacer", "Redo"), ("Exportar", "Export"), ("Tema claro", "Light theme"), ("Tema oscuro", "Dark theme"), ("Medios", "Media"), ("Texto", "Text"), ("Filtros", "Filters"), ("Efectos", "Effects"), ("Transiciones", "Transitions"), ("+ Importar", "+ Import"), ("+ Fondo negro", "+ Black background"), ("Mover antes", "Move earlier"), ("Mover despues", "Move later"), ("Musica de fondo", "Background music"), ("+ Elegir musica", "+ Choose music"), ("Quitar musica", "Remove music"), ("Sonido del clip", "Clip sound"), ("Silenciar", "Mute"), ("Primero agrega un clip", "Add a clip first"), ("Texto del clip", "Clip text"), ("tamaño", "size"), ("Arriba", "Top"), ("Centro", "Middle"), ("Abajo", "Bottom"), ("Fondo detras del texto", "Box behind text"), ("Puedes combinar varios", "You can combine several"), ("Intensidad del filtro", "Filter strength"), ("Aplicar a todos", "Apply to all"), ("Desde el clip anterior", "From the previous clip"), ("Elegi el segundo clip o uno posterior", "Pick the second clip or later"), ("Fundido negro", "Fade to black"), ("Destello blanco", "White flash"), ("Al empezar el clip", "Clip start"), ("Al terminar el clip", "Clip end"), ("Velocidad", "Speed"), ("Ajustes", "Adjustments"), ("Sin clip", "No clip"), ("Restablecer clip", "Reset clip"), ("Girar izq.", "Rotate left"), ("Girar der.", "Rotate right"), ("Espejo horizontal", "Flip horizontal"), ("Espejo vertical", "Flip vertical"), ("segundos", "seconds"), ("Solo para videos", "Videos only"), ("brillo", "brightness"), ("contraste", "contrast"), ("saturacion", "saturation"), ("tono", "hue"), ("temperatura", "temperature"), ("exposicion", "exposure"), ("desvanecido", "fade"), ("nitidez", "sharpness"), ("desenfoque", "blur"), ("viñeta", "vignette"), ("granulado", "grain"), ("Restablecer ajustes", "Reset adjustments"), ("Inicio", "Home"), ("Cortar (S)", "Split (S)"), ("Borrar", "Delete"), ("Congelar cuadro", "Freeze frame"), ("Ajustar", "Fit"), ("Pausa", "Pause"), ("Reproducir", "Play"), ("Exportando video", "Exporting video"), ("Cerrar", "Close"), ("Uniendo clips...", "Joining clips..."), ("Volver", "Back"), ("Galeria y borradores", "Gallery and drafts"), ("Todavia no hay borradores.", "No drafts yet."), ("Proyecto", "Project"), ("Abrir", "Open"), ("Confirmar borrado", "Confirm delete"), ("Aqui va tu imagen", "Your image goes here"), ("Elegir imagen...", "Choose image..."), ("Editor de video liviano y de codigo abierto", "Lightweight open source video editor"), ("+ Nuevo proyecto", "+ New project"), ("Continuar editando", "Keep editing"), ("Importar videos o imagenes", "Import videos or images"), ("Empezar otro proyecto", "Start another project"), ("1. Importa", "1. Import"), ("Arrastra tus archivos a la ventana.", "Drag your files into the window."), ("2. Edita", "2. Edit"), ("Corta, combina filtros y efectos, agrega stickers y transiciones.", "Split, combine filters and effects, add stickers and transitions."), ("3. Exporta", "3. Export"), ("Guarda en MP4, de 360p a 1080p.", "Save as MP4, from 360p to 1080p."), ("Video sin guardar", "Unsaved video"), ("Todavia no exportaste tus cambios. ¿Seguro que quieres cerrar?", "You have not exported your changes. Close anyway?"), ("Cancelar", "Cancel"), ("Cerrar sin guardar", "Close without saving"), ("No se pudo guardar la imagen", "Could not save the image")];

const CATEGORIES: &[(&str, &[Filter])] = &[
    ("Retro", &[Filter::Vintage, Filter::Vhs, Filter::OldTv, Filter::Polaroid, Filter::Super8, Filter::Seventies, Filter::Eighties, Filter::Nineties, Filter::GameBoy, Filter::Disposable, Filter::Lomo, Filter::Chrome]),
    ("Clasicos", &[Filter::Gray, Filter::Sepia, Filter::Noir, Filter::Faded, Filter::Silver, Filter::Daguerreotype, Filter::SilentFilm, Filter::Kodak, Filter::Fuji, Filter::Bleach, Filter::Manga]),
    ("Cine", &[Filter::Cinema, Filter::TealOrange, Filter::Cross, Filter::Blockbuster, Filter::Thriller, Filter::Western, Filter::Matrix, Filter::Moody]),
    ("Paisaje", &[Filter::Sunset, Filter::Golden, Filter::Night, Filter::Warm, Filter::Cool, Filter::Mint, Filter::Forest, Filter::Ocean, Filter::Autumn, Filter::Dawn, Filter::Ice, Filter::Fire, Filter::Emerald]),
    ("Retrato", &[Filter::Dream, Filter::Pink, Filter::SoftSkin, Filter::Cream, Filter::Porcelain, Filter::Peach, Filter::Pastel, Filter::HighKey]),
    ("Creativos", &[Filter::Invert, Filter::Negative, Filter::Sketch, Filter::Pixel, Filter::Poster, Filter::Mirror, Filter::XRay, Filter::Duotone, Filter::Vaporwave, Filter::Cyberpunk, Filter::Comic, Filter::Neon, Filter::Violet, Filter::Infrared, Filter::Negate70]),
    ("Basicos", &[Filter::Bright, Filter::Dark, Filter::Contrast, Filter::Blur, Filter::Vivid, Filter::Vignette, Filter::Sharpen, Filter::Grain]),
];
const EFFECTS: &[Filter] = &[Filter::Glitch, Filter::Shake, Filter::Flash, Filter::Rainbow, Filter::Echo, Filter::Strobe, Filter::Spin, Filter::Heartbeat, Filter::BlurPulse, Filter::Static, Filter::Split, Filter::Flicker, Filter::Disco];

/// Clave para ordenar nombres de forma natural: 2 va antes que 10.
fn natural_key(path: &std::path::Path) -> Vec<(u64, String)> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut key: Vec<(u64, String)> = Vec::new();
    let mut digits = false;
    for c in name.chars() {
        if let Some(d) = c.to_digit(10) {
            if !digits { key.push((0, String::new())); }
            if let Some(last) = key.last_mut() { last.0 = last.0.saturating_mul(10).saturating_add(d.into()); }
            digits = true;
        } else {
            // las letras van despues de cualquier numero
            key.push((u64::MAX, c.to_string()));
            digits = false;
        }
    }
    key
}

#[test]
fn orden_natural() {
    let mut names = ["10.png", "2.png", "1.png", "foto 11.png", "foto 3.png"].map(PathBuf::from);
    names.sort_by_cached_key(|p| natural_key(p));
    assert_eq!(names, ["1.png", "2.png", "10.png", "foto 3.png", "foto 11.png"].map(PathBuf::from));
}

fn new_id() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
fn drafts_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"));
    base.map_or_else(std::env::temp_dir, PathBuf::from).join("BocchiEditor").join("borradores")
}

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
    cover: Option<egui::TextureHandle>,
    draft: u64,
    stored: Project,
    deleting: Option<PathBuf>,
    gallery: bool,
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
        ENGLISH.store(std::fs::read_to_string(language_file()).is_ok_and(|s| s == "en"), Ordering::Relaxed);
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
        App { cover: load_cover().map(|d| image_from(ctx, "portada", 1344, 756, &d)),
            draft: new_id(), stored: Project::default(), deleting: None, gallery: false, saved: None, pending: Project::default(), asking: false, closing: false, welcome: true, project: Project::default(), history: History::default(), selected: 0,
            time: 0.0, zoom: 40.0, drag: None, left: LeftTab::Media, right: RightTab::Video, dark: true, help: false, marked: BTreeSet::new(), exporting: None,
            height: 480, status: tr("Importa o arrastra videos e imagenes").into(), busy: false,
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

    /// Abre los archivos uno por uno, para que lleguen en orden de nombre.
    fn open_all(&self, ctx: &egui::Context, mut paths: Vec<PathBuf>) {
        if paths.is_empty() { return; }
        paths.sort_by_cached_key(|p| natural_key(p));
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        thread::spawn(move || {
            for p in paths {
                let _ = tx.send(Msg::Opened(open(&p)));
                ctx.request_repaint();
            }
        });
    }

    /// Ordena por nombre los clips elegidos, o todos si solo hay uno elegido.
    fn sort_clips(&mut self, descending: bool) {
        let mut slots = self.selection();
        if slots.len() < 2 { slots = (0..self.project.clips.len()).collect(); }
        let mut clips: Vec<_> = slots.iter().map(|&i| self.project.clips[i].clone()).collect();
        clips.sort_by_cached_key(|c| match &c.source {
            Source::Video(p) | Source::Image(p) => natural_key(p),
            _ => Vec::new(),
        });
        if descending { clips.reverse(); }
        for (i, c) in slots.into_iter().zip(clips) { self.project.clips[i] = c; }
    }

    fn import(&self, ctx: &egui::Context) {
        let files = rfd::FileDialog::new()
            .add_filter(tr("Video e imagen"), &["mp4", "mkv", "mov", "avi", "webm", "png", "jpg", "jpeg", "bmp"])
            .pick_files();
        self.open_all(ctx, files.unwrap_or_default());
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
            Msg::Done(result.map(|_| format!("{} {}", tr("Video guardado en"), out.display())))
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
            ui.menu_button(tr("Archivo"), |ui| {
                if ui.button(tr("Nuevo proyecto")).clicked() {
                    self.stop();
                    self.marked.clear();
                    self.project = Project::default();
                    (self.selected, self.time) = (0, 0.0);
                    ui.close_menu();
                }
                if ui.button(tr("Importar...")).clicked() { ui.close_menu(); self.import(ctx); }
                if ui.button(tr("Agregar musica...")).clicked() { ui.close_menu(); self.add_music(ctx); }
                if ui.add_enabled(!self.busy, egui::Button::new(tr("Exportar..."))).clicked() {
                    ui.close_menu();
                    self.export_dialog(ctx);
                }
            });
            ui.menu_button(tr("Editar"), |ui| {
                if ui.button(tr("Deshacer  Ctrl+Z")).clicked() { ui.close_menu(); self.undo(false); }
                if ui.button(tr("Rehacer  Ctrl+Y")).clicked() { ui.close_menu(); self.undo(true); }
                if ui.button(tr("Cortar  S")).clicked() { ui.close_menu(); self.split(); }
                if ui.button(tr("Duplicar")).clicked() { ui.close_menu(); self.duplicate(); }
                if ui.button(tr("Borrar  Supr")).clicked() { ui.close_menu(); self.delete(); }
            });
            ui.menu_button(tr("Ver"), |ui| {
                if ui.button(tr("Tema claro / oscuro")).clicked() { ui.close_menu(); self.toggle_theme(ctx); }
                if ui.button(tr("Cambiar GIF de exportacion...")).clicked() {
                    ui.close_menu();
                    if let Some(r) = replace_asset("export.gif", &["gif"]) {
                        self.status = r.map_or_else(|e| e, |_| tr("GIF cambiado").into());
                    }
                }
                if ui.button(tr("Pantalla de inicio")).clicked() { ui.close_menu(); self.stop(); self.welcome = true; }
            });
            if ui.button(tr("Atajos")).clicked() { self.help = !self.help; }
        });
        egui::Window::new(tr("Atajos de teclado")).open(&mut self.help).collapsible(false).resizable(false)
            .show(ctx, |ui| {
                for line in [tr("Espacio: reproducir o pausar"), tr("S: cortar en el cursor"), tr("Supr: borrar el clip"),
                             tr("Ctrl+Z: deshacer"), tr("Ctrl+Y: rehacer"), tr("Arrastrar bordes: recortar"),
                             tr("Arrastrar el centro de un clip: moverlo"),
                             tr("Arrastrar sobre clips sin elegir: seleccionar varios"), tr("Ctrl+clic o Mayus+clic: elegir varios"), tr("Ctrl+A: elegir todos")] {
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
            if ui.add_enabled(self.history.can_undo(), egui::Button::new(tr("Deshacer"))).clicked() { self.undo(false); }
            if ui.add_enabled(self.history.can_redo(), egui::Button::new(tr("Rehacer"))).clicked() { self.undo(true); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let export = egui::Button::new(egui::RichText::new(tr("Exportar")).color(egui::Color32::WHITE)).fill(ACCENT);
                if ui.add_enabled(!self.busy, export).clicked() { self.export_dialog(ctx); }
                for (a, name) in Aspect::ALL.iter().rev() {
                    ui.selectable_value(&mut self.project.aspect, *a, *name);
                }
                egui::ComboBox::from_id_salt("res").selected_text(format!("{}p", self.height)).show_ui(ui, |ui| {
                    for h in [360, 480, 720, 1080] { ui.selectable_value(&mut self.height, h, format!("{h}p")); }
                });
                if ui.button(if self.dark { tr("Tema claro") } else { tr("Tema oscuro") }).clicked() {
                    self.toggle_theme(ctx);
                }
            });
        });
    }

    fn left_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            for (tab, name) in [(LeftTab::Media, tr("Medios")), (LeftTab::Audio, "Audio"), (LeftTab::Text, tr("Texto")),
                                (LeftTab::Filters, tr("Filtros")), (LeftTab::Effects, tr("Efectos")), (LeftTab::Stickers, "Stickers"), (LeftTab::Transitions, tr("Transiciones"))] {
                ui.selectable_value(&mut self.left, tab, name);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.left {
            LeftTab::Media => self.media_tab(ui, ctx),
            LeftTab::Audio => self.audio_tab(ui, ctx),
            LeftTab::Text => self.text_tab(ui),
            LeftTab::Filters => self.filters_tab(ui, false),
            LeftTab::Effects => self.filters_tab(ui, true),
            LeftTab::Stickers => self.stickers_tab(ui),
            LeftTab::Transitions => self.transitions_tab(ui),
        });
    }

    fn media_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if ui.button(tr("+ Importar")).clicked() { self.import(ctx); }
        if ui.button(tr("+ Fondo negro")).clicked() {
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
            if ui.button(tr("Mover antes")).clicked() && i > 0 && i < self.project.clips.len() {
                self.project.clips.swap(i, i - 1);
                self.select(i - 1);
            }
            if ui.button(tr("Mover despues")).clicked() && i + 1 < self.project.clips.len() {
                self.project.clips.swap(i, i + 1);
                self.select(i + 1);
            }
        });
    }

    fn audio_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(tr("Musica de fondo"));
        if ui.button(tr("+ Elegir musica")).clicked() { self.add_music(ctx); }
        let mut remove = false;
        if let Some(m) = &mut self.project.music {
            ui.label(m.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            ui.add(egui::Slider::new(&mut m.volume, 0..=200).text("%"));
            remove = ui.button(tr("Quitar musica")).clicked();
        }
        if remove { self.project.music = None; }
        ui.separator();
        ui.label(tr("Sonido del clip"));
        if let Some(c) = self.project.clips.get_mut(self.selected) {
            ui.checkbox(&mut c.mute, tr("Silenciar"));
            ui.add(egui::Slider::new(&mut c.volume, 0..=200).text("%"));
        }
    }

    fn text_tab(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label(tr("Primero agrega un clip")); return };
        ui.label(tr("Texto del clip"));
        ui.text_edit_multiline(&mut c.text);
        ui.add(egui::Slider::new(&mut c.text_size, 4..=20).text(tr("tamaño")));
        ui.horizontal(|ui| {
            for (v, name) in [tr("Arriba"), tr("Centro"), tr("Abajo")].iter().enumerate() {
                ui.selectable_value(&mut c.text_pos, v as u32, *name);
            }
        });
        ui.label("Color");
        ui.horizontal_wrapped(|ui| {
            for (i, (_, name)) in TEXT_COLORS.iter().enumerate() {
                let name = &tr(name);
                ui.selectable_value(&mut c.text_color, i as u32, *name);
            }
        });
        ui.checkbox(&mut c.text_box, tr("Fondo detras del texto"));
    }

    fn stickers_tab(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label(tr("Primero agrega un clip")); return };
        ui.horizontal_wrapped(|ui| {
            for (i, (symbol, name, _)) in STICKERS.iter().enumerate() {
                let on = c.stickers.contains(&i);
                if ui.selectable_label(on, format!("{symbol} {}", tr(name))).clicked() {
                    if on { c.stickers.retain(|&x| x != i); } else { c.stickers.push(i); }
                }
            }
        });
        ui.add(egui::Slider::new(&mut c.sticker_x, 0..=100).text("horizontal"));
        ui.add(egui::Slider::new(&mut c.sticker_y, 0..=100).text("vertical"));
    }

    fn filters_tab(&mut self, ui: &mut egui::Ui, effects: bool) {
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label(tr("Primero agrega un clip")); return };
        ui.label(tr("Puedes combinar varios"));
        if ui.button(tr("Quitar todos")).clicked() { c.filters.clear(); }
        let mut toggles = |ui: &mut egui::Ui, list: &[Filter]| {
            ui.horizontal_wrapped(|ui| {
                for &f in list {
                    let on = c.filters.contains(&f);
                    if ui.selectable_label(on, tr(f.name())).clicked() {
                        if on { c.filters.retain(|&x| x != f); } else { c.filters.push(f); }
                    }
                }
            });
        };
        if effects {
            toggles(ui, EFFECTS);
        } else {
            egui::ScrollArea::vertical().max_height((ui.available_height() - 110.0).max(100.0)).show(ui, |ui| {
                for &(name, list) in CATEGORIES {
                    egui::CollapsingHeader::new(tr(name)).default_open(name == "Retro").show(ui, |ui| toggles(ui, list));
                }
            });
        }
        ui.separator();
        ui.label(tr("Intensidad del filtro"));
        ui.add(egui::Slider::new(&mut c.strength, 0..=100).text("%"));
        let chosen = (c.filters.clone(), c.strength);
        ui.separator();
        if ui.button(tr("Aplicar a todos")).clicked() {
            for c in &mut self.project.clips { (c.filters, c.strength) = chosen.clone(); }
        }
    }

    fn transitions_tab(&mut self, ui: &mut egui::Ui) {
        let index = self.selected;
        let Some(c) = self.project.clips.get_mut(index) else { ui.label(tr("Primero agrega un clip")); return };
        ui.label(egui::RichText::new(tr("Desde el clip anterior")).strong());
        if index == 0 {
            ui.label(tr("Elegi el segundo clip o uno posterior"));
        } else {
            ui.horizontal_wrapped(|ui| {
                for (id, name) in TRANSITIONS { ui.selectable_value(&mut c.transition, id, tr(name)); }
            });
        }
        let chosen = c.transition;
        if index > 0 && ui.button(tr("Aplicar a todos")).clicked() {
            for c in self.project.clips.iter_mut().skip(1) { c.transition = chosen; }
        }
        ui.separator();
        let Some(c) = self.project.clips.get_mut(index) else { return };
        let names = [(Fade::None, tr("Ninguno")), (Fade::Black, tr("Fundido negro")), (Fade::White, tr("Destello blanco"))];
        ui.label(tr("Al empezar el clip"));
        for (f, name) in names { ui.selectable_value(&mut c.fade_in, f, name); }
        ui.label(tr("Al terminar el clip"));
        for (f, name) in names { ui.selectable_value(&mut c.fade_out, f, name); }
    }

    fn right_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, name) in [(RightTab::Video, "Video"), (RightTab::Speed, tr("Velocidad")), (RightTab::Adjust, tr("Ajustes"))] {
                ui.selectable_value(&mut self.right, tab, name);
            }
        });
        ui.separator();
        let tab = self.right;
        let Some(c) = self.project.clips.get_mut(self.selected) else { ui.label(tr("Sin clip")); return };
        ui.label(egui::RichText::new(c.name()).strong().color(ACCENT));
        ui.label(format!("{}: {:.1} s", tr("Duracion"), c.duration()));
        if ui.button(tr("Restablecer clip")).clicked() {
            let mut fresh = Clip::new(c.source.clone(), c.length, c.has_audio);
            (fresh.start, fresh.end) = (c.start, c.end);
            *c = fresh;
        }
        ui.separator();
        match tab {
            RightTab::Video => {
                ui.add(egui::Slider::new(&mut c.zoom, 100..=300).text("zoom %"));
                ui.horizontal(|ui| {
                    if ui.button(tr("Girar izq.")).clicked() { c.rotation = (c.rotation + 270) % 360; }
                    if ui.button(tr("Girar der.")).clicked() { c.rotation = (c.rotation + 90) % 360; }
                });
                ui.checkbox(&mut c.flip_h, tr("Espejo horizontal"));
                ui.checkbox(&mut c.flip_v, tr("Espejo vertical"));
                if !matches!(c.source, Source::Video(_)) {
                    ui.add(egui::Slider::new(&mut c.end, 0.5..=60.0).text(tr("segundos")));
                }
            }
            RightTab::Speed => {
                if matches!(c.source, Source::Video(_)) {
                    ui.add(egui::Slider::new(&mut c.speed, 0.25..=4.0).logarithmic(true).text("x"));
                    ui.horizontal_wrapped(|ui| {
                        for v in [0.5, 1.0, 1.5, 2.0] { ui.selectable_value(&mut c.speed, v, format!("{v}x")); }
                    });
                } else {
                    ui.label(tr("Solo para videos"));
                }
            }
            RightTab::Adjust => {
                ui.add(egui::Slider::new(&mut c.brightness, -100..=100).text(tr("brillo")));
                ui.add(egui::Slider::new(&mut c.contrast, -100..=100).text(tr("contraste")));
                ui.add(egui::Slider::new(&mut c.saturation, -100..=100).text(tr("saturacion")));
                ui.add(egui::Slider::new(&mut c.hue, -180..=180).text(tr("tono")));
                ui.add(egui::Slider::new(&mut c.temperature, -100..=100).text(tr("temperatura")));
                ui.add(egui::Slider::new(&mut c.exposure, -100..=100).text(tr("exposicion")));
                ui.add(egui::Slider::new(&mut c.fade, 0..=100).text(tr("desvanecido")));
                ui.add(egui::Slider::new(&mut c.sharpness, 0..=100).text(tr("nitidez")));
                ui.add(egui::Slider::new(&mut c.blur, 0..=100).text(tr("desenfoque")));
                ui.add(egui::Slider::new(&mut c.vignette, 0..=100).text(tr("viñeta")));
                ui.add(egui::Slider::new(&mut c.grain, 0..=100).text(tr("granulado")));
                if ui.button(tr("Restablecer ajustes")).clicked() {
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

    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            if ui.button(if english() { "Español" } else { "English" }).clicked() { set_english(!english()); }
            if ui.button(tr("Inicio")).clicked() { self.welcome = true; }
            ui.menu_button(tr("Ordenar"), |ui| {
                if ui.button(tr("Nombre ascendente")).clicked() { self.sort_clips(false); ui.close_menu(); }
                if ui.button(tr("Nombre descendente")).clicked() { self.sort_clips(true); ui.close_menu(); }
            });
            if ui.button(tr("Cortar (S)")).clicked() { self.split(); }
            if ui.button(tr("Borrar")).clicked() { self.delete(); }
            if ui.button(tr("Duplicar")).clicked() { self.duplicate(); }
            if ui.button(tr("Congelar cuadro")).clicked() {
                if let Some((i, offset)) = self.project.locate(self.time) {
                    let c = self.project.clips[i].clone();
                    let work = self.work.join("freeze");
                    self.job(ctx, move || Msg::Frozen(i, freeze(&c, c.source_time(offset), &work)));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("Ajustar")).clicked() {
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
            if ui.button(if self.player.is_some() { tr("Pausa") } else { tr("Reproducir") }).clicked() { self.toggle_play(ctx); }
            let fmt = |t: f64| format!("{:02}:{:04.1}", (t / 60.0) as u32, t % 60.0);
            ui.label(format!("{} / {}", fmt(self.time), fmt(self.project.total())));
        });
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some(v) = &self.exporting else { return };
        let mut close = false;
        egui::Window::new(tr("Exportando video")).collapsible(false).resizable(false)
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
                        close = ui.button(tr("Cerrar")).clicked();
                    }
                    None => {
                        let progress = v.done as f32 / (v.total + 1) as f32;
                        ui.add(egui::ProgressBar::new(progress).show_percentage());
                        ui.label(if v.done < v.total {
                            format!("{} {} / {}", tr("Procesando clip"), v.done + 1, v.total)
                        } else {
                            tr("Uniendo clips...").into()
                        });
                    }
                }
            });
        if close { self.exporting = None; }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn open_project(&mut self, id: u64, project: Project) {
        self.stored = project.clone();
        (self.draft, self.project, self.saved) = (id, project, None);
        self.history = History::default();
        self.marked.clear();
        (self.selected, self.time, self.welcome, self.gallery) = (0, 0.0, false, false);
    }

    fn gallery_screen(&mut self, ctx: &egui::Context) {
        let mut files: Vec<(u64, PathBuf)> = std::fs::read_dir(drafts_dir()).into_iter().flatten().flatten()
            .filter_map(|f| Some((f.path().file_stem()?.to_str()?.parse().ok()?, f.path()))).collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        egui::CentralPanel::default().show(ctx, |ui| {
            if ui.button(tr("Volver")).clicked() { self.gallery = false; }
            ui.heading(tr("Galeria y borradores"));
            if files.is_empty() { ui.label(tr("Todavia no hay borradores.")); }
            egui::ScrollArea::vertical().show(ui, |ui| for (id, path) in files {
                let Some(p) = std::fs::read(&path).ok().and_then(|d| serde_json::from_slice::<Project>(&d).ok()) else { continue };
                let name = match p.clips.first().map(|c| &c.source) {
                    Some(Source::Video(f) | Source::Image(f)) => f.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    _ => tr("Proyecto").into(),
                };
                ui.group(|ui| ui.horizontal(|ui| {
                    ui.label(format!("{name} ({} clips)", p.clips.len()));
                    if ui.button(tr("Abrir")).clicked() { self.open_project(id, p.clone()); }
                    let sure = self.deleting.as_ref() == Some(&path);
                    if ui.button(if sure { tr("Confirmar borrado") } else { tr("Borrar") }).clicked() {
                        if !sure { self.deleting = Some(path.clone()); }
                        else if std::fs::remove_file(&path).is_ok() && id == self.draft {
                            self.open_project(new_id(), Project::default());
                            (self.welcome, self.gallery) = (true, true);
                        }
                    }
                }));
            });
        });
    }

    fn welcome_screen(&mut self, ctx: &egui::Context) {
        if self.gallery { return self.gallery_screen(ctx); }
        let pink = egui::Color32::from_rgb(220, 169, 175);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pink)).show(ctx, |ui| {
            let area = ui.max_rect();
            if let Some(t) = &self.cover {
                // cubre toda la ventana sin deformar la imagen
                let k = (area.width() / 1344.0).max(area.height() / 756.0);
                let rect = egui::Rect::from_center_size(area.center(), egui::vec2(1344.0, 756.0) * k);
                ui.painter().image(t.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            }
            let scale = (area.width() / 1220.0).min(area.height() / 700.0);
            // La columna baja perpendicular al titulo de la portada
            let at = |y: f32| area.min + egui::vec2(40.0 + 0.4 * (y - 220.0), y) * scale;
            let has = !self.project.clips.is_empty();
            let first = if has { tr("continuar") } else { tr("nuevo proyecto") };
            if slanted_button(ui, first, at(215.0), scale) { self.welcome = false; }
            if slanted_button(ui, tr("importar"), at(315.0), scale) {
                self.welcome = false;
                self.import(ctx);
            }
            if slanted_button(ui, tr("galeria"), at(415.0), scale) { self.gallery = true; }
            if has && slanted_button(ui, tr("otro proyecto"), at(515.0), scale) {
                self.open_project(new_id(), Project::default());
            }
            let language = if english() { "español" } else { "english" };
            if slanted_button(ui, language, at(605.0), scale * 0.65) { set_english(!english()); }
        });
    }
}

/// El fondo de la pantalla principal, incluido en el programa.
fn load_cover() -> Option<Vec<u8>> {
    let path = std::env::temp_dir().join("bocchi-portada.jpg");
    std::fs::write(&path, include_bytes!("../portada.jpg")).ok()?;
    let out = tool("ffmpeg").args(["-v", "error", "-i"]).arg(path)
        .args(["-frames:v", "1", "-vf", "scale=1344:756:force_original_aspect_ratio=increase,crop=1344:756",
            "-pix_fmt", "rgba", "-f", "rawvideo", "-"]).output().ok()?;
    (out.stdout.len() == 1344 * 756 * 4).then_some(out.stdout)
}

/// Trazos de cada letra en una rejilla de 3x5: pares "xy" unidos por lineas.
fn glyph(c: char) -> &'static [&'static str] {
    match c {
        'a' => &["022224040323"], 'c' => &["22020424"], 'e' => &["032322020424"],
        'g' => &["240402222505"], 'h' => &["0004", "022224"], 'i' => &["1214", "1011"],
        'j' => &["222404"], 'l' => &["1014"], 'm' => &["04022224", "1214"], 'n' => &["04022224"],
        'o' => &["0222240402"], 'p' => &["0502222404"], 'r' => &["040222"], 's' => &["220203232404"], 'ñ' => &["04022224", "0120"], 't' => &["101424", "0222"],
        'u' => &["02042422"], 'v' => &["021422"], 'w' => &["02042422", "1214"], 'y' => &["020323", "222505"],
        _ => &[],
    }
}

/// Opcion del menu inclinada, con un marco en los tonos de la portada.
fn slanted_button(ui: &mut egui::Ui, text: &str, origin: egui::Pos2, scale: f32) -> bool {
    let rot = egui::emath::Rot2::from_angle(-0.38);
    let size = egui::vec2(text.chars().count() as f32 * 24.0 - 8.0, 30.0);
    let frame = egui::Rect::from_min_max(egui::pos2(-14.0, -11.0), (size + egui::vec2(14.0, 9.0)).to_pos2());
    let place = |v: egui::Vec2| origin + rot * (v * scale);
    let hover = ui.input(|i| i.pointer.hover_pos())
        .is_some_and(|p| frame.contains((rot.inverse() * (p - origin) / scale).to_pos2()));
    if hover { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
    let rgb = egui::Color32::from_rgb;
    let (fill, border) = if hover { (rgb(243, 208, 214), egui::Color32::WHITE) }
        else { (rgb(213, 159, 168), rgb(168, 115, 128)) };
    let corners = [frame.left_top(), frame.right_top(), frame.right_bottom(), frame.left_bottom()];
    ui.painter().add(egui::Shape::convex_polygon(corners.iter().map(|c| place(c.to_vec2())).collect(),
        fill, egui::Stroke::new(3.0 * scale, border)));
    for (n, c) in text.chars().enumerate() {
        for stroke in glyph(c) {
            let digits: Vec<f32> = stroke.chars().filter_map(|d| d.to_digit(10)).map(|d| d as f32).collect();
            let points = digits.chunks_exact(2).map(|p| place(egui::vec2(n as f32 * 24.0 + p[0] * 8.0, p[1] * 6.0))).collect();
            ui.painter().add(egui::Shape::line(points, egui::Stroke::new(5.0 * scale, rgb(68, 60, 60))));
        }
    }
    hover && ui.input(|i| i.pointer.primary_clicked())
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let unsaved = !self.project.clips.is_empty() && self.saved.as_ref() != Some(&self.project);
        if ctx.input(|i| i.viewport().close_requested()) && unsaved && !self.closing {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.asking = true;
        }
        if self.asking {
            egui::Window::new(tr("Video sin guardar")).collapsible(false).resizable(false)
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(tr("Todavia no exportaste tus cambios. ¿Seguro que quieres cerrar?"));
                    ui.horizontal(|ui| {
                        if ui.button(tr("Cancelar")).clicked() { self.asking = false; }
                        if ui.button(tr("Cerrar sin guardar")).clicked() {
                            (self.asking, self.closing) = (false, true);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
        }
        if !self.project.clips.is_empty() && self.project != self.stored && !ctx.input(|i| i.pointer.any_down()) {
            let dir = drafts_dir();
            let ok = std::fs::create_dir_all(&dir).is_ok() && serde_json::to_vec(&self.project)
                .is_ok_and(|data| std::fs::write(dir.join(format!("{}.json", self.draft)), data).is_ok());
            if ok { self.stored = self.project.clone(); }
        }
        if self.welcome {
            self.welcome_screen(ctx);
            return;
        }
        self.receive(ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        self.open_all(ctx, dropped);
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
            let index = self.selected;
            let before = self.project.clips.get(index).cloned();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.right_panel(ui));
            self.spread_changes(index, before);
        });
        egui::CentralPanel::default().show(ctx, |ui| self.player_view(ui, ctx));

        // Cada cambio terminado queda como un paso de tr("Deshacer")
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
