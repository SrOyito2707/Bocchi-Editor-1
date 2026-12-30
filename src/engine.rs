//! Motor de edicion: todo el trabajo pesado lo hace FFmpeg, un proceso a la vez.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const PREVIEW_W: usize = 426;
pub const PREVIEW_H: usize = 240;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter { None, Gray, Sepia, Invert, Bright, Dark, Contrast, Blur }

impl Filter {
    pub const ALL: [Filter; 8] = [Filter::None, Filter::Gray, Filter::Sepia, Filter::Invert,
        Filter::Bright, Filter::Dark, Filter::Contrast, Filter::Blur];
    pub fn name(self) -> &'static str {
        match self {
            Filter::None => "Ninguno", Filter::Gray => "Blanco y negro", Filter::Sepia => "Sepia",
            Filter::Invert => "Invertir", Filter::Bright => "Mas brillo", Filter::Dark => "Mas oscuro",
            Filter::Contrast => "Contraste", Filter::Blur => "Desenfoque",
        }
    }
    fn chain(self) -> Option<&'static str> {
        match self {
            Filter::None => None,
            Filter::Gray => Some("hue=s=0"),
            Filter::Sepia => Some("colorchannelmixer=.393:.769:.189:0:.349:.686:.168:0:.272:.534:.131"),
            Filter::Invert => Some("negate"),
            Filter::Bright => Some("eq=brightness=0.15"),
            Filter::Dark => Some("eq=brightness=-0.15"),
            Filter::Contrast => Some("eq=contrast=1.4"),
            Filter::Blur => Some("boxblur=4:1"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Source { Video(PathBuf), Image(PathBuf), Color }

#[derive(Clone, Debug)]
pub struct Clip {
    pub source: Source,
    pub start: f64,
    pub end: f64,
    pub length: f64,
    pub has_audio: bool,
    pub mute: bool,
    pub rotation: u32, // 0, 90, 180, 270
    pub flip_h: bool,
    pub flip_v: bool,
    pub filter: Filter,
    pub text: String,
    pub text_size: u32, // % de la altura
    pub text_pos: u32,  // 0 arriba, 1 centro, 2 abajo
}

impl Clip {
    pub fn new(source: Source, length: f64, has_audio: bool) -> Clip {
        let end = if matches!(source, Source::Video(_)) { length } else { 3.0 };
        Clip { source, start: 0.0, end, length, has_audio, mute: false, rotation: 0,
            flip_h: false, flip_v: false, filter: Filter::None, text: String::new(),
            text_size: 8, text_pos: 2 }
    }
    pub fn duration(&self) -> f64 { (self.end - self.start).max(0.1) }
    pub fn name(&self) -> String {
        match &self.source {
            Source::Video(p) | Source::Image(p) =>
                p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Source::Color => "Fondo negro".into(),
        }
    }
    /// Corta el clip en dos en el segundo `at` (tiempo del archivo original).
    pub fn split(&self, at: f64) -> Option<(Clip, Clip)> {
        if at <= self.start + 0.1 || at >= self.end - 0.1 { return None; }
        let (mut a, mut b) = (self.clone(), self.clone());
        a.end = at;
        b.start = at;
        Some((a, b))
    }
}

/// Busca ffmpeg junto al programa; si no esta, usa el del sistema.
pub fn tool(name: &str) -> Command {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let local = std::env::current_exe().ok()
        .and_then(|e| e.parent().map(|d| d.join(&file)))
        .filter(|p| p.exists());
    #[allow(unused_mut)]
    let mut c = Command::new(local.unwrap_or_else(|| PathBuf::from(file)));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c
}

pub fn parse_duration(info: &str) -> Option<f64> {
    let t = info.split("Duration: ").nth(1)?.split(',').next()?;
    let mut p = t.trim().split(':').map(|x| x.parse::<f64>().ok());
    Some(p.next()?? * 3600.0 + p.next()?? * 60.0 + p.next()??)
}

pub fn open(path: &Path) -> Result<Clip, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let out = tool("ffmpeg").args(["-hide_banner", "-i"]).arg(path).output()
        .map_err(|e| format!("No encuentro FFmpeg: {e}"))?;
    let info = String::from_utf8_lossy(&out.stderr);
    if !info.contains("Video:") { return Err(format!("No es un video o imagen: {}", path.display())); }
    if ["png", "jpg", "jpeg", "bmp", "webp"].contains(&ext.as_str()) {
        return Ok(Clip::new(Source::Image(path.into()), 60.0, false));
    }
    let len = parse_duration(&info).ok_or("No pude leer la duracion")?;
    Ok(Clip::new(Source::Video(path.into()), len, info.contains("Audio:")))
}

fn system_font() -> Option<PathBuf> {
    ["C:/Windows/Fonts/arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
     "/usr/share/fonts/TTF/DejaVuSans.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"]
        .iter().map(PathBuf::from).find(|p| p.exists())
}

/// Cadena de filtros. El texto y la fuente van como archivos en `work` para evitar escapes.
pub fn video_filter(c: &Clip, w: usize, h: usize, work: &Path) -> Result<String, String> {
    let mut f: Vec<String> = Vec::new();
    match c.rotation {
        90 => f.push("transpose=1".into()),
        180 => f.push("hflip,vflip".into()),
        270 => f.push("transpose=2".into()),
        _ => {}
    }
    if c.flip_h { f.push("hflip".into()); }
    if c.flip_v { f.push("vflip".into()); }
    f.push(format!("scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2"));
    f.push(format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"));
    if let Some(x) = c.filter.chain() { f.push(x.into()); }
    if !c.text.trim().is_empty() {
        let font = system_font().ok_or("No encontre una fuente para el texto")?;
        fs::copy(font, work.join("font.ttf")).map_err(|e| e.to_string())?;
        fs::write(work.join("text.txt"), &c.text).map_err(|e| e.to_string())?;
        let y = ["h*0.06", "(h-th)/2", "h-th-h*0.06"][c.text_pos.min(2) as usize];
        let size = (h as u32 * c.text_size / 100).max(8);
        f.push(format!("drawtext=fontfile=font.ttf:textfile=text.txt:expansion=none:fontsize={size}:\
fontcolor=white:borderw=2:bordercolor=black:x=(w-tw)/2:y={y}"));
    }
    f.push("format=yuv420p".into());
    Ok(f.join(","))
}

fn input(cmd: &mut Command, c: &Clip, at: f64) {
    match &c.source {
        Source::Video(p) => { cmd.args(["-ss", &format!("{at:.3}"), "-i"]).arg(p); }
        Source::Image(p) => { cmd.args(["-loop", "1", "-i"]).arg(p); }
        Source::Color => { cmd.args(["-f", "lavfi", "-i", "color=c=black:s=1280x720:r=30"]); }
    }
}

fn run(mut cmd: Command) -> Result<Vec<u8>, String> {
    let out = cmd.output().map_err(|e| format!("No se pudo ejecutar FFmpeg: {e}"))?;
    if out.status.success() { return Ok(out.stdout); }
    let err = String::from_utf8_lossy(&out.stderr);
    let mut last: Vec<&str> = err.lines().rev().take(3).collect();
    last.reverse();
    Err(last.join("\n"))
}

/// Un solo cuadro RGBA de PREVIEW_W x PREVIEW_H.
pub fn preview(c: &Clip, at: f64, work: &Path) -> Result<Vec<u8>, String> {
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let vf = video_filter(c, PREVIEW_W, PREVIEW_H, work)?;
    let mut cmd = tool("ffmpeg");
    cmd.current_dir(work).args(["-v", "error", "-threads", "1"]);
    input(&mut cmd, c, at);
    cmd.args(["-frames:v", "1", "-vf", &vf, "-pix_fmt", "rgba", "-f", "rawvideo", "-"]);
    let data = run(cmd)?;
    if data.len() == PREVIEW_W * PREVIEW_H * 4 { Ok(data) } else { Err("Sin imagen en ese punto".into()) }
}

/// Exporta clip por clip y luego los une sin recodificar: la RAM no crece con el proyecto.
pub fn export(clips: &[Clip], out: &Path, height: usize, work: &Path,
              progress: &dyn Fn(usize)) -> Result<(), String> {
    if clips.is_empty() { return Err("Agrega al menos un clip".into()); }
    if clips.iter().any(|c| matches!(&c.source, Source::Video(p) | Source::Image(p) if p == out)) {
        return Err("No guardes encima de un archivo original".into());
    }
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let width = (height * 16 / 9 + 1) / 2 * 2;
    let mut list = String::new();
    for (i, c) in clips.iter().enumerate() {
        progress(i);
        let vf = video_filter(c, width, height, work)?;
        let name = format!("part{i:04}.mp4");
        let mut cmd = tool("ffmpeg");
        cmd.current_dir(work).args(["-v", "error", "-y"]);
        input(&mut cmd, c, c.start);
        let real_audio = c.has_audio && !c.mute;
        if !real_audio { cmd.args(["-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo"]); }
        cmd.args(["-map", "0:v:0", "-map", if real_audio { "0:a:0" } else { "1:a:0" }]);
        cmd.args(["-t", &format!("{:.3}", c.duration()), "-vf", &vf, "-r", "30",
            "-af", "apad", "-shortest",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-threads", "2",
            "-c:a", "aac", "-ar", "44100", "-ac", "2", "-video_track_timescale", "30000", &name]);
        run(cmd)?;
        list.push_str(&format!("file '{name}'\n"));
    }
    progress(clips.len());
    fs::write(work.join("list.txt"), list).map_err(|e| e.to_string())?;
    let mut cmd = tool("ffmpeg");
    cmd.current_dir(work).args(["-v", "error", "-y", "-f", "concat", "-i", "list.txt", "-c", "copy"]).arg(out);
    run(cmd)?;
    for i in 0..clips.len() { let _ = fs::remove_file(work.join(format!("part{i:04}.mp4"))); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration() {
        assert_eq!(parse_duration("  Duration: 00:01:02.50, start"), Some(62.5));
        assert_eq!(parse_duration("Duration: N/A, x"), None);
    }

    #[test]
    fn split() {
        let c = Clip::new(Source::Video("a.mp4".into()), 10.0, true);
        let (a, b) = c.split(4.0).unwrap();
        assert_eq!((a.end, b.start, b.end), (4.0, 4.0, 10.0));
        assert!(c.split(0.0).is_none() && c.split(10.0).is_none());
    }

    #[test]
    fn real_ffmpeg() {
        let d = std::env::temp_dir().join("bocchi test");
        fs::create_dir_all(&d).unwrap();
        let v = d.join("mi video.mp4");
        let n = d.join("sin audio.mp4");
        let img = d.join("foto.png");
        for (args, p) in [
            (vec!["-f", "lavfi", "-i", "testsrc=s=640x360:d=4", "-f", "lavfi", "-i", "sine=d=4", "-pix_fmt", "yuv420p"], &v),
            (vec!["-f", "lavfi", "-i", "testsrc=s=360x640:d=2", "-pix_fmt", "yuv420p"], &n),
            (vec!["-f", "lavfi", "-i", "testsrc=s=301x201", "-frames:v", "1"], &img),
        ] {
            let mut c = tool("ffmpeg");
            c.args(["-v", "error", "-y"]).args(args).arg(p);
            run(c).unwrap();
        }
        let mut a = open(&v).unwrap();
        assert!(a.has_audio && (a.length - 4.0).abs() < 0.2);
        a.text = "Hola: 100% 'Bocchi' \\ ñ".into();
        a.rotation = 90;
        let (mut a, mut b) = a.split(2.0).unwrap();
        a.mute = true;
        b.flip_h = true;
        b.flip_v = true;
        let mut all = vec![a, b, open(&n).unwrap(), open(&img).unwrap(), Clip::new(Source::Color, 60.0, false)];
        for (i, f) in Filter::ALL.iter().enumerate() {
            all[0].filter = *f;
            all[0].rotation = (i as u32 % 4) * 90;
            preview(&all[0], 1.0, &d).unwrap_or_else(|e| panic!("{f:?}: {e}"));
        }
        for c in &all { preview(c, c.start, &d).unwrap(); }
        let out = d.join("salida final.mp4");
        export(&all, &out, 480, &d, &|_| {}).unwrap();
        let len = open(&out).unwrap().length;
        assert!((len - 12.0).abs() < 0.5, "duracion {len}");
        assert!(export(&all, &v, 480, &d, &|_| {}).is_err());
    }
}
