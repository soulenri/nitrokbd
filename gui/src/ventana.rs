//! La ventana principal. Los controles son la única copia de lo que se ve:
//! `leer` los convierte en un `Estado` y `mostrar` hace lo contrario.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use nitrokbd::{
    Error, Result,
    almacen::{Almacen, Huella},
    control,
    dispositivo::Teclado,
    tipos::{Ajustes, Brillo, Color, Direccion, Estado, Iluminacion, Inactividad, Modo, Velocidad},
};

/// Agrupa los cambios seguidos, como arrastrar el brillo, en pocos envíos.
const AGRUPAR: Duration = Duration::from_millis(80);

const FIJO: u32 = 0;
const ONDA: u32 = 1;
const NEON: u32 = 2;
const ZOOM: u32 = 3;

pub struct Ventana {
    ventana: adw::ApplicationWindow,
    avisos: adw::ToastOverlay,
    problema: adw::Banner,

    encendido: adw::SwitchRow,
    controles: Vec<gtk::Widget>,
    modo: adw::ComboRow,
    mismo_color: adw::SwitchRow,
    fila_colores: adw::ActionRow,
    colores: [gtk::ColorDialogButton; 4],
    fila_velocidad: adw::ActionRow,
    velocidad: gtk::Scale,
    direccion: adw::ComboRow,
    brillo: gtk::Scale,

    reposo: adw::SwitchRow,
    segundos: adw::SpinRow,

    grupo_perfiles: adw::PreferencesGroup,
    nuevo_perfil: adw::EntryRow,
    filas_perfiles: RefCell<Vec<adw::ActionRow>>,

    almacen: Almacen,
    huella: Cell<Huella>,
    /// Los controles cambian porque se está cargando algo, no por la persona.
    cargando: Cell<bool>,
    luz_cambiada: Cell<bool>,
    ajustes_cambiados: Cell<bool>,
    programado: Cell<bool>,
    enviando: Cell<bool>,
}

fn deslizador(minimo: f64, maximo: f64) -> gtk::Scale {
    let s = gtk::Scale::with_range(gtk::Orientation::Horizontal, minimo, maximo, 1.0);
    s.set_draw_value(true);
    s.set_value_pos(gtk::PositionType::Left);
    s.set_size_request(230, -1);
    s.set_valign(gtk::Align::Center);
    s
}

fn grupo(titulo: &str, filas: &[&gtk::Widget]) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(titulo).build();
    for f in filas {
        g.add(*f);
    }
    g
}

fn a_rgba(c: Color) -> gdk::RGBA {
    let f = |n: u8| f32::from(n) / 255.0;
    gdk::RGBA::new(f(c.r), f(c.g), f(c.b), 1.0)
}

fn de_rgba(c: gdk::RGBA) -> Color {
    // La conversión de decimal a u8 satura, así que nunca se sale de rango.
    let n = |f: f32| (f * 255.0).round() as u8;
    Color::new(n(c.red()), n(c.green()), n(c.blue()))
}

fn a_u8(escala: &gtk::Scale) -> u8 {
    escala.value().round() as u8
}

/// Lo que se muestra antes de haber aplicado nada.
fn estado_inicial() -> Estado {
    Estado {
        encendido: true,
        iluminacion: Iluminacion {
            brillo: Brillo::default(),
            modo: Modo::Fijo {
                zonas: [Color::new(0, 0x66, 0xff); 4],
            },
        },
    }
}

impl Ventana {
    pub fn abrir(app: &adw::Application) -> adw::ApplicationWindow {
        let ventana = adw::ApplicationWindow::builder()
            .application(app)
            .title("Luz del teclado")
            .default_width(560)
            .default_height(760)
            .width_request(360)
            .build();
        let almacen = match Almacen::del_usuario() {
            Ok(a) => a,
            Err(e) => {
                let pagina = adw::StatusPage::builder()
                    .title("No se puede continuar")
                    .description(e.to_string())
                    .build();
                ventana.set_content(Some(&pagina));
                return ventana;
            }
        };
        Self::construir(ventana, almacen).ventana.clone()
    }

    fn construir(ventana: adw::ApplicationWindow, almacen: Almacen) -> Rc<Self> {
        let encendido = adw::SwitchRow::builder().title("Iluminación").build();

        let modo = adw::ComboRow::builder()
            .title("Modo")
            .model(&gtk::StringList::new(&[
                "Color fijo",
                "Onda",
                "Neón",
                "Zoom",
            ]))
            .build();
        let mismo_color = adw::SwitchRow::builder()
            .title("Mismo color en todo el teclado")
            .build();
        let dialogo = gtk::ColorDialog::builder()
            .title("Elige un color")
            .with_alpha(false)
            .build();
        let colores = std::array::from_fn(|i| {
            gtk::ColorDialogButton::builder()
                .dialog(&dialogo)
                .valign(gtk::Align::Center)
                .tooltip_text(format!("Zona {}, contando desde la izquierda", i + 1))
                .build()
        });
        let fila_colores = adw::ActionRow::new();
        for c in &colores {
            fila_colores.add_suffix(c);
        }
        let velocidad = deslizador(1.0, 9.0);
        let fila_velocidad = adw::ActionRow::builder().title("Velocidad").build();
        fila_velocidad.add_suffix(&velocidad);
        let direccion = adw::ComboRow::builder()
            .title("Dirección")
            .model(&gtk::StringList::new(&["Derecha", "Izquierda"]))
            .build();
        let brillo = deslizador(1.0, 100.0);
        let fila_brillo = adw::ActionRow::builder().title("Brillo").build();
        fila_brillo.add_suffix(&brillo);

        let reposo = adw::SwitchRow::builder()
            .title("Apagar si no uso el teclado")
            .subtitle("Vuelve al pulsar una tecla del portátil")
            .build();
        let segundos = adw::SpinRow::with_range(5.0, 3600.0, 5.0);
        segundos.set_title("Segundos de espera");

        let grupo_luz = grupo("", &[encendido.upcast_ref()]);
        let grupo_modo = grupo(
            "Aspecto",
            &[
                modo.upcast_ref(),
                mismo_color.upcast_ref(),
                fila_colores.upcast_ref(),
                fila_velocidad.upcast_ref(),
                direccion.upcast_ref(),
                fila_brillo.upcast_ref(),
            ],
        );
        let grupo_reposo = grupo("Inactividad", &[reposo.upcast_ref(), segundos.upcast_ref()]);
        let nuevo_perfil = adw::EntryRow::builder()
            .title("Guardar la iluminación actual como…")
            .show_apply_button(true)
            .build();
        let grupo_perfiles = grupo("Perfiles", &[nuevo_perfil.upcast_ref()]);

        let pagina = adw::PreferencesPage::new();
        for g in [&grupo_luz, &grupo_modo, &grupo_reposo, &grupo_perfiles] {
            pagina.add(g);
        }
        let avisos = adw::ToastOverlay::new();
        avisos.set_child(Some(&pagina));
        let problema = adw::Banner::builder().button_label("Reintentar").build();
        let vista = adw::ToolbarView::new();
        vista.add_top_bar(&adw::HeaderBar::new());
        vista.add_top_bar(&problema);
        vista.set_content(Some(&avisos));
        ventana.set_content(Some(&vista));

        let v = Rc::new(Ventana {
            ventana,
            avisos,
            problema,
            encendido,
            controles: vec![grupo_modo.upcast()],
            modo,
            mismo_color,
            fila_colores,
            colores,
            fila_velocidad,
            velocidad,
            direccion,
            brillo,
            reposo,
            segundos,
            grupo_perfiles,
            nuevo_perfil,
            filas_perfiles: RefCell::default(),
            huella: Cell::new(almacen.huella()),
            almacen,
            cargando: Cell::new(false),
            luz_cambiada: Cell::new(false),
            ajustes_cambiados: Cell::new(false),
            programado: Cell::new(false),
            enviando: Cell::new(false),
        });
        v.mostrar(&estado_inicial());
        v.cargar();
        v.conectar();
        v.comprobar();
        v
    }

    // --- De los controles a los datos y al revés

    fn leer(&self) -> Result<Estado> {
        let velocidad = Velocidad::try_from(a_u8(&self.velocidad))?;
        let modo = match self.modo.selected() {
            ONDA => Modo::Onda {
                velocidad,
                direccion: match self.direccion.selected() {
                    0 => Direccion::Derecha,
                    _ => Direccion::Izquierda,
                },
            },
            NEON => Modo::Neon { velocidad },
            ZOOM => Modo::Zoom { velocidad },
            _ => {
                let mut zonas = [0, 1, 2, 3].map(|i: usize| de_rgba(self.colores[i].rgba()));
                if self.mismo_color.is_active() {
                    zonas = [zonas[0]; 4];
                }
                Modo::Fijo { zonas }
            }
        };
        Ok(Estado {
            encendido: self.encendido.is_active(),
            iluminacion: Iluminacion {
                brillo: Brillo::try_from(a_u8(&self.brillo))?,
                modo,
            },
        })
    }

    fn mostrar(&self, estado: &Estado) {
        self.cargando.set(true);
        self.encendido.set_active(estado.encendido);
        self.brillo
            .set_value(estado.iluminacion.brillo.get().into());
        let poner_velocidad = |v: &Velocidad| self.velocidad.set_value(v.get().into());
        match &estado.iluminacion.modo {
            Modo::Fijo { zonas } => {
                self.modo.set_selected(FIJO);
                self.mismo_color
                    .set_active(zonas.iter().all(|c| *c == zonas[0]));
                for (boton, color) in self.colores.iter().zip(zonas) {
                    boton.set_rgba(&a_rgba(*color));
                }
            }
            Modo::Onda {
                velocidad,
                direccion,
            } => {
                self.modo.set_selected(ONDA);
                poner_velocidad(velocidad);
                self.direccion.set_selected(match direccion {
                    Direccion::Derecha => 0,
                    Direccion::Izquierda => 1,
                });
            }
            Modo::Neon { velocidad } => {
                self.modo.set_selected(NEON);
                poner_velocidad(velocidad);
            }
            Modo::Zoom { velocidad } => {
                self.modo.set_selected(ZOOM);
                poner_velocidad(velocidad);
            }
        }
        self.ajustar_controles();
        self.cargando.set(false);
    }

    /// Enseña solo lo que sirve en el modo elegido.
    fn ajustar_controles(&self) {
        let modo = self.modo.selected();
        let mismo = self.mismo_color.is_active();
        self.mismo_color.set_visible(modo == FIJO);
        self.fila_colores.set_visible(modo == FIJO);
        self.fila_colores
            .set_title(if mismo { "Color" } else { "Color de cada zona" });
        for c in &self.colores[1..] {
            c.set_visible(!mismo);
        }
        self.fila_velocidad.set_visible(modo != FIJO);
        self.direccion.set_visible(modo == ONDA);
        for c in &self.controles {
            c.set_sensitive(self.encendido.is_active());
        }
        self.segundos.set_sensitive(self.reposo.is_active());
    }

    /// Relee los archivos: pueden haber cambiado desde la terminal.
    fn cargar(self: &Rc<Self>) {
        self.huella.set(self.almacen.huella());
        match self.almacen.estado() {
            Ok(Some(e)) => self.mostrar(&e),
            Ok(None) => {}
            Err(e) => self.avisar(&e.to_string()),
        }
        match self.almacen.ajustes() {
            Ok(a) => {
                self.cargando.set(true);
                let limite = a.inactividad.limite();
                self.reposo.set_active(limite.is_some());
                let segundos = limite.map_or(30.0, |l| l.as_secs_f64());
                self.segundos.set_value(segundos);
                self.ajustar_controles();
                self.cargando.set(false);
            }
            Err(e) => self.avisar(&e.to_string()),
        }
        self.listar_perfiles();
    }

    // --- Respuesta a la persona

    fn conectar(self: &Rc<Self>) {
        // Referencias débiles: la ventana no debe mantenerse viva a sí misma.
        macro_rules! al_cambiar {
            ($control:expr, $senal:ident, $marca:ident) => {{
                let debil = Rc::downgrade(self);
                $control.$senal(move |_| {
                    if let Some(v) = debil.upgrade() {
                        v.cambio(&v.$marca);
                    }
                });
            }};
        }
        al_cambiar!(self.encendido, connect_active_notify, luz_cambiada);
        al_cambiar!(self.modo, connect_selected_notify, luz_cambiada);
        al_cambiar!(self.mismo_color, connect_active_notify, luz_cambiada);
        for c in &self.colores {
            al_cambiar!(c, connect_rgba_notify, luz_cambiada);
        }
        al_cambiar!(self.velocidad, connect_value_changed, luz_cambiada);
        al_cambiar!(self.direccion, connect_selected_notify, luz_cambiada);
        al_cambiar!(self.brillo, connect_value_changed, luz_cambiada);
        al_cambiar!(self.reposo, connect_active_notify, ajustes_cambiados);
        al_cambiar!(self.segundos, connect_value_notify, ajustes_cambiados);

        let debil = Rc::downgrade(self);
        self.problema.connect_button_clicked(move |_| {
            if let Some(v) = debil.upgrade() {
                v.comprobar();
            }
        });
        let debil = Rc::downgrade(self);
        self.nuevo_perfil.connect_apply(move |fila| {
            if let Some(v) = debil.upgrade() {
                v.pedir_guardar_perfil(fila.text().trim());
            }
        });
        // La ventana guarda la única referencia fuerte; muere con ella.
        let fuerte = self.clone();
        self.ventana.connect_is_active_notify(move |w| {
            let quieto = !fuerte.enviando.get() && !fuerte.programado.get();
            if w.is_active() && quieto && fuerte.almacen.huella() != fuerte.huella.get() {
                fuerte.cargar();
            }
        });
    }

    fn cambio(self: &Rc<Self>, marca: &Cell<bool>) {
        if self.cargando.get() {
            return;
        }
        self.ajustar_controles();
        marca.set(true);
        if !self.programado.replace(true) {
            let v = self.clone();
            let abierta = self.no_terminar();
            glib::timeout_add_local_once(AGRUPAR, move || {
                let _abierta = abierta;
                v.programado.set(false);
                v.enviar();
            });
        }
    }

    /// Mientras exista lo que devuelve, cerrar la ventana no termina el
    /// programa: así no se pierde un cambio hecho justo antes de cerrar.
    fn no_terminar(&self) -> Option<gio::ApplicationHoldGuard> {
        self.ventana.application().map(|app| app.hold())
    }

    /// Escribe en otro hilo, porque el teclado puede estar ocupado un momento.
    fn enviar(self: &Rc<Self>) {
        if self.enviando.get() {
            return; // Al terminar el envío en curso se vuelve a mirar.
        }
        let luz = self.luz_cambiada.replace(false).then(|| self.leer());
        let ajustes = self
            .ajustes_cambiados
            .replace(false)
            .then(|| self.leer_ajustes());
        if luz.is_none() && ajustes.is_none() {
            return;
        }
        self.enviando.set(true);
        let v = self.clone();
        let abierta = self.no_terminar();
        glib::spawn_future_local(async move {
            let _abierta = abierta;
            let resultado = en_otro_hilo(move || {
                let almacen = Almacen::del_usuario()?;
                if let Some(a) = ajustes {
                    almacen.guardar_ajustes(&a?)?;
                }
                if let Some(estado) = luz {
                    let estado = estado?;
                    control::aplicar(&almacen, |_| Ok(estado))?;
                }
                Ok(())
            })
            .await;
            v.enviando.set(false);
            v.huella.set(v.almacen.huella());
            v.informar(resultado);
            v.enviar();
        });
    }

    fn leer_ajustes(&self) -> Result<Ajustes> {
        let inactividad = if self.reposo.is_active() {
            Inactividad::try_from(self.segundos.value().round() as u16)?
        } else {
            Inactividad::Nunca
        };
        Ok(Ajustes { inactividad })
    }

    /// Mira que el chip esté y haya permiso, sin enviarle nada.
    fn comprobar(self: &Rc<Self>) {
        let v = self.clone();
        glib::spawn_future_local(async move {
            let resultado = en_otro_hilo(|| Teclado::abrir().map(|_| ())).await;
            v.informar(resultado);
        });
    }

    fn informar(&self, resultado: Result<()>) {
        match resultado {
            Ok(()) => self.problema.set_revealed(false),
            Err(
                e @ (Error::NoEncontrado | Error::DescriptorDistinto(_) | Error::SinPermiso(_)),
            ) => {
                self.problema.set_title(&mayuscula(&e.to_string()));
                self.problema.set_revealed(true);
            }
            Err(e) => self.avisar(&e.to_string()),
        }
    }

    fn avisar(&self, texto: &str) {
        self.avisos.add_toast(aviso(texto));
    }

    // --- Perfiles

    fn listar_perfiles(self: &Rc<Self>) {
        for fila in self.filas_perfiles.take() {
            self.grupo_perfiles.remove(&fila);
        }
        let nombres = self.almacen.perfiles().unwrap_or_else(|e| {
            self.avisar(&e.to_string());
            Vec::new()
        });
        let filas = nombres.iter().map(|n| self.fila_perfil(n)).collect();
        self.filas_perfiles.replace(filas);
    }

    fn fila_perfil(self: &Rc<Self>, nombre: &str) -> adw::ActionRow {
        let perfil = self.almacen.perfil(nombre);
        let fila = adw::ActionRow::builder()
            .title(nombre)
            .subtitle(match &perfil {
                Ok(i) => mayuscula(&i.to_string()),
                Err(_) => "Este archivo no es válido".into(),
            })
            .use_markup(false)
            .build();
        let aplicar = gtk::Button::builder()
            .label("Aplicar")
            .valign(gtk::Align::Center)
            .sensitive(perfil.is_ok())
            .build();
        let borrar = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text(format!("Borrar {nombre}"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        fila.add_suffix(&aplicar);
        fila.add_suffix(&borrar);

        if let Ok(iluminacion) = &perfil {
            let (debil, iluminacion) = (Rc::downgrade(self), iluminacion.clone());
            aplicar.connect_clicked(move |_| {
                if let Some(v) = debil.upgrade() {
                    v.mostrar(&Estado {
                        encendido: true,
                        iluminacion: iluminacion.clone(),
                    });
                    v.cambio(&v.luz_cambiada);
                }
            });
        }
        let (debil, nombre) = (Rc::downgrade(self), nombre.to_owned());
        borrar.connect_clicked(move |_| {
            if let Some(v) = debil.upgrade() {
                v.borrar_perfil(&nombre, perfil.as_ref().ok().cloned());
            }
        });
        self.grupo_perfiles.add(&fila);
        fila
    }

    fn pedir_guardar_perfil(self: &Rc<Self>, nombre: &str) {
        let existe = self
            .almacen
            .perfiles()
            .is_ok_and(|p| p.iter().any(|n| n == nombre));
        if !existe {
            self.guardar_perfil(nombre);
            return;
        }
        let dialogo = adw::AlertDialog::new(
            Some(&format!("¿Reemplazar «{nombre}»?")),
            Some("Ya hay un perfil con ese nombre. Se perderá lo que tenía guardado."),
        );
        dialogo.add_responses(&[("cancelar", "Cancelar"), ("reemplazar", "Reemplazar")]);
        dialogo.set_response_appearance("reemplazar", adw::ResponseAppearance::Destructive);
        dialogo.set_close_response("cancelar");
        let (debil, nombre) = (Rc::downgrade(self), nombre.to_owned());
        dialogo.connect_response(Some("reemplazar"), move |_, _| {
            if let Some(v) = debil.upgrade() {
                v.guardar_perfil(&nombre);
            }
        });
        dialogo.present(Some(&self.ventana));
    }

    fn guardar_perfil(self: &Rc<Self>, nombre: &str) {
        let guardado = self
            .leer()
            .and_then(|e| self.almacen.guardar_perfil(nombre, &e.iluminacion));
        match guardado {
            Ok(()) => {
                self.nuevo_perfil.set_text("");
                self.avisar(&format!("Perfil «{nombre}» guardado"));
                self.listar_perfiles();
            }
            Err(e) => self.avisar(&e.to_string()),
        }
    }

    fn borrar_perfil(self: &Rc<Self>, nombre: &str, copia: Option<Iluminacion>) {
        if let Err(e) = self.almacen.borrar_perfil(nombre) {
            self.avisar(&e.to_string());
            return;
        }
        self.listar_perfiles();
        let borrado = aviso(&format!("Perfil «{nombre}» borrado"));
        if let Some(iluminacion) = copia {
            borrado.set_button_label(Some("Deshacer"));
            let (debil, nombre) = (Rc::downgrade(self), nombre.to_owned());
            borrado.connect_button_clicked(move |_| {
                if let Some(v) = debil.upgrade() {
                    if let Err(e) = v.almacen.guardar_perfil(&nombre, &iluminacion) {
                        v.avisar(&e.to_string());
                    }
                    v.listar_perfiles();
                }
            });
        }
        self.avisos.add_toast(borrado);
    }
}

fn aviso(texto: &str) -> adw::Toast {
    adw::Toast::builder()
        .title(mayuscula(texto))
        .use_markup(false)
        .build()
}

fn mayuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    letras
        .next()
        .map(|c| c.to_uppercase().chain(letras).collect())
        .unwrap_or_default()
}

async fn en_otro_hilo(tarea: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    gio::spawn_blocking(tarea)
        .await
        .unwrap_or_else(|_| Err(Error::Entrada("la operación falló por sorpresa".into())))
}
