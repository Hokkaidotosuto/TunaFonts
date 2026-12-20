//! Inventario de fuentes: qué hay instalado (sistema y usuario), qué ha
//! desactivado tuna-fonts y qué hay en las carpetas vigiladas, agrupado por familia.

pub mod cache;
pub mod cambios;
pub mod categoria;
pub mod leer;
mod libarchive;
pub mod registro;
pub mod sistema;

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

use leer::Cara;

pub const EXTENSIONES: [&str; 4] = ["ttf", "otf", "ttc", "otc"];

/// Las que Windows necesita para verse bien: nunca se tocan.
const IMPRESCINDIBLES: [&str; 8] = [
    "segoe fluent icons", "segoe mdl2 assets", "marlett", "tahoma", "microsoft sans serif", "arial", "consolas", "segoe ui",
];

pub fn es_imprescindible(familia: &str) -> bool {
    let f = familia.to_lowercase();
    IMPRESCINDIBLES.iter().any(|i| f == *i) || f.starts_with("segoe ui")
}

pub fn es_fuente(ruta: &Path) -> bool {
    ruta.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONES.contains(&e.to_ascii_lowercase().as_str()))
}

const TOPE_CABECERAS: usize = 20_000;
const DANADO: &str = "el archivo comprimido está dañado";
pub(super) const MUCHOS: &str = "el archivo comprimido tiene demasiados archivos";

pub(super) fn es_archivo(ruta: &Path) -> bool {
    ruta.extension().is_some_and(|ext| ["zip", "7z", "rar"].iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

/// Recorre el archivo una sola vez, incluso cuando las fuentes comparten un bloque comprimido.
pub(super) fn recorrer_archivo(
    archivo: &Path,
    mut procesar: impl FnMut(&str, u64, &mut dyn std::io::Read) -> Result<(), String>,
) -> Result<(), String> {
    if !archivo.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return libarchive::recorrer(archivo, procesar);
    }
    let fichero = fs::File::open(archivo).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(fichero).map_err(|_| DANADO)?;
    if zip.len() > TOPE_CABECERAS {
        return Err(MUCHOS.into());
    }
    for i in 0..zip.len() {
        let mut entrada = zip.by_index(i).map_err(|_| DANADO)?;
        if entrada.is_file() && !entrada.encrypted() {
            procesar(&entrada.name().to_owned(), entrada.size(), &mut entrada)?;
        }
    }
    Ok(())
}

/// Los bytes de una fuente en disco, con tope de tamaño para leerla desde memoria.
pub fn datos_fuente(ruta: &Path, tope: u64) -> Result<Vec<u8>, String> {
    let tam = fs::metadata(ruta).map_err(|e| e.to_string())?.len();
    if tam > tope {
        return Err(format!("demasiado grande para leerla desde memoria ({tam} B)"));
    }
    fs::read(ruta).map_err(|e| e.to_string())
}

/// Dónde vive cada cosa. En los tests apunta a carpetas temporales y a una
/// clave de registro de prueba, y no carga nada en Windows.
#[derive(Clone, Debug)]
pub struct Entorno {
    pub fuentes_sistema: PathBuf,
    pub fuentes_usuario: PathBuf,
    pub clave_sistema: String,
    pub clave_usuario: String,
    /// Carpeta de datos de la app.
    pub datos: PathBuf,
    /// false en los tests: ni AddFontResourceEx ni WM_FONTCHANGE.
    pub tocar_windows: bool,
    /// ¿Este archivo de la carpeta de fuentes del sistema lo trae Windows?
    /// En la app, mira si es de TrustedInstaller; en los tests se simula.
    pub de_windows: fn(&Path) -> bool,
    /// Nombres de archivo (en minúsculas) de las fuentes que trae Office: su
    /// instalador las copia a la carpeta del sistema y cuentan como del sistema.
    pub de_programas: HashSet<String>,
}

impl Entorno {
    pub fn real(datos: PathBuf) -> Self {
        use windows_sys::Win32::UI::Shell::{FOLDERID_Fonts, FOLDERID_LocalAppData};
        // Carpetas conocidas; las variables de entorno solo como último recurso.
        let fuentes_sistema = crate::win::carpeta_conocida(&FOLDERID_Fonts).unwrap_or_else(|| {
            std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("Fonts")
        });
        let local = crate::win::carpeta_conocida(&FOLDERID_LocalAppData)
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
            .unwrap_or_default();
        Entorno {
            fuentes_sistema,
            fuentes_usuario: local.join(r"Microsoft\Windows\Fonts"),
            clave_sistema: registro::CLAVE.into(),
            clave_usuario: registro::CLAVE.into(),
            datos,
            tocar_windows: true,
            de_windows: propietario_windows,
            de_programas: fuentes_de_office(),
        }
    }
    pub fn desactivadas(&self) -> PathBuf {
        self.datos.join("desactivadas")
    }
    /// Desinstaladas que Windows no dejó mandar a la papelera: se guardan aquí.
    pub fn apartadas(&self) -> PathBuf {
        self.datos.join("desinstaladas")
    }
    pub fn respaldo(&self) -> PathBuf {
        self.datos.join("respaldo-sistema")
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Origen {
    #[serde(rename = "sis")]
    Sistema,
    #[serde(rename = "bib")]
    Biblioteca,
    #[serde(rename = "usu")]
    Usuario,
    #[serde(rename = "car")]
    Carpeta,
}

/// Una fuente que tuna-fonts ha quitado de Windows y guarda en su carpeta.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Guardada {
    /// Dónde está ahora (carpeta de la app).
    pub archivo: PathBuf,
    /// Dónde estaba.
    pub original: PathBuf,
    /// Su entrada del registro, para dejarla igual.
    pub valor: String,
    pub datos: String,
    pub origen: Origen,
}

pub(crate) fn leer_json<T: for<'a> Deserialize<'a> + Default>(ruta: &Path) -> T {
    fs::read(ruta).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub(crate) fn escribir_json<T: Serialize>(ruta: &Path, v: &T) -> Result<(), String> {
    if let Some(d) = ruta.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    // Primero a un temporal: si se corta a medias, el bueno sigue entero.
    let tmp = ruta.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, ruta).map_err(|e| e.to_string())
}

pub fn guardadas(ent: &Entorno) -> Vec<Guardada> {
    leer_json(&ent.datos.join("desactivadas.json"))
}
pub fn poner_guardadas(ent: &Entorno, v: &[Guardada]) -> Result<(), String> {
    escribir_json(&ent.datos.join("desactivadas.json"), &v)
}
pub fn respaldadas(ent: &Entorno) -> Vec<Guardada> {
    leer_json(&ent.datos.join("respaldo-sistema.json"))
}
pub fn poner_respaldadas(ent: &Entorno, v: &[Guardada]) -> Result<(), String> {
    escribir_json(&ent.datos.join("respaldo-sistema.json"), &v)
}
/// De Windows si su dueño es TrustedInstaller; si no se puede leer, por si acaso, también.
/// Las de Office y las instaladas a mano «para todos» son de Administradores.
pub fn propietario_windows(ruta: &Path) -> bool {
    crate::win::de_trustedinstaller(ruta).unwrap_or(true)
}

/// Fuentes de Windows que tuna-fonts ha desactivado alguna vez. Al volver a
/// activarlas se copian de nuevo y dejan de ser de TrustedInstaller, así que
/// se apuntan aquí para que sigan contando como del sistema (y con candado).
pub fn de_windows_apuntadas(ent: &Entorno) -> HashSet<String> {
    leer_json(&ent.datos.join("de-windows.json"))
}
pub fn poner_de_windows_apuntadas(ent: &Entorno, v: &HashSet<String>) -> Result<(), String> {
    escribir_json(&ent.datos.join("de-windows.json"), v)
}

/// Office (Click-to-Run) guarda una copia de cada fuente que instala en
/// `Microsoft Office\root\vfs\Fonts\private`; con eso se reconocen en la
/// carpeta del sistema aunque no sean de TrustedInstaller.
fn fuentes_de_office() -> HashSet<String> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86};
    let mut v = HashSet::new();
    for id in [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86] {
        let Some(pf) = crate::win::carpeta_conocida(id) else { continue };
        for ruta in listar(&pf.join(r"Microsoft Office\root\vfs\Fonts\private"), false) {
            if let Some(n) = ruta.file_name() {
                v.insert(n.to_string_lossy().to_lowercase());
            }
        }
    }
    v
}

/// Origen de un archivo de la carpeta de fuentes del sistema.
pub fn origen_en_sistema(ent: &Entorno, ruta: &Path, app: &HashSet<String>, apuntadas: &HashSet<String>) -> Origen {
    let k = clave_ruta(ruta);
    if app.contains(&k) {
        Origen::Biblioteca
    } else if apuntadas.contains(&k) || (ent.de_windows)(ruta) || de_programa(ent, ruta) {
        Origen::Sistema
    } else {
        Origen::Usuario
    }
}

fn de_programa(ent: &Entorno, ruta: &Path) -> bool {
    ruta.file_name().is_some_and(|n| ent.de_programas.contains(&n.to_string_lossy().to_lowercase()))
}

/// Archivos que ha instalado tuna-fonts (soltados o de Google Fonts): origen "biblioteca".
pub fn de_la_app(ent: &Entorno) -> HashSet<String> {
    leer_json(&ent.datos.join("instaladas-por-app.json"))
}
pub fn poner_de_la_app(ent: &Entorno, v: &HashSet<String>) -> Result<(), String> {
    escribir_json(&ent.datos.join("instaladas-por-app.json"), v)
}
pub fn clave_ruta(r: &Path) -> String {
    r.to_string_lossy().to_lowercase()
}

/// Clave de una carpeta absoluta. Windows puede entregar la misma ruta con
/// el prefijo de rutas extendidas, por ejemplo al resolver una carpeta.
pub(crate) fn clave_carpeta(ruta: &Path) -> PathBuf {
    let clave = clave_ruta(ruta);
    if let Some(unc) = clave.strip_prefix(r"\\?\unc\") {
        PathBuf::from(format!(r"\\{unc}"))
    } else {
        PathBuf::from(clave.strip_prefix(r"\\?\").unwrap_or(&clave))
    }
}

pub(crate) fn en_subarbol(ruta: &Path, raices: &[PathBuf]) -> bool {
    if raices.is_empty() {
        return false;
    }
    let clave = clave_carpeta(ruta);
    raices.iter().any(|raiz| clave.starts_with(raiz))
}

/// Un archivo de fuente con su sitio en el inventario.
#[derive(Clone, Debug)]
pub struct Entrada {
    pub ruta: PathBuf,
    pub origen: Origen,
    pub activa: bool,
    /// Entrada del registro (nombre, datos), si la tiene.
    pub valor: Option<(String, String)>,
}

/// Datos del registro: relativos a la carpeta de fuentes, o rutas completas.
fn resolver(datos: &str, carpeta: &Path) -> PathBuf {
    let p = PathBuf::from(datos);
    if p.is_absolute() { p } else { carpeta.join(p) }
}

/// Todos los archivos, sin leerlos: registro, carpetas de fuentes, lo que
/// guarda la app y las carpetas vigiladas.
pub fn entradas(ent: &Entorno, vigiladas: &[PathBuf]) -> Vec<Entrada> {
    entradas_con_exclusiones(ent, vigiladas, &[])
}

pub(crate) fn entradas_con_exclusiones(
    ent: &Entorno,
    vigiladas: &[PathBuf],
    excluidas: &[PathBuf],
) -> Vec<Entrada> {
    let mut fuera: Vec<Entrada> = Vec::new();
    let mut vistas: HashSet<String> = HashSet::new();
    let app = de_la_app(ent);
    let apuntadas = de_windows_apuntadas(ent);
    // Del sistema desactivadas cuyo archivo aún no se ha podido borrar (hasta reiniciar).
    for g in respaldadas(ent) {
        vistas.insert(clave_ruta(&g.original));
    }
    let mut meter = |e: Entrada, fuera: &mut Vec<Entrada>| {
        if vistas.insert(clave_ruta(&e.ruta)) {
            fuera.push(e);
        }
    };

    // Carpeta del sistema: lo registrado en HKLM y lo que haya suelto. Las que trae
    // Windows son «sistema»; las de Office o instaladas a mano «para todos», «usuario».
    for (nombre, datos) in registro::leer(registro::hklm(), &ent.clave_sistema) {
        let ruta = resolver(&datos, &ent.fuentes_sistema);
        if es_fuente(&ruta) && ruta.is_file() {
            let origen = origen_en_sistema(ent, &ruta, &app, &apuntadas);
            meter(Entrada { ruta, origen, activa: true, valor: Some((nombre, datos)) }, &mut fuera);
        }
    }
    for ruta in listar(&ent.fuentes_sistema, false) {
        let origen = origen_en_sistema(ent, &ruta, &app, &apuntadas);
        meter(Entrada { ruta, origen, activa: true, valor: None }, &mut fuera);
    }

    // Usuario: lo registrado en HKCU está activo; lo suelto en su carpeta, no.
    for (nombre, datos) in registro::leer(registro::hkcu(), &ent.clave_usuario) {
        let ruta = resolver(&datos, &ent.fuentes_usuario);
        if es_fuente(&ruta) && ruta.is_file() {
            let origen = if app.contains(&clave_ruta(&ruta)) { Origen::Biblioteca } else { Origen::Usuario };
            meter(Entrada { ruta, origen, activa: true, valor: Some((nombre, datos)) }, &mut fuera);
        }
    }
    for ruta in listar(&ent.fuentes_usuario, false) {
        let origen = if app.contains(&clave_ruta(&ruta)) { Origen::Biblioteca } else { Origen::Usuario };
        meter(Entrada { ruta, origen, activa: false, valor: None }, &mut fuera);
    }

    // Desactivadas por la app.
    for g in guardadas(ent).into_iter().chain(respaldadas(ent)) {
        if g.archivo.is_file() {
            meter(Entrada { ruta: g.archivo, origen: g.origen, activa: false, valor: Some((g.valor, g.datos)) }, &mut fuera);
        }
    }

    let exclusiones: Vec<_> = excluidas.iter().map(|p| clave_carpeta(p)).collect();
    for c in vigiladas {
        for ruta in listar_filtrado(c, true, &exclusiones) {
            meter(Entrada { ruta, origen: Origen::Carpeta, activa: true, valor: None }, &mut fuera);
        }
    }
    fuera
}

pub fn listar(carpeta: &Path, recursivo: bool) -> Vec<PathBuf> {
    listar_filtrado(carpeta, recursivo, &[])
}

fn listar_filtrado(carpeta: &Path, recursivo: bool, exclusiones: &[PathBuf]) -> Vec<PathBuf> {
    let mut fuera = Vec::new();
    let mut pendientes = vec![carpeta.to_path_buf()];
    while let Some(d) = pendientes.pop() {
        if en_subarbol(&d, exclusiones) {
            continue;
        }
        let Ok(it) = fs::read_dir(&d) else { continue };
        for e in it.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() && recursivo => pendientes.push(p),
                Ok(t) if t.is_file() && es_fuente(&p) => fuera.push(p),
                _ => {}
            }
        }
    }
    fuera
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Estilo {
    pub nombre: String,
    pub peso: u16,
    pub cursiva: bool,
    pub archivo: String,
    /// Nombre con el que Windows conoce esta cara (para pintarla sin cargar nada).
    pub familia_win: String,
    /// Nombre completo (name 4): el que entiende `local()` en CSS.
    #[serde(default)]
    pub completo: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Familia {
    pub nombre: String,
    pub categoria: String,
    /// La de su estilo normal (ver `categoria::subclasificar`).
    #[serde(default)]
    pub subcategoria: String,
    pub origen: Origen,
    pub activa: bool,
    pub imprescindible: bool,
    pub estilos: Vec<Estilo>,
    /// La cara normal (o la primera): con ella se pinta la vista previa.
    pub archivo: String,
    pub archivos: Vec<String>,
    /// Si el archivo no se ha podido leer.
    pub error: Option<String>,
    /// Funciones OpenType de cualquiera de sus estilos (ver leer::RASGOS).
    #[serde(default)]
    pub rasgos: Vec<String>,
    /// Archivos que repiten un estilo que ya está en otro archivo de la familia.
    #[serde(default)]
    pub duplicados: Vec<String>,
    /// La muestra que pinta la vista previa: la de la escritura de la fuente, si
    /// la sabe escribir (ver `leer::muestra`). Vacía en las latinas, que enseñan
    /// el texto de la interfaz.
    #[serde(default)]
    pub muestra: String,
    /// Sus archivos que no están activos ahora. La barra lateral lo usa para el
    /// estado de cada carpeta vigilada (todo, parte o nada activo).
    #[serde(default)]
    pub apagados: Vec<String>,
}

/// Agrupa las entradas ya leídas por familia.
pub fn agrupar(entradas: &[Entrada], caras: &dyn Fn(&Path) -> Result<Vec<Cara>, String>) -> Vec<Familia> {
    let mut por: BTreeMap<String, Familia> = BTreeMap::new();
    let mut ordenadas: Vec<&Entrada> = entradas.iter().collect();
    ordenadas.sort_by_key(|e| e.origen);
    for e in ordenadas {
        let archivo = e.ruta.to_string_lossy().into_owned();
        match caras(&e.ruta) {
            Err(err) => {
                let nombre = e.ruta.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                por.insert(
                    format!("\u{0}{}", archivo.to_lowercase()),
                    Familia {
                        nombre,
                        categoria: "display".into(),
                        subcategoria: String::new(),
                        origen: e.origen,
                        activa: e.activa,
                        imprescindible: false,
                        estilos: vec![],
                        archivo: archivo.clone(),
                        archivos: vec![archivo.clone()],
                        error: Some(err),
                        rasgos: vec![],
                        duplicados: vec![],
                        muestra: String::new(),
                        apagados: if e.activa { vec![] } else { vec![archivo.clone()] },
                    },
                );
            }
            Ok(cs) => {
                for c in cs {
                    let f = por.entry(c.familia.to_lowercase()).or_insert_with(|| Familia {
                        nombre: c.familia.clone(),
                        categoria: c.categoria.clone(),
                        subcategoria: c.subcategoria.clone(),
                        origen: e.origen,
                        activa: false,
                        imprescindible: es_imprescindible(&c.familia),
                        estilos: vec![],
                        archivo: archivo.clone(),
                        archivos: vec![],
                        error: None,
                        rasgos: vec![],
                        duplicados: vec![],
                        muestra: String::new(),
                        apagados: vec![],
                    });
                    for r in &c.rasgos {
                        if !f.rasgos.contains(r) {
                            f.rasgos.push(r.clone());
                        }
                    }
                    f.activa |= e.activa;
                    if !e.activa && !f.apagados.contains(&archivo) {
                        f.apagados.push(archivo.clone());
                    }
                    if f.muestra.is_empty() {
                        f.muestra = c.muestra.clone();
                    }
                    if !f.archivos.contains(&archivo) {
                        f.archivos.push(archivo.clone());
                    }
                    let normal = !c.cursiva && c.peso == 400;
                    if normal && !f.estilos.iter().any(|s| !s.cursiva && s.peso == 400) {
                        f.archivo = archivo.clone();
                        f.categoria = c.categoria.clone();
                        f.subcategoria = c.subcategoria.clone();
                    }
                    let repetido = f.estilos.iter().find(|s| s.nombre == c.estilo && s.peso == c.peso && s.cursiva == c.cursiva);
                    if let Some(s) = repetido {
                        if s.archivo != archivo && !f.duplicados.contains(&archivo) {
                            f.duplicados.push(archivo.clone());
                        }
                    } else {
                        f.estilos.push(Estilo { nombre: c.estilo, peso: c.peso, cursiva: c.cursiva, archivo: archivo.clone(), familia_win: c.familia_win, completo: c.completo });
                    }
                }
            }
        }
    }
    let mut v: Vec<Familia> = por.into_values().collect();
    for f in &mut v {
        f.estilos.sort_by_key(|s| (s.cursiva, (s.peso as i32 - 400).abs(), s.peso));
    }
    v.sort_by_key(|f| f.nombre.to_lowercase());
    v
}
