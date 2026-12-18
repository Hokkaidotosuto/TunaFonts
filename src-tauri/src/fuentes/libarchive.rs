//! Lector de 7z y RAR con la libarchive incluida en algunas versiones de Windows.

use super::{DANADO, MUCHOS, TOPE_CABECERAS};
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    mem,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{self, NonNull},
    slice,
};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::{
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        SystemInformation::GetSystemDirectoryW,
    },
};

const ARCHIVE_OK: c_int = 0;
const ARCHIVE_EOF: c_int = 1;
const ARCHIVE_WARN: c_int = -20;
const AE_IFREG: u16 = 0o100000;
const SIN_DLL: &str = "Esta versión de Windows no dispone de archiveint.dll para abrir .7z y .rar. Los archivos .zip siguen funcionando.";
const BLOQUE: usize = 64 * 1024;

struct Biblioteca(HMODULE);

impl Biblioteca {
    fn cargar(nombre: &str) -> Result<Self, String> {
        let mut directorio = [0u16; 260];
        // SAFETY: el búfer admite el número de unidades UTF-16 indicado.
        let longitud =
            unsafe { GetSystemDirectoryW(directorio.as_mut_ptr(), directorio.len() as u32) }
                as usize;
        if longitud == 0 || longitud >= directorio.len() {
            return Err(SIN_DLL.into());
        }
        let mut ruta = directorio[..longitud].to_vec();
        ruta.push(b'\\' as u16);
        ruta.extend(nombre.encode_utf16());
        ruta.push(0);
        // SAFETY: la ruta absoluta a System32 está terminada en NUL.
        let modulo = unsafe { LoadLibraryW(ruta.as_ptr()) };
        if modulo.is_null() {
            return Err(SIN_DLL.into());
        }
        Ok(Self(modulo))
    }
}

impl Drop for Biblioteca {
    fn drop(&mut self) {
        // SAFETY: se libera la referencia adquirida al cargar la DLL.
        unsafe { FreeLibrary(self.0) };
    }
}

// Firmas de la API C de libarchive 3.x en Windows (wchar_t de 16 bits).
macro_rules! api_libarchive {
    ($(fn $nombre:ident($($arg:ty),*) -> $retorno:ty;)+) => {
        struct Api {
            $($nombre: unsafe extern "C" fn($($arg),*) -> $retorno,)+
            _biblioteca: Biblioteca,
        }

        impl Api {
            fn cargar() -> Result<Self, String> {
                let biblioteca = Biblioteca::cargar("archiveint.dll")?;
                $(
                    // SAFETY: la DLL sigue cargada y los nombres terminan en NUL.
                    let simbolo = unsafe {
                        GetProcAddress(biblioteca.0, concat!(stringify!($nombre), "\0").as_ptr())
                    }.ok_or(SIN_DLL)?;
                    // SAFETY: la firma coincide con la API C exportada bajo este nombre.
                    let $nombre = unsafe {
                        mem::transmute::<_, unsafe extern "C" fn($($arg),*) -> $retorno>(simbolo)
                    };
                )+
                Ok(Self { $($nombre,)+ _biblioteca: biblioteca })
            }
        }
    };
}

api_libarchive! {
    fn archive_read_new() -> *mut c_void;
    fn archive_read_free(*mut c_void) -> c_int;
    fn archive_read_support_filter_none(*mut c_void) -> c_int;
    fn archive_read_support_format_7zip(*mut c_void) -> c_int;
    fn archive_read_support_format_rar(*mut c_void) -> c_int;
    fn archive_read_support_format_rar5(*mut c_void) -> c_int;
    fn archive_read_open_filename_w(*mut c_void, *const u16, usize) -> c_int;
    fn archive_read_next_header(*mut c_void, *mut *mut c_void) -> c_int;
    fn archive_read_data(*mut c_void, *mut c_void, usize) -> isize;
    fn archive_error_string(*mut c_void) -> *const c_char;
    fn archive_entry_pathname_w(*mut c_void) -> *const u16;
    fn archive_entry_size(*mut c_void) -> i64;
    fn archive_entry_size_is_set(*mut c_void) -> c_int;
    fn archive_entry_filetype(*mut c_void) -> u16;
    fn archive_entry_is_encrypted(*mut c_void) -> c_int;
}

struct Lector {
    api: Api,
    archivo: NonNull<c_void>,
    encabezados: usize,
}

struct Entrada {
    nombre: String,
    tamano: u64,
}

impl Lector {
    fn abrir(ruta: &Path) -> Result<Self, String> {
        let mut ruta_w: Vec<_> = ruta.as_os_str().encode_wide().collect();
        if ruta_w.is_empty() || ruta_w.contains(&0) {
            return Err("La ruta del archivo comprimido no es válida".into());
        }
        ruta_w.push(0);

        let api = Api::cargar()?;
        // SAFETY: la biblioteca sigue cargada. El puntero se libera en Drop.
        let archivo = NonNull::new(unsafe { (api.archive_read_new)() })
            .ok_or("No se pudo crear el lector de archivos 7z y RAR")?;
        let lector = Self {
            api,
            archivo,
            encabezados: 0,
        };
        let a = archivo.as_ptr();
        // SAFETY: a identifica un lector recién creado y ruta_w termina en NUL.
        unsafe {
            lector.comprobar((lector.api.archive_read_support_filter_none)(a))?;
            if ruta
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("7z"))
            {
                lector.comprobar((lector.api.archive_read_support_format_7zip)(a))?;
            } else if ruta
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("rar"))
            {
                lector.comprobar((lector.api.archive_read_support_format_rar)(a))?;
                lector.comprobar((lector.api.archive_read_support_format_rar5)(a))?;
            } else {
                return Err("El archivo comprimido no es 7z ni RAR".into());
            }
            lector.comprobar((lector.api.archive_read_open_filename_w)(
                a,
                ruta_w.as_ptr(),
                BLOQUE,
            ))?;
        }
        Ok(lector)
    }

    fn error(&self) -> String {
        // SAFETY: libarchive devuelve NULL o un texto terminado en NUL,
        // que sigue válido mientras no se modifique el lector.
        unsafe {
            let detalle = (self.api.archive_error_string)(self.archivo.as_ptr());
            if detalle.is_null() {
                DANADO.into()
            } else {
                format!("{DANADO}: {}", CStr::from_ptr(detalle).to_string_lossy())
            }
        }
    }

    fn comprobar(&self, codigo: c_int) -> Result<(), String> {
        if codigo == ARCHIVE_OK {
            Ok(())
        } else {
            Err(self.error())
        }
    }

    fn siguiente(&mut self) -> Result<Option<Entrada>, String> {
        let a = self.archivo.as_ptr();
        loop {
            let mut entrada = ptr::null_mut();
            // SAFETY: a y el puntero de salida son válidos. Libarchive mantiene
            // la entrada y sus metadatos hasta la siguiente llamada de lectura.
            unsafe {
                match (self.api.archive_read_next_header)(a, &mut entrada) {
                    ARCHIVE_EOF => return Ok(None),
                    ARCHIVE_OK | ARCHIVE_WARN => (),
                    _ => return Err(self.error()),
                }
                if self.encabezados >= TOPE_CABECERAS {
                    return Err(MUCHOS.into());
                }
                self.encabezados += 1;
                if entrada.is_null()
                    || (self.api.archive_entry_filetype)(entrada) != AE_IFREG
                    || (self.api.archive_entry_is_encrypted)(entrada) != 0
                    || (self.api.archive_entry_size_is_set)(entrada) == 0
                {
                    continue;
                }
                let Ok(tamano) = u64::try_from((self.api.archive_entry_size)(entrada)) else {
                    continue;
                };
                let ruta = (self.api.archive_entry_pathname_w)(entrada);
                if ruta.is_null() {
                    continue;
                }
                // Evita aceptar nombres que superan la longitud máxima de una ruta de Windows.
                let Some(longitud) = (0..32_767).find(|&i| *ruta.add(i) == 0) else {
                    continue;
                };
                let Ok(nombre) = String::from_utf16(slice::from_raw_parts(ruta, longitud)) else {
                    continue;
                };
                return Ok(Some(Entrada { nombre, tamano }));
            }
        }
    }
}

impl std::io::Read for Lector {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // SAFETY: hay una entrada abierta y el búfer admite buf.len() bytes.
        let n = unsafe {
            (self.api.archive_read_data)(self.archivo.as_ptr(), buf.as_mut_ptr().cast(), buf.len())
        };
        if n < 0 || n as usize > buf.len() {
            return Err(std::io::Error::other(self.error()));
        }
        Ok(n as usize)
    }
}

impl Drop for Lector {
    fn drop(&mut self) {
        // SAFETY: el lector es nuestro y su DLL sigue cargada hasta liberar Api.
        unsafe { (self.api.archive_read_free)(self.archivo.as_ptr()) };
    }
}

pub(super) fn recorrer(
    archivo: &Path,
    mut procesar: impl FnMut(&str, u64, &mut dyn std::io::Read) -> Result<(), String>,
) -> Result<(), String> {
    let mut lector = Lector::abrir(archivo)?;
    while let Some(entrada) = lector.siguiente()? {
        procesar(&entrada.nombre, entrada.tamano, &mut lector)?;
    }
    Ok(())
}

#[test]
fn sin_dll_se_indica_que_zip_sigue_funcionando() {
    let error = Biblioteca::cargar("tuna-prueba-inexistente.dll")
        .err()
        .unwrap();
    for texto in ["archiveint.dll", ".7z", ".rar", ".zip siguen funcionando"] {
        assert!(error.contains(texto));
    }
}
