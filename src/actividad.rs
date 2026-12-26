//! Detecta si se usa el teclado del portátil sin saber qué teclas se pulsan.
//!
//! El kernel publica cuántas interrupciones ha generado cada dispositivo. Leer
//! `/dev/input` obligaría a dar acceso a todo lo que se escribe.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// Suma de interrupciones de los dos dispositivos que forman el teclado.
#[derive(Debug)]
pub struct Contador(Vec<PathBuf>);

impl Contador {
    /// `None` si el sistema no publica los contadores.
    pub fn localizar() -> Option<Self> {
        Self::en(Path::new("/sys/kernel/irq"))
    }

    fn en(raiz: &Path) -> Option<Self> {
        let archivos: Vec<PathBuf> = fs::read_dir(raiz)
            .ok()?
            .flatten()
            .filter(|irq| {
                let acciones = fs::read_to_string(irq.path().join("actions")).unwrap_or_default();
                acciones.trim().split(',').any(|a| {
                    // La interrupción 12 de i8042 sería la de un ratón PS/2.
                    a == "1025174B:00" || (a == "i8042" && irq.file_name() == "1")
                })
            })
            .map(|irq| irq.path().join("per_cpu_count"))
            .collect();
        (!archivos.is_empty()).then_some(Contador(archivos))
    }

    pub fn total(&self) -> u64 {
        self.0
            .iter()
            .filter_map(|a| fs::read_to_string(a).ok())
            .flat_map(|t| {
                t.trim()
                    .split(',')
                    .filter_map(|n| n.parse::<u64>().ok())
                    .collect::<Vec<_>>()
            })
            .fold(0, u64::wrapping_add)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    Nada,
    Apagar,
    Encender,
}

/// Decide cuándo apagar por inactividad y cuándo volver a encender.
#[derive(Debug)]
pub struct Reposo {
    ultimo_uso: Instant,
    cuenta: u64,
    dormido: bool,
}

impl Reposo {
    pub fn new(ahora: Instant, cuenta: u64) -> Self {
        Reposo {
            ultimo_uso: ahora,
            cuenta,
            dormido: false,
        }
    }

    pub fn dormido(&self) -> bool {
        self.dormido
    }

    /// `cambio` indica que otra orden ha tocado la iluminación o los ajustes.
    pub fn paso(
        &mut self,
        ahora: Instant,
        cuenta: u64,
        cambio: bool,
        limite: Option<Duration>,
    ) -> Accion {
        if cuenta != self.cuenta || cambio {
            self.cuenta = cuenta;
            self.ultimo_uso = ahora;
            if self.dormido {
                self.dormido = false;
                return Accion::Encender;
            }
        } else if !self.dormido
            && limite.is_some_and(|l| ahora.saturating_duration_since(self.ultimo_uso) >= l)
        {
            self.dormido = true;
            return Accion::Apagar;
        }
        Accion::Nada
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITE: Option<Duration> = Some(Duration::from_secs(30));

    #[test]
    fn apaga_una_vez_y_enciende_al_pulsar() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut r = Reposo::new(t, 12);
        assert_eq!(r.paso(s(29), 12, false, LIMITE), Accion::Nada);
        assert_eq!(r.paso(s(30), 12, false, LIMITE), Accion::Apagar);
        assert_eq!(r.paso(s(90), 12, false, LIMITE), Accion::Nada);
        assert_eq!(r.paso(s(91), 14, false, LIMITE), Accion::Encender);
        assert_eq!(r.paso(s(120), 14, false, LIMITE), Accion::Nada);
        assert_eq!(r.paso(s(121), 14, false, LIMITE), Accion::Apagar);
    }

    #[test]
    fn escribir_reinicia_la_espera() {
        let t = Instant::now();
        let mut r = Reposo::new(t, 0);
        for n in 1..100 {
            let ahora = t + Duration::from_secs(n * 20);
            assert_eq!(r.paso(ahora, n, false, LIMITE), Accion::Nada);
        }
    }

    #[test]
    fn otra_orden_despierta_y_reinicia_la_espera() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut r = Reposo::new(t, 0);
        assert_eq!(r.paso(s(29), 0, true, LIMITE), Accion::Nada);
        assert_eq!(r.paso(s(58), 0, false, LIMITE), Accion::Nada);
        assert_eq!(r.paso(s(59), 0, false, LIMITE), Accion::Apagar);
        assert_eq!(r.paso(s(60), 0, true, None), Accion::Encender);
        assert_eq!(r.paso(s(9999), 0, false, None), Accion::Nada);
    }

    #[test]
    fn solo_cuenta_el_teclado_del_portatil() {
        let raiz = std::env::temp_dir().join(format!("nitrokbd-{}-irq", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        for (irq, accion, cuenta) in [
            ("1", "i8042\n", "0,12,3\n"),
            ("12", "i8042\n", "1000,0,0\n"),
            ("59", "ENEK5130:00\n", "500,0,0\n"),
            ("60", "1025174B:00\n", "0,0,5\n"),
            ("61", "\n", "7,0,0\n"),
        ] {
            fs::create_dir_all(raiz.join(irq)).unwrap();
            fs::write(raiz.join(irq).join("actions"), accion).unwrap();
            fs::write(raiz.join(irq).join("per_cpu_count"), cuenta).unwrap();
        }
        assert_eq!(Contador::en(&raiz).unwrap().total(), 20);
        fs::remove_dir_all(&raiz).unwrap();
        assert!(Contador::en(&raiz).is_none());
    }
}
