[English](README.md) | **Español**

# Kestrel

Microkernel RISC-V SMP `no_std` de alta integridad con control de acceso
basado en capacidades, aislamiento hardware PMP y verificación formal acotada.

`Rust no_std` · `RISC-V RV64 y RV32 / RP2350` · `Arquitectura inspirada en MILS` ·
`Verificación formal con Kani` · `Sin heap` · `MIT OR Apache-2.0`

Kestrel es un microkernel RISC-V bare-metal escrito en Rust con servicios
aislados en modo usuario. Se ejecuta en QEMU `virt` (`RV64GC`, dos harts) y
dispone de un port experimental para Raspberry Pi Pico 2 / RP2350 Hazard3
(`RV32IMAC`, dos núcleos). El kernel y los servicios son `no_std`, no usan
asignador de heap y no tienen dependencias externas de crates.

> **Estado del hardware:** RP2350 se compila de forma cruzada y se empaqueta,
> pero no se ha validado en una placa física. QEMU y la comprobación de modelos
> no demuestran el comportamiento del hardware ni constituyen una
> certificación de seguridad.

## Visión general de la arquitectura y modelo de amenazas

Kestrel sigue una separación inspirada en MILS: un pequeño kernel en M-mode
planifica tareas en U-mode y controla sus configuraciones PMP y capacidades.
La shell accede a los dispositivos mediante servidores aislados, no mediante
MMIO directo. El diseño contempla tareas de usuario defectuosas o no
autorizadas; el kernel y su configuración de arranque siguen siendo de
confianza. Los ataques físicos, el código M-mode comprometido y el
comportamiento hardware no modelado quedan fuera de las garantías demostradas.

Según el principio de Kerckhoffs, el diseño y los mecanismos de seguridad son
abiertos: la protección se basa en el aislamiento hardware configurado y en
la comprobación de capacidades, no en ocultar su implementación. Las
comprobaciones formales cubren modelos acotados concretos, no todo el sistema.

![Arquitectura MILS de Kestrel](docs/architecture.svg)

## Características principales

### Aislamiento hardware de memoria (`RISC-V PMP`)

Cada tarea tiene una región privada de pila y datos de lectura/escritura, sin
permiso de ejecución, y comparte una región de código de usuario de 16 KiB de
lectura/ejecución, sin permiso de escritura. Cada cambio de contexto instala
la configuración PMP de la tarea seleccionada en el hart correspondiente.
QEMU usa TOR para código y memoria de tarea; RP2350 usa entradas NAPOT
alineadas con granularidad mínima de 32 bytes. Un acceso a la memoria de otra
tarea provoca una excepción de acceso y termina la tarea infractora.

![Aislamiento de memoria PMP de Kestrel](docs/memory-pmp.svg)

En RP2350, únicamente el servidor correspondiente recibe acceso MMIO a
UART0, GPIO/SIO o I2C0; la shell no recibe ninguno. QEMU simula GPIO e I2C,
con respuestas ACK I2C en `0x3C` y `0x68`. En RP2350, la imagen compartida,
incluidos el código de usuario y los textos estáticos de la shell, se ejecuta
actualmente desde SRAM; no está mapeada desde Flash XIP. Consulta
[memoria y PMP](specs/memory-pmp.md).

### Seguridad basada en capacidades (`CSpace`) e IPC

Cada tarea dispone de un CSpace residente en el kernel; un manejador es un
índice de slot local, no un puntero. El kernel comprueba el objeto y sus
derechos antes de un rendezvous síncrono `SYS_SEND`/`SYS_RECV`. Las respuestas
son envíos separados, no respuestas implícitas de `SYS_CALL`. `fault cap`
demuestra el rechazo de un endpoint válido sin `SEND`.

![Flujo de CSpace e IPC de Kestrel](docs/ipc-cspace.svg)

`grant` exige `GRANT` en la capacidad de origen y un endpoint con `SEND`
hacia el destino. Los derechos transferidos son la intersección de los
solicitados y los del origen; una delegación no modifica las configuraciones
PMP. Los derechos actuales incluyen `SEND`, `RECV`, `IRQ_CLAIM`, `SYSINFO`,
`GRANT` y `REBOOT`. No hay interfaz de revocación ni eliminación de
capacidades. Consulta [planificador e IPC](specs/scheduler-ipc.md) y
[syscalls](specs/syscalls.md).

- **SMP de dos harts:** QEMU arranca con `-smp 2`; RP2350 usa una secuencia
  de arranque acotada mediante SIO FIFO para el segundo núcleo Hazard3.
- **Uso estático de memoria:** `no_std`, sin heap, con slots de tarea y búferes
  fijos; un spinlock de tickets con guardia RAII serializa el estado compartido.
- **Diagnóstico:** soporte de watchdog RP2350 y volcado de pánico por UART sin
  locks con identificador de hart, `mcause`, `mepc` y `mtval`; el watchdog de
  QEMU no tiene efecto. El watchdog y el reinicio físicos siguen sin verificarse.
- **Verificación:** 11 harnesses acotados de
  [Kani](https://model-checking.github.io/kani/) modelan el rechazo y la
  atenuación de capacidades, la codificación NAPOT/TOR y el aislamiento de
  regiones, la selección y la asignación exclusiva a un hart, los despertares
  por timeout, el bloqueo de tickets, los límites del destino de snapshots y
  el despertar IPC por terminación de una tarea. La comprobación de límites de
  snapshots no demuestra la validez de todos los búferes IPC. Kani trata las
  operaciones atómicas de forma secuencial y no modela los intercalados
  concurrentes entre harts. `make audit` recoge las limitaciones de las
  herramientas en `target/audit-report.md`.
- **Evidencias:** trazabilidad bidireccional de requisitos en
  [traceability](specs/traceability.md) e inventario de `unsafe` en el
  [manual de seguridad](docs/safety-manual.md).

## Shell interactiva (`kestrel-sh`) y demostración

La shell muestra mensajes en español en ambas ediciones de esta documentación.
`help [comando]` muestra la tabla de comandos o la ayuda detallada.

| Comando | Función |
|---|---|
| `help [comando]` | Ayuda general o de un comando. |
| `clear` | Limpiar el terminal. |
| `ps` | Estado, hart y ticks acumulados de cada tarea. |
| `ticks` | Leer el temporizador monotónico. |
| `sleep <ms>` | Esperar sin detener otras tareas. |
| `sysinfo` | Información de plataforma, PMP, temporizador y harts. |
| `uptime` | Tiempo transcurrido y carga media de los harts. |
| `mon [segundos]` | Carga por hart y tarea, de 1 a 10 segundos; por defecto 3. |
| `caps [id]` | Inspeccionar los slots de capacidades de una tarea. |
| `pmp [id]` | Inspeccionar las regiones PMP de una tarea. |
| `grant <slot> <task> <rights>` | Delegar derechos atenuados. |
| `fault [mem\|cap\|spin]` | Demostrar una excepción de memoria, un rechazo de capacidad o la preempción. |
| `led on\|off\|toggle\|status\|blink <ms>\|blink off` | Controlar el servidor GPIO y el worker de parpadeo. |
| `i2c scan` | Explorar el bus mediante el servidor I2C. |
| `bootsel` | Solicitar el cargador USB; no está soportado en QEMU. |

Usa ↑/↓ para el historial de ocho comandos, `Tab` para completar, `Ctrl+C`
para cancelar la línea actual y `Ctrl+L` para limpiar conservándola. `Tab`
también completa nombres de comandos después de `help `. `mon` acepta `q` o
`Ctrl+C` para detener la monitorización.

Ejemplo de comandos en una shell QEMU:

```text
SMP hart 0 running task ...
SMP hart 1 running task ...
kestrel> sysinfo
  [arquitectura, plataforma, PMP, temporizador y harts activos]
kestrel> uptime
  [tiempo transcurrido y carga media de los harts]
kestrel> mon 3
  [tres muestras por hart y tarea]
kestrel> fault cap
fault cap: ERR_PERMISSION_DENIED
kestrel> fault mem
  [la tarea aislada de fallo termina por una excepción de acceso PMP]
kestrel> fault spin
fault spin started
kestrel> mon 3
  [muestras por hart y tarea]
kestrel> led blink 250
LED blink started
kestrel> led off
kestrel> i2c scan
I2C scan
ADDRESS
0x3C
0x68
```

Los puntos suspensivos y las líneas entre corchetes describen una salida
variable, no literal; el orden de planificación puede variar. La tarea de
fallo solo puede ejecutarse una vez hasta
reiniciar. El trabajo de cómputo es finito y puede terminar antes de iniciar
la monitorización; el parpadeo usa un worker de baja prioridad y mantiene el
prompt operativo. Los intervalos admitidos son de 50 a 5000 ms.

## Inicio rápido (QEMU y Raspberry Pi Pico 2 / RP2350)

Instala GNU Make, Python 3, QEMU con `qemu-system-riscv64` y Rust mediante
rustup. `rust-toolchain.toml` fija la versión nightly, los componentes y los
targets `riscv64gc-unknown-none-elf` y `riscv32imac-unknown-none-elf`. Kani es
opcional para el uso normal de QEMU; `make audit` requiere Kani 0.68.0 y su toolchain
compatible; consulta la [guía de instalación de Kani](https://model-checking.github.io/kani/install-guide.html).

```sh
make run            # consola QEMU interactiva; Ctrl-A y después X para salir
make test           # pruebas de integración del kernel y la shell
make build-rp2350   # target/kestrel-rp2350.uf2
make audit          # formato, lint, tests, builds, UF2 y Kani
```

Las ejecuciones automatizadas de QEMU deben estar acotadas, por ejemplo con
`timeout 3s make run`. `make audit` escribe `target/audit-report.md` después
de superar todas sus comprobaciones.

Para Pico 2, conecta un adaptador UART con **lógica de 3,3 V** a 115200
baudios, 8N1:

| Pin de Pico 2 / Pico 2 H | Adaptador UART de 3,3 V |
|---|---|
| GP0 / UART0 TX | RXD |
| GP1 / UART0 RX | TXD |
| GND | GND |

Mantén pulsado **BOOTSEL** al conectar la placa por USB y copia
`target/kestrel-rp2350.uf2` al volumen de almacenamiento USB expuesto. El
comando `bootsel` de la shell solicita el cargador ROM en RP2350, pero su
comportamiento físico aún no se ha validado. Para un bus I2C real, GP4 es SDA
y GP5 es SCL; utiliza resistencias pull-up externas adecuadas.

## Estructura del repositorio y licencia

```text
src/                 Kernel, plataformas y servicios U-mode
specs/               Contratos: architecture.md, memory-pmp.md,
                     syscalls.md y traceability.md
docs/                safety-manual.md y los tres diagramas SVG
scripts/             Pruebas de integración, auditoría y herramientas UF2
Makefile             Objetivos de compilación, ejecución y verificación
```

Licencia **MIT OR Apache-2.0**, a tu elección: [MIT](LICENSE-MIT) o
[Apache-2.0](LICENSE-APACHE). Consulta también [LICENSE](LICENSE).
