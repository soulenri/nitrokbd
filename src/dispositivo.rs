//! Localiza el chip, comprueba que es exactamente el esperado y le escribe.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

use crate::{Error, Result, ioctl, protocolo::Paquete};

const HID_ID: &str = "HID_ID=0018:00000CF2:00005130";
/// Descriptor HID leído en un ANV16S-41 con BIOS V1.14.
const DESCRIPTOR: &[u8] = include_bytes!("descriptor.bin");
/// Pausa tras cada paquete, con el bloqueo tomado: como mucho 50 por segundo
/// entre todos los procesos.
const PAUSA: Duration = Duration::from_millis(20);
const ESPERA_BLOQUEO: Duration = Duration::from_secs(2);

/// Un chip ya identificado en sysfs; todavía no se ha abierto.
#[derive(Debug, PartialEq, Eq)]
pub struct Ubicacion {
    pub ruta: PathBuf,
    /// `mayor:menor`, para confirmar que se abre este mismo dispositivo.
    numero: String,
}

pub fn localizar() -> Result<Ubicacion> {
    localizar_en(Path::new("/sys/class/hidraw"))
}

fn localizar_en(clase: &Path) -> Result<Ubicacion> {
    let Ok(entradas) = fs::read_dir(clase) else {
        return Err(Error::NoEncontrado);
    };
    let mut distinto = None;
    for entrada in entradas.flatten() {
        let sys = entrada.path();
        let ruta = Path::new("/dev").join(entrada.file_name());
        let coincide = fs::read_to_string(sys.join("device/uevent"))
            .is_ok_and(|u| u.lines().any(|l| l.eq_ignore_ascii_case(HID_ID)));
        if !coincide {
            continue;
        }
        if fs::read(sys.join("device/report_descriptor"))
            .ok()
            .as_deref()
            != Some(DESCRIPTOR)
        {
            distinto = Some(ruta);
            continue;
        }
        let numero = fs::read_to_string(sys.join("dev"))
            .map_err(|e| Error::archivo(sys.join("dev"), e))?
            .trim()
            .to_owned();
        return Ok(Ubicacion { ruta, numero });
    }
    Err(distinto.map_or(Error::NoEncontrado, Error::DescriptorDistinto))
}

fn numero_de(rdev: u64) -> String {
    let mayor = ((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff);
    let menor = (rdev & 0xff) | ((rdev >> 12) & !0xff);
    format!("{mayor}:{menor}")
}

/// El teclado abierto y reservado para este proceso hasta que se suelte.
#[derive(Debug)]
pub struct Teclado(File);

impl Teclado {
    pub fn abrir() -> Result<Self> {
        let Ubicacion { ruta, numero } = localizar()?;
        let archivo = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&ruta)
            .map_err(|e| match e.kind() {
                io::ErrorKind::PermissionDenied => Error::SinPermiso(ruta.clone()),
                io::ErrorKind::NotFound => Error::NoEncontrado,
                _ => Error::archivo(&ruta, e),
            })?;
        let meta = archivo.metadata().map_err(|e| Error::archivo(&ruta, e))?;
        if !meta.file_type().is_char_device() || numero_de(meta.rdev()) != numero {
            return Err(Error::DescriptorDistinto(ruta));
        }
        reservar(&archivo, &ruta, ESPERA_BLOQUEO)?;
        Ok(Teclado(archivo))
    }

    pub fn enviar(&mut self, paquetes: &[Paquete]) -> Result<()> {
        for p in paquetes {
            let enviado = ioctl::enviar(&self.0, p);
            sleep(PAUSA);
            enviado.map_err(Error::Envio)?;
        }
        Ok(())
    }
}

fn reservar(archivo: &File, ruta: &Path, espera: Duration) -> Result<()> {
    let limite = Instant::now() + espera;
    loop {
        match archivo.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) if Instant::now() < limite => {
                sleep(Duration::from_millis(25));
            }
            Err(TryLockError::WouldBlock) => return Err(Error::Ocupado),
            Err(TryLockError::Error(e)) => return Err(Error::archivo(ruta, e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clase_falsa(nombre: &str, uevent: &str, descriptor: &[u8]) -> PathBuf {
        let raiz = std::env::temp_dir().join(format!("nitrokbd-{}-{nombre}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        for (n, u, d) in [
            ("hidraw0", "HID_ID=0003:00001532:00000098\n", &b"raton"[..]),
            ("hidraw7", uevent, descriptor),
        ] {
            fs::create_dir_all(raiz.join(n).join("device")).unwrap();
            fs::write(raiz.join(n).join("device/uevent"), u).unwrap();
            fs::write(raiz.join(n).join("device/report_descriptor"), d).unwrap();
            fs::write(raiz.join(n).join("dev"), "241:7\n").unwrap();
        }
        raiz
    }

    #[test]
    fn encuentra_el_chip_sin_depender_del_numero() {
        let uevent = format!("DRIVER=hid-generic\n{HID_ID}\n");
        let u = localizar_en(&clase_falsa("ok", &uevent, DESCRIPTOR)).unwrap();
        assert_eq!(u.ruta, Path::new("/dev/hidraw7"));
        assert_eq!(u.numero, "241:7");
    }

    #[test]
    fn rechaza_un_descriptor_distinto() {
        let mut d = DESCRIPTOR.to_vec();
        d[20] ^= 1;
        let r = localizar_en(&clase_falsa("desc", HID_ID, &d));
        assert!(matches!(r, Err(Error::DescriptorDistinto(_))));
    }

    #[test]
    fn ignora_otros_productos_aunque_se_llamen_igual() {
        let otro = "HID_ID=0018:00000CF2:00005131\nHID_NAME=ENEK5130\n";
        let r = localizar_en(&clase_falsa("prod", otro, DESCRIPTOR));
        assert!(matches!(r, Err(Error::NoEncontrado)));
        let r = localizar_en(Path::new("/no/existe"));
        assert!(matches!(r, Err(Error::NoEncontrado)));
    }

    #[test]
    fn dos_procesos_no_escriben_a_la_vez() {
        let ruta = std::env::temp_dir().join(format!("nitrokbd-{}-lock", std::process::id()));
        let uno = File::create(&ruta).unwrap();
        let otro = File::open(&ruta).unwrap();
        let poco = Duration::from_millis(60);
        reservar(&uno, &ruta, poco).unwrap();
        assert!(matches!(reservar(&otro, &ruta, poco), Err(Error::Ocupado)));
        drop(uno);
        reservar(&otro, &ruta, poco).unwrap();
        fs::remove_file(ruta).unwrap();
    }

    #[test]
    fn descompone_el_numero_de_dispositivo() {
        let m = fs::metadata("/dev/null").unwrap();
        assert_eq!(numero_de(m.rdev()), "1:3");
    }
}
