use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, ExitCode, Stdio},
    str::FromStr,
    sync::mpsc::{self, RecvTimeoutError},
    thread::{self, sleep},
    time::{Duration, Instant},
};

use lexopt::prelude::*;
use nitrokbd::{
    Error, Result,
    actividad::{Accion, Contador, Reposo},
    almacen::Almacen,
    control,
    dispositivo::{Teclado, localizar},
    protocolo::Paquete,
    tipos::{Ajustes, Brillo, Color, Direccion, Estado, Iluminacion, Modo, Velocidad},
};

const AYUDA: &str = "\
nitrokbd: iluminación del teclado del Acer Nitro V 16S AI (ANV16S-41)

USO
  nitrokbd <orden> [opciones]

COLOR FIJO
  color <C>                      Un color en todo el teclado
  color <C1> <C2> <C3> <C4>      Un color por zona, de izquierda a derecha
  zona <1-4> <C>                 Cambia una sola zona

EFECTOS (los anima el propio teclado, con sus propios colores)
  efecto neon [--velocidad N]    Todo el teclado cambia de color a la vez
  efecto onda [--velocidad N] [--direccion derecha|izquierda]
  efecto zoom [--velocidad N]    Del centro hacia los lados

BRILLO Y ENCENDIDO
  brillo <1-100>                 Cambia el brillo sin tocar lo demás
  apagar | encender              Encender recupera lo que había
  inactividad <5-3600|nunca>     Segundos sin usar el teclado para apagarlo
                                 (por defecto 30; sin número, lo muestra)

PERFILES
  perfil guardar <nombre>        Guarda la iluminación actual
  perfil aplicar <nombre>
  perfil ver <nombre>
  perfil borrar <nombre>
  perfil listar

INFORMACIÓN Y SERVICIO
  estado                         Lo último que aplicó este programa
  dispositivo                    Comprueba el chip sin enviarle nada
  restaurar                      Vuelve a aplicar lo último
  vigilar                        Restaura la luz y la apaga por inactividad

OPCIONES
  --brillo <1-100>               Con color, efecto
  --velocidad <1-9>              Más es más rápido (por defecto 5)
  --dry-run                      Muestra los bytes sin enviarlos ni guardar nada
  -h, --help                     Esta ayuda
  -V, --version                  Versión

Los colores son RRGGBB (0066ff) o un nombre: rojo, verde, azul, blanco,
amarillo, cian, magenta, naranja, negro.
";

#[derive(Default)]
struct Opciones {
    posicionales: Vec<String>,
    brillo: Option<Brillo>,
    velocidad: Option<Velocidad>,
    direccion: Option<Direccion>,
    simular: bool,
}

fn uso(mensaje: impl Into<String>) -> Error {
    Error::Entrada(format!("{}. Consulta nitrokbd --help", mensaje.into()))
}

fn valor<T: FromStr<Err = Error>>(args: &mut lexopt::Parser, nombre: &str) -> Result<T> {
    args.value()
        .ok()
        .and_then(|v| v.into_string().ok())
        .ok_or_else(|| uso(format!("{nombre} necesita un valor")))?
        .parse()
}

/// `None` si solo se pidió la ayuda o la versión.
fn leer_opciones() -> Result<Option<Opciones>> {
    let mut o = Opciones::default();
    let mut args = lexopt::Parser::from_env();
    while let Some(arg) = args.next().map_err(|e| uso(e.to_string()))? {
        match arg {
            Short('h') | Long("help") => {
                imprimir(AYUDA);
                return Ok(None);
            }
            Short('V') | Long("version") => {
                imprimir(concat!("nitrokbd ", env!("CARGO_PKG_VERSION"), "\n"));
                return Ok(None);
            }
            Long("dry-run") => o.simular = true,
            Long("brillo") => o.brillo = Some(valor(&mut args, "--brillo")?),
            Long("velocidad") => o.velocidad = Some(valor(&mut args, "--velocidad")?),
            Long("direccion") => o.direccion = Some(valor(&mut args, "--direccion")?),
            Value(v) => o.posicionales.push(
                v.into_string()
                    .map_err(|_| uso("hay un argumento que no es texto"))?,
            ),
            Short(c) => return Err(uso(format!("opción desconocida: -{c}"))),
            Long(l) => return Err(uso(format!("opción desconocida: --{l}"))),
        }
    }
    Ok(Some(o))
}

/// Como `print!`, pero sin `panic` si quien lee cierra la tubería.
fn imprimir(texto: &str) {
    let _ = std::io::stdout().write_all(texto.as_bytes());
}

/// Rechaza las opciones que la orden no usa, en vez de ignorarlas.
fn solo(o: &Opciones, permitidas: &[&str]) -> Result<()> {
    for (nombre, presente) in [
        ("--brillo", o.brillo.is_some()),
        ("--velocidad", o.velocidad.is_some()),
        ("--direccion", o.direccion.is_some()),
    ] {
        if presente && !permitidas.contains(&nombre) {
            return Err(uso(format!("aquí no se puede usar {nombre}")));
        }
    }
    Ok(())
}

fn modo_de_efecto(nombre: &str, o: &Opciones) -> Result<Modo> {
    let velocidad = o.velocidad.unwrap_or_default();
    let (modo, extra) = match nombre {
        "neon" | "neón" => (Modo::Neon { velocidad }, ""),
        "onda" => {
            let direccion = o.direccion.unwrap_or_default();
            let modo = Modo::Onda {
                velocidad,
                direccion,
            };
            (modo, "--direccion")
        }
        "zoom" => (Modo::Zoom { velocidad }, ""),
        _ => return Err(uso(format!("efecto desconocido: «{nombre}»"))),
    };
    solo(o, &["--brillo", "--velocidad", extra])?;
    Ok(modo)
}

struct Programa {
    almacen: Almacen,
    simular: bool,
}

impl Programa {
    fn aplicar(&self, cambio: impl FnOnce(&Almacen) -> Result<Estado>) -> Result<Estado> {
        if self.simular {
            let estado = cambio(&self.almacen)?;
            for p in estado.paquetes() {
                imprimir(&format!("{p}\n"));
            }
            return Ok(estado);
        }
        control::aplicar(&self.almacen, cambio)
    }
}

fn ultimo(a: &Almacen) -> Result<Estado> {
    a.estado()?.ok_or_else(|| {
        Error::Entrada(
            "todavía no has aplicado ninguna iluminación. Prueba: nitrokbd color azul".into(),
        )
    })
}

/// El brillo pedido o el último usado. Un estado ilegible no impide elegir un
/// color nuevo, que lo reemplaza.
fn brillo_o_ultimo(pedido: Option<Brillo>, a: &Almacen) -> Brillo {
    pedido.unwrap_or_else(|| {
        a.estado()
            .ok()
            .flatten()
            .map_or_else(Brillo::default, |e| e.iluminacion.brillo)
    })
}

fn encendido(brillo: Brillo, modo: Modo) -> Estado {
    Estado {
        encendido: true,
        iluminacion: Iluminacion { brillo, modo },
    }
}

fn ejecutar(o: Opciones) -> Result<()> {
    control::rechazar_root()?;
    let p = Programa {
        almacen: Almacen::del_usuario()?,
        simular: o.simular,
    };
    let args: Vec<&str> = o.posicionales.iter().map(String::as_str).collect();

    let estado = match args.as_slice() {
        [] => {
            imprimir(AYUDA);
            return Ok(());
        }
        ["color", colores @ ..] => {
            solo(&o, &["--brillo"])?;
            let c: Vec<Color> = colores.iter().map(|c| c.parse()).collect::<Result<_>>()?;
            let zonas = match c.as_slice() {
                [uno] => [*uno; 4],
                [a, b, c, d] => [*a, *b, *c, *d],
                _ => return Err(uso("color necesita 1 color, o 4 para las zonas")),
            };
            p.aplicar(|a| {
                Ok(encendido(
                    brillo_o_ultimo(o.brillo, a),
                    Modo::Fijo { zonas },
                ))
            })?
        }
        ["zona", numero, color] => {
            solo(&o, &[])?;
            let indice = match *numero {
                "1" => 0,
                "2" => 1,
                "3" => 2,
                "4" => 3,
                _ => return Err(uso(format!("zona no válida: «{numero}». Usa de 1 a 4"))),
            };
            let color: Color = color.parse()?;
            p.aplicar(|a| {
                let mut e = ultimo(a)?;
                let Modo::Fijo { zonas } = &mut e.iluminacion.modo else {
                    return Err(Error::Entrada(
                        "ahora hay un efecto; elige antes un color fijo con nitrokbd color".into(),
                    ));
                };
                zonas[indice] = color;
                e.encendido = true;
                Ok(e)
            })?
        }
        ["efecto", nombre] => {
            let modo = modo_de_efecto(nombre, &o)?;
            p.aplicar(|a| Ok(encendido(brillo_o_ultimo(o.brillo, a), modo)))?
        }
        ["brillo", n] => {
            solo(&o, &[])?;
            let brillo: Brillo = n.parse()?;
            p.aplicar(|a| Ok(encendido(brillo, ultimo(a)?.iluminacion.modo)))?
        }
        [orden @ ("apagar" | "encender")] => {
            solo(&o, &[])?;
            let encendido = *orden == "encender";
            p.aplicar(|a| match a.estado()? {
                Some(e) => Ok(Estado { encendido, ..e }),
                // Apagar tiene que funcionar también la primera vez.
                None if !encendido => Ok(Estado {
                    encendido,
                    iluminacion: Iluminacion {
                        brillo: Brillo::default(),
                        modo: Modo::Fijo {
                            zonas: [Color::new(255, 255, 255); 4],
                        },
                    },
                }),
                None => ultimo(a),
            })?
        }
        ["perfil", resto @ ..] => {
            solo(&o, &[])?;
            match resto {
                ["aplicar", nombre] => p.aplicar(|a| {
                    Ok(Estado {
                        encendido: true,
                        iluminacion: a.perfil(nombre)?,
                    })
                })?,
                otros => return perfiles(&p, otros),
            }
        }
        ["inactividad", resto @ ..] => {
            solo(&o, &[])?;
            if let [valor] = resto {
                let ajustes = Ajustes {
                    inactividad: valor.parse()?,
                };
                if o.simular {
                    return Err(uso("inactividad no admite --dry-run"));
                }
                p.almacen.guardar_ajustes(&ajustes)?;
            } else if !resto.is_empty() {
                return Err(uso("inactividad necesita un solo valor"));
            }
            imprimir(&format!(
                "Inactividad: {}\n",
                p.almacen.ajustes()?.inactividad
            ));
            return Ok(());
        }
        ["estado"] => {
            solo(&o, &[])?;
            match p.almacen.estado()? {
                None => imprimir("Este programa todavía no ha aplicado ninguna iluminación.\n"),
                Some(e) => mostrar("Último estado aplicado", &e),
            }
            return Ok(());
        }
        ["dispositivo"] => {
            solo(&o, &[])?;
            return diagnosticar();
        }
        ["restaurar"] => {
            solo(&o, &[])?;
            p.aplicar(ultimo)?
        }
        ["vigilar"] => {
            solo(&o, &[])?;
            if o.simular {
                return Err(uso("vigilar no admite --dry-run"));
            }
            return vigilar(&p);
        }
        [orden, ..] => return Err(uso(format!("orden incompleta o desconocida: «{orden}»"))),
    };

    mostrar(
        if o.simular {
            "Simulación, no se ha enviado nada"
        } else {
            "Aplicado"
        },
        &estado,
    );
    Ok(())
}

fn mostrar(titulo: &str, e: &Estado) {
    let apagado = if e.encendido {
        ""
    } else {
        "apagado; al encender: "
    };
    imprimir(&format!("{titulo}: {apagado}{}\n", e.iluminacion));
}

fn perfiles(p: &Programa, args: &[&str]) -> Result<()> {
    if p.simular {
        return Err(uso("en perfil, --dry-run solo sirve con aplicar"));
    }
    match args {
        ["guardar", nombre] => {
            let iluminacion = ultimo(&p.almacen)?.iluminacion;
            p.almacen.guardar_perfil(nombre, &iluminacion)?;
            imprimir(&format!("Perfil «{nombre}» guardado: {iluminacion}\n"));
        }
        ["ver", nombre] => imprimir(&format!("{nombre}: {}\n", p.almacen.perfil(nombre)?)),
        ["borrar", nombre] => {
            p.almacen.borrar_perfil(nombre)?;
            imprimir(&format!("Perfil «{nombre}» borrado\n"));
        }
        ["listar"] => {
            let nombres = p.almacen.perfiles()?;
            if nombres.is_empty() {
                imprimir("No hay perfiles guardados.\n");
            }
            for n in nombres {
                let detalle = match p.almacen.perfil(&n) {
                    Ok(i) => i.to_string(),
                    Err(_) => "archivo no válido".into(),
                };
                imprimir(&format!("{n}: {detalle}\n"));
            }
        }
        _ => {
            return Err(uso(
                "usa perfil guardar, aplicar, ver o borrar con un nombre, o perfil listar",
            ));
        }
    }
    Ok(())
}

fn diagnosticar() -> Result<()> {
    let u = localizar()?;
    imprimir(&format!(
        "Chip ENEK5130 (0CF2:5130) en {}; el descriptor es el esperado.\n",
        u.ruta.display()
    ));
    // Abrir y reservar comprueba los permisos sin enviar ningún informe.
    Teclado::abrir()?;
    imprimir("Permisos correctos. No se ha enviado nada al teclado.\n");
    Ok(())
}

/// Reintenta un rato: al iniciar sesión o despertar, el chip y sus permisos
/// pueden tardar en estar listos. No guarda nada, para que la vigilancia
/// distinga los cambios que hacen otras órdenes.
fn reenviar(p: &Programa) -> Result<()> {
    let limite = Instant::now() + Duration::from_secs(15);
    loop {
        let intento = Teclado::abrir().and_then(|mut t| match p.almacen.estado()? {
            Some(e) => t.enviar(&e.paquetes()),
            None => Ok(()),
        });
        match intento {
            Err(e @ (Error::Entrada(_) | Error::Corrupto { .. })) => return Err(e),
            Err(e) if Instant::now() >= limite => return Err(e),
            Err(_) => sleep(Duration::from_secs(1)),
            Ok(()) => return Ok(()),
        }
    }
}

/// Un fallo puntual se anota, pero no detiene la vigilancia.
fn anotar(resultado: Result<()>) {
    if let Err(e) = resultado {
        eprintln!("nitrokbd: {e}");
    }
}

fn vigilar(p: &Programa) -> Result<()> {
    let despertares = escuchar_despertares()?;
    let contador = Contador::localizar();
    if contador.is_none() {
        eprintln!("nitrokbd: no puedo saber si se usa el teclado; no se apagará por inactividad");
    }
    let cuenta = || contador.as_ref().map_or(0, Contador::total);
    let leer_limite = || {
        let ajustes = p.almacen.ajustes().unwrap_or_else(|e| {
            eprintln!("nitrokbd: {e}");
            Ajustes::default()
        });
        contador.as_ref().and(ajustes.inactividad.limite())
    };

    let mut huella = p.almacen.huella();
    let mut limite = leer_limite();
    anotar(reenviar(p));
    let mut reposo = Reposo::new(Instant::now(), cuenta());
    loop {
        // Encendido basta con mirar cada segundo, porque el contador acumula.
        // Apagado hay que responder a la primera tecla sin que se note.
        let espera = Duration::from_millis(if reposo.dormido() { 100 } else { 1000 });
        match despertares.recv_timeout(espera) {
            Ok(()) => {
                anotar(reenviar(p));
                reposo = Reposo::new(Instant::now(), cuenta());
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Error::Vigilancia(
                    "se cortó la conexión con systemd-logind".into(),
                ));
            }
        }
        let nueva = p.almacen.huella();
        let cambio = nueva != huella;
        if cambio {
            huella = nueva;
            limite = leer_limite();
        }
        match reposo.paso(Instant::now(), cuenta(), cambio, limite) {
            Accion::Nada => {}
            Accion::Encender => anotar(reenviar(p)),
            Accion::Apagar => {
                anotar(Teclado::abrir().and_then(|mut t| t.enviar(&[Paquete::apagar()])));
            }
        }
    }
}

/// Avisa por el canal cada vez que el equipo sale de la suspensión.
/// `gdbus` viene con GNOME; usarlo evita traer una biblioteca de D-Bus entera.
fn escuchar_despertares() -> Result<mpsc::Receiver<()>> {
    let mut hijo = Command::new("/usr/bin/gdbus")
        .args(["monitor", "--system", "--dest", "org.freedesktop.login1"])
        .args(["--object-path", "/org/freedesktop/login1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Vigilancia(format!("no se pudo iniciar gdbus: {e}")))?;
    let (aviso, despertares) = mpsc::channel();
    let salida = hijo.stdout.take();
    thread::spawn(move || {
        for linea in salida
            .into_iter()
            .flat_map(|s| BufReader::new(s).lines())
            .map_while(|l| l.ok())
        {
            if es_despertar(&linea) && aviso.send(()).is_err() {
                break;
            }
        }
        let _ = hijo.kill();
        let _ = hijo.wait();
    });
    Ok(despertares)
}

fn es_despertar(linea: &str) -> bool {
    linea.contains("org.freedesktop.login1.Manager.PrepareForSleep (false,)")
}

fn main() -> ExitCode {
    match leer_opciones().and_then(|o| o.map_or(Ok(()), ejecutar)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("nitrokbd: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::es_despertar;

    #[test]
    fn distingue_dormir_de_despertar() {
        let s = "/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep";
        assert!(es_despertar(&format!("{s} (false,)")));
        assert!(!es_despertar(&format!("{s} (true,)")));
        assert!(!es_despertar(
            "Monitoring signals on object /org/freedesktop/login1"
        ));
    }
}
