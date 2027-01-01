//! Motor de edicion: todo el trabajo pesado lo hace FFmpeg, un proceso a la vez.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const PREVIEW_W: usize = 426;
pub const PREVIEW_H: usize = 240;

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Filter { None, Gray, Sepia, Invert, Bright, Dark, Contrast, Blur, Warm, Cool, Vintage, Vivid,
    Vignette, Sharpen, Grain, Pixel, Sketch, Negative, Cross, Cinema,
    Sunset, Mint, Pink, TealOrange, Faded, Night, Noir, Vhs, Dream, Golden, Poster, Mirror,
    Glitch, Shake, Flash, Rainbow, Echo, OldTv,
    Polaroid, Super8, Seventies, Eighties, Nineties, GameBoy, Disposable, Silver, Daguerreotype, SilentFilm, Kodak, Fuji, Blockbuster, Thriller, Western, Matrix, Forest, Ocean, Autumn, Dawn, SoftSkin, Cream, Porcelain, Peach, XRay, Duotone, Vaporwave, Cyberpunk, Comic,
    Lomo, Bleach, Chrome, Moody, Pastel, Neon, Ice, Fire, Emerald, Violet, HighKey, Infrared, Negate70, Manga, Strobe, Spin, Heartbeat, BlurPulse, Static, Split, Flicker, Disco }

impl Filter {
    pub const ALL: [Filter; 89] = [Filter::None, Filter::Gray, Filter::Sepia, Filter::Invert,
        Filter::Bright, Filter::Dark, Filter::Contrast, Filter::Blur, Filter::Warm, Filter::Cool,
        Filter::Vintage, Filter::Vivid, Filter::Vignette, Filter::Sharpen, Filter::Grain, Filter::Pixel,
        Filter::Sketch, Filter::Negative, Filter::Cross, Filter::Cinema,
        Filter::Sunset, Filter::Mint, Filter::Pink, Filter::TealOrange, Filter::Faded, Filter::Night, Filter::Noir, Filter::Vhs, Filter::Dream, Filter::Golden, Filter::Poster, Filter::Mirror,
        Filter::Glitch, Filter::Shake, Filter::Flash, Filter::Rainbow, Filter::Echo, Filter::OldTv,
        Filter::Polaroid, Filter::Super8, Filter::Seventies, Filter::Eighties, Filter::Nineties, Filter::GameBoy, Filter::Disposable, Filter::Silver, Filter::Daguerreotype, Filter::SilentFilm, Filter::Kodak, Filter::Fuji, Filter::Blockbuster, Filter::Thriller, Filter::Western, Filter::Matrix, Filter::Forest, Filter::Ocean, Filter::Autumn, Filter::Dawn, Filter::SoftSkin, Filter::Cream, Filter::Porcelain, Filter::Peach, Filter::XRay, Filter::Duotone, Filter::Vaporwave, Filter::Cyberpunk, Filter::Comic,
        Filter::Lomo, Filter::Bleach, Filter::Chrome, Filter::Moody, Filter::Pastel, Filter::Neon, Filter::Ice, Filter::Fire, Filter::Emerald, Filter::Violet, Filter::HighKey, Filter::Infrared, Filter::Negate70, Filter::Manga, Filter::Strobe, Filter::Spin, Filter::Heartbeat, Filter::BlurPulse, Filter::Static, Filter::Split, Filter::Flicker, Filter::Disco];
    pub fn name(self) -> &'static str {
        match self {
            Filter::None => "Ninguno", Filter::Gray => "Blanco y negro", Filter::Sepia => "Sepia",
            Filter::Invert => "Invertir", Filter::Bright => "Mas brillo", Filter::Dark => "Mas oscuro",
            Filter::Contrast => "Contraste", Filter::Blur => "Desenfoque", Filter::Warm => "Calido",
            Filter::Cool => "Frio", Filter::Vintage => "Vintage", Filter::Vivid => "Vivo",
            Filter::Vignette => "Vineta", Filter::Sharpen => "Nitidez", Filter::Grain => "Grano de cine",
            Filter::Pixel => "Pixelado", Filter::Sketch => "Dibujo", Filter::Negative => "Negativo",
            Filter::Cross => "Revelado cruzado", Filter::Cinema => "Barras de cine",
            Filter::Sunset => "Atardecer",
            Filter::Mint => "Menta",
            Filter::Pink => "Rosa Bocchi",
            Filter::TealOrange => "Cine azul y naranja",
            Filter::Faded => "Desteñido",
            Filter::Night => "Noche",
            Filter::Noir => "Noir",
            Filter::Vhs => "VHS",
            Filter::Dream => "Ensueño",
            Filter::Golden => "Dorado",
            Filter::Poster => "Poster",
            Filter::Mirror => "Caleidoscopio",
            Filter::Glitch => "Glitch", Filter::Shake => "Temblor", Filter::Flash => "Destellos",
            Filter::Rainbow => "Arcoiris", Filter::Echo => "Estela", Filter::OldTv => "TV antigua",
            Filter::Polaroid => "Polaroid",
            Filter::Super8 => "Super 8",
            Filter::Seventies => "Años 70",
            Filter::Eighties => "Años 80",
            Filter::Nineties => "Años 90",
            Filter::GameBoy => "Consola portatil",
            Filter::Disposable => "Camara desechable",
            Filter::Silver => "Plata",
            Filter::Daguerreotype => "Daguerrotipo",
            Filter::SilentFilm => "Cine mudo",
            Filter::Kodak => "Pelicula calida",
            Filter::Fuji => "Pelicula fria",
            Filter::Blockbuster => "Superproduccion",
            Filter::Thriller => "Suspenso",
            Filter::Western => "Oeste",
            Filter::Matrix => "Codigo verde",
            Filter::Forest => "Bosque",
            Filter::Ocean => "Oceano",
            Filter::Autumn => "Otoño",
            Filter::Dawn => "Amanecer",
            Filter::SoftSkin => "Piel suave",
            Filter::Cream => "Crema",
            Filter::Porcelain => "Porcelana",
            Filter::Peach => "Durazno",
            Filter::XRay => "Rayos X",
            Filter::Duotone => "Duotono",
            Filter::Vaporwave => "Vaporwave",
            Filter::Cyberpunk => "Cyberpunk",
            Filter::Comic => "Comic",
            Filter::Lomo => "Lomografia",
            Filter::Bleach => "Blanqueado",
            Filter::Chrome => "Cromo",
            Filter::Moody => "Oscuro dramatico",
            Filter::Pastel => "Pastel",
            Filter::Neon => "Neon",
            Filter::Ice => "Hielo",
            Filter::Fire => "Fuego",
            Filter::Emerald => "Esmeralda",
            Filter::Violet => "Violeta",
            Filter::HighKey => "Luminoso",
            Filter::Infrared => "Infrarrojo",
            Filter::Negate70 => "Solarizado",
            Filter::Manga => "Manga",
            Filter::Strobe => "Estroboscopio",
            Filter::Spin => "Balanceo",
            Filter::Heartbeat => "Latido",
            Filter::BlurPulse => "Pulso borroso",
            Filter::Static => "Interferencia",
            Filter::Split => "Doble color",
            Filter::Flicker => "Parpadeo antiguo",
            Filter::Disco => "Disco",


        }
    }
    fn chain(self) -> Option<&'static str> {
        Some(match self {
            Filter::None => return None,
            Filter::Lomo => "eq=saturation=1.6:contrast=1.35,vignette=PI/3",
            Filter::Bleach => "eq=saturation=0.3:contrast=1.6",
            Filter::Chrome => "eq=saturation=1.5:contrast=1.3:brightness=0.03",
            Filter::Moody => "eq=contrast=1.4:brightness=-0.12:saturation=0.7",
            Filter::Pastel => "eq=contrast=0.75:brightness=0.12:saturation=0.8",
            Filter::Neon => "eq=saturation=2.6:contrast=1.35",
            Filter::Ice => "colorbalance=bs=.45:bm=.35:bh=.2:rm=-.25,eq=brightness=0.05",
            Filter::Fire => "colorbalance=rs=.45:rm=.4:bm=-.35,eq=contrast=1.25",
            Filter::Emerald => "colorbalance=gs=.35:gm=.3:rm=-.2",
            Filter::Violet => "colorbalance=rm=.25:bm=.4:gm=-.25",
            Filter::HighKey => "eq=gamma=1.6:contrast=1.1",
            Filter::Infrared => "colorchannelmixer=rr=0:rg=1:rb=0:gr=1:gg=0:gb=0,eq=saturation=1.4",
            Filter::Negate70 => "curves=all='0/0 0.5/1 1/0'",
            Filter::Manga => "hue=s=0,eq=contrast=2:brightness=0.05",
            Filter::Strobe => "negate=enable='lt(mod(t,0.6),0.12)'",
            Filter::Spin => "rotate=0.06*sin(t*3):fillcolor=black",
            Filter::Heartbeat => "vignette=angle='PI/4+PI/9*sin(t*7)':eval=frame",
            Filter::BlurPulse => "gblur=sigma=9:enable='lt(mod(t,1),0.25)'",
            Filter::Static => "noise=alls=60:allf=t",
            Filter::Split => "rgbashift=rh=25:bh=-25",
            Filter::Flicker => "eq=brightness='0.12*sin(t*31)':eval=frame",
            Filter::Disco => "hue=H=2*PI*t*1.5:s=2",

            Filter::Polaroid => "curves=preset=lighter,colorbalance=rs=0.14:bh=-0.22,eq=saturation=0.76",
            Filter::Super8 => "curves=preset=vintage,eq=contrast=1.15:saturation=1.25,noise=alls=18:allf=t,vignette=PI/4",
            Filter::Seventies => "colorbalance=rs=0.36:gm=0.14:bm=-0.36,eq=saturation=1.24:contrast=0.87",
            Filter::Eighties => "colorbalance=rs=0.36:bs=0.36:gm=-0.18,eq=saturation=1.64:contrast=1.16",
            Filter::Nineties => "eq=saturation=0.68:gamma=1.1,colorbalance=gm=0.13,noise=alls=8:allf=t",
            Filter::GameBoy => "format=gray,format=rgb24,colorchannelmixer=rr=.6:gg=.75:bb=.2",
            Filter::Disposable => "eq=contrast=1.32:saturation=1.16,colorbalance=rh=0.22:bs=0.22,vignette=PI/4",
            Filter::Silver => "hue=s=0,eq=contrast=1.24:brightness=0.07",
            Filter::Daguerreotype => "hue=s=0,colorbalance=rm=0.22:bm=-0.18,eq=contrast=0.76,vignette=PI/3",
            Filter::SilentFilm => "hue=s=0,eq=contrast=1.48:brightness='0.04*sin(t*23)':eval=frame,noise=alls=25:allf=t",
            Filter::Kodak => "curves=r='0/0.02 0.5/0.56 1/1':b='0/0.05 0.5/0.45 1/0.94'",
            Filter::Fuji => "curves=g='0/0 0.5/0.53 1/1':b='0/0.06 0.5/0.52 1/0.97'",
            Filter::Blockbuster => "eq=contrast=1.40:saturation=1.16,colorbalance=bs=0.36:rh=0.27",
            Filter::Thriller => "eq=saturation=0.28:contrast=1.32:brightness=-0.07,colorbalance=gs=0.14:bm=0.18",
            Filter::Western => "eq=saturation=0.60:contrast=1.24,colorbalance=rm=0.45:gm=0.14:bm=-0.36",
            Filter::Matrix => "eq=saturation=0.20:contrast=1.32,colorbalance=gs=0.36:gm=0.45:bm=-0.18",
            Filter::Forest => "colorbalance=gm=0.27:rm=-0.14,eq=saturation=1.24",
            Filter::Ocean => "colorbalance=bm=0.36:gm=0.14:rs=-0.27,eq=saturation=1.32",
            Filter::Autumn => "colorbalance=rm=0.45:gm=-0.04:bm=-0.36,eq=saturation=1.32",
            Filter::Dawn => "colorbalance=rs=0.27:bs=0.18:rh=0.18:gh=0.07,eq=brightness=0.06",
            Filter::SoftSkin => "smartblur=lr=1.5:ls=0.8:lt=12,eq=brightness=0.04",
            Filter::Cream => "curves=all='0/0.08 0.5/0.56 1/0.96',colorbalance=rm=0.14:bm=-0.14",
            Filter::Porcelain => "eq=brightness=0.11:saturation=0.76,colorbalance=bh=0.13",
            Filter::Peach => "colorbalance=rm=0.32:gm=0.05:rh=0.14,eq=brightness=0.04",
            Filter::XRay => "hue=s=0,negate,colorbalance=bm=0.45",
            Filter::Duotone => "hue=s=0,colorbalance=rs=0.54:bs=0.70:rh=0.70:gh=0.36:bh=-0.54",
            Filter::Vaporwave => "hue=h=-35:s=1.5,colorbalance=rs=0.36:bs=0.54",
            Filter::Cyberpunk => "eq=contrast=1.32:saturation=1.80,colorbalance=bs=0.63:rh=0.45:gm=-0.22",
            Filter::Comic => "eq=saturation=2.28:contrast=1.64,unsharp=7:7:2",

            Filter::Glitch => "rgbashift=rh=0.70:bh=-0.70:gv=4",
            Filter::Shake => "crop=iw-16:ih-16:8+8*sin(n*2):8+8*cos(n*1.7),pad=iw+16:ih+16:8:8",
            Filter::Flash => "eq=brightness='0.3*lt(mod(t,0.5),0.1)':eval=frame",
            Filter::Rainbow => "hue=H=2*PI*t/3",
            Filter::Echo => "tmix=frames=5",
            Filter::OldTv => "drawgrid=w=0:h=4:t=1:c=black@0.5",
            Filter::Gray => "hue=s=0",
            Filter::Sepia => "colorchannelmixer=.393:.769:.189:0:.349:.686:.168:0:.272:.534:.131",
            Filter::Invert => "negate",
            Filter::Bright => "eq=brightness=0.21",
            Filter::Dark => "eq=brightness=-0.21",
            Filter::Contrast => "eq=contrast=1.64",
            Filter::Blur => "boxblur=4:1",
            Filter::Warm => "colorbalance=rs=0.36:bs=-0.36:rm=0.18:bm=-0.18",
            Filter::Cool => "colorbalance=rs=-0.36:bs=0.36:rm=-0.18:bm=0.18",
            Filter::Vintage => "curves=preset=vintage,eq=contrast=1.15:saturation=1.25",
            Filter::Vivid => "eq=saturation=1.96:contrast=1.16",
            Filter::Vignette => "vignette",
            Filter::Sharpen => "unsharp=5:5:1.2",
            Filter::Grain => "noise=alls=18:allf=t",
            Filter::Pixel => "pixelize=w=8:h=8",
            Filter::Sketch => "edgedetect=mode=colormix",
            Filter::Negative => "curves=preset=color_negative",
            Filter::Cross => "curves=preset=cross_process",
            Filter::Cinema => "drawbox=y=0:h=ih*0.12:t=fill:c=black,drawbox=y=ih*0.88:h=ih*0.12:t=fill:c=black",
            Filter::Sunset => "colorbalance=rs=0.54:gs=0.09:bs=-0.54:rh=0.27",
            Filter::Mint => "colorbalance=gs=0.36:gm=0.18:bs=0.09",
            Filter::Pink => "colorbalance=rs=0.36:bs=0.18:rm=0.36:gm=-0.18:bm=0.18",
            Filter::TealOrange => "colorbalance=rs=-0.36:bs=0.45:rh=0.36:bh=-0.36",
            Filter::Faded => "curves=all='0/0.12 1/0.88'",
            Filter::Night => "eq=brightness=-0.14:saturation=0.52,colorbalance=bs=0.54:bm=0.36",
            Filter::Noir => "hue=s=0,eq=contrast=1.96",
            Filter::Vhs => "rgbashift=rh=0.70:bh=-0.70,noise=alls=10:allf=t",
            Filter::Dream => "gblur=sigma=1.2,eq=brightness=0.08:saturation=1.32",
            Filter::Golden => "colorbalance=rm=0.36:gm=0.18:bm=-0.45",
            Filter::Poster => "lutrgb=r='trunc(val/64)*64+32':g='trunc(val/64)*64+32':b='trunc(val/64)*64+32'",
            Filter::Mirror => "format=rgb24,split[ml][mr];[mr]crop=trunc(iw/2):ih:0:0,hflip[mf];[ml][mf]overlay=x=W-w:y=0",
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Aspect { #[default] Wide, Tall, Square }

impl Aspect {
    pub const ALL: [(Aspect, &'static str); 3] =
        [(Aspect::Wide, "16:9"), (Aspect::Tall, "9:16"), (Aspect::Square, "1:1")];
    /// Tamano de salida; `p` es el lado corto (480p, 720p...).
    pub fn size(self, p: usize) -> (usize, usize) {
        let long = (p * 16 / 9 + 1) / 2 * 2;
        match self { Aspect::Wide => (long, p), Aspect::Tall => (p, long), Aspect::Square => (p, p) }
    }
    pub fn preview(self) -> (usize, usize) {
        match self { Aspect::Wide => (PREVIEW_W, PREVIEW_H), Aspect::Tall => (136, 240), Aspect::Square => (240, 240) }
    }
}

#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Source { Video(PathBuf), Image(PathBuf), Color }

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Fade { None, Black, White }

/// Transicion desde el clip anterior (nombre del filtro xfade de FFmpeg).
pub const TRANSITIONS: [(&str, &str); 45] = [("", "Ninguna"), ("fade", "Disolver"),
    ("fadeblack", "Por negro"), ("fadewhite", "Por blanco"), ("dissolve", "Granulado"),
    ("wipeleft", "Barrido izq."), ("wiperight", "Barrido der."), ("wipeup", "Barrido arriba"),
    ("wipedown", "Barrido abajo"), ("slideleft", "Deslizar izq."), ("slideright", "Deslizar der."),
    ("slideup", "Deslizar arriba"), ("slidedown", "Deslizar abajo"), ("smoothleft", "Suave izq."),
    ("smoothright", "Suave der."), ("circleopen", "Circulo abre"), ("circleclose", "Circulo cierra"),
    ("radial", "Reloj"), ("zoomin", "Acercar"), ("pixelize", "Pixelado"),
    ("hblur", "Desenfoque"), ("fadegrays", "Por grises"), ("circlecrop", "Circulo negro"),
    ("rectcrop", "Rectangulo"), ("distance", "Distorsion"), ("diagtl", "Diagonal"),
    ("hlslice", "Persianas horiz."), ("vuslice", "Persianas vert."), ("squeezeh", "Aplastar horiz."),
    ("squeezev", "Aplastar vert."),
    ("horzopen", "Abrir horizontal"), ("vertopen", "Abrir vertical"), ("horzclose", "Cerrar horizontal"), ("vertclose", "Cerrar vertical"), ("diagtr", "Diagonal arriba"), ("diagbr", "Diagonal abajo"), ("wipetl", "Barrido esquina"), ("hrslice", "Tiras horizontales"), ("vdslice", "Tiras verticales"), ("coverleft", "Cubrir izq."), ("coverright", "Cubrir der."), ("revealleft", "Revelar izq."), ("revealright", "Revelar der."), ("hlwind", "Viento"), ("vuwind", "Viento vertical")];
pub type TransitionId = &'static str; // alias: asi serde no exige un prestamo eterno
fn transition_id<'de, D: serde::Deserializer<'de>>(d: D) -> Result<&'static str, D::Error> {
    let id = <String as serde::Deserialize>::deserialize(d)?;
    Ok(TRANSITIONS.iter().find(|t| t.0 == id).map_or("", |t| t.0))
}
/// Simbolos presentes en las fuentes comunes, con su color.
pub const STICKERS: [(&str, &str, &str); 6] = [("♥", "Corazon", "red"), ("♫", "Musica", "deeppink"),
    ("☺", "Carita", "yellow"), ("☼", "Sol", "orange"), ("♦", "Diamante", "cyan"), ("▲", "Triangulo", "lime")];

pub const TEXT_COLORS: [(&str, &str); 4] =
    [("white", "Blanco"), ("yellow", "Amarillo"), ("0xF49ABE", "Rosa"), ("black", "Negro")];

/// Duracion de cada fundido, en segundos.
const FADE: f64 = 0.5;

#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Clip {
    pub source: Source,
    pub start: f64,
    pub end: f64,
    pub length: f64,
    pub has_audio: bool,
    pub mute: bool,
    pub volume: u32, // %
    pub speed: f64,
    pub zoom: u32, // %
    pub brightness: i32,
    pub contrast: i32,
    pub saturation: i32,
    pub hue: i32,
    pub temperature: i32,
    pub exposure: i32,
    pub grain: i32,
    pub sharpness: i32,
    pub vignette: i32,
    pub blur: i32,
    pub fade: i32,
    pub strength: u32, // intensidad del filtro, %
    #[serde(deserialize_with = "transition_id")]
    pub transition: TransitionId,
    pub fade_in: Fade,
    pub fade_out: Fade,
    pub rotation: u32, // 0, 90, 180, 270
    pub flip_h: bool,
    pub flip_v: bool,
    pub filters: Vec<Filter>, // se aplican en orden
    pub stickers: Vec<usize>, // indices de STICKERS
    pub sticker_x: u32, // posicion, %
    pub sticker_y: u32,
    pub text: String,
    pub text_size: u32, // % de la altura
    pub text_pos: u32,  // 0 arriba, 1 centro, 2 abajo
    pub text_color: u32, // indice de TEXT_COLORS
    pub text_box: bool,
}

impl Clip {
    pub fn new(source: Source, length: f64, has_audio: bool) -> Clip {
        let end = if matches!(source, Source::Video(_)) { length } else { 3.0 };
        Clip { source, start: 0.0, end, length, has_audio, mute: false, volume: 100, speed: 1.0,
            zoom: 100, transition: "", brightness: 0, contrast: 0, saturation: 0, hue: 0, fade_in: Fade::None,
            fade_out: Fade::None, rotation: 0, flip_h: false, flip_v: false, filters: Vec::new(), stickers: Vec::new(), sticker_x: 80, sticker_y: 15,
            text: String::new(), text_size: 8, text_pos: 2,
            text_color: 0, text_box: false,
            temperature: 0, exposure: 0, grain: 0, sharpness: 0, vignette: 0, blur: 0, fade: 0, strength: 100 }
    }
    /// Duracion en la linea de tiempo (ya con la velocidad aplicada).
    pub fn duration(&self) -> f64 { (self.end - self.start).max(0.1) / self.speed }
    /// Segundo del archivo original que corresponde a `offset` dentro del clip.
    pub fn source_time(&self, offset: f64) -> f64 {
        (self.start + offset * self.speed).min(self.end - 0.05).max(0.0)
    }
    pub fn name(&self) -> String {
        match &self.source {
            Source::Video(p) | Source::Image(p) =>
                p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Source::Color => "Fondo negro".into(),
        }
    }
    /// Recorta un borde; `delta` son segundos de la linea de tiempo.
    pub fn trim(&mut self, left: bool, delta: f64) {
        let d = delta * self.speed;
        if !matches!(self.source, Source::Video(_)) {
            let d = if left { -d } else { d };
            self.end = (self.end + d).clamp(0.2, self.length);
        } else if left {
            self.start = (self.start + d).min(self.end - 0.2).max(0.0);
        } else {
            self.end = (self.end + d).min(self.length).max(self.start + 0.2);
        }
    }
    /// Corta el clip en dos en el segundo `at` (tiempo del archivo original).
    pub fn split(&self, at: f64) -> Option<(Clip, Clip)> {
        if at <= self.start + 0.1 || at >= self.end - 0.1 { return None; }
        let (mut a, mut b) = (self.clone(), self.clone());
        a.end = at;
        b.start = at;
        a.fade_out = Fade::None;
        b.fade_in = Fade::None;
        b.transition = "";
        Some((a, b))
    }
}

#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct Music { pub path: PathBuf, pub volume: u32 }

#[derive(Clone, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Project { pub clips: Vec<Clip>, pub music: Option<Music>, pub aspect: Aspect }

impl Project {
    pub fn total(&self) -> f64 { self.clips.iter().map(|c| c.duration()).sum() }
    pub fn start_of(&self, index: usize) -> f64 { self.clips.iter().take(index).map(|c| c.duration()).sum() }
    /// Clip y posicion dentro de el para un segundo de la linea de tiempo.
    pub fn locate(&self, time: f64) -> Option<(usize, f64)> {
        let mut t = time.max(0.0);
        for (i, c) in self.clips.iter().enumerate() {
            if t < c.duration() { return Some((i, t)); }
            t -= c.duration();
        }
        self.clips.last().map(|c| (self.clips.len() - 1, (c.duration() - 0.05).max(0.0)))
    }
}

/// Copia a `target` solo los ajustes que cambiaron entre `old` y `new` (seleccion multiple).
pub fn spread(old: &Clip, new: &Clip, target: &mut Clip) {
    macro_rules! copy {
        ($($f:ident),*) => { $( if old.$f != new.$f { target.$f = new.$f.clone(); } )* };
    }
    copy!(mute, volume, zoom, transition, brightness, contrast, saturation, hue, temperature, exposure,
        grain, sharpness, vignette, blur, fade, strength, fade_in, fade_out, rotation, flip_h, flip_v,
        filters, stickers, sticker_x, sticker_y, text, text_size, text_pos, text_color, text_box);
    if old.speed != new.speed && matches!(target.source, Source::Video(_)) { target.speed = new.speed; }
}

/// Deshacer y rehacer guardando copias del proyecto (solo datos, no video).
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct History { undo: Vec<Project>, redo: Vec<Project>, last: Project }

impl History {
    pub fn commit(&mut self, now: &Project) {
        if *now == self.last { return; }
        self.undo.push(std::mem::replace(&mut self.last, now.clone()));
        if self.undo.len() > 50 { self.undo.remove(0); }
        self.redo.clear();
    }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
    pub fn undo(&mut self, now: &mut Project) {
        self.commit(now);
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.last, p));
            *now = self.last.clone();
        }
    }
    pub fn redo(&mut self, now: &mut Project) {
        self.commit(now);
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.last, p));
            *now = self.last.clone();
        }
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
    if c.zoom > 100 { f.push(format!("crop=iw*100/{0}:ih*100/{0}", c.zoom)); }
    f.push(format!("scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2"));
    let x = c.filters.iter().filter_map(|f| f.chain()).collect::<Vec<_>>().join(",");
    if !x.is_empty() {
        if c.strength >= 100 {
            f.push(x);
        } else if c.strength > 0 {
            // Mezcla la imagen filtrada sobre la original
            f.push(format!("format=yuv420p,split[so][sf];[sf]{x},format=yuv420p[sg];\
[sg][so]blend=all_opacity={:.2}", c.strength as f64 / 100.0));
        }
    }
    if c.brightness != 0 || c.contrast != 0 || c.saturation != 0 {
        f.push(format!("eq=brightness={:.3}:contrast={:.3}:saturation={:.3}",
            c.brightness as f64 / 200.0, 1.0 + c.contrast as f64 / 100.0, 1.0 + c.saturation as f64 / 100.0));
    }
    if c.hue != 0 { f.push(format!("hue=h={}", c.hue)); }
    if c.temperature != 0 {
        let t = c.temperature as f64 / 400.0;
        f.push(format!("colorbalance=rm={t:.3}:bm={:.3}", -t));
    }
    if c.exposure != 0 { f.push(format!("eq=gamma={:.3}", 2f64.powf(c.exposure as f64 / 100.0))); }
    if c.fade > 0 { f.push(format!("curves=all='0/{:.3} 1/1'", c.fade as f64 / 250.0)); }
    if c.blur > 0 { f.push(format!("gblur=sigma={:.2}", c.blur as f64 / 12.0)); }
    if c.sharpness > 0 { f.push(format!("unsharp=5:5:{:.2}", c.sharpness as f64 / 50.0)); }
    if c.vignette > 0 { f.push(format!("vignette=angle={:.3}", c.vignette as f64 / 100.0 * 1.2)); }
    if c.grain > 0 { f.push(format!("noise=alls={}:allf=t", (c.grain * 2 / 5).max(1))); }
    // El marco negro se agrega al final, para que los filtros no lo tiñan
    f.push(format!("pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"));
    if !c.text.trim().is_empty() {
        let font = system_font().ok_or("No encontre una fuente para el texto")?;
        fs::copy(font, work.join("font.ttf")).map_err(|e| e.to_string())?;
        fs::write(work.join("text.txt"), &c.text).map_err(|e| e.to_string())?;
        let y = ["h*0.06", "(h-th)/2", "h-th-h*0.06"][c.text_pos.min(2) as usize];
        let color = TEXT_COLORS[(c.text_color as usize).min(3)].0;
        let border = if color == "black" { "white" } else { "black" };
        let boxed = if c.text_box { ":box=1:boxcolor=gray@0.6:boxborderw=8" } else { "" };
        let size = (h as u32 * c.text_size / 100).max(8);
        f.push(format!("drawtext=fontfile=font.ttf:textfile=text.txt:expansion=none:fontsize={size}:\
fontcolor={color}:borderw=2:bordercolor={border}:x=(w-tw)/2:y={y}{boxed}"));
    }
    if !c.stickers.is_empty() {
        let font = system_font().ok_or("No encontre una fuente para los stickers")?;
        fs::copy(font, work.join("font.ttf")).map_err(|e| e.to_string())?;
    }
    for (n, &(symbol, _, color)) in c.stickers.iter().filter_map(|&i| STICKERS.get(i)).enumerate() {
        let size = (h as u32 / 6).max(8);
        f.push(format!("drawtext=fontfile=font.ttf:text='{symbol}':fontsize={size}:fontcolor={color}:\
borderw=2:bordercolor=black:x=(w-tw)*{}/100+{}:y=(h-th)*{}/100", c.sticker_x, n as u32 * size, c.sticker_y));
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

/// Filtro con velocidad y fundidos; `offset` es el punto del clip donde empieza.
fn timed_filter(c: &Clip, w: usize, h: usize, work: &Path, offset: f64) -> Result<String, String> {
    let mut f = format!("setpts=(PTS-STARTPTS)/{}+{offset:.3}/TB,{}", c.speed, video_filter(c, w, h, work)?);
    let color = |x: Fade| if x == Fade::White { "white" } else { "black" };
    if c.fade_in != Fade::None {
        f.push_str(&format!(",fade=t=in:st=0:d={FADE}:color={}", color(c.fade_in)));
    }
    if c.fade_out != Fade::None {
        let st = (c.duration() - FADE).max(0.0);
        f.push_str(&format!(",fade=t=out:st={st:.3}:d={FADE}:color={}", color(c.fade_out)));
    }
    f.push_str(",setpts=PTS-STARTPTS");
    Ok(f)
}

/// Mezcla el ultimo cuadro del clip anterior con el comienzo del actual.
/// Agrega la entrada y el filtro al comando; no cambia la duracion del clip.
#[allow(clippy::too_many_arguments)]
fn video_args(cmd: &mut Command, prev: Option<&Clip>, c: &Clip, w: usize, h: usize, work: &Path,
              offset: f64, fps: u32, index: usize) -> Result<(), String> {
    let prev = prev.filter(|_| !c.transition.is_empty() && offset < 0.01);
    let Some(prev) = prev else {
        let vf = format!("{},fps={fps}", timed_filter(c, w, h, work, offset)?);
        cmd.args(["-map", "0:v:0", "-vf", &vf]);
        return Ok(());
    };
    // Primero el cuadro anterior, porque ambos usan los mismos archivos de texto
    let last = frame(prev, (prev.end - 0.15).max(prev.start), w, h, work)
        .or_else(|_| frame(prev, prev.start, w, h, work))?;
    fs::write(work.join("prev.raw"), last).map_err(|e| e.to_string())?;
    cmd.args(["-stream_loop", "-1", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"),
        "-framerate", &fps.to_string(), "-i", "prev.raw"]);
    let same = format!("fps={fps},settb=AVTB,format=yuv420p,setsar=1");
    let graph = format!("[0:v]{},{same}[b];[{index}:v]{same}[a];\
[a][b]xfade=transition={}:duration={:.3}:offset=0[v]",
        timed_filter(c, w, h, work, offset)?, c.transition, (c.duration() / 2.0).min(FADE));
    cmd.args(["-filter_complex", &graph, "-map", "[v]"]);
    Ok(())
}

fn audio_filter(c: &Clip, offset: f64) -> String {
    let mut f = Vec::new();
    let mut s = c.speed;
    while s < 0.5 { f.push("atempo=0.5".to_string()); s /= 0.5; }
    while s > 2.0 { f.push("atempo=2.0".to_string()); s /= 2.0; }
    f.push(format!("atempo={s:.3}"));
    f.push(format!("volume={:.2}", c.volume as f64 / 100.0));
    if c.fade_in != Fade::None && offset < 0.01 { f.push(format!("afade=t=in:st=0:d={FADE}")); }
    if c.fade_out != Fade::None {
        f.push(format!("afade=t=out:st={:.3}:d={FADE}", (c.duration() - offset - FADE).max(0.0)));
    }
    f.join(",")
}

/// Un solo cuadro RGBA de w x h.
pub fn frame(c: &Clip, at: f64, w: usize, h: usize, work: &Path) -> Result<Vec<u8>, String> {
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let vf = video_filter(c, w, h, work)?;
    let mut cmd = tool("ffmpeg");
    cmd.current_dir(work).args(["-v", "error", "-threads", "1"]);
    input(&mut cmd, c, at);
    cmd.args(["-frames:v", "1", "-vf", &vf, "-pix_fmt", "rgba", "-f", "rawvideo", "-"]);
    let data = run(cmd)?;
    if data.len() == w * h * 4 { Ok(data) } else { Err("Sin imagen en ese punto".into()) }
}

/// Comando que emite cuadros seguidos para ver el video dentro del programa.
pub fn stream(prev: Option<&Clip>, c: &Clip, offset: f64, fps: u32, (w, h): (usize, usize), work: &Path) -> Result<Command, String> {
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let mut cmd = tool("ffmpeg");
    cmd.current_dir(work).args(["-v", "error", "-threads", "1"]);
    input(&mut cmd, c, c.source_time(offset));
    video_args(&mut cmd, prev, c, w, h, work, offset, fps, 1)?;
    cmd.args(["-t", &format!("{:.3}", (c.duration() - offset).max(0.05)), "-an",
        "-pix_fmt", "rgba", "-f", "rawvideo", "-"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    Ok(cmd)
}

/// Audio de un clip con ffplay, sin ventana.
pub fn play_audio(c: &Clip, offset: f64) -> Option<Command> {
    let Source::Video(p) = &c.source else { return None };
    if !c.has_audio || c.mute { return None; }
    let mut cmd = tool("ffplay");
    cmd.args(["-v", "quiet", "-nodisp", "-autoexit", "-vn"])
        .args(["-ss", &format!("{:.3}", c.source_time(offset))])
        .args(["-t", &format!("{:.3}", c.end - c.source_time(offset))])
        .args(["-af", &audio_filter(c, offset)]).arg(p)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Some(cmd)
}

pub fn play_music(m: &Music, from: f64, length: f64) -> Command {
    let mut cmd = tool("ffplay");
    cmd.args(["-v", "quiet", "-nodisp", "-autoexit", "-vn", "-ss", &format!("{from:.3}"),
        "-t", &format!("{length:.3}"), "-af", &format!("volume={:.2}", m.volume as f64 / 100.0)])
        .arg(&m.path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd
}

pub fn open_music(path: &Path) -> Result<Music, String> {
    let out = tool("ffmpeg").args(["-hide_banner", "-i"]).arg(path).output()
        .map_err(|e| format!("No encuentro FFmpeg: {e}"))?;
    if !String::from_utf8_lossy(&out.stderr).contains("Audio:") {
        return Err("Ese archivo no tiene audio".into());
    }
    Ok(Music { path: path.into(), volume: 60 })
}

/// Guarda el cuadro actual como imagen y devuelve un clip quieto de 2 segundos.
pub fn freeze(c: &Clip, at: f64, work: &Path) -> Result<Clip, String> {
    let Source::Video(p) = &c.source else { return Err("Solo se puede congelar un video".into()) };
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos()).unwrap_or(0);
    let png = work.join(format!("cuadro-{stamp}.png"));
    let mut cmd = tool("ffmpeg");
    cmd.args(["-v", "error", "-y", "-ss", &format!("{at:.3}"), "-i"]).arg(p)
        .args(["-frames:v", "1"]).arg(&png);
    run(cmd)?;
    let mut still = c.clone();
    still.source = Source::Image(png);
    (still.start, still.end, still.length, still.speed, still.has_audio) = (0.0, 2.0, 60.0, 1.0, false);
    (still.fade_in, still.fade_out) = (Fade::None, Fade::None);
    still.transition = "";
    Ok(still)
}

/// Exporta clip por clip y luego los une sin recodificar el video: la RAM no crece.
pub fn export(project: &Project, out: &Path, height: usize, work: &Path,
              progress: &dyn Fn(usize)) -> Result<(), String> {
    let clips = &project.clips;
    if clips.is_empty() { return Err("Agrega al menos un clip".into()); }
    let overwrites = clips.iter().any(|c| matches!(&c.source, Source::Video(p) | Source::Image(p) if p == out))
        || project.music.as_ref().is_some_and(|m| m.path == out);
    if overwrites { return Err("No guardes encima de un archivo original".into()); }
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let (width, height) = project.aspect.size(height);
    let mut list = String::new();
    for (i, c) in clips.iter().enumerate() {
        progress(i);
        let name = format!("part{i:04}.mp4");
        let mut cmd = tool("ffmpeg");
        cmd.current_dir(work).args(["-v", "error", "-y"]);
        input(&mut cmd, c, c.start);
        let real_audio = c.has_audio && !c.mute;
        if !real_audio { cmd.args(["-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo"]); }
        let af = if real_audio { format!("{},apad", audio_filter(c, 0.0)) } else { "apad".into() };
        let prev = i.checked_sub(1).map(|p| &clips[p]);
        video_args(&mut cmd, prev, c, width, height, work, 0.0, 30, if real_audio { 1 } else { 2 })?;
        cmd.args(["-map", if real_audio { "0:a:0" } else { "1:a:0" }]);
        cmd.args(["-t", &format!("{:.3}", c.duration()), "-r", "30", "-af", &af, "-shortest",
            "-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-threads", "2",
            "-c:a", "aac", "-ar", "44100", "-ac", "2", "-video_track_timescale", "30000", &name]);
        run(cmd)?;
        list.push_str(&format!("file '{name}'\n"));
    }
    progress(clips.len());
    fs::write(work.join("list.txt"), list).map_err(|e| e.to_string())?;
    let mut cmd = tool("ffmpeg");
    cmd.current_dir(work).args(["-v", "error", "-y", "-f", "concat", "-i", "list.txt"]);
    if let Some(m) = &project.music {
        let mix = format!("[1:a]volume={:.2}[m];[0:a][m]amix=inputs=2:duration=first:normalize=0[a]",
            m.volume as f64 / 100.0);
        let music = std::path::absolute(&m.path).map_err(|e| e.to_string())?;
        cmd.arg("-i").arg(music).args(["-filter_complex", &mix, "-map", "0:v", "-map", "[a]",
            "-c:v", "copy", "-c:a", "aac"]);
    } else {
        cmd.args(["-c", "copy"]);
    }
    cmd.arg(out);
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
    fn timeline_and_history() {
        let mut c = Clip::new(Source::Video("a.mp4".into()), 10.0, true);
        c.speed = 2.0;
        let mut p = Project::default();
        let mut h = History::default();
        p.clips = vec![c.clone(), c];
        h.commit(&p);
        assert_eq!(p.total(), 10.0);
        assert_eq!(p.locate(6.0), Some((1, 1.0)));
        p.clips[0].trim(true, 1.0);
        assert_eq!(p.clips[0].start, 2.0);
        h.undo(&mut p);
        assert_eq!(p.clips[0].start, 0.0);
        h.redo(&mut p);
        assert_eq!(p.clips[0].start, 2.0);
        h.undo(&mut p);
        h.undo(&mut p);
        assert!(p.clips.is_empty() && !h.can_undo() && h.can_redo());
    }

    #[test]
    fn multi_edit() {
        let a = Clip::new(Source::Color, 60.0, false);
        let mut b = a.clone();
        b.filters = vec![Filter::Warm];
        let mut other = a.clone();
        other.end = 9.0;
        other.zoom = 150;
        spread(&a, &b, &mut other);
        assert_eq!((other.filters[0], other.end, other.zoom), (Filter::Warm, 9.0, 150));
    }

    #[test]
    fn adjustments_and_strength() {
        let d = std::env::temp_dir().join("bocchi ajustes");
        let mut c = Clip::new(Source::Color, 60.0, false);
        let pixel = |c: &Clip| frame(c, 0.0, PREVIEW_W, PREVIEW_H, &d).unwrap()[0] as i32;
        let base = pixel(&c);
        c.filters = vec![Filter::Invert];
        let full = pixel(&c);
        c.strength = 25;
        let quarter = pixel(&c);
        assert!((quarter - (base * 3 + full) / 4).abs() < 12, "{base} {quarter} {full}");
        (c.temperature, c.exposure, c.grain, c.sharpness, c.vignette, c.blur, c.fade) =
            (50, -30, 60, 60, 60, 40, 30);
        for f in Filter::ALL {
            c.filters = vec![f];
            c.strength = 60;
            c.stickers = (0..STICKERS.len()).collect();
            frame(&c, 0.0, PREVIEW_W, PREVIEW_H, &d).unwrap_or_else(|e| panic!("{f:?}: {e}"));
        }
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
            all[0].filters = vec![*f];
            all[0].rotation = (i as u32 % 4) * 90;
            frame(&all[0], 1.0, PREVIEW_W, PREVIEW_H, &d).unwrap_or_else(|e| panic!("{f:?}: {e}"));
        }
        for c in &all { frame(c, c.start, 80, 46, &d).unwrap(); }
        all[0].speed = 0.25;
        all[1].speed = 2.0;
        all[1].zoom = 150;
        (all[1].brightness, all[1].contrast, all[1].saturation, all[1].hue) = (20, -20, 30, 90);
        (all[2].fade_in, all[2].fade_out) = (Fade::Black, Fade::White);
        for c in &all {
            let data = run_stream(c, 0.3, &d);
            assert!(data >= PREVIEW_W * PREVIEW_H * 4 && data % (PREVIEW_W * PREVIEW_H * 4) == 0);
        }
        let size = PREVIEW_W * PREVIEW_H * 4;
        for (id, name) in TRANSITIONS {
            let mut next = all[2].clone();
            next.transition = id;
            next.text = "texto".into();
            let cmd = stream(Some(&all[0]), &next, 0.0, 12, (PREVIEW_W, PREVIEW_H), &d).unwrap();
            let data = run(cmd).unwrap_or_else(|e| panic!("{name}: {e}"));
            let frames = data.len() / size;
            let expected = (next.duration() * 12.0) as usize;
            assert!(data.len() % size == 0 && frames.abs_diff(expected) <= 2, "{name}: {frames} {expected}");
        }
        (all[1].transition, all[2].transition, all[3].transition) = ("fade", "slideleft", "pixelize");
        let still = freeze(&all[1], all[1].start + 0.5, &d).unwrap();
        all.push(still);
        let music = d.join("musica.wav");
        let mut c = tool("ffmpeg");
        c.args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=f=200:d=3"]).arg(&music);
        run(c).unwrap();
        let project = Project { clips: all, music: Some(open_music(&music).unwrap()), aspect: Aspect::Wide };
        let out = d.join("salida final.mp4");
        export(&project, &out, 480, &d, &|_| {}).unwrap();
        let len = open(&out).unwrap().length;
        assert!((len - project.total()).abs() < 0.6, "duracion {len} vs {}", project.total());
        for (aspect, _) in Aspect::ALL {
            let (w, h) = aspect.preview();
            let mut c = project.clips[1].clone();
            (c.text, c.text_box, c.text_color) = ("hola".into(), true, 2);
            assert_eq!(frame(&c, c.start, w, h, &d).unwrap().len(), w * h * 4);
            let mut p = project.clone();
            p.aspect = aspect;
            let other = d.join("formato.mp4");
            export(&p, &other, 360, &d, &|_| {}).unwrap();
        }
        assert!(export(&project, &v, 480, &d, &|_| {}).is_err());
    }

    fn run_stream(c: &Clip, offset: f64, d: &Path) -> usize {
        run(stream(None, c, offset, 12, (PREVIEW_W, PREVIEW_H), d).unwrap()).unwrap().len()
    }
}

#[test]
fn borrador_ida_y_vuelta() {
    let mut p = Project::default();
    p.clips.push(Clip::new(Source::Color, 3.0, false));
    p.clips[0].transition = "fade";
    let data = serde_json::to_vec(&p).unwrap();
    assert!(serde_json::from_slice::<Project>(&data).unwrap() == p);
}
