mod bandeja;
mod inicio;
pub mod fuentes;
mod google;
pub mod win;

use fuentes::{cache::Cache, cambios, Entorno, Familia, Origen};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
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

pub struct Estado {
    ent: Entorno,
    cache: Mutex<Cache>,
    /// Carpetas vigiladas.
    carpetas: Mutex<CarpetasVigiladas>,
    /// Fuentes de carpetas vigiladas cargadas ahora en la sesión.
    cargadas: Mutex<HashSet<String>>,
    /// Las que se han cambiado a mano en esta sesión respecto a lo normal
    /// (encendidas, o apagadas si `carpetas_apagadas`).
    apagadas: Mutex<HashSet<String>>,
    /// Ajuste: las fuentes de carpetas vigiladas empiezan desactivadas.
    carpetas_apagadas: std::sync::atomic::AtomicBool,
    vigilante: Mutex<EstadoVigilante>,
}

impl Estado {
    fn archivo_cache(&self) -> PathBuf {
        self.ent.datos.join("fonts-cache.json")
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
    fn entradas(&self) -> Vec<fuentes::Entrada> {
        let carpetas = self.carpetas.lock().unwrap().clone();
        let apagadas = self.apagadas.lock().unwrap();
        let mut v = fuentes::entradas_con_exclusiones(&self.ent, &carpetas.raices, &carpetas.excluidas);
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
        for e in entradas.iter().filter(|e| e.origen == Origen::Carpeta) {
            let k = fuentes::clave_ruta(&e.ruta);
            if quiero.contains(&k) && !cargadas.contains(&k) && win::cargar(&e.ruta, false) {
                cargadas.insert(k);
                cambio = true;
            }
        }
        for k in cargadas.iter().filter(|k| !quiero.contains(*k)).cloned().collect::<Vec<_>>() {
            win::descargar(Path::new(&k), false);
            cargadas.remove(&k);
            cambio = true;
        }
        if cambio {
            win::avisar_cambio();
        }
    }
    fn descargar_carpetas(&self) {
        if !self.ent.tocar_windows {
            return;
        }
        let mut cargadas = self.cargadas.lock().unwrap();
        for k in cargadas.drain() {
            win::descargar(Path::new(&k), false);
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
        let mut fuentes_restantes = 2000;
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

/// Cada fuente va en su propia carpeta. Nunca se recrean las rutas del archivo.
fn extraer_fuentes(archivo: &Path, destino: &Path, max_fuentes: usize, max_bytes: u64) -> Result<(Vec<PathBuf>, u64), String> {
    use std::io::Read;
    const POR_FUENTE: u64 = 64 * 1024 * 1024;
    const GRANDE: &str = "el archivo comprimido es demasiado grande";
    let (mut fuera, mut total) = (Vec::new(), 0u64);
    fuentes::recorrer_archivo(archivo, |entrada, tamano, lector| {
        let mut partes = entrada.rsplit(['/', '\\']);
        let nombre = partes.next().unwrap_or_default();
        if entrada.contains(':') || nombre.starts_with("._") || partes.any(|p| p == "__MACOSX")
            || !fuentes::es_fuente(Path::new(nombre))
        {
            return Ok(());
        }
        if fuera.len() >= max_fuentes {
            return Err(fuentes::MUCHOS.into());
        }
        let tope = POR_FUENTE.min(max_bytes - total);
        if tamano > tope {
            return Err(GRANDE.into());
        }
        let carpeta = destino.join(fuera.len().to_string());
        fs::create_dir(&carpeta).map_err(err)?;
        let ruta = carpeta.join(nombre);
        let mut fichero = fs::File::create_new(&ruta).map_err(err)?;
        let escritos = std::io::copy(&mut lector.take(tope + 1), &mut fichero).map_err(err)?;
        if escritos > tope {
            return Err(GRANDE.into());
        }
        total += escritos;
        fuera.push(ruta);
        Ok(())
    })?;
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
    fondo(move || fuentes::leer::caracteres(Path::new(&ruta), 4000)).await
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
    fondo(move || fuentes::leer::info(Path::new(&ruta))).await
}

// ---- carpetas vigiladas ----

#[derive(Clone, Default)]
struct CarpetasVigiladas {
    raices: Vec<PathBuf>,
    excluidas: Vec<PathBuf>,
    version: u64,
}

struct EstadoVigilante<W = notify::RecommendedWatcher> {
    version: Option<u64>,
    activo: Option<W>,
}

impl<W> Default for EstadoVigilante<W> {
    fn default() -> Self {
        Self { version: None, activo: None }
    }
}

impl<W> EstadoVigilante<W> {
    fn necesita(&self, version: u64) -> bool {
        self.version.is_none_or(|actual| version > actual)
    }

    fn instalar(&mut self, version: u64, watcher: W) -> bool {
        if !self.necesita(version) {
            return false;
        }
        self.version = Some(version);
        self.activo = Some(watcher);
        true
    }
}

impl CarpetasVigiladas {
    const RAICES: &'static str = "carpetas.json";
    const EXCLUIDAS: &'static str = "carpetas-excluidas.json";

    fn cargar(datos: &Path) -> Self {
        Self {
            raices: fuentes::leer_json(&datos.join(Self::RAICES)),
            excluidas: fuentes::leer_json(&datos.join(Self::EXCLUIDAS)),
            version: 0,
        }
    }

    fn anadir(&mut self, datos: &Path, ruta: &Path) -> Result<(), String> {
        if !ruta.is_absolute() || !ruta.is_dir() {
            return Err("La ruta debe ser una carpeta existente y absoluta.".into());
        }
        let ruta = std::path::absolute(ruta).map_err(err)?;
        let clave = fuentes::clave_carpeta(&ruta);
        let real = fs::canonicalize(&ruta).ok().map(|r| fuentes::clave_carpeta(&r));
        if self.raices.iter().any(|x| {
            fuentes::clave_carpeta(x) == clave
                || real.is_some() && fs::canonicalize(x).ok().map(|r| fuentes::clave_carpeta(&r)) == real
        }) {
            return Ok(());
        }
        for exc in &self.excluidas {
            let clave_exc = fuentes::clave_carpeta(exc);
            let real_exc = fs::canonicalize(exc).ok().map(|r| fuentes::clave_carpeta(&r));
            if clave.starts_with(&clave_exc)
                || real.as_ref().zip(real_exc.as_ref()).is_some_and(|(r, re)| r.starts_with(re))
            {
                return Err(
                    "Esta carpeta o una carpeta superior está excluida. Vuelve a incluirla antes de añadirla como raíz.".into(),
                );
            }
        }
        let mut raices = self.raices.clone();
        raices.push(ruta);
        fuentes::escribir_json(&datos.join(Self::RAICES), &raices)?;
        self.raices = raices;
        self.version += 1;
        Ok(())
    }

    fn excluir(&mut self, datos: &Path, ruta: &Path) -> Result<(), String> {
        if !ruta.is_absolute() || !ruta.is_dir() {
            return Err("La ruta debe ser una carpeta existente y absoluta.".into());
        }
        let ruta = std::path::absolute(ruta).map_err(err)?;
        let clave = fuentes::clave_carpeta(&ruta);
        let real = fuentes::clave_carpeta(&fs::canonicalize(&ruta).map_err(err)?);
        let mut dentro = false;
        for raiz in &self.raices {
            let clave_raiz = fuentes::clave_carpeta(raiz);
            let real_raiz = fs::canonicalize(raiz).ok().map(|r| fuentes::clave_carpeta(&r));
            if clave == clave_raiz || real_raiz.as_ref() == Some(&real) {
                return Err("No se puede excluir una raíz vigilada.".into());
            }
            if clave_raiz.starts_with(&clave) || real_raiz.as_ref().is_some_and(|r| r.starts_with(&real)) {
                return Err("No se puede excluir una carpeta que contiene una raíz vigilada.".into());
            }
            dentro |= clave.starts_with(&clave_raiz) && real_raiz.is_some_and(|r| real.starts_with(r));
        }
        if !dentro {
            return Err("La carpeta debe estar dentro de una raíz vigilada.".into());
        }
        if self.excluidas.iter().any(|p| fuentes::clave_carpeta(p) == clave) {
            return Ok(());
        }
        let mut excluidas = self.excluidas.clone();
        excluidas.push(ruta);
        self.guardar_excluidas(datos, excluidas)
    }

    fn incluir(&mut self, datos: &Path, ruta: &Path) -> Result<(), String> {
        let clave = fuentes::clave_carpeta(&std::path::absolute(ruta).map_err(err)?);
        let mut excluidas = self.excluidas.clone();
        excluidas.retain(|p| fuentes::clave_carpeta(p) != clave);
        self.guardar_excluidas(datos, excluidas)
    }

    fn guardar_excluidas(&mut self, datos: &Path, excluidas: Vec<PathBuf>) -> Result<(), String> {
        if excluidas != self.excluidas {
            fuentes::escribir_json(&datos.join(Self::EXCLUIDAS), &excluidas)?;
            self.excluidas = excluidas;
            self.version += 1;
        }
        Ok(())
    }

    fn quitar(&mut self, datos: &Path, ruta: &Path) -> Result<(), String> {
        let clave = fuentes::clave_carpeta(ruta);
        let mut raices = self.raices.clone();
        raices.retain(|c| fuentes::clave_carpeta(c) != clave);
        if raices == self.raices {
            return Ok(());
        }
        let restantes: Vec<_> = raices.iter().map(|r| fuentes::clave_carpeta(r)).collect();
        let mut excluidas = self.excluidas.clone();
        excluidas.retain(|c| {
            let cc = fuentes::clave_carpeta(c);
            !cc.starts_with(&clave) || restantes.iter().any(|r| cc.starts_with(r))
        });
        let archivo = datos.join(Self::RAICES);
        fuentes::escribir_json(&archivo, &raices)?;
        if let Err(error) = self.guardar_excluidas(datos, excluidas) {
            if let Err(reversion) = fuentes::escribir_json(&archivo, &self.raices) {
                self.raices = raices;
                self.version += 1;
                return Err(format!("{error}. No se pudieron restaurar las raíces: {reversion}"));
            }
            return Err(error);
        }
        self.raices = raices;
        self.version += 1;
        Ok(())
    }
}

fn cambio_vigilado(evento: &notify::Event, exclusiones: &[PathBuf]) -> bool {
    evento.paths.iter().any(|p| {
        (fuentes::es_fuente(p) || p.extension().is_none()) && !fuentes::en_subarbol(p, exclusiones)
    })
}

fn vigilar(app: &AppHandle) {
    use notify::Watcher;
    let estado = app.state::<Estado>();
    let carpetas = estado.carpetas.lock().unwrap().clone();
    if !estado.vigilante.lock().unwrap().necesita(carpetas.version) {
        return;
    }
    let exclusiones: Vec<_> = carpetas.excluidas.iter().map(|p| fuentes::clave_carpeta(p)).collect();
    let (tx, rx) = mpsc::channel::<()>();
    let w = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if let Ok(ev) = ev {
            if cambio_vigilado(&ev, &exclusiones) {
                let _ = tx.send(());
            }
        }
    });
    let Ok(mut w) = w else { return };
    for c in &carpetas.raices {
        let _ = w.watch(c, notify::RecursiveMode::Recursive);
    }
    if !estado.vigilante.lock().unwrap().instalar(carpetas.version, w) {
        return;
    }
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

fn lista_carpetas(rutas: &[PathBuf]) -> Vec<Carpeta> {
    rutas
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
    lista_carpetas(&estado.carpetas.lock().unwrap().raices)
}

#[tauri::command]
fn carpetas_excluidas(estado: State<Estado>) -> Vec<Carpeta> {
    lista_carpetas(&estado.carpetas.lock().unwrap().excluidas)
}

#[tauri::command]
async fn excluir_carpeta(app: AppHandle, ruta: String) -> Result<Vec<Carpeta>, String> {
    cambiar_exclusion(app, ruta, CarpetasVigiladas::excluir).await
}

#[tauri::command]
async fn incluir_carpeta(app: AppHandle, ruta: String) -> Result<Vec<Carpeta>, String> {
    cambiar_exclusion(app, ruta, CarpetasVigiladas::incluir).await
}

async fn cambiar_exclusion(
    app: AppHandle,
    ruta: String,
    cambiar: fn(&mut CarpetasVigiladas, &Path, &Path) -> Result<(), String>,
) -> Result<Vec<Carpeta>, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        cambiar(&mut estado.carpetas.lock().unwrap(), &estado.ent.datos, Path::new(&ruta))?;
        vigilar(&app);
        estado.refrescar();
        Ok(carpetas_excluidas(estado))
    })
    .await
}

#[tauri::command]
async fn anadir_carpeta(app: AppHandle) -> Result<Option<Vec<Carpeta>>, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(elegida) = app.dialog().file().blocking_pick_folder() else { return Ok(None) };
    let ruta = elegida.into_path().map_err(err)?;
    fondo(move || {
        let estado = app.state::<Estado>();
        estado.carpetas.lock().unwrap().anadir(&estado.ent.datos, &ruta)?;
        let _ = app.asset_protocol_scope().allow_directory(&ruta, true);
        vigilar(&app);
        Ok(Some(carpetas(estado)))
    })
    .await
}

/// En segundo plano: si aún se están leyendo las fuentes de una carpeta grande,
/// refrescar espera a que acabe, y en el hilo principal eso colgaba la ventana.
#[tauri::command]
async fn quitar_carpeta(app: AppHandle, ruta: String) -> Result<Vec<Carpeta>, String> {
    fondo(move || {
        let estado = app.state::<Estado>();
        let resultado = estado.carpetas.lock().unwrap().quitar(&estado.ent.datos, Path::new(&ruta));
        vigilar(&app);
        // Descarga las de esa carpeta (refrescar ya no las ve).
        let _ = estado.refrescar();
        resultado?;
        Ok(carpetas(estado))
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

/// Abre el Explorador con el archivo de una fuente seleccionado. Solo acepta
/// archivos de fuente que existan: la interfaz no puede abrir otra cosa.
#[tauri::command]
fn mostrar_en_explorador(ruta: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let p = PathBuf::from(&ruta);
    let es_fuente = p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "otc"));
    if !es_fuente || !p.is_file() || ruta.contains('"') {
        return Err(format!("no es un archivo de fuente: {ruta}"));
    }
    // raw_arg: explorer interpreta él mismo «/select,"ruta"», con comillas por los espacios.
    std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{ruta}\""))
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
            carpetas_excluidas,
            excluir_carpeta,
            incluir_carpeta,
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
            let carpetas = CarpetasVigiladas::cargar(&datos);

            // Vistas previas de las que no están instaladas ahora (desactivadas,
            // de carpetas, recién instaladas): se cargan desde su archivo.
            let alcance = app.asset_protocol_scope();
            for d in [ent.desactivadas(), ent.respaldo(), ent.fuentes_usuario.clone(), ent.fuentes_sistema.clone()] {
                let _ = alcance.allow_directory(d, true);
            }
            for c in &carpetas.raices {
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
            app.state::<Estado>().descargar_carpetas();
        }
    });
}

#[cfg(test)]
mod pruebas_archivos {
    use super::*;
    use std::io::Write;

    #[test]
    fn saca_solo_fuentes_y_sin_salirse_de_la_carpeta() {
        let tmp = tempfile::tempdir().unwrap();
        let fuente = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/GochiHand-Regular.ttf")).unwrap();
        let zip_ruta = tmp.path().join("pack.zip");
        let mut z = zip::ZipWriter::new(fs::File::create(&zip_ruta).unwrap());
        let op = zip::write::SimpleFileOptions::default();
        for nombre in ["Familia/Static/GochiHand-Regular.ttf", "../../fuera.ttf", "__MACOSX/._GochiHand-Regular.ttf",
            "__MACOSX/otra.ttf", "sub/._oculta.ttf", "a:b.ttf", "C:/sub/algo.ttf"] {
            z.start_file(nombre, op).unwrap();
            z.write_all(&fuente).unwrap();
        }
        z.start_file("LEEME.txt", op).unwrap();
        z.write_all(b"hola").unwrap();
        z.finish().unwrap();

        let destino = tmp.path().join("sale");
        let bytes = 2 * fuente.len() as u64;
        for (cantidad, limite, mensaje) in [(1, bytes, "demasiados archivos"), (2, bytes - 1, "demasiado grande")] {
            let parcial = tempfile::tempdir().unwrap();
            let error = extraer_fuentes(&zip_ruta, parcial.path(), cantidad, limite).unwrap_err();
            assert!(error.contains(mensaje));
        }
        fs::create_dir(&destino).unwrap();
        let (v, total) = extraer_fuentes(&zip_ruta, &destino, 2, bytes).unwrap();
        assert_eq!(total, bytes);
        assert_eq!(fs::read(&v[0]).unwrap(), fuente);
        let nombres: Vec<String> = v.iter().map(|p| nombre_de(p)).collect();
        assert_eq!(nombres, ["GochiHand-Regular.ttf", "fuera.ttf"]);
        assert!(v.iter().all(|p| p.starts_with(&destino)), "{v:?}");
        assert!(!tmp.path().join("fuera.ttf").exists());
        assert!(fuentes::leer::caras(&v[0]).is_ok());
    }

    fn hay_archiveint() -> bool {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/archiveint.dll").is_file()
    }

    #[test]
    fn lee_las_fuentes_de_7z_y_rar_en_subcarpetas() {
        if !hay_archiveint() {
            return;
        }
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let fuente = fs::read(fixtures.join("GochiHand-Regular.ttf")).unwrap();
        for nombre in ["pack.7z", "pack.rar"] {
            let mut entradas = Vec::new();
            fuentes::recorrer_archivo(&fixtures.join(nombre), |ruta, tamano, lector| {
                if fuentes::es_fuente(Path::new(ruta)) {
                    let mut datos = Vec::new();
                    lector.read_to_end(&mut datos).unwrap();
                    assert_eq!(tamano, fuente.len() as u64);
                    assert_eq!(datos, fuente);
                    entradas.push(ruta.replace('\\', "/"));
                }
                Ok(())
            }).unwrap();
            assert_eq!(entradas, ["Familia/Gochi.ttf"]);
        }
    }

    #[test]
    fn extraer_7z_y_rar_respeta_el_nombre_y_los_topes_de_instalacion() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let fuente = fs::read(fixtures.join("GochiHand-Regular.ttf")).unwrap();
        let bytes = fuente.len() as u64;
        for nombre in ["pack.7z", "pack.rar"] {
            let archivo = fixtures.join(nombre);
            let tmp = tempfile::tempdir().unwrap();
            let destino = tmp.path();
            let error = extraer_fuentes(&archivo, destino, 0, bytes).unwrap_err();
            if !hay_archiveint() {
                assert!(error.contains("archiveint.dll"));
                assert!(error.contains(".zip siguen funcionando"));
                continue;
            }
            assert!(error.contains("demasiados archivos"), "{error}");
            assert!(extraer_fuentes(&archivo, destino, 1, bytes - 1).unwrap_err().contains("demasiado grande"));
            assert!(!destino.join("0").exists());
            let (rutas, escritas) = extraer_fuentes(&archivo, destino, 1, bytes).unwrap();
            assert_eq!(rutas, [destino.join("0").join("Gochi.ttf")]);
            assert_eq!(fs::read(&rutas[0]).unwrap(), fuente);
            assert_eq!(escritas, bytes);
        }
    }
}

#[cfg(test)]
mod pruebas_exclusiones {
    use super::*;

    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    fn entorno_de_prueba(tmp: &Path) -> Entorno {
        Entorno {
            fuentes_sistema: tmp.join("sistema"),
            fuentes_usuario: tmp.join("usuario"),
            clave_sistema: r"Software\tuna-fonts-pruebas\no-existe".into(),
            clave_usuario: r"Software\tuna-fonts-pruebas\no-existe".into(),
            datos: tmp.join("datos"),
            tocar_windows: false,
            de_windows: |_| true,
            de_programas: HashSet::new(),
        }
    }

    fn estado_de_prueba(tmp: &Path, carpetas: CarpetasVigiladas) -> Estado {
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
    fn excluir_una_rama_omite_sus_fuentes_y_respeta_carpetas_hermanas() {
        let tmp = tempfile::tempdir().unwrap();
        let ent = entorno_de_prueba(tmp.path());
        let raiz = tmp.path().join("vigilada");
        let excluida = raiz.join("archivo");
        let hermana = raiz.join("archivo-nuevo");
        let profunda = excluida.join("uno").join("dos");
        let fixture = fixtures().join("GochiHand-Regular.ttf");
        for dir in [&excluida, &profunda, &hermana] {
            fs::create_dir_all(dir).unwrap();
            fs::copy(&fixture, dir.join("Gochi.ttf")).unwrap();
        }
        let raices = [raiz];
        let rutas = |excluidas: &[PathBuf]| -> HashSet<PathBuf> {
            fuentes::entradas_con_exclusiones(&ent, &raices, excluidas)
                .into_iter()
                .map(|e| e.ruta)
                .collect()
        };
        assert_eq!(
            rutas(&[]),
            HashSet::from([excluida.join("Gochi.ttf"), profunda.join("Gochi.ttf"), hermana.join("Gochi.ttf")])
        );
        assert_eq!(
            rutas(&[profunda]),
            HashSet::from([excluida.join("Gochi.ttf"), hermana.join("Gochi.ttf")])
        );
        assert_eq!(rutas(&[excluida]), HashSet::from([hermana.join("Gochi.ttf")]));
    }

    #[test]
    fn excluir_requiere_un_directorio_existente_dentro_de_una_raiz() {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path().join("fuentes");
        let subraiz = raiz.join("subraiz");
        let fuera = tmp.path().join("fuentes-extra");
        fs::create_dir_all(&subraiz).unwrap();
        fs::create_dir(&fuera).unwrap();
        let archivo = raiz.join("fuente.ttf");
        fs::write(&archivo, b"").unwrap();
        let mut carpetas = CarpetasVigiladas {
            raices: vec![raiz.clone(), subraiz.clone()],
            excluidas: vec![],
            ..Default::default()
        };
        let datos = tmp.path().join("datos");
        let relativa = PathBuf::from("relativa");
        for ruta in [
            &raiz,
            &subraiz,
            &fuera,
            &raiz.join("no-existe"),
            &raiz.join("..").join("fuentes-extra"),
            &archivo,
            &relativa,
        ] {
            assert!(carpetas.excluir(&datos, ruta).is_err(), "{ruta:?}");
        }
        assert!(!datos.join(CarpetasVigiladas::EXCLUIDAS).exists());
    }

    #[test]
    fn las_exclusiones_persisten_y_al_incluir_vuelven_las_fuentes() {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path().join("vigilada");
        let padre = raiz.join("archivo");
        let hija = padre.join("subcarpeta");
        fs::create_dir_all(&hija).unwrap();
        let ruta = hija.join("Gochi.ttf");
        fs::copy(fixtures().join("GochiHand-Regular.ttf"), &ruta).unwrap();
        let datos = entorno_de_prueba(tmp.path()).datos;
        fuentes::escribir_json(&datos.join(CarpetasVigiladas::RAICES), &vec![raiz]).unwrap();
        let mut carpetas = CarpetasVigiladas::cargar(&datos);
        assert!(carpetas.excluidas.is_empty());
        carpetas.excluir(&datos, &padre).unwrap();
        carpetas.excluir(&datos, &padre.join(".")).unwrap();
        carpetas.excluir(&datos, &hija).unwrap();
        let guardadas: Vec<String> = serde_json::from_slice(
            &fs::read(datos.join(CarpetasVigiladas::EXCLUIDAS)).unwrap(),
        )
        .unwrap();
        assert_eq!(guardadas, [padre.to_str().unwrap(), hija.to_str().unwrap()]);
        let estado = estado_de_prueba(tmp.path(), CarpetasVigiladas::cargar(&datos));
        assert_eq!(estado.carpetas.lock().unwrap().excluidas, [padre.clone(), hija.clone()]);
        assert!(estado.refrescar().0.is_empty());
        estado.carpetas.lock().unwrap().incluir(&datos, &padre).unwrap();
        assert!(estado.refrescar().0.is_empty());
        estado.carpetas.lock().unwrap().incluir(&datos, &hija).unwrap();
        let familias = estado.refrescar().0;
        assert_eq!(familias.len(), 1);
        assert_eq!(familias[0].archivos, [ruta.to_str().unwrap()]);
        assert!(CarpetasVigiladas::cargar(&datos).excluidas.is_empty());
    }

    #[test]
    fn quitar_una_raiz_limpia_solo_sus_exclusiones() {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path().join("raiz");
        let vecina = tmp.path().join("raiz-vecina");
        let subraiz = raiz.join("subraiz");
        let rama = raiz.join("rama");
        let rama_subraiz = subraiz.join("rama");
        let otra = vecina.join("rama");
        for dir in [&rama, &rama_subraiz, &otra] {
            fs::create_dir_all(dir).unwrap();
        }
        let datos = tmp.path().join("datos");
        let mut carpetas = CarpetasVigiladas {
            raices: vec![raiz.clone(), subraiz.clone(), vecina.clone()],
            excluidas: vec![],
            ..Default::default()
        };
        carpetas.excluir(&datos, &rama).unwrap();
        carpetas.excluir(&datos, &rama_subraiz).unwrap();
        carpetas.excluir(&datos, &otra).unwrap();
        carpetas.quitar(&datos, &raiz).unwrap();
        let leidas = CarpetasVigiladas::cargar(&datos);
        assert_eq!(leidas.raices, [subraiz, vecina]);
        assert_eq!(leidas.excluidas, [rama_subraiz, otra]);
    }

    #[test]
    fn el_vigilante_ignora_cambios_internos_y_detecta_rutas_fuera_de_la_rama() {
        let exclusiones = [fuentes::clave_carpeta(Path::new(r"C:\Fonts\Archive"))];
        let internos = notify::Event::new(notify::EventKind::Any)
            .add_path(PathBuf::from(r"c:\fonts\ARCHIVE\sub\a.ttf"))
            .add_path(PathBuf::from(r"\\?\C:\Fonts\Archive\b.otf"))
            .add_path(PathBuf::from(r"C:\Fonts\Archive"))
            .add_path(PathBuf::from(r"C:\Fonts\Archive\sub"))
            .add_path(PathBuf::from(r"C:\Fonts\notas.txt"));
        assert!(!cambio_vigilado(&internos, &exclusiones));
        let traslado = internos.clone().add_path(PathBuf::from(r"C:\Fonts\Archive-new\a.ttf"));
        assert!(cambio_vigilado(&traslado, &exclusiones));
        let nueva_carpeta = internos.add_path(PathBuf::from(r"C:\Fonts\Archive-new\sub"));
        assert!(cambio_vigilado(&nueva_carpeta, &exclusiones));
    }

    #[test]
    fn anadir_raiz_rechaza_rutas_excluidas_o_bajo_una_exclusion() {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path().join("fuentes");
        let excluida = raiz.join("archivo");
        let nieta = excluida.join("sub");
        let hermana = raiz.join("archivo-nuevo");
        for dir in [&nieta, &hermana] {
            fs::create_dir_all(dir).unwrap();
        }
        let datos = tmp.path().join("datos");
        let mut carpetas = CarpetasVigiladas::default();
        carpetas.anadir(&datos, &raiz).unwrap();
        carpetas.excluir(&datos, &excluida).unwrap();
        let version_antes = carpetas.version;

        assert!(carpetas.anadir(&datos, &excluida).is_err());
        assert!(carpetas.anadir(&datos, &nieta).is_err());
        assert_eq!(carpetas.version, version_antes);

        // Añadir la misma raíz es idempotente y no cambia la versión.
        carpetas.anadir(&datos, &raiz).unwrap();
        assert_eq!(carpetas.version, version_antes);

        // Una carpeta hermana con el mismo prefijo textual sí se puede añadir.
        carpetas.anadir(&datos, &hermana).unwrap();
        assert!(carpetas.version > version_antes);
        let leidas = CarpetasVigiladas::cargar(&datos);
        assert_eq!(leidas.raices, [raiz, hermana]);
        assert_eq!(leidas.excluidas, [excluida]);
    }

    #[test]
    fn excluir_rechaza_ancestros_de_otra_raiz_vigilada() {
        let tmp = tempfile::tempdir().unwrap();
        let raiz = tmp.path().join("fuentes");
        let rama_a = raiz.join("a");
        let subraiz = rama_a.join("b");
        let profunda = subraiz.join("c");
        let otra = rama_a.join("otro");
        let hermana = raiz.join("a-2");
        for dir in [&profunda, &otra, &hermana] {
            fs::create_dir_all(dir).unwrap();
        }
        let datos = tmp.path().join("datos");
        let mut carpetas = CarpetasVigiladas {
            raices: vec![raiz.clone(), subraiz.clone()],
            excluidas: vec![],
            ..Default::default()
        };

        assert!(carpetas.excluir(&datos, &rama_a).is_err());
        assert!(carpetas.excluir(&datos, &subraiz).is_err());
        assert!(carpetas.excluidas.is_empty());

        carpetas.excluir(&datos, &profunda).unwrap();
        carpetas.excluir(&datos, &otra).unwrap();
        carpetas.excluir(&datos, &hermana).unwrap();
        assert_eq!(CarpetasVigiladas::cargar(&datos).excluidas, [profunda, otra, hermana]);
    }

    #[test]
    fn el_vigilante_descarta_instantaneas_antiguas() {
        let mut vigilante: EstadoVigilante<&'static str> = EstadoVigilante::default();
        assert!(vigilante.necesita(0));
        assert!(vigilante.instalar(0, "v0"));
        assert_eq!(vigilante.activo, Some("v0"));

        // Una instantánea más nueva (v2) gana antes de que acabe v1.
        assert!(vigilante.necesita(2));
        assert!(vigilante.instalar(2, "v2"));
        assert_eq!(vigilante.activo, Some("v2"));

        // La instantánea vieja (v1) y una repetida (v2) no sobrescriben v2.
        assert!(!vigilante.necesita(1));
        assert!(!vigilante.instalar(1, "v1"));
        assert!(!vigilante.necesita(2));
        assert!(!vigilante.instalar(2, "v2-dup"));
        assert_eq!(vigilante.activo, Some("v2"));

        // Una versión posterior (v3) sí reemplaza v2.
        assert!(vigilante.necesita(3));
        assert!(vigilante.instalar(3, "v3"));
        assert_eq!(vigilante.activo, Some("v3"));
    }
}
