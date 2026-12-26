//! Los bytes esperados los generó kbrgb 0.2.1 (commit 3fc431c) con el envío
//! sustituido por una captura.

use nitrokbd::tipos::{Brillo, Color, Direccion, Estado, Iluminacion, Modo, Velocidad};

fn hex(encendido: bool, brillo: u8, modo: Modo) -> Vec<String> {
    let iluminacion = Iluminacion {
        brillo: Brillo::try_from(brillo).unwrap(),
        modo,
    };
    let e = Estado {
        encendido,
        iluminacion,
    };
    e.paquetes().iter().map(ToString::to_string).collect()
}

fn c(s: &str) -> Color {
    s.parse().unwrap()
}

fn v(n: u8) -> Velocidad {
    Velocidad::try_from(n).unwrap()
}

#[test]
fn color_fijo_igual_que_kbrgb() {
    let zonas = [c("0066ff"); 4];
    assert_eq!(
        hex(true, 100, Modo::Fijo { zonas }),
        ["a4 21 02 64 00 00 00 66 ff 0f 00"]
    );
    assert_eq!(
        hex(true, 40, Modo::Fijo { zonas }),
        ["a4 21 02 28 00 00 00 66 ff 0f 00"]
    );
    assert_eq!(
        hex(false, 40, Modo::Fijo { zonas }),
        ["a4 21 02 01 00 00 00 00 00 0f 00"]
    );
}

#[test]
fn zonas_igual_que_kbrgb() {
    let zonas = [c("ff0000"), c("00ff41"), c("0066ff"), c("ff00ff")];
    assert_eq!(
        hex(true, 100, Modo::Fijo { zonas }),
        [
            "a4 21 02 64 00 00 ff 00 00 01 00",
            "a4 21 02 64 00 00 00 ff 41 02 00",
            "a4 21 02 64 00 00 00 66 ff 04 00",
            "a4 21 02 64 00 00 ff 00 ff 08 00",
        ]
    );
}

#[test]
fn efectos_igual_que_kbrgb() {
    let onda = |direccion| Modo::Onda {
        velocidad: v(9),
        direccion,
    };
    let casos = [
        (
            100,
            Modo::Neon { velocidad: v(5) },
            "a4 21 05 64 05 01 ff 00 00 0f 00",
        ),
        (
            100,
            onda(Direccion::Derecha),
            "a4 21 07 64 09 01 ff 00 00 0f 00",
        ),
        (
            100,
            onda(Direccion::Izquierda),
            "a4 21 07 64 09 02 ff 00 00 0f 00",
        ),
        (
            100,
            Modo::Zoom { velocidad: v(1) },
            "a4 21 09 64 01 01 ff 00 00 0f 00",
        ),
    ];
    for (brillo, modo, esperado) in casos {
        assert_eq!(hex(true, brillo, modo), [esperado]);
    }
}

#[test]
fn no_existen_valores_fuera_de_rango() {
    for n in 0..=255u8 {
        assert_eq!(Brillo::try_from(n).is_ok(), (1..=100).contains(&n));
        assert_eq!(Velocidad::try_from(n).is_ok(), (1..=9).contains(&n));
    }
    for s in ["", "-1", "101", "256", "1.5", "diez"] {
        assert!(s.parse::<Brillo>().is_err(), "{s}");
    }
    for s in [
        "", "#", "fff", "gggggg", "0066ff0", "ñandú", "##0066ff", "+066ff", "ññña",
    ] {
        assert!(s.parse::<Color>().is_err(), "{s}");
    }
}
