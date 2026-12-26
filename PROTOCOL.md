# Protocolo del chip de iluminación ENEK5130

Lo que se sabe del chip, de dónde sale cada dato y qué usa `nitrokbd`.

**Grado de certeza**

- **Descriptor**: lo declara el propio chip de este portátil.
- **ANV16S-41**: lo ha visto funcionar otra persona en este mismo modelo.
- **Otro modelo**: solo se ha visto en un modelo con el mismo chip.
- **Suposición**: nadie lo ha confirmado.

En el teclado del autor se ha confirmado el color fijo en todas las zonas y por zonas (modo `02`; zonas `0f`, `01`, `02`, `04` y `08`). Los demás resultados se anotan en la tabla de `README.md`.

## Dispositivo

| Dato | Valor | Origen |
|---|---|---|
| Identidad | HID por I2C (bus `0018`), `0CF2:5130`, nombre `ENEK5130` | sysfs de este equipo |
| Portátil | Nitro ANV16S-41, placa BRZ_SKF, BIOS V1.14 | sysfs de este equipo |
| Descriptor | 203 bytes, copiado en `src/descriptor.bin` | sysfs de este equipo |
| Teclas | Son otro dispositivo; este chip solo lleva luces | sysfs de este equipo |

La vía WMI de Acer acepta órdenes en este modelo, pero no cambia las luces [K, L].

## Informes que declara el descriptor

Todos son de tipo *feature*. Los tamaños incluyen el identificador.

| Informe | Tamaño | Para qué sirve | ¿Lo usa nitrokbd? |
|---|---|---|---|
| `0xA1` | 5 | Lista de objetivos (teclado, logo, botón) [P] | No |
| `0xA2` | 2 | Elige el objetivo que describirá `0xA3` [P] | No |
| `0xA3` | 9 | Capacidades: zonas y modos admitidos [P] | No |
| `0xA4` | 11 | Cambia la iluminación | **Sí, es el único** |

Leer las capacidades obliga a escribir antes `0xA2`. Como el descriptor ya se compara byte a byte, no compensa.

El descriptor no declara ningún informe de actualización de firmware, y ninguna fuente describe escrituras en memoria persistente.

## Informe `0xA4`

| Byte | Significado | Rango del descriptor | Lo que envía nitrokbd | Certeza |
|---|---|---|---|---|
| 0 | Identificador | `a4` | `a4` | Descriptor |
| 1 | Objetivo | 0–255 | Siempre `21`, el teclado | ANV16S-41 [K, D, L] |
| 2 | Modo | 0–31 | Los cuatro de la tabla siguiente | ANV16S-41 [K, D] |
| 3 | Brillo, en % | 0–100 | 1–100 | Descriptor y ANV16S-41 |
| 4 | Velocidad | 0–255 | 1–9; 0 en color fijo | ANV16S-41 [D] |
| 5 | Dirección | 0–255 | 1 o 2; 0 en color fijo | ANV16S-41 en la onda [D] |
| 6–8 | Rojo, verde, azul | 0–255 | 0–255 | ANV16S-41 [K, D, L] |
| 9–10 | Zonas, 16 bits, primero el byte bajo | 0–65535 | `01`, `02`, `04`, `08` o `0f` | ANV16S-41 [K, D, L] |

Se envía con `HIDIOCSFEATURE`. Con `write()` el chip puede descartar la orden sin dar error [K, L].

### Modos

| Byte | Orden de nitrokbd | Usa el color | Certeza |
|---|---|---|---|
| `02` | `color`, `zona`, `apagar` | Sí | ANV16S-41 [K, D, L] |
| `05` | `efecto neon` | No | ANV16S-41 [K, D, L] |
| `07` | `efecto onda` | No | ANV16S-41 [K, D, L] |
| `09` | `efecto zoom` | No | ANV16S-41 [D] |

### Lo que nitrokbd no puede enviar

| Valor | Motivo |
|---|---|
| Modos `04` (respirar), `0a` (meteoro) y `0b` (destellos) | Funcionan, pero en el teclado del autor ignoran el color elegido y van cambiando. En respirar da igual que el byte 5 sea `00` o `01`. Se quitaron por decisión del autor |
| Modos `01` y `03` | Dejan el teclado a oscuras [K]. Para apagar se usa negro fijo |
| Modo `06` | Un destello y vuelve al efecto anterior [K] |
| Modo `08` | Inestable [K] |
| Modo `0c` | Congela la iluminación [K] |
| Resto de modos | Nadie los ha documentado |
| Objetivo `65`, el LED del botón de modo | Una animación colgó el bus I2C de un AN16S-61 y hubo que reiniciar [P] |
| Otros objetivos | Fuera del alcance |

## Dudas y discrepancias

- **Longitud.** El controlador Linuwu-Sense envía 20 bytes y kbrgb 11. El descriptor da 11, y es lo que se usa.
- **Velocidad.** Las fuentes usan de 0 a 9 en unos efectos y de 1 a 10 en otros. Se usa 1–9, válido en todos. Que más sea más rápido solo está confirmado en la onda.
- **Dirección.** En la onda, 1 es hacia la derecha y 2 hacia la izquierda; confirmado en el teclado del autor.
- **Orden de las zonas.** De izquierda a derecha, confirmado en el teclado del autor.
- **Apagado del portátil.** El chip lo olvida todo y arranca con su propia onda [K].
- **Suspensión.** Ninguna fuente dice qué ocurre. `nitrokbd vigilar` restaura siempre al despertar.
- **Ritmo.** kbrgb envía entre 50 y 80 informes por segundo sin problemas en otro modelo. Aquí el máximo es 50.
- **Teclas Fn de brillo.** Cambian el brillo por su cuenta y nitrokbd no se entera [K].

## Fuentes

- **[K]** [kbrgb](https://github.com/shwetankg07/kbrgb), commit `3fc431c`, licencia MIT.
- **[D]** [DAMX, PR #213](https://github.com/PXDiv/Div-Acer-Manager-Max/pull/213), pruebas en un ANV16S-41.
- **[L]** [Linuwu-Sense, PR #127](https://github.com/0x7375646F/Linuwu-Sense/pull/127), pruebas en un ANV16S-41.
- **[P]** [predator-sense, issue #31](https://github.com/cleyton1986/predator-sense/issues/31), pruebas en un AN16S-61.

`nitrokbd` está escrito desde cero a partir de estos datos y no copia código de esos proyectos. Los paquetes de referencia de `tests/protocolo.rs` se generaron ejecutando kbrgb con el envío simulado.
