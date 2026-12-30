fn main() {
    let mut res = winresource::WindowsResource::new();
        res.set_icon("bocchi_editor.ico");
    res.compile().expect("no se pudo poner el icono");
}
