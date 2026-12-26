//! Ejecuta el programa real. Toda orden que escribiría en el chip lleva
//! `--dry-run`: estas pruebas no deben cambiar nunca la iluminación.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

struct Caja(PathBuf);

impl Caja {
    fn new(nombre: &str) -> Self {
        let d = std::env::temp_dir().join(format!("nitrokbd-cli-{}-{nombre}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("config/nitrokbd/perfiles")).unwrap();
        fs::create_dir_all(d.join("state/nitrokbd")).unwrap();
        Caja(d)
    }

    fn estado(self, toml: impl AsRef<[u8]>) -> Self {
        fs::write(self.0.join("state/nitrokbd/estado.toml"), toml).unwrap();
        self
    }

    fn run(&self, args: &str) -> (bool, String, String) {
        let Output {
            status,
            stdout,
            stderr,
        } = Command::new(env!("CARGO_BIN_EXE_nitrokbd"))
            .args(args.split_whitespace())
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .output()
            .unwrap();
        let err = String::from_utf8(stderr).unwrap();
        assert!(!err.contains("panicked"), "{args}: {err}");
        (status.success(), String::from_utf8(stdout).unwrap(), err)
    }
}

impl Drop for Caja {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const AZUL: &str = r##"
encendido = true
[iluminacion]
brillo = 40
[iluminacion.modo]
tipo = "fijo"
zonas = ["#0066ff", "#0066ff", "#0066ff", "#0066ff"]
"##;

#[test]
fn simular_muestra_los_bytes_y_no_guarda() {
    let c = Caja::new("simular");
    let (ok, out, _) = c.run("color 0066ff --brillo 40 --dry-run");
    assert!(ok);
    assert!(out.contains("a4 21 02 28 00 00 00 66 ff 0f 00"), "{out}");
    assert!(out.contains("no se ha enviado nada"));
    assert!(!c.0.join("state/nitrokbd/estado.toml").exists());
}

#[test]
fn los_cambios_parten_del_ultimo_estado() {
    let c = Caja::new("cambios").estado(AZUL);
    assert!(
        c.run("restaurar --dry-run")
            .1
            .contains("a4 21 02 28 00 00 00 66 ff 0f 00")
    );
    assert!(
        c.run("brillo 80 --dry-run")
            .1
            .contains("a4 21 02 50 00 00 00 66 ff 0f 00")
    );
    assert!(
        c.run("zona 3 rojo --dry-run")
            .1
            .contains("a4 21 02 28 00 00 ff 00 00 04 00")
    );
    assert!(
        c.run("apagar --dry-run")
            .1
            .contains("a4 21 02 01 00 00 00 00 00 0f 00")
    );
    assert!(
        c.run("efecto onda --direccion izquierda --dry-run")
            .1
            .contains("a4 21 07 28 05 02")
    );
}

#[test]
fn encender_recupera_lo_que_habia() {
    let c = Caja::new("encender").estado(AZUL.replace("true", "false"));
    assert!(c.run("restaurar --dry-run").1.contains("a4 21 02 01"));
    assert!(
        c.run("encender --dry-run")
            .1
            .contains("a4 21 02 28 00 00 00 66 ff")
    );
}

#[test]
fn ciclo_completo_de_un_perfil() {
    let c = Caja::new("perfil").estado(AZUL);
    assert!(c.run("perfil guardar trabajo").0);
    assert!(
        c.run("perfil listar")
            .1
            .contains("trabajo: color fijo #0066ff, brillo 40 %")
    );
    assert!(
        c.run("perfil aplicar trabajo --dry-run")
            .1
            .contains("a4 21 02 28")
    );
    assert!(c.run("perfil borrar trabajo").0);
    assert!(!c.run("perfil ver trabajo").0);
}

#[test]
fn todos_los_modos_se_guardan_y_se_leen() {
    use nitrokbd::{almacen::Almacen, tipos::*};
    let c = Caja::new("modos");
    let a = Almacen::en(&c.0.join("config/nitrokbd"), &c.0.join("state/nitrokbd"));
    let (color, velocidad) = (Color::new(1, 2, 3), Velocidad::default());
    for modo in [
        Modo::Fijo {
            zonas: [color, Color::NEGRO, color, color],
        },
        Modo::Neon { velocidad },
        Modo::Onda {
            velocidad,
            direccion: Direccion::Izquierda,
        },
        Modo::Zoom { velocidad },
    ] {
        let e = Estado {
            encendido: true,
            iluminacion: Iluminacion {
                brillo: Brillo::default(),
                modo,
            },
        };
        a.guardar_estado(&e).unwrap();
        assert_eq!(a.estado().unwrap(), Some(e));
    }
    let archivos = fs::read_dir(c.0.join("state/nitrokbd")).unwrap().count();
    assert_eq!(archivos, 1, "quedó un archivo temporal");
}

#[test]
fn un_estado_corrupto_se_explica_y_no_bloquea() {
    let casos: [Vec<u8>; 8] = [
        b"esto no es toml [".to_vec(),
        vec![0xff, 0xfe, 0x00],
        vec![b'#'; 70_000],
        AZUL.replace("brillo = 40", "brillo = 101").into(),
        AZUL.replace("brillo = 40", "brillo = 0").into(),
        AZUL.replace("brillo = 40", "brillo = -5").into(),
        AZUL.replace("fijo", "firmware").into(),
        AZUL.replace("encendido", "bytes = [1]\nencendido").into(),
    ];
    for caso in casos {
        let c = Caja::new("corrupto").estado(caso);
        let (ok, _, err) = c.run("restaurar --dry-run");
        assert!(!ok && err.contains("no es válido"), "{err}");
        assert!(!c.run("estado").0);
        assert!(c.run("color rojo --dry-run").0);
    }
}

#[test]
fn rechaza_entradas_no_validas() {
    let c = Caja::new("entradas").estado(AZUL);
    for args in [
        "color",
        "color rojo verde",
        "color 12345g --dry-run",
        "color rojo --brillo 0 --dry-run",
        "color rojo --velocidad 3 --dry-run",
        "efecto neon --color rojo --dry-run",
        "efecto respirar --dry-run",
        "efecto meteoro --dry-run",
        "efecto destellos --dry-run",
        "inactividad 4",
        "inactividad 0",
        "inactividad 3601",
        "inactividad 99999",
        "inactividad siempre",
        "inactividad 10 20",
        "efecto neon --velocidad 10 --dry-run",
        "efecto firmware --dry-run",
        "efecto onda --direccion arriba --dry-run",
        "zona 5 rojo --dry-run",
        "zona 0 rojo --dry-run",
        "brillo 101 --dry-run",
        "brillo --dry-run",
        "perfil guardar ../fuera",
        "perfil ver a.b",
        "perfil ver /etc/passwd",
        "perfil borrar ..",
        "vigilar --dry-run",
        "--inventada",
        "enviar a4 21",
    ] {
        let (ok, _, err) = c.run(args);
        assert!(!ok, "aceptó: {args}");
        assert!(err.starts_with("nitrokbd: "), "{args}: {err}");
    }
}

#[test]
fn sin_estado_previo_lo_dice() {
    let c = Caja::new("vacio");
    for args in [
        "restaurar --dry-run",
        "encender --dry-run",
        "zona 1 rojo --dry-run",
    ] {
        assert!(c.run(args).2.contains("todavía no has aplicado"), "{args}");
    }
    assert!(c.run("apagar --dry-run").0);
    assert!(c.run("estado").0);
    assert!(c.run("--help").1.contains("PERFILES"));
}

#[test]
fn la_inactividad_se_guarda_y_se_valida() {
    let c = Caja::new("inactividad");
    assert!(c.run("inactividad").1.contains("tras 30 segundos"));
    assert!(c.run("inactividad 45").0);
    assert!(c.run("inactividad").1.contains("tras 45 segundos"));
    assert!(c.run("inactividad nunca").0);
    assert!(c.run("inactividad").1.contains("no se apaga"));
    fs::write(c.0.join("config/nitrokbd/ajustes.toml"), "inactividad = 2").unwrap();
    assert!(c.run("inactividad").2.contains("no es válido"));
    assert!(c.run("inactividad 60").0);
}
