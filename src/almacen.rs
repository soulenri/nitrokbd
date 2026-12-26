//! Perfiles y último estado, en archivos TOML del usuario.

use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process,
    time::SystemTime,
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    Error, Result,
    tipos::{Ajustes, Estado, Iluminacion},
};

const TAMANO_MAXIMO: u64 = 64 * 1024;

pub struct Almacen {
    perfiles: PathBuf,
    ajustes: PathBuf,
    estado: PathBuf,
}

/// Cambia cada vez que se guarda el estado o los ajustes.
pub type Huella = [Option<(u64, SystemTime)>; 2];

impl Almacen {
    /// Las carpetas estándar: `~/.config/nitrokbd` y `~/.local/state/nitrokbd`.
    pub fn del_usuario() -> Result<Self> {
        let base = |variable: &str, relativa: &str| {
            env::var_os(variable)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| env::home_dir().map(|h| h.join(relativa)))
                .ok_or_else(|| Error::Entrada("no sé cuál es tu carpeta personal".into()))
        };
        Ok(Self::en(
            &base("XDG_CONFIG_HOME", ".config")?.join("nitrokbd"),
            &base("XDG_STATE_HOME", ".local/state")?.join("nitrokbd"),
        ))
    }

    pub fn en(config: &Path, estado: &Path) -> Self {
        Almacen {
            perfiles: config.join("perfiles"),
            ajustes: config.join("ajustes.toml"),
            estado: estado.join("estado.toml"),
        }
    }

    /// `None` si nunca se ha aplicado nada.
    pub fn estado(&self) -> Result<Option<Estado>> {
        leer(&self.estado)
    }

    pub fn guardar_estado(&self, estado: &Estado) -> Result<()> {
        escribir(&self.estado, estado)
    }

    pub fn ajustes(&self) -> Result<Ajustes> {
        Ok(leer(&self.ajustes)?.unwrap_or_default())
    }

    pub fn guardar_ajustes(&self, ajustes: &Ajustes) -> Result<()> {
        escribir(&self.ajustes, ajustes)
    }

    pub fn huella(&self) -> Huella {
        [&self.estado, &self.ajustes].map(|ruta| {
            let m = fs::metadata(ruta).ok()?;
            Some((m.ino(), m.modified().ok()?))
        })
    }

    pub fn perfil(&self, nombre: &str) -> Result<Iluminacion> {
        leer(&self.ruta_perfil(nombre)?)?.ok_or_else(|| no_existe(nombre))
    }

    pub fn guardar_perfil(&self, nombre: &str, iluminacion: &Iluminacion) -> Result<()> {
        escribir(&self.ruta_perfil(nombre)?, iluminacion)
    }

    pub fn borrar_perfil(&self, nombre: &str) -> Result<()> {
        let ruta = self.ruta_perfil(nombre)?;
        fs::remove_file(&ruta).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => no_existe(nombre),
            _ => Error::archivo(ruta, e),
        })
    }

    pub fn perfiles(&self) -> Result<Vec<String>> {
        let entradas = match fs::read_dir(&self.perfiles) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(Error::archivo(&self.perfiles, e)),
        };
        let mut nombres: Vec<String> = entradas
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".toml")
                    .map(str::to_owned)
            })
            .filter(|n| validar_nombre(n).is_ok())
            .collect();
        nombres.sort();
        Ok(nombres)
    }

    fn ruta_perfil(&self, nombre: &str) -> Result<PathBuf> {
        validar_nombre(nombre)?;
        Ok(self.perfiles.join(format!("{nombre}.toml")))
    }
}

fn no_existe(nombre: &str) -> Error {
    Error::Entrada(format!("no existe el perfil «{nombre}»"))
}

/// Sin barras ni puntos, un nombre no puede salir de la carpeta de perfiles.
fn validar_nombre(nombre: &str) -> Result<()> {
    let valido = (1..=40).contains(&nombre.chars().count())
        && !nombre.starts_with('-')
        && nombre
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    if valido {
        Ok(())
    } else {
        Err(Error::Entrada(
            "nombre de perfil no válido: usa hasta 40 letras, números, «-» o «_», \
             sin espacios y sin empezar por «-»"
                .into(),
        ))
    }
}

fn leer<T: DeserializeOwned>(ruta: &Path) -> Result<Option<T>> {
    let archivo = match fs::File::open(ruta) {
        Ok(a) => a,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::archivo(ruta, e)),
    };
    let corrupto = |detalle: String| Error::Corrupto {
        ruta: ruta.to_owned(),
        detalle,
    };
    let mut texto = String::new();
    archivo
        .take(TAMANO_MAXIMO + 1)
        .read_to_string(&mut texto)
        .map_err(|e| match e.kind() {
            io::ErrorKind::InvalidData => corrupto("no es texto".into()),
            _ => Error::archivo(ruta, e),
        })?;
    if texto.len() as u64 > TAMANO_MAXIMO {
        return Err(corrupto("es demasiado grande".into()));
    }
    toml::from_str(&texto)
        .map(Some)
        .map_err(|e| corrupto(e.to_string()))
}

/// Escribe aparte y renombra, para que un corte nunca deje medio archivo.
fn escribir<T: Serialize>(ruta: &Path, valor: &T) -> Result<()> {
    let texto = toml::to_string(valor).map_err(|e| Error::Entrada(e.to_string()))?;
    if let Some(carpeta) = ruta.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(carpeta)
            .map_err(|e| Error::archivo(carpeta, e))?;
    }
    let temporal = ruta.with_extension(format!("tmp{}", process::id()));
    let resultado = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temporal)
        .and_then(|mut a| {
            a.write_all(texto.as_bytes())?;
            a.sync_all()
        })
        .and_then(|()| fs::rename(&temporal, ruta));
    resultado.map_err(|e| {
        let _ = fs::remove_file(&temporal);
        Error::archivo(ruta, e)
    })
}
