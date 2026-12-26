//! Control de la iluminación del teclado del Acer Nitro ANV16S-41 a través
//! del chip `ENEK5130`. El protocolo y sus fuentes están en `PROTOCOL.md`.

pub mod actividad;
pub mod almacen;
pub mod control;
pub mod dispositivo;
pub mod error;
mod ioctl;
pub mod protocolo;
pub mod tipos;

pub use error::{Error, Result};
