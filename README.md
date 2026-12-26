# nitrokbd

Controla la iluminación del teclado del **Acer Nitro V 16S AI (ANV16S-41)** en Linux. Es un programa normal, no un módulo del kernel: funciona con Secure Boot activado y nunca se ejecuta como administrador.

> **Estado:** probado en un ANV16S-41 con Fedora Workstation 45, tanto desde la terminal como con la interfaz gráfica. Falta comprobar qué ocurre tras una suspensión.

## Uso

Abre **Luz del teclado** desde el menú de aplicaciones. Los cambios se aplican al momento. También puedes usar la terminal:

```
nitrokbd color azul                          un color en todo el teclado
nitrokbd color ff0000 00ff41 0066ff ff00ff   un color por zona
nitrokbd zona 2 verde                        cambia solo una zona
nitrokbd efecto onda --direccion izquierda   una animación
nitrokbd brillo 40
nitrokbd apagar
nitrokbd encender                            recupera lo que había
nitrokbd inactividad 30                      se apaga tras 30 segundos sin usarlo
nitrokbd inactividad nunca
nitrokbd perfil guardar noche
nitrokbd perfil aplicar noche
nitrokbd estado                              lo último que aplicó
```

Añade `--dry-run` a cualquier orden que cambie las luces para ver los bytes sin enviarlos. La lista completa está en `nitrokbd --help`.

## Instalación

Descarga el código y entra en su carpeta:

```
git clone https://github.com/soulenri/nitrokbd.git
cd nitrokbd
```

**1. Instala el programa en tu usuario.** Necesitas [Rust](https://rustup.rs).

```
cargo build --release --locked
install -Dm755 target/release/nitrokbd ~/.local/bin/nitrokbd
```

**2. Da permiso a tu usuario para usar el chip.** Es el único paso que pide tu contraseña. Copia una regla que da acceso a ese chip, y a ningún otro dispositivo, a quien tenga la sesión abierta.

```
sudo install -m644 instalacion/60-nitrokbd.rules /etc/udev/rules.d/
sudo udevadm control --reload
sudo udevadm trigger --subsystem-match=hidraw
```

**3. Comprueba que todo está bien.** Esto no cambia las luces.

```
nitrokbd dispositivo
```

**4. Activa el servicio.** Recupera el color al iniciar sesión y al despertar, porque el chip lo olvida al apagar el portátil. También apaga el teclado cuando no lo usas. Funciona con tu usuario.

```
install -Dm644 instalacion/nitrokbd.service ~/.config/systemd/user/nitrokbd.service
systemctl --user daemon-reload
systemctl --user enable --now nitrokbd
```

**5. Instala la interfaz gráfica** (opcional). El primer comando instala las bibliotecas para compilarla y pide tu contraseña.

```
sudo dnf install gtk4-devel libadwaita-devel
cargo build --release --locked -p nitrokbd-gui
install -Dm755 target/release/nitrokbd-gui ~/.local/bin/nitrokbd-gui
install -Dm644 instalacion/local.nitrokbd.Gui.desktop ~/.local/share/applications/local.nitrokbd.Gui.desktop
install -Dm644 instalacion/local.nitrokbd.Gui.svg ~/.local/share/icons/hicolor/scalable/apps/local.nitrokbd.Gui.svg
```

## Desinstalación

```
systemctl --user disable --now nitrokbd
rm ~/.config/systemd/user/nitrokbd.service ~/.local/bin/nitrokbd
rm -f ~/.local/bin/nitrokbd-gui ~/.local/share/applications/local.nitrokbd.Gui.desktop
rm -f ~/.local/share/icons/hicolor/scalable/apps/local.nitrokbd.Gui.svg
systemctl --user daemon-reload
sudo rm /etc/udev/rules.d/60-nitrokbd.rules
sudo udevadm control --reload
```

Reinicia para que desaparezca el permiso ya concedido. Tus perfiles siguen en `~/.config/nitrokbd` y el último estado en `~/.local/state/nitrokbd`; borra esas carpetas si no los quieres.

## Si algo falla

| Mensaje | Qué hacer |
|---|---|
| Sin permiso | Repite el paso 2. Si sigue igual, reinicia |
| Otro programa está usando la iluminación | Espera un momento y repite la orden |
| Su descriptor no es el conocido | Una actualización de BIOS puede haber cambiado el chip. El programa no envía nada hasta que se revise |
| El archivo no es válido | Aplica un color nuevo con `nitrokbd color`; si es un perfil, bórralo |

Para ver los mensajes del servicio: `journalctl --user -u nitrokbd`.

## Seguridad

- Antes de escribir comprueba el fabricante, el producto y el descriptor completo del chip.
- Solo sabe enviar un tipo de informe, siempre al teclado y con valores dentro de rango. No hay forma de enviar otros bytes.
- Para saber si usas el teclado solo mira cuántas interrupciones ha generado. No puede saber qué teclas pulsas. Cuenta el teclado del portátil, no uno externo ni el ratón.
- Reserva el dispositivo mientras lo usa y envía como mucho 50 órdenes por segundo.
- El protocolo no es oficial de Acer: lo ha averiguado la comunidad. Los detalles están en [PROTOCOL.md](PROTOCOL.md).

## Comparación con NitroSense

Acer no publica la lista exacta de funciones de NitroSense para este modelo. Esa columna recoge lo que hemos encontrado y puede estar incompleta.

| Función | NitroSense | nitrokbd | Probado en el teclado real |
|---|---|---|---|
| Un color en todo el teclado | Sí, según análisis de prensa | Listo | **Funciona** (azul al 40 %) |
| Color en 4 zonas | Sí, según análisis de prensa | Listo | **Funciona**, en orden de izquierda a derecha |
| Efectos animados | Sí, lista sin confirmar | 3: neón, onda y zoom. Respirar, meteoro y destellos se quitaron porque no respetan el color elegido | **Funcionan** |
| Brillo | Sin confirmar | Listo, de 1 a 100 | **Funciona** (10, 50 y 100 %) |
| Velocidad y dirección | Sin confirmar | Listo; la dirección solo afecta a la onda | **Funcionan** en la onda |
| Apagar y encender | Sin confirmar | Listo | **Funciona**; al encender recupera lo que había |
| Perfiles con nombre | Sin confirmar | Listo | **Funciona** |
| Recuperar al iniciar sesión | Sin confirmar | Listo | **Funciona** |
| Recuperar tras suspender | Sin confirmar | Listo | Pendiente |
| Uso desde la terminal y ver sin enviar | No se conoce | Listo | **Funciona** |
| Interfaz gráfica | Sí | Lista | **Funciona** |
| Apagado automático por inactividad | Sin confirmar | Listo, de 5 a 3600 segundos | **Funciona** |
| Color por tecla | No: el teclado tiene 4 zonas | No es posible | — |

## Licencia

MIT. El protocolo se conoce gracias a los proyectos citados en [PROTOCOL.md](PROTOCOL.md).
