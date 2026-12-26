//! Informe `0xA4`, el único que este programa sabe enviar. Véase `PROTOCOL.md`.

use std::fmt;

use crate::tipos::{Color, Direccion, Estado, Iluminacion, Modo};

pub const LONGITUD: usize = 11;

const INFORME: u8 = 0xa4;
/// Siempre el teclado. El chip gobierna también el LED del botón de modo, y
/// enviarle una animación colgó el bus en un modelo hermano.
const TECLADO: u8 = 0x21;

const FIJO: u8 = 0x02;
const NEON: u8 = 0x05;
const ONDA: u8 = 0x07;
const ZOOM: u8 = 0x09;

const TODAS: u8 = 0x0f;
const ZONAS: [u8; 4] = [0x01, 0x02, 0x04, 0x08];

/// Los efectos usan sus propios colores e ignoran este campo.
const SIN_COLOR: Color = Color::new(255, 0, 0);

/// Un paquete listo para enviar. Solo este módulo puede construirlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paquete([u8; LONGITUD]);

impl Paquete {
    fn new(modo: u8, brillo: u8, velocidad: u8, direccion: u8, c: Color, zonas: u8) -> Self {
        Paquete([
            INFORME, TECLADO, modo, brillo, velocidad, direccion, c.r, c.g, c.b, zonas, 0,
        ])
    }

    /// Negro fijo, y no el modo 0x01, que otros proyectos desaconsejan.
    pub fn apagar() -> Self {
        Paquete::new(FIJO, 1, 0, 0, Color::NEGRO, TODAS)
    }

    pub fn bytes(&self) -> &[u8; LONGITUD] {
        &self.0
    }
}

impl fmt::Display for Paquete {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, b) in self.0.iter().enumerate() {
            write!(f, "{}{b:02x}", if i == 0 { "" } else { " " })?;
        }
        Ok(())
    }
}

impl Estado {
    pub fn paquetes(&self) -> Vec<Paquete> {
        if self.encendido {
            self.iluminacion.paquetes()
        } else {
            vec![Paquete::apagar()]
        }
    }
}

impl Iluminacion {
    pub fn paquetes(&self) -> Vec<Paquete> {
        let brillo = self.brillo.get();
        let efecto = |modo, velocidad: crate::tipos::Velocidad, direccion| {
            vec![Paquete::new(
                modo,
                brillo,
                velocidad.get(),
                direccion,
                SIN_COLOR,
                TODAS,
            )]
        };
        match self.modo {
            Modo::Fijo { zonas } if zonas.iter().all(|c| *c == zonas[0]) => {
                vec![Paquete::new(FIJO, brillo, 0, 0, zonas[0], TODAS)]
            }
            Modo::Fijo { zonas } => ZONAS
                .iter()
                .zip(zonas)
                .map(|(mascara, color)| Paquete::new(FIJO, brillo, 0, 0, color, *mascara))
                .collect(),
            Modo::Neon { velocidad } => efecto(NEON, velocidad, 1),
            Modo::Onda {
                velocidad,
                direccion,
            } => {
                let sentido = match direccion {
                    Direccion::Derecha => 1,
                    Direccion::Izquierda => 2,
                };
                efecto(ONDA, velocidad, sentido)
            }
            Modo::Zoom { velocidad } => efecto(ZOOM, velocidad, 1),
        }
    }
}
