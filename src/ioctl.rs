//! El único `unsafe` del proyecto: la biblioteca estándar no ofrece `ioctl`,
//! y el chip descarta en silencio lo que recibe por `write()`.
#![allow(unsafe_code)]

use std::{fs::File, io, os::fd::AsRawFd};

use crate::protocolo::{LONGITUD, Paquete};

/// `HIDIOCSFEATURE(11)`: `_IOC(READ|WRITE, 'H', 0x06, 11)`.
const HIDIOCSFEATURE: libc::c_ulong =
    (3 << 30) | ((LONGITUD as libc::c_ulong) << 16) | ((b'H' as libc::c_ulong) << 8) | 0x06;

pub fn enviar(archivo: &File, paquete: &Paquete) -> io::Result<()> {
    let mut bytes = *paquete.bytes();
    // SAFETY: el descriptor está abierto mientras dure el préstamo de
    // `archivo`. El tamaño codificado en la petición es LONGITUD, justo el de
    // `bytes`, que vive en la pila hasta después de la llamada y es
    // modificable, así que el kernel no puede leer ni escribir fuera de él.
    let n = unsafe { libc::ioctl(archivo.as_raw_fd(), HIDIOCSFEATURE as _, bytes.as_mut_ptr()) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    if usize::try_from(n) != Ok(LONGITUD) {
        return Err(io::Error::other(format!(
            "se enviaron {n} bytes en vez de {LONGITUD}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_peticion_coincide_con_la_de_kbrgb() {
        assert_eq!(super::HIDIOCSFEATURE, 0xc00b_4806);
    }
}
