mod bandeja;
mod inicio;
pub mod fuentes;
mod google;
pub mod win;

use fuentes::{cache::Cache, cambios, Entorno, Familia, Origen};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

/// Mismo archivo que usa tauri-plugin-store desde la interfaz (ver src/lib/ajustes.svelte.js).
const AJUSTES: &str = "ajustes.json";

/// Fondo de la ventana de cada tema (--win en src/app.css): así no hay
/// destello blanco mientras carga la página.
const FONDO_CLARO: (u8, u8, u8, u8) = (0xf7, 0xf6, 0xf3, 255);
const FONDO_OSCURO: (u8, u8, u8, u8) = (0x19, 0x18, 0x16, 255);

fn err(e: impl ToString) -> String {
    e.to_string()
}

/// Una fuente de carpeta vigilada cargada en esta sesión. `real` es el archivo
/// que se le pasó a Windows: la propia ruta o, si es una entrada comprimida, la
/// copia temporal que se descomprimió.
#[derive(Clone)]
struct Cargada {
    real: PathBuf,
    /// Fecha del archivo comprimido (nanosegundos); 0 si la fuente está suelta.
    sello: u64,
    de_archivo: bool,
}

fn sello_de_archivo(ruta: &Path) -> Option<u64> {
    let (archivo, _) = fuentes::partir_archivo(ruta)?;
    let m = fs::metadata(&archivo).ok()?;
    Some(m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64)
}

pub struct Estado {
    ent: Entorno,
    cache: Mutex<Cache>,
    /// Carpetas vigiladas.
    carpetas: Mutex<Vec<PathBuf>>,
    /// Fuentes de carpetas vigiladas cargadas ahora en la sesión.
    cargadas: Mutex<HashMap<String, Cargada>>,
    /// Las que se han cambiado a mano en esta sesión respecto a lo normal
    /// (encendidas, o apagadas si `carpetas_apagadas`).
    apagadas: Mutex<HashSet<String>>,
    /// Ajuste: las fuentes de carpetas vigiladas empiezan desactivadas.
    carpetas_apagadas: std::sync::atomic::AtomicBool,
    vigilante: Mutex<Option<notify::RecommendedWatcher>>,
}

impl Estado {
    fn archivo_cache(&self) -> PathBuf {
        self.ent.datos.join("fonts-cache.json")
    }
    fn archivo_carpetas(&self) -> PathBuf {
        self.ent.datos.join("carpetas.json")
    }
    /// Las fuentes de carpetas vigiladas cambiadas a mano: se guardan para que
    /// lo que activas o desactivas siga así al volver a abrir la app.
    fn archivo_marcas(&self) -> PathBuf {
        self.ent.datos.join("carpetas-marcas.json")
    }
    fn guardar_marcas(&self) {
        let marcas: Vec<String> = self.apagadas.lock().unwrap().iter().cloned().collect();
        let _ = fs::create_dir_all(&self.ent.datos);
        let _ = fs::write(self.archivo_marcas(), serde_json::to_vec(&marcas).unwrap_or_default());
    }
    /// La ruta real que hay que darle a Windows para cargar `ruta`. Si es una
    /// entrada comprimida, descomprime sus bytes a una copia temporal de la app
    /// que AddFontResourceEx puede abrir.
    fn materializar(&self, ruta: &Path) -> Option<PathBuf> {
        if fuentes::partir_archivo(ruta).is_none() {
            return Some(ruta.to_path_buf());
        }
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        fuentes::clave_ruta(ruta).hash(&mut h);
        let ext = ruta.extension().and_then(|e| e.to_str()).unwrap_or("ttf").to_ascii_lowercase();
        let dir = self.ent.datos.join("zip-cargadas");
        fs::create_dir_all(&dir).ok()?;
        let destino = dir.join(format!("{:016x}.{ext}", h.finish()));
        let datos = fuentes::datos_fuente(ruta, fuentes::TOPE_ENTRADA_ARCHIVO).ok()?;
        fs::write(&destino, datos).ok()?;
        Some(destino)
    }
    fn entradas(&self) -> Vec<fuentes::Entrada> {
        let carpetas = self.carpetas.lock().unwrap().clone();
        let apagadas = self.apagadas.lock().unwrap();
        let mut v = fuentes::entradas(&self.ent, &carpetas);
        for e in v.iter_mut().filter(|e| e.origen == Origen::Carpeta) {
            e.activa = apagadas.contains(&fuentes::clave_ruta(&e.ruta)) == self.carpetas_apagadas.load(std::sync::atomic::Ordering::Relaxed);
        }
        v
    }
    /// Lee lo cambiado, guarda la caché y carga en la sesión las de carpetas vigiladas.
    fn refrescar(&self) -> (Vec<Familia>, usize) {
        let entradas = self.entradas();
        let mut cache = self.cache.lock().unwrap();
        let leidas = cache.actualizar(&entradas);
        cache.guardar(&self.archivo_cache());
        let familias = cache.familias.clone();
        drop(cache);
        self.sincronizar_carpetas(&entradas);
        (familias, leidas)
    }
    fn sincronizar_carpetas(&self, entradas: &[fuentes::Entrada]) {
        if !self.ent.tocar_windows {
            return;
        }
        let mut cargadas = self.cargadas.lock().unwrap();
        let quiero: HashSet<String> = entradas
            .iter()
            .filter(|e| e.origen == Origen::Carpeta && e.activa)
            .map(|e| fuentes::clave_ruta(&e.ruta))
            .collect();
        let mut cambio = false;
        // Lo que ya no está activo, o cuyo archivo comprimido cambió, se descarga.
        let mut bajar: Vec<String> = cargadas.keys().filter(|k| !quiero.contains(*k)).cloned().collect();
        for e in entradas.iter().filter(|e| e.origen == Origen::Carpeta && e.activa) {
            let k = fuentes::clave_ruta(&e.ruta);
            if let Some(c) = cargadas.get(&k) {
                if c.de_archivo && c.sello != sello_de_archivo(&e.ruta).unwrap_or(0) {
                    bajar.push(k);
                }
            }
        }
        for k in bajar {
            if let Some(c) = cargadas.remove(&k) {
                win::descargar(&c.real, false);
                if c.de_archivo {
                    let _ = fs::remove_file(&c.real);
                }
                cambio = true;
            }
        }
        for e in entradas.iter().filter(|e| e.origen == Origen::Carpeta && e.activa) {
            let k = fuentes::clave_ruta(&e.ruta);
            if cargadas.contains_key(&k) {
                continue;
            }
            let Some(real) = self.materializar(&e.ruta) else { continue };
            let virtual_ = fuentes::partir_archivo(&e.ruta).is_some();
            if win::cargar(&real, false) {
                cargadas.insert(k, Cargada { real, sello: sello_de_archivo(&e.ruta).unwrap_or(0), de_archivo: virtual_ });
                cambio = true;
            } else if virtual_ {
                let _ = fs::remove_file(&real);
            }
        }
        if cambio {
            win::avisar_cambio();
        }
    }
    fn descargar_carpetas(&self) {
        let mut cargadas = self.cargadas.lock().unwrap();
        for (_, c) in cargadas.drain() {
            win::descargar(&c.real, false);
            if c.de_archivo {
                let _ = fs::remove_file(&c.real);
            }
        }
        win::avisar_cambio();
    }
}

async fn fondo<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

#[derive(Serialize)]
struct Salida {
    familias: Vec<Familia>,
    resultado: cambios::Resultado,
}

/// La lista guardada de la última vez: se pinta al instante.
#[tauri::command]
fn fuentes_guardadas(estado: State<Estado>) -> Vec<Familia> {
    estado.cache.lock().unwrap().familias.clone()
}

/// Comprueba en segundo plano qué ha cambiado y lee solo eso.
#[tauri::command]
async fn fuentes_actualizar(app: AppHandle) -> Result<Value, String> {
    fondo(move || {
        let (familias, leidas) = app.state::<Estado>().refrescar();
        Ok(json!({ "familias": familias, "leidas": leidas }))
    })
    .await
}

#[tauri::command]
async fn alternar(app: AppHandle, familias: Vec<String>, activar: bool, desbloqueadas: bool, archivos: Option<Vec<String>>) -> Result<Salida, String> {
    // Con `archivos`, solo esos estilos de la familia (activar estilos sueltos).
    let solo: Option<std::collections::HashSet<String>> = archivos.map(|v| v.iter().map(|a| fuentes::clave_ruta(Path::new(a))).collect());
    fondo(move || {
        let estado = app.state::<Estado>();
        let entradas = estado.entradas();
        let resultado = {
            let mut cache = estado.cache.lock().unwrap();
            cache.actualizar(&entradas);
            let mut apagadas = estado.apagadas.lock().unwrap();
            cambios::alternar(&estado.ent, &entradas, &cache, &familias, activar, desbloqueadas, &mut apagadas, solo.as_ref())
        };
        estado.guardar_marcas();
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado })
    })
    .await
}

/// Activa o desactiva todo lo que hay dentro de una carpeta vigilada (o de una
/// de sus subcarpetas), subcarpetas incluidas.
#[tauri::command]
async fn alternar_carpeta(app: AppHandle, ruta: String, activar: bool) -> Result<Salida, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        let dentro = format!("{}\\", fuentes::clave_ruta(Path::new(&ruta)).trim_end_matches('\\'));
        let mut resultado = cambios::Resultado::default();
        // Las entradas antes de coger el cerrojo: `entradas()` también lo coge,
        // y con el cerrojo ya cogido se quedaba esperando para siempre.
        let entradas = estado.entradas();
        {
            let mut apagadas = estado.apagadas.lock().unwrap();
            for e in entradas {
                if e.origen != Origen::Carpeta || e.activa == activar {
                    continue;
                }
                let k = fuentes::clave_ruta(&e.ruta);
                if !k.starts_with(&dentro) {
                    continue;
                }
                // Igual que en cambios::alternar: se invierte la marca.
                if !apagadas.remove(&k) {
                    apagadas.insert(k);
                }
                resultado.cambiadas += 1;
            }
        }
        estado.guardar_marcas();
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado })
    })
    .await
}

/// Ajuste: las fuentes de carpetas vigiladas empiezan desactivadas (o no).
#[tauri::command]
async fn poner_carpetas_apagadas(app: AppHandle, valor: bool) -> Result<Salida, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        estado.carpetas_apagadas.store(valor, std::sync::atomic::Ordering::Relaxed);
        estado.apagadas.lock().unwrap().clear();
        estado.guardar_marcas();
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado: Default::default() })
    })
    .await
}

/// Desinstala familias de este usuario: los archivos van a la papelera.
#[tauri::command]
async fn desinstalar(app: AppHandle, familias: Vec<String>) -> Result<Salida, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        let entradas = estado.entradas();
        let resultado = {
            let mut cache = estado.cache.lock().unwrap();
            cache.actualizar(&entradas);
            cambios::desinstalar(&estado.ent, &entradas, &cache, &familias)
        };
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado })
    })
    .await
}

/// Instala archivos soltados en la ventana. `para_todos` pide permisos.
#[tauri::command]
async fn instalar(app: AppHandle, rutas: Vec<String>, para_todos: bool) -> Result<Salida, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        let mut temporales = Vec::new();
        let mut archivos = Vec::new();
        let mut errores = Vec::new();
        let mut fuentes_restantes = fuentes::TOPE_ENTRADAS_ARCHIVO;
        let mut bytes_restantes = TOPE_INSTALACION_ARCHIVO;
        for ruta in rutas.iter().map(PathBuf::from) {
            if !fuentes::es_archivo(&ruta) {
                archivos.push(ruta);
                continue;
            }
            let extraidas = (|| {
                fs::create_dir_all(&estado.ent.datos).map_err(err)?;
                let tmp = tempfile::Builder::new().prefix("archivos-temporal-")
                    .tempdir_in(&estado.ent.datos).map_err(err)?;
                let (rutas, bytes) = extraer_fuentes(&ruta, tmp.path(), fuentes_restantes, bytes_restantes)?;
                Ok::<_, String>((tmp, rutas, bytes))
            })();
            match extraidas {
                Ok((_, v, _)) if v.is_empty() => errores.push(format!("{}: no trae ninguna fuente", nombre_de(&ruta))),
                Ok((tmp, v, bytes)) => {
                    fuentes_restantes -= v.len();
                    bytes_restantes -= bytes;
                    archivos.extend(v);
                    temporales.push(tmp);
                }
                Err(e) => errores.push(format!("{}: {e}", nombre_de(&ruta))),
            }
        }
        let mut r = instalar_archivos(&estado, &archivos, para_todos);
        drop(temporales);
        r.errores.extend(errores);
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado: r })
    })
    .await
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

const TOPE_INSTALACION_ARCHIVO: u64 = 1024 * 1024 * 1024;

/// Saca cada fuente a su propia carpeta para evitar que choquen los nombres.
fn extraer_fuentes(archivo: &Path, destino: &Path, max_fuentes: usize, max_bytes: u64) -> Result<(Vec<PathBuf>, u64), String> {
    use std::io::Write;
    let (mut fuera, mut total) = (Vec::new(), 0u64);
    for entrada in fuentes::fuentes_del_archivo(archivo)? {
        let nombre = entrada.rsplit(['/', '\\']).next().unwrap_or_default();
        if nombre.contains(':') || !fuentes::es_fuente(Path::new(nombre)) {
            continue;
        }
        if fuera.len() >= max_fuentes {
            return Err("el archivo comprimido tiene demasiados archivos".into());
        }
        let virtual_ = fuentes::ruta_de_archivo(archivo, &entrada);
        let datos = fuentes::datos_fuente(&virtual_, max_bytes - total)?;
        total += datos.len() as u64;
        let carpeta = destino.join(fuera.len().to_string());
        fs::create_dir_all(&carpeta).map_err(err)?;
        let ruta = carpeta.join(nombre);
        fs::File::create_new(&ruta).and_then(|mut f| f.write_all(&datos)).map_err(err)?;
        fuera.push(ruta);
    }
    Ok((fuera, total))
}

fn instalar_archivos(estado: &Estado, rutas: &[PathBuf], para_todos: bool) -> cambios::Resultado {
    let mut r = cambios::Resultado::default();
    let mut ops = Vec::new();
    for ruta in rutas {
        let nombre = ruta.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if !fuentes::es_fuente(ruta) {
            r.errores.push(format!("{nombre}: no es una fuente"));
            continue;
        }
        let caras = match fuentes::leer::caras(ruta) {
            Ok(c) => c,
            Err(e) => {
                r.errores.push(format!("{nombre}: {e}"));
                continue;
            }
        };
        let familia = caras[0].familia.clone();
        if para_todos {
            let destino = cambios::libre(&estado.ent.fuentes_sistema, &nombre);
            let cff = ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("otf"));
            let valor = fuentes::registro::nombre_valor(&caras.iter().map(|c| c.completo.clone()).collect::<Vec<_>>(), cff);
            let datos = destino.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            ops.push(fuentes::sistema::Op::Instalar { origen: ruta.clone(), ruta: destino, valor, datos });
            r.instaladas.push(familia);
        } else {
            match cambios::instalar_usuario(&estado.ent, ruta, &caras) {
                Ok(_) => {
                    r.cambiadas += 1;
                    if !r.instaladas.contains(&familia) {
                        r.instaladas.push(familia);
                    }
                }
                Err(e) => r.errores.push(format!("{nombre}: {e}")),
            }
        }
    }
    if !ops.is_empty() {
        let antes = r.cambiadas;
        cambios::aplicar_sistema(&estado.ent, &ops, &mut r);
        if r.cambiadas == antes {
            r.instaladas.clear();
        }
    }
    if r.cambiadas > 0 {
        win::avisar_cambio();
    }
    r
}

/// Ajustes → «restaurar todas las del sistema».
#[tauri::command]
async fn restaurar_sistema(app: AppHandle) -> Result<Salida, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        let ops: Vec<_> = fuentes::respaldadas(&estado.ent)
            .into_iter()
            .map(|g| fuentes::sistema::Op::Activar { respaldo: g.archivo, ruta: g.original, valor: g.valor, datos: g.datos })
            .collect();
        let mut r = cambios::Resultado::default();
        if !ops.is_empty() {
            cambios::aplicar_sistema(&estado.ent, &ops, &mut r);
            win::avisar_cambio();
        }
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado: r })
    })
    .await
}

/// Fuente de la interfaz de Windows (experimental): la que sustituye a Segoe UI, o None.
#[tauri::command]
fn fuente_sistema() -> Option<String> {
    fuentes::sistema::fuente_sistema()
}

/// Cambia la fuente de la interfaz de Windows (Some) o vuelve a Segoe UI (None).
/// Pide permisos de administrador; se ve al cerrar sesión y volver a entrar.
#[tauri::command]
async fn poner_fuente_sistema(app: AppHandle, familia: Option<String>) -> Result<(), String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        let r = fuentes::sistema::pedir(&estado.ent, &[fuentes::sistema::Op::FuenteSistema { familia }])?;
        match r.hechas.into_iter().next().flatten() {
            Some(err) => Err(err),
            None => Ok(()),
        }
    })
    .await
}

/// Cierra la sesión de Windows (para ver la fuente nueva). Solo cuando lo pulsa el usuario.
#[tauri::command]
fn cerrar_sesion() -> Result<(), String> {
    std::process::Command::new("shutdown").arg("/l").spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn respaldadas(estado: State<Estado>) -> usize {
    fuentes::respaldadas(&estado.ent).len()
}

/// Caracteres reales de la fuente (tabla cmap), para el mapa del espécimen.
#[tauri::command]
async fn caracteres(ruta: String) -> Result<Vec<u32>, String> {
    fondo(move || fuentes::caracteres_archivo(Path::new(&ruta), 4000)).await
}

/// Los bytes de una fuente, para pintarla desde memoria (`blob:`).
///
/// Si el webview abre el archivo directamente (`url(asset:…)`) lo deja ocupado:
/// entonces la papelera lo rechaza con 124 y hasta renombrarlo falla. Leyéndolo
/// aquí y cerrando el archivo enseguida, nadie más lo tiene abierto.
#[tauri::command]
async fn fuente_bytes(ruta: String) -> Result<tauri::ipc::Response, String> {
    fondo(move || {
        let p = PathBuf::from(&ruta);
        if !fuentes::es_fuente(&p) {
            return Err(format!("no es una fuente: {ruta}"));
        }
        // Un .ttc de CJK ronda los 20 MB; más que esto no se pinta desde memoria.
        let datos = fuentes::datos_fuente(&p, 32 * 1024 * 1024)?;
        Ok(tauri::ipc::Response::new(datos))
    })
    .await
}

/// Abre una web que trae la propia fuente (diseñador, licencia). Solo http(s).
#[tauri::command]
fn abrir_enlace_fuente(url: String) -> Result<(), String> {
    let u = url.trim();
    let l = u.to_ascii_lowercase();
    if !(l.starts_with("https://") || l.starts_with("http://")) || u.chars().any(|c| c.is_whitespace() || c == '"') {
        return Err("solo se abren direcciones web".into());
    }
    win::abrir_url(u)
}

/// Guarda la copia de la biblioteca (favoritas y colecciones) donde diga el usuario.
#[tauri::command]
async fn exportar_biblioteca(app: AppHandle, contenido: String, nombre: Option<String>) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    // Nombre propuesto: el de la colección (sin caracteres que Windows no admite) o el de la biblioteca.
    let nombre = nombre
        .map(|n| n.chars().filter(|c| !r#"<>:"/\|?*"#.contains(*c) && !c.is_control()).collect::<String>().trim().to_string())
        .filter(|n| !n.is_empty())
        .map(|n| format!("{n}.json"))
        .unwrap_or_else(|| "tuna-fonts-biblioteca.json".into());
    let Some(ruta) = app.dialog().file().set_file_name(nombre).add_filter("JSON", &["json"]).blocking_save_file() else { return Ok(false) };
    fs::write(ruta.into_path().map_err(err)?, contenido).map_err(err)?;
    Ok(true)
}

/// Lee una copia de la biblioteca elegida por el usuario (la interfaz la comprueba y la mezcla).
#[tauri::command]
async fn importar_biblioteca(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(ruta) = app.dialog().file().add_filter("JSON", &["json"]).blocking_pick_file() else { return Ok(None) };
    let ruta = ruta.into_path().map_err(err)?;
    if fs::metadata(&ruta).map_err(err)?.len() > 5 * 1024 * 1024 {
        return Err("el archivo es demasiado grande".into());
    }
    fs::read_to_string(ruta).map(Some).map_err(err)
}

/// Lo que dice el archivo de sí mismo (autor, licencia…), para la ficha.
#[tauri::command]
async fn info_fuente(ruta: String) -> Result<fuentes::leer::Info, String> {
    fondo(move || fuentes::info_archivo(Path::new(&ruta))).await
}

// ---- carpetas vigiladas ----

fn guardar_carpetas(estado: &Estado) {
    let c: Vec<String> = estado.carpetas.lock().unwrap().iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let _ = fs::create_dir_all(&estado.ent.datos);
    let _ = fs::write(estado.archivo_carpetas(), serde_json::to_vec(&c).unwrap_or_default());
}

fn vigilar(app: &AppHandle) {
    use notify::Watcher;
    let estado = app.state::<Estado>();
    let (tx, rx) = mpsc::channel::<()>();
    let w = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if let Ok(ev) = ev {
            if ev.paths.iter().any(|p| fuentes::es_fuente(p) || fuentes::es_archivo(p) || p.extension().is_none()) {
                let _ = tx.send(());
            }
        }
    });
    let Ok(mut w) = w else { return };
    for c in estado.carpetas.lock().unwrap().iter() {
        let _ = w.watch(c, notify::RecursiveMode::Recursive);
    }
    *estado.vigilante.lock().unwrap() = Some(w);
    let app = app.clone();
    std::thread::spawn(move || {
        // Agrupa los cambios seguidos (copiar diez archivos = un aviso).
        while rx.recv().is_ok() {
            while rx.recv_timeout(Duration::from_millis(500)).is_ok() {}
            let _ = app.emit("fuentes-cambiadas", ());
        }
    });
}

#[derive(Serialize)]
struct Carpeta {
    ruta: String,
    nombre: String,
}

fn lista_carpetas(estado: &Estado) -> Vec<Carpeta> {
    estado
        .carpetas
        .lock()
        .unwrap()
        .iter()
        .map(|p| {
            let comps: Vec<String> = p.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
            let nombre = comps.into_iter().rev().collect::<Vec<_>>().join("\\");
            Carpeta { ruta: p.to_string_lossy().into_owned(), nombre }
        })
        .collect()
}

#[tauri::command]
fn carpetas(estado: State<Estado>) -> Vec<Carpeta> {
    lista_carpetas(&estado)
}

#[tauri::command]
async fn anadir_carpeta(app: AppHandle) -> Result<Option<Vec<Carpeta>>, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(elegida) = app.dialog().file().blocking_pick_folder() else { return Ok(None) };
    let ruta = elegida.into_path().map_err(err)?;
    let estado = app.state::<Estado>();
    {
        let mut c = estado.carpetas.lock().unwrap();
        if !c.iter().any(|x| fuentes::clave_ruta(x) == fuentes::clave_ruta(&ruta)) {
            c.push(ruta.clone());
        }
    }
    let _ = app.asset_protocol_scope().allow_directory(&ruta, true);
    guardar_carpetas(&estado);
    vigilar(&app);
    Ok(Some(lista_carpetas(&estado)))
}

/// En segundo plano: si aún se están leyendo las fuentes de una carpeta grande,
/// refrescar espera a que acabe, y en el hilo principal eso colgaba la ventana.
#[tauri::command]
async fn quitar_carpeta(app: AppHandle, ruta: String) -> Result<Vec<Carpeta>, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        estado.carpetas.lock().unwrap().retain(|c| fuentes::clave_ruta(c) != fuentes::clave_ruta(Path::new(&ruta)));
        guardar_carpetas(&estado);
        vigilar(&app);
        // Descarga las de esa carpeta (refrescar ya no las ve).
        let _ = estado.refrescar();
        Ok(lista_carpetas(&estado))
    })
    .await
}

// ---- google fonts ----

#[tauri::command]
async fn google_catalogo(app: AppHandle, forzar: bool) -> Result<Value, String> {
    let datos = app.state::<Estado>().ent.datos.clone();
    let lista = google::catalogo(&datos, forzar).await?;
    serde_json::to_value(lista).map_err(err)
}

#[tauri::command]
async fn google_instalar(app: AppHandle, familia: String) -> Result<Salida, String> {
    let datos = app.state::<Estado>().ent.datos.clone();
    let destino = datos.join("descargas").join(familia.replace(|c: char| !c.is_alphanumeric(), "_"));
    let a = app.clone();
    let f = familia.clone();
    let mut ultimo = -1.0;
    let archivos = google::bajar(&familia, &destino, move |p| {
        if p - ultimo >= 2.0 {
            ultimo = p;
            let _ = a.emit("descarga", json!({ "familia": f, "pct": p }));
        }
    })
    .await;
    let archivos = match archivos {
        Ok(a) => a,
        Err(e) => {
            let _ = app.emit("descarga", json!({ "familia": familia, "error": true }));
            return Err(e);
        }
    };
    let app2 = app.clone();
    let salida = fondo(move || {
        let estado = app2.state::<Estado>();
        let r = instalar_archivos(&estado, &archivos, false);
        let _ = fs::remove_dir_all(&destino);
        let (familias, _) = estado.refrescar();
        Ok(Salida { familias, resultado: r })
    })
    .await?;
    let _ = app.emit("descarga", json!({ "familia": familia, "pct": 100 }));
    Ok(salida)
}

// ---- actualizaciones y enlaces ----

/// La portable no se puede actualizar sola (el actualizador instalaría la app):
/// en ella el aviso lleva a la página de la release. La instalada tiene su desinstalador al lado.
#[tauri::command]
fn es_portable() -> bool {
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| !d.join("uninstall.exe").is_file())).unwrap_or(true)
}

/// Abre en el navegador una de estas direcciones fijas: la interfaz no puede pedir otra.
#[tauri::command]
fn abrir_web(cual: String) -> Result<(), String> {
    let url = match cual.as_str() {
        "release" => "https://github.com/atunfrito/tuna-fonts/releases/latest",
        "fallo" => "https://github.com/atunfrito/tuna-fonts/issues/new/choose",
        "tuna-dlp" => "https://github.com/atunfrito/tuna-dlp",
        "repo" => "https://github.com/atunfrito/tuna-fonts",
        // Solo el recuadro para donar (el que usa el botón flotante de Ko-fi), sin el resto de la página.
        "kofi" => "https://ko-fi.com/atunfrito?hidefeed=true&widget=true&embed=true",
        _ => return Err(format!("dirección desconocida: {cual}")),
    };
    // Con ShellExecute y no con «explorer url»: el Explorador no reconoce como web
    // una dirección con parámetros (?a=1&b=2) y abría la carpeta Documentos.
    win::abrir_url(url)
}

/// Selecciona la fuente o el archivo comprimido que la contiene en el Explorador.
#[tauri::command]
fn mostrar_en_explorador(ruta: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let p = PathBuf::from(&ruta);
    let real = match fuentes::partir_archivo(&p) {
        Some((archivo, entrada)) if fuentes::es_archivo(&archivo) && fuentes::es_fuente(Path::new(&entrada)) => archivo,
        None if fuentes::es_fuente(&p) => p,
        _ => return Err(format!("no es un archivo de fuente: {ruta}")),
    };
    if !real.is_file() || ruta.contains('"') {
        return Err(format!("no es un archivo de fuente: {ruta}"));
    }
    // raw_arg: explorer interpreta él mismo «/select,"ruta"», con comillas por los espacios.
    std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", real.to_string_lossy()))
        .spawn()
        .map(|_| ())
        .map_err(err)
}

// ---- arranque ----

fn leer_ajustes(app: &AppHandle) -> Value {
    app.path()
        .app_data_dir()
        .ok()
        .and_then(|d| fs::read_to_string(d.join(AJUSTES)).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

/// Antes de la primera línea de la página: los ajustes guardados y el tema
/// puesto en <html>, para que el primer fotograma ya salga con su color e idioma.
fn script_inicio(inicio: &Value) -> String {
    format!(
        "window.__TUNA__ = {inicio};
        (function (t) {{
          if (t !== 'light' && t !== 'dark')
            t = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
          var d = document, s = function () {{ d.documentElement.dataset.theme = t; }};
          if (d.documentElement) s();
          else new MutationObserver(function (m, o) {{
            if (d.documentElement) {{ s(); o.disconnect(); }}
          }}).observe(d, {{ childList: true }});
        }})(window.__TUNA__.ajustes.tema);"
    )
}

/// Tema oscuro de Windows (apps), para la primera vez que se abre.
fn windows_oscuro() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(false)
}

/// Idioma de Windows para el primer arranque: "es" si la interfaz del sistema
/// está en español (cualquier variante), "en" para todo lo demás.
fn idioma_windows() -> &'static str {
    // SAFETY: sin argumentos; devuelve el LANGID de la interfaz del usuario.
    let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    // 0x0a = español, 0x04 = chino (simplificado y tradicional comparten primario),
    // 0x16 = portugués, 0x11 = japonés.
    match langid & 0x3ff {
        0x0a => "es",
        0x04 => "zh",
        0x16 => "pt",
        0x11 => "ja",
        _ => "en",
    }
}

/// Con `--elevado <peticion.json>`: la copia con permisos de administrador.
pub fn modo_elevado() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.to_str()? != "--elevado" {
        return None;
    }
    let peticion = PathBuf::from(args.next()?);
    Some(fuentes::sistema::atender(&peticion))
}

pub fn run() {
    let app = tauri::Builder::default()
        // Una sola tuna-fonts a la vez: dos moviendo las mismas fuentes se pisarían.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| bandeja::mostrar(app)))
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // La X y Alt+F4: a la bandeja (las carpetas vigiladas siguen disponibles),
        // salvo que en ajustes se haya elegido cerrar del todo.
        .on_window_event(|w, ev| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                if w.label() == "main" && leer_ajustes(w.app_handle())["alCerrar"].as_str() != Some("salir") {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            fuentes_guardadas,
            fuentes_actualizar,
            alternar,
            fuente_sistema,
            poner_fuente_sistema,
            cerrar_sesion,
            alternar_carpeta,
            desinstalar,
            info_fuente,
            abrir_enlace_fuente,
            exportar_biblioteca,
            importar_biblioteca,
            poner_carpetas_apagadas,
            instalar,
            restaurar_sistema,
            respaldadas,
            caracteres,
            fuente_bytes,
            carpetas,
            anadir_carpeta,
            quitar_carpeta,
            google_catalogo,
            google_instalar,
            es_portable,
            abrir_web,
            bandeja::poner_bandeja,
            bandeja::estado_bandeja,
            bandeja::accion_bandeja,
            inicio::inicio_windows,
            inicio::poner_inicio_windows,
            inicio::marcar_mostrar_al_abrir,
            mostrar_en_explorador,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let datos = app.path().app_data_dir()?;
            // Copias temporales de fuentes comprimidas de la sesión anterior: ya no
            // hay nadie que las tenga cargadas.
            let _ = fs::remove_dir_all(datos.join("zip-cargadas"));
            // Con Windows (--oculta) se queda en la bandeja; tras actualizarse, no.
            let oculta = inicio::arrancar_oculta(&datos);
            // Primera vez con esta versión (recién instalada o actualizada): que el
            // Explorador refresque el icono de la barra de tareas.
            let version = app.package_info().version.to_string();
            let marca = datos.join("version.txt");
            if fs::read_to_string(&marca).ok().as_deref() != Some(version.as_str()) {
                win::refrescar_iconos();
                let _ = fs::create_dir_all(&datos);
                let _ = fs::write(&marca, &version);
            }
            let ent = Entorno::real(datos.clone());
            let cache = Cache::cargar(&datos.join("fonts-cache.json"));
            let carpetas: Vec<PathBuf> = fs::read(datos.join("carpetas.json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
                .unwrap_or_default()
                .into_iter()
                .map(PathBuf::from)
                .collect();

            // Vistas previas de las que no están instaladas ahora (desactivadas,
            // de carpetas, recién instaladas): se cargan desde su archivo.
            let alcance = app.asset_protocol_scope();
            for d in [ent.desactivadas(), ent.respaldo(), ent.fuentes_usuario.clone(), ent.fuentes_sistema.clone()] {
                let _ = alcance.allow_directory(d, true);
            }
            for c in &carpetas {
                let _ = alcance.allow_directory(c, true);
            }

            app.manage(Estado {
                ent,
                cache: Mutex::new(cache),
                carpetas: Mutex::new(carpetas),
                cargadas: Mutex::default(),
                apagadas: Mutex::new(
                    fs::read(datos.join("carpetas-marcas.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice::<HashSet<String>>(&b).ok())
                        .unwrap_or_default(),
                ),
                carpetas_apagadas: Default::default(),
                vigilante: Mutex::default(),
            });
            vigilar(&handle);

            let ajustes = leer_ajustes(&handle);
            handle.state::<Estado>().carpetas_apagadas.store(ajustes["carpetasApagadas"].as_bool().unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
            let oscuro = match ajustes["tema"].as_str() {
                Some("dark") => true,
                Some("light") => false,
                _ => windows_oscuro(),
            };
            let tema = if oscuro { "dark" } else { "light" };
            bandeja::crear(&handle, tema, ajustes["idioma"].as_str().unwrap_or(idioma_windows()))?;
            let inicio = json!({
                "ajustes": ajustes,
                "version": app.package_info().version.to_string(),
                "idiomaSistema": idioma_windows(),
            });

            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("tuna-fonts")
                .visible(!oculta)
                .inner_size(1280.0, 820.0)
                .min_inner_size(960.0, 600.0)
                .center()
                .decorations(false)
                .shadow(true)
                .zoom_hotkeys_enabled(false)
                .background_color(if oscuro { FONDO_OSCURO } else { FONDO_CLARO }.into())
                .initialization_script(script_inicio(&inicio))
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error al arrancar tuna-fonts");

    app.run(|app, ev| {
        // Al cerrar: las de carpetas vigiladas solo estaban mientras la app estuviera abierta.
        if let RunEvent::Exit = ev {
            let estado = app.state::<Estado>();
            estado.descargar_carpetas();
            let _ = fs::remove_dir_all(estado.ent.datos.join("zip-cargadas"));
        }
    });
}

#[cfg(test)]
mod pruebas_archivos {
    use super::*;
    use std::io::Write;

    const ARCHIVOS_DE_PRUEBA: [&str; 2] = ["pack.7z", "pack.rar"];
    const ENTRADA_DE_PRUEBA: &str = "Familia/Gochi.ttf";

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    #[test]
    fn saca_solo_fuentes_y_sin_salirse_de_la_carpeta() {
        let tmp = tempfile::tempdir().unwrap();
        let fuente = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/GochiHand-Regular.ttf")).unwrap();
        let zip_ruta = tmp.path().join("pack.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&zip_ruta).unwrap());
        let op = zip::write::SimpleFileOptions::default();
        for nombre in ["Familia/Static/GochiHand-Regular.ttf", "../../fuera.ttf", "__MACOSX/._GochiHand-Regular.ttf"] {
            z.start_file(nombre, op).unwrap();
            z.write_all(&fuente).unwrap();
        }
        z.start_file("LEEME.txt", op).unwrap();
        z.write_all(b"hola").unwrap();
        z.finish().unwrap();

        let destino = tmp.path().join("sale");
        let (v, total) = extraer_fuentes(&zip_ruta, &destino, fuentes::TOPE_ENTRADAS_ARCHIVO, TOPE_INSTALACION_ARCHIVO).unwrap();
        let nombres: Vec<String> = v.iter().map(|p| nombre_de(p)).collect();
        assert_eq!(nombres, ["GochiHand-Regular.ttf", "fuera.ttf"]);
        assert!(v.iter().all(|p| p.starts_with(&destino)), "{v:?}");
        assert!(!tmp.path().join("fuera.ttf").exists());
        assert!(fuentes::leer::caras(&v[0]).is_ok());
        assert_eq!(total, 2 * fuente.len() as u64);
    }

    fn zip_de_prueba(tmp: &Path, fuente: &[u8]) -> PathBuf {
        let zip_ruta = tmp.join("pack.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&zip_ruta).unwrap());
        let op = zip::write::SimpleFileOptions::default();
        z.start_file("Familia/Gochi.ttf", op).unwrap();
        z.write_all(fuente).unwrap();
        z.start_file("LEEME.txt", op).unwrap();
        z.write_all(b"hola").unwrap();
        z.finish().unwrap();
        zip_ruta
    }

    #[test]
    fn lee_una_fuente_dentro_de_un_zip() {
        let tmp = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/GochiHand-Regular.ttf");
        let fuente = fs::read(&fixture).unwrap();
        let zip_ruta = zip_de_prueba(tmp.path(), &fuente);

        let nombres = fuentes::fuentes_del_archivo(&zip_ruta).unwrap();
        assert_eq!(nombres, ["Familia/Gochi.ttf"]);
        let v = fuentes::ruta_de_archivo(&zip_ruta, &nombres[0]);
        assert_eq!(fuentes::partir_archivo(&v).unwrap(), (zip_ruta.clone(), "Familia/Gochi.ttf".to_string()));
        assert_eq!(fuentes::datos_fuente(&v, fuentes::TOPE_ENTRADA_ARCHIVO).unwrap(), fuente);

        let de_archivo = fuentes::caras_archivo(&v).unwrap();
        let del_archivo = fuentes::leer::caras(&fixture).unwrap();
        assert_eq!(de_archivo.len(), del_archivo.len());
        assert_eq!(de_archivo[0].familia, del_archivo[0].familia);
        assert_eq!(de_archivo[0].estilo, del_archivo[0].estilo);
        assert_eq!(de_archivo[0].muestra, del_archivo[0].muestra);

        assert_eq!(fuentes::caracteres_archivo(&v, 4000).unwrap(), fuentes::caracteres_archivo(&fixture, 4000).unwrap());
        let (i_zip, i_arch) = (fuentes::info_archivo(&v).unwrap(), fuentes::info_archivo(&fixture).unwrap());
        assert_eq!(i_zip.copyright, i_arch.copyright);
        assert_eq!(i_zip.version, i_arch.version);
    }

    #[test]
    fn las_carpetas_vigiladas_listan_las_fuentes_de_sus_zip() {
        let tmp = tempfile::tempdir().unwrap();
        let fuente = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/GochiHand-Regular.ttf")).unwrap();
        let vigilada = tmp.path().join("vigilada");
        fs::create_dir_all(&vigilada).unwrap();
        zip_de_prueba(&vigilada, &fuente);
        let ent = entorno_de_prueba(tmp.path());
        let entradas = fuentes::entradas(&ent, &[vigilada]);
        assert_eq!(entradas.len(), 1);
        let (zip, entrada) = fuentes::partir_archivo(&entradas[0].ruta).unwrap();
        assert_eq!(entrada, "Familia/Gochi.ttf");
        assert_eq!(zip.file_name().unwrap(), "pack.zip");
        assert_eq!(entradas[0].origen, Origen::Carpeta);

        let mut cache = Cache::default();
        assert_eq!(cache.actualizar(&entradas), 1);
        assert_eq!(cache.actualizar(&entradas), 0);
        let ruta = &entradas[0].ruta;
        assert!(cache.caras(ruta).is_some());
        let sello = sello_de_archivo(ruta).unwrap();
        zip_de_prueba(zip.parent().unwrap(), b"datos invalidos");
        let fecha = std::time::UNIX_EPOCH + Duration::from_nanos(sello + 100_000_000);
        fs::File::options().write(true).open(zip).unwrap().set_modified(fecha).unwrap();
        assert_ne!(sello_de_archivo(ruta), Some(sello));
        assert_eq!(cache.actualizar(&entradas), 1);
        assert!(cache.caras(ruta).is_none());
    }

    #[test]
    fn las_fuentes_de_7z_y_rar_coinciden_con_la_fuente_suelta() {
        let suelta = fixtures().join("GochiHand-Regular.ttf");
        let bytes = fs::read(&suelta).unwrap();
        let caras = fuentes::caras_archivo(&suelta).unwrap();
        let info = serde_json::to_value(fuentes::info_archivo(&suelta).unwrap()).unwrap();
        let caracteres = fuentes::caracteres_archivo(&suelta, 4000).unwrap();
        for nombre in ARCHIVOS_DE_PRUEBA {
            let archivo = fixtures().join(nombre);
            assert_eq!(fuentes::fuentes_del_archivo(&archivo).unwrap(), [ENTRADA_DE_PRUEBA], "{nombre}");
            let virtual_ = fuentes::ruta_de_archivo(&archivo, ENTRADA_DE_PRUEBA);
            assert_eq!(fuentes::datos_fuente(&virtual_, bytes.len() as u64).unwrap(), bytes, "{nombre}");
            assert!(fuentes::datos_fuente(&virtual_, bytes.len() as u64 - 1).unwrap_err().contains("demasiado grande"), "{nombre}");
            assert_eq!(fuentes::caras_archivo(&virtual_).unwrap(), caras, "{nombre}");
            assert_eq!(serde_json::to_value(fuentes::info_archivo(&virtual_).unwrap()).unwrap(), info, "{nombre}");
            assert_eq!(fuentes::caracteres_archivo(&virtual_, 4000).unwrap(), caracteres, "{nombre}");
        }
    }

    #[test]
    fn las_carpetas_vigiladas_listan_las_fuentes_de_7z_y_rar() {
        let tmp = tempfile::tempdir().unwrap();
        let vigilada = tmp.path().join("tipografía-字体");
        fs::create_dir(&vigilada).unwrap();
        let archivos = ARCHIVOS_DE_PRUEBA.map(|nombre| {
            let ruta = vigilada.join(nombre);
            fs::copy(fixtures().join(nombre), &ruta).unwrap();
            ruta
        });
        let entradas = fuentes::entradas(&entorno_de_prueba(tmp.path()), &[vigilada]);
        assert_eq!(entradas.len(), archivos.len());
        for archivo in archivos {
            let ruta = fuentes::ruta_de_archivo(&archivo, ENTRADA_DE_PRUEBA);
            assert!(entradas.iter().any(|e| e.ruta == ruta && e.origen == Origen::Carpeta && e.activa), "{ruta:?}");
        }
    }

    #[test]
    fn extraer_7z_y_rar_respeta_el_nombre_y_los_topes_de_instalacion() {
        let tmp = tempfile::tempdir().unwrap();
        let fuente = fs::read(fixtures().join("GochiHand-Regular.ttf")).unwrap();
        for nombre in ARCHIVOS_DE_PRUEBA {
            let archivo = fixtures().join(nombre);
            let destino = tmp.path().join(nombre);
            let bytes = fuente.len() as u64;
            assert!(extraer_fuentes(&archivo, &destino, 0, bytes).unwrap_err().contains("demasiados archivos"));
            assert!(extraer_fuentes(&archivo, &destino, 1, bytes - 1).unwrap_err().contains("demasiado grande"));
            assert!(!destino.exists());
            let (rutas, escritas) = extraer_fuentes(&archivo, &destino, 1, bytes).unwrap();
            assert_eq!(rutas, [destino.join("0").join("Gochi.ttf")]);
            assert_eq!(fs::read(&rutas[0]).unwrap(), fuente);
            assert_eq!(escritas, bytes);
        }
    }

    fn entorno_de_prueba(tmp: &Path) -> Entorno {
        Entorno {
            fuentes_sistema: tmp.join("sis"),
            fuentes_usuario: tmp.join("usu"),
            clave_sistema: r"Software\TunaFontsPrueba\NoExiste".into(),
            clave_usuario: r"Software\TunaFontsPrueba\NoExiste".into(),
            datos: tmp.join("datos"),
            tocar_windows: false,
            de_windows: |_| false,
            de_programas: HashSet::new(),
        }
    }

    fn estado_de_prueba(tmp: &Path, carpetas: Vec<PathBuf>) -> Estado {
        Estado {
            ent: entorno_de_prueba(tmp),
            cache: Mutex::default(),
            carpetas: Mutex::new(carpetas),
            cargadas: Mutex::default(),
            apagadas: Mutex::default(),
            carpetas_apagadas: Default::default(),
            vigilante: Mutex::default(),
        }
    }

    #[test]
    fn al_cargar_una_fuente_de_archivo_se_descomprime_a_una_copia_temporal() {
        let tmp = tempfile::tempdir().unwrap();
        let fixture = fixtures().join("GochiHand-Regular.ttf");
        let fuente = fs::read(&fixture).unwrap();
        let zip_ruta = zip_de_prueba(tmp.path(), &fuente);
        let estado = estado_de_prueba(tmp.path(), Vec::new());
        let comprimidos = std::iter::once(zip_ruta).chain(ARCHIVOS_DE_PRUEBA.map(|nombre| fixtures().join(nombre)));
        for archivo in comprimidos {
            let v = fuentes::ruta_de_archivo(&archivo, ENTRADA_DE_PRUEBA);
            let real = estado.materializar(&v).unwrap();
            assert_eq!(fs::read(&real).unwrap(), fuente);
            assert_eq!(real.extension().unwrap(), "ttf");
            assert!(real.starts_with(tmp.path().join("datos").join("zip-cargadas")));
        }
        // Una fuente normal no se copia: se carga donde está.
        assert_eq!(estado.materializar(&fixture).unwrap(), fixture);
    }
}
