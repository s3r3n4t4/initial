# Initial

[![Versión](assets/etiquetas/version.svg)](https://github.com/s3r3n4t4/initial/releases/latest)
[![Windows x64](assets/etiquetas/windows.svg)](https://github.com/s3r3n4t4/initial/releases/latest)
[![Licencia MIT](assets/etiquetas/licencia.svg)](LICENSE)

[![Hecha con Rust](assets/etiquetas/rust.svg)](https://www.rust-lang.org/)
[![Sin cuentas ni telemetría](assets/etiquetas/sin-telemetria.svg)](ALCANCE.md#privacidad-y-seguridad)
[![Sin Electron ni .NET](assets/etiquetas/sin-electron.svg)](Cargo.toml)

Abre tus programas en su lugar y ordena tus accesorios en Windows. Todo se queda en tu PC.

[![Descargar Initial para Windows](assets/etiquetas/descargar.svg)](https://github.com/s3r3n4t4/initial/releases/latest/download/Initial.exe)

El botón baja `Initial.exe`, la versión más reciente. Pesa unos 6 MB y no necesita instalador. También puedes [ver todas las versiones](https://github.com/s3r3n4t4/initial/releases).

Hecha con Rust. Es de código abierto, con licencia [MIT](LICENSE).

Soporte: [@salazarparis en X](https://x.com/salazarparis).

## Screenshots

**Programas:** eliges qué programas se abren, en qué monitor, de qué tamaño y cuál va delante.

![Programas: dos monitores dibujados a escala, con Claude y tres ventanas de Chrome numeradas según cuál va delante, y el renglón de la elegida marcado en azul claro](assets/capturas/setup-inicial.png)

**Accesorios:** se usa el primero de la lista que esté conectado. Cada setup guarda sus programas y sus accesorios, y lo eliges arriba del menú.

![Bocinas y audífonos: 13 salidas de audio en orden de prioridad, con los audífonos Arctis Nova Pro Wireless en uso](assets/capturas/bocinas-y-audifonos.png)

**Monitores:** cambias la resolución, la frecuencia y la orientación, y quedan fijadas para que vuelvan igual al despertar la PC.

![Monitores: la fila del Odyssey G80SD abierta, con sus listas de Resolución, Frecuencia y Orientación y el botón para fijarlas](assets/capturas/monitores.png)

## Cómo empezar

1. Descarga `Initial.exe` con el botón de arriba.
2. Muévelo a una carpeta donde se vaya a quedar, por ejemplo Documentos, y ábrelo.
3. Si Windows muestra "Windows protegió su PC", es porque el archivo aún no tiene firma digital. Elige "Más información" y luego "Ejecutar de todas formas".

Para confirmar que es el archivo original, compara su huella SHA-256 con la de `SHA256.txt`, que está en la [versión más reciente](https://github.com/s3r3n4t4/initial/releases/latest).

**¿Ya tienes Initial?** Abre la descarga desde donde quedó: te pregunta si quieres actualizar y conserva tu configuración.

## Requisitos

- Windows 11 o Windows 10, de 64 bits (x64).
- Un driver de video con OpenGL, como el que traen casi todas las PC.
- No necesita permisos de administrador ni instalar nada más.

Está probada en Windows 11. En Windows 10 debería funcionar, pero todavía no la hemos comprobado: si la usas ahí, cuéntanos en [X](https://x.com/salazarparis). No funciona en Windows 7, 8 ni de 32 bits.

## Versiones

### 1.2.0

- **Resolución, frecuencia y orientación:** en Monitores, la fila de cada monitor conectado deja cambiarlas. Al cambiar algo pregunta si se ve bien y, si no respondes en 15 segundos, regresa solo a como estaba.
- **Tu monitor vuelve como lo dejaste:** lo que cambias queda fijado en el setup, e Initial lo vuelve a poner al conectar el monitor, al despertar la PC y al activar el setup. "Fijar como está" guarda lo de ahora sin cambiar nada.
- **Pantalla temporal al despertar:** si la tarjeta de video no reconoce un monitor y pone su pantalla de respaldo ("NV-Failsafe", de NVIDIA), Initial ya no la agrega a tu lista: te avisa y te dice qué hacer.

### 1.1.0

- **Un setup lo cambia todo:** cada setup guarda ahora sus programas y también sus accesorios: el orden de bocinas, micrófonos, monitores, mouse y teclado, sus volúmenes, sus perfiles y el bloqueo de micrófonos. Al activar otro, cambia todo junto. Uno sin programas solo cambia tus accesorios, sin tocar tus ventanas.
- **El setup se elige arriba del menú:** ahí lo activas, le cambias el nombre o lo eliminas. Debajo, "Programas" (antes "Setup inicial") y "Accesorios" muestran lo del setup elegido, así que puedes preparar uno sin activarlo.
- **Cambia de setup desde la bandeja:** con clic derecho en el ícono de Initial.
- **Tu configuración sigue igual:** al actualizar, todos tus setups empiezan con los accesorios que tienes hoy.

### 1.0.0

- **Tú decides qué ventana va delante:** cuando varias se enciman, la número 1 de tu lista queda delante de las demás. Cambia el orden con las flechas o arrastrando. "Usar lo que tengo abierto" también copia el orden.
- **Encuentra rápido lo que elegiste:** al elegir una ventana en el dibujo, su renglón en la lista se marca en azul claro. El dibujo y la lista usan los mismos números.
- **Monitoreo más compacto:** títulos más pequeños y menos espacio vacío.

### 0.5.2

- **Cambia el tamaño de cualquier ventana:** también el de las que abren minimizadas. Es el tamaño que tendrán al restaurarlas.
- **Lo que agregas queda a la vista:** si agregas un programa que está minimizado, se guarda como "Normal". Si quieres que abra minimizado, lo eliges en "Al abrir".
- **Un aviso que se ve más:** su botón "Ir a Configuración" ahora es azul.

### 0.5.1

- **Avisos más claros:** si Setup inicial o Accesorios aún no están activos, un aviso arriba de sus secciones lo dice y te lleva a Configuración para activarlos.

### 0.5.0

- **Un solo menú:** "Setup inicial" y "Accesorios" ahora están en el menú lateral, sin pestañas. Accesorios se abre y se cierra para mostrar sus secciones.
- **Tú decides qué se activa:** Configuración, antes "Ajustes", empieza con dos botones grandes: "Activar setup inicial" y "Activar accesorios".
- **Si algo está apagado, te lo dice:** la sección lo explica y te lleva a donde se enciende.
- **Setup 1, 2 y 3:** así se llaman ahora los acomodos. Los que ya tienen un nombre tuyo lo conservan.
- **Barra de scroll más discreta:** se ve al abrir una página, mientras te mueves o al acercar el mouse a la orilla. Quieta, desaparece.

### 0.4.0

- **Hasta 3 acomodos:** cada uno con su nombre, sus programas y sus lugares. Solo uno está activo, y es el que abre al iniciar la PC.
- **Cambia de acomodo cuando quieras:** Initial te pregunta si cierra lo que tienes abierto o lo deja, y después abre lo nuevo. Los programas que están en los dos acomodos solo se mueven.
- **Tu trabajo está a salvo:** nunca cierra un programa a la fuerza. Si uno te pide guardar, espera tu respuesta.
- **Tres formas de crear uno:** vacío, como copia de otro o con lo que tienes abierto.
- **En 6 idiomas:** español, inglés, portugués, chino, alemán y francés, en Ajustes. Si algo no suena bien en tu idioma, cuéntanos en [X](https://x.com/salazarparis).

### 0.3.3

- **Setup sin scroll de más:** el dibujo de tus monitores ahora ocupa solo el espacio que necesita.
- **Cambiar el tamaño es más fácil:** los cuadrados de la ventana elegida son más grandes y también se toman por fuera.

### 0.3.2

- **Avisos al iniciar la PC:** uno cuando empieza a abrir tus programas y otro cuando ya están en su lugar.
- **Audio nuevo sin sorpresas:** unas bocinas, audífonos o un micrófono nuevos quedan al final de tu lista y no cambian por dónde escuchas o hablas, tampoco en llamadas.
- **Aviso de dispositivo nuevo:** al tocarlo, abre sus opciones.
- **Tu elección se respeta:** si eliges un dispositivo a mano, conectar otros no lo cambia, salvo el que va primero en tu lista.
- **Ícono de Initial en los avisos:** el de advertencia queda solo para lo que debes revisar.

### 0.3.1

- **Cerrar Initial:** nuevo botón en Ajustes para cerrarla por completo.
- **Misma versión:** si abres una descarga de la versión que ya tienes, te lo dice y abre la que ya tenías.

### 0.3.0

Primera versión pública.

**Setup**

- Elige qué programas se abren al iniciar sesión, en qué monitor, dónde y de qué tamaño.
- Acomódalos arrastrándolos sobre un dibujo de tus monitores, o copia las ventanas que tienes abiertas.
- Abre cada programa normal, maximizado o minimizado.
- En Google Chrome, elige con qué cuenta abre cada ventana.

**Accesories**

- Ordena audífonos, bocinas y micrófonos: se usa el que esté conectado y más arriba en tu lista.
- Elige qué monitor es la pantalla principal cuando está conectado.
- Guarda el volumen de cada dispositivo de audio que lo permita, y prueba bocinas y audífonos con un sonido corto.
- Guarda la velocidad y el scroll de cada mouse, y el idioma de cada teclado.
- Bloquea todos los micrófonos con un botón.
- Avisa si aparece un teclado o mouse desconocido, o si cambia un driver.
- Muestra si Windows ofrece un driver más reciente y te lleva a la página oficial del fabricante.

**General**

- Funciona sin cuentas y sin permisos de administrador.
- Para actualizar, abre la versión nueva: reemplaza a la anterior y conserva tu configuración.

## Código

- [LEEME.md](LEEME.md): cómo se usa, qué guarda en tu PC y cómo compilarla.
- [ALCANCE.md](ALCANCE.md): qué hace, sus reglas de privacidad y sus límites.
