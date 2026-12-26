//! Lo que comparten la línea de órdenes y la interfaz gráfica.

use std::{fs, os::unix::fs::MetadataExt};

use crate::{Error, Result, almacen::Almacen, dispositivo::Teclado, tipos::Estado};

pub fn rechazar_root() -> Result<()> {
    if fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) {
        return Err(Error::Entrada(
            "no ejecutes nitrokbd como root ni con sudo: no lo necesita".into(),
        ));
    }
    Ok(())
}

/// Reserva el teclado antes de calcular el cambio, para que dos órdenes
/// simultáneas no se pisen al leer y guardar el estado.
pub fn aplicar(
    almacen: &Almacen,
    cambio: impl FnOnce(&Almacen) -> Result<Estado>,
) -> Result<Estado> {
    let mut teclado = Teclado::abrir()?;
    let estado = cambio(almacen)?;
    teclado.enviar(&estado.paquetes())?;
    almacen.guardar_estado(&estado)?;
    Ok(estado)
}
