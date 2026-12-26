//! Valores que no se pueden construir fuera de rango, ni desde la línea de
//! órdenes ni desde un archivo.

use serde::{Deserialize, Serialize};
use std::{fmt, num::NonZeroU16, str::FromStr, time::Duration};

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const NEGRO: Color = Color::new(0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Color { r, g, b }
    }
}

const NOMBRES: [(&str, Color); 9] = [
    ("rojo", Color::new(255, 0, 0)),
    ("verde", Color::new(0, 255, 0)),
    ("azul", Color::new(0, 0, 255)),
    ("blanco", Color::new(255, 255, 255)),
    ("amarillo", Color::new(255, 255, 0)),
    ("cian", Color::new(0, 255, 255)),
    ("magenta", Color::new(255, 0, 255)),
    ("naranja", Color::new(255, 96, 0)),
    ("negro", Color::NEGRO),
];

impl FromStr for Color {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self> {
        if let Some((_, c)) = NOMBRES.iter().find(|(n, _)| n.eq_ignore_ascii_case(s)) {
            return Ok(*c);
        }
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() == 6
            && hex.bytes().all(|b| b.is_ascii_hexdigit())
            && let Ok(n) = u32::from_str_radix(hex, 16)
        {
            let [_, r, g, b] = n.to_be_bytes();
            return Ok(Color::new(r, g, b));
        }
        let nombres: Vec<_> = NOMBRES.iter().map(|(n, _)| *n).collect();
        Err(Error::Entrada(format!(
            "color no válido: «{s}». Usa RRGGBB (por ejemplo 0066ff) o un nombre: {}",
            nombres.join(", ")
        )))
    }
}

impl TryFrom<String> for Color {
    type Error = Error;
    fn try_from(s: String) -> Result<Self> {
        s.parse()
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl From<Color> for String {
    fn from(c: Color) -> String {
        c.to_string()
    }
}

macro_rules! acotado {
    ($(#[$doc:meta])* $tipo:ident, $nombre:literal, $min:literal, $max:literal, $defecto:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(try_from = "u8", into = "u8")]
        pub struct $tipo(u8);

        impl $tipo {
            pub fn get(self) -> u8 {
                self.0
            }
        }

        impl Default for $tipo {
            fn default() -> Self {
                $tipo($defecto)
            }
        }

        impl TryFrom<u8> for $tipo {
            type Error = Error;
            fn try_from(n: u8) -> Result<Self> {
                if ($min..=$max).contains(&n) {
                    Ok($tipo(n))
                } else {
                    Err(Error::Entrada(format!(
                        concat!($nombre, " no válido: {}. Debe estar entre ", $min, " y ", $max),
                        n
                    )))
                }
            }
        }

        impl FromStr for $tipo {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self> {
                s.parse::<u8>().ok().and_then(|n| $tipo::try_from(n).ok()).ok_or_else(|| {
                    Error::Entrada(format!(
                        concat!($nombre, " no válido: «{}». Debe ser un número entre ", $min, " y ", $max),
                        s
                    ))
                })
            }
        }

        impl From<$tipo> for u8 {
            fn from(v: $tipo) -> u8 {
                v.0
            }
        }
    };
}

acotado!(
    /// Porcentaje de brillo. El 0 no existe: para eso está apagar.
    Brillo,
    "valor de brillo",
    1,
    100,
    100
);
acotado!(
    /// Velocidad de un efecto; más es más rápido. Es el rango que las fuentes
    /// dan por bueno para todos los efectos.
    Velocidad,
    "valor de velocidad",
    1,
    9,
    5
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direccion {
    #[default]
    Derecha,
    Izquierda,
}

impl FromStr for Direccion {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "derecha" => Ok(Direccion::Derecha),
            "izquierda" => Ok(Direccion::Izquierda),
            _ => Err(Error::Entrada(format!(
                "dirección no válida: «{s}». Usa derecha o izquierda"
            ))),
        }
    }
}

/// Lo que muestra el teclado. Cada variante lleva solo lo que el efecto usa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "lowercase", deny_unknown_fields)]
pub enum Modo {
    /// Un color por zona, de izquierda a derecha.
    Fijo {
        zonas: [Color; 4],
    },
    Neon {
        velocidad: Velocidad,
    },
    Onda {
        velocidad: Velocidad,
        direccion: Direccion,
    },
    Zoom {
        velocidad: Velocidad,
    },
}

impl fmt::Display for Modo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Modo::Fijo {
                zonas: [a, b, c, d],
            } if a == b && b == c && c == d => {
                write!(f, "color fijo {a}")
            }
            Modo::Fijo {
                zonas: [a, b, c, d],
            } => write!(f, "color por zonas {a} {b} {c} {d}"),
            Modo::Neon { velocidad } => write!(f, "neón, velocidad {}", velocidad.get()),
            Modo::Onda {
                velocidad,
                direccion,
            } => write!(
                f,
                "onda hacia la {}, velocidad {}",
                match direccion {
                    Direccion::Derecha => "derecha",
                    Direccion::Izquierda => "izquierda",
                },
                velocidad.get()
            ),
            Modo::Zoom { velocidad } => write!(f, "zoom, velocidad {}", velocidad.get()),
        }
    }
}

/// Una iluminación completa: es lo que guarda un perfil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Iluminacion {
    pub brillo: Brillo,
    pub modo: Modo,
}

impl fmt::Display for Iluminacion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, brillo {} %", self.modo, self.brillo.get())
    }
}

/// Lo último aplicado. Al apagar se conserva la iluminación para `encender`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Estado {
    pub encendido: bool,
    pub iluminacion: Iluminacion,
}

/// Segundos sin usar el teclado antes de apagarlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub enum Inactividad {
    Nunca,
    Segundos(NonZeroU16),
}

impl Inactividad {
    pub fn limite(self) -> Option<Duration> {
        match self {
            Inactividad::Nunca => None,
            Inactividad::Segundos(n) => Some(Duration::from_secs(n.get().into())),
        }
    }
}

impl TryFrom<u16> for Inactividad {
    type Error = Error;
    /// En el archivo, 0 significa «nunca».
    fn try_from(n: u16) -> Result<Self> {
        match NonZeroU16::new(n) {
            None => Ok(Inactividad::Nunca),
            Some(n) if (5..=3600).contains(&n.get()) => Ok(Inactividad::Segundos(n)),
            Some(_) => Err(Error::Entrada(format!(
                "tiempo no válido: {n}. Usa entre 5 y 3600 segundos, o nunca"
            ))),
        }
    }
}

impl From<Inactividad> for u16 {
    fn from(i: Inactividad) -> u16 {
        match i {
            Inactividad::Nunca => 0,
            Inactividad::Segundos(n) => n.get(),
        }
    }
}

impl FromStr for Inactividad {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.parse::<u16>() {
            _ if s == "nunca" => Ok(Inactividad::Nunca),
            Ok(n) if n > 0 => n.try_into(),
            _ => Err(Error::Entrada(format!(
                "tiempo no válido: «{s}». Usa entre 5 y 3600 segundos, o nunca"
            ))),
        }
    }
}

impl fmt::Display for Inactividad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Inactividad::Nunca => f.write_str("el teclado no se apaga por inactividad"),
            Inactividad::Segundos(n) => {
                write!(f, "el teclado se apaga tras {n} segundos sin usarlo")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ajustes {
    pub inactividad: Inactividad,
}

impl Default for Ajustes {
    fn default() -> Self {
        const TREINTA: NonZeroU16 = NonZeroU16::new(30).unwrap();
        Ajustes {
            inactividad: Inactividad::Segundos(TREINTA),
        }
    }
}
