use std::{fmt, io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// Un dato que escribió la persona no es válido.
    Entrada(String),
    NoEncontrado,
    DescriptorDistinto(PathBuf),
    SinPermiso(PathBuf),
    Ocupado,
    Envio(io::Error),
    Archivo {
        ruta: PathBuf,
        causa: io::Error,
    },
    Corrupto {
        ruta: PathBuf,
        detalle: String,
    },
    Vigilancia(String),
}

impl Error {
    pub fn archivo(ruta: impl Into<PathBuf>, causa: io::Error) -> Self {
        Error::Archivo {
            ruta: ruta.into(),
            causa,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Entrada(m) | Error::Vigilancia(m) => f.write_str(m),
            Error::NoEncontrado => f.write_str(
                "no encuentro el chip de iluminación ENEK5130 (0CF2:5130) en este equipo",
            ),
            Error::DescriptorDistinto(r) => write!(
                f,
                "{} se identifica como ENEK5130, pero su descriptor no es el conocido. \
                 Por seguridad no se envía nada",
                r.display()
            ),
            Error::SinPermiso(r) => write!(
                f,
                "sin permiso para usar {}. Falta instalar la regla udev: consulta \
                 «Instalación» en README.md (no uses sudo con este programa)",
                r.display()
            ),
            Error::Ocupado => f.write_str(
                "otro programa está usando la iluminación del teclado; inténtalo de nuevo",
            ),
            Error::Envio(e) => write!(f, "el teclado rechazó la orden: {e}"),
            Error::Archivo { ruta, causa } => write!(f, "{}: {causa}", ruta.display()),
            Error::Corrupto { ruta, detalle } => write!(
                f,
                "el archivo {} no es válido: {}",
                ruta.display(),
                detalle.trim()
            ),
        }
    }
}

impl std::error::Error for Error {}
