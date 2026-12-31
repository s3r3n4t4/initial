# Initial

Control local de cómo arranca tu PC: qué programas abren y dónde (Setup), y qué accesorios se usan primero (Accesorios).
El alcance y los límites están en [ALCANCE.md](ALCANCE.md).

## Probarla

1. Copia `dist/Initial.exe` a una carpeta fija y ábrelo. No necesita instalación ni permisos de administrador.
2. La primera vez no cambia nada: tu dispositivo actual sigue en uso y tus teclados y mouse actuales se dan por conocidos.
3. Al cerrar la ventana sigue activa en la bandeja. Para cerrarla por completo: Configuración, "Cerrar Initial", o clic derecho en el ícono, Salir.

En otra PC, Windows puede mostrar "Windows protegió su PC", porque el ejecutable no tiene firma digital.
Para confirmar que es el mismo archivo, compara su huella con la de `dist/SHA256.txt`:

```powershell
Get-FileHash .\Initial.exe
```

Si usaste Accesories Gateway, Initial trae tus listas, perfiles e historial la primera vez que abre. Cierra antes la versión anterior desde la bandeja.

## Actualizar

1. Descarga la versión nueva y ábrela desde donde quedó, por ejemplo Descargas.
2. Initial pregunta si quieres actualizar. Si aceptas, cierra la anterior y la reemplaza en su misma carpeta, así que el inicio con Windows sigue funcionando.
3. Tu configuración se conserva. Ya puedes borrar el archivo descargado.

Si abres una descarga de la misma versión que ya tienes, Initial te lo dice y abre la que ya tenías.

La app no revisa sola si hay una versión nueva, porque no se conecta a internet. En Configuración, "Ver versiones" abre la página de descargas en tu navegador.

## Acomodar tus programas

1. En Programas, elige "Usar lo que tengo abierto" o "Agregar programa".
2. Arrastra cada ventana a su lugar y ajusta su tamaño desde las orillas. Con el teclado: flechas para moverla y Supr para quitarla. Si se enciman, la número 1 de la lista va delante: cambia el orden con las flechas de cada fila o arrastrándola.
3. El botón de controles de cada fila abre sus ajustes. En navegadores con varias cuentas, como Chrome, ahí eliges con cuál abre cada ventana. El bote de basura la elimina del setup, sin desinstalar el programa.
4. "Probar ahora" lo aplica sin reiniciar.
5. En Configuración, enciende "Activar programas". También activa "Iniciar con Windows", que hace falta para esto.

Puedes tener hasta 3 setups, y cada uno guarda sus programas y sus accesorios: el orden de cada lista, los volúmenes, los perfiles de mouse y teclado y el bloqueo de micrófonos. Arriba del menú eliges cuál ves, y "Programas" y "Accesorios" muestran lo de ese. Ahí mismo, "Nuevo setup" crea otro, el lápiz le cambia el nombre y "Activar" lo pone en uso; también puedes activarlo con clic derecho en el ícono de la bandeja. Lo que cambies en un setup que no está activo se aplica cuando lo actives.

Al activar un setup, tus accesorios cambian de inmediato. Si tiene programas y hay otras ventanas abiertas, primero pregunta si las cierra o las deja. "Cerrar lo abierto" pide a cada programa que se cierre, como con su botón X, así que guarda antes tu trabajo.

## Idioma

En Configuración, "Idioma". Al instalarla usa el de Windows; si vienes de una versión anterior, sigue en español hasta que lo cambies.

## Los dos interruptores

Son lo primero en Configuración:

- **"Activar programas"**: abre y acomoda tus programas al entrar a tu sesión.
- **"Activar accesorios"**: aplica tu orden, volumen y perfiles. Apagado, la app no cambia nada: el mouse y el teclado regresan a como los tenía Windows, y el audio y la pantalla principal se quedan como están hasta que tú o Windows los cambien.

Si uno no está activo, un aviso arriba de sus secciones lo dice y te lleva a Configuración. Cámaras, Monitoreo y Drivers siguen mostrando su información.

## Resolución y orientación de un monitor

En Monitores, abre la fila de un monitor conectado: ahí están "Resolución", "Frecuencia" y "Orientación". Al cambiar una, la pantalla cambia de inmediato y la app pregunta si se ve bien; si no respondes en 15 segundos, regresa sola a como estaba.

Lo que cambias queda fijado en el setup: Initial lo vuelve a poner al conectar ese monitor, al despertar la PC y al activar el setup. "Fijar como está" fija lo que ya tiene sin cambiar nada, y "Dejar de fijar" lo suelta.

Si al despertar la PC un monitor aparece con poca resolución o girado, puede ser que la tarjeta de video no lo reconoció y puso una pantalla temporal. Initial lo avisa. Apaga y enciende ese monitor, o presiona Windows + Ctrl + Shift + B; cuando vuelva, Initial le pone lo que tenga fijado.

## Dispositivos anteriores

La primera vez que abre, la app agrega a cada lista los accesorios que Windows recuerda y que no están conectados, con la fecha en que los usaste por última vez. Van al final, o antes del audio integrado de una laptop. No agrega los que Windows guarda sin nombre propio, como "HID Keyboard Device".

Al abrir uno que no esté conectado, "Desconectar del OS" lo quita de Windows y de la app, con sus ajustes, después de confirmar. Si es Bluetooth, borra su emparejamiento. Los demás necesitan permiso de administrador, así que la app abre el Administrador de dispositivos para que lo quites ahí.

## Desinstalar

En Configuración, Desinstalar app. Pide confirmación y luego borra la configuración y el historial, quita el inicio con Windows, quita el bloqueo de micrófonos y elimina el ejecutable. Si copiaste el ejecutable a otra carpeta, esa copia no se borra.

## Dónde guarda sus datos

`%LOCALAPPDATA%\Initial`. Las versiones de prueba usaban `%APPDATA%`; la app mueve esos archivos la primera vez que abre.

- `config.json`: tus setups, tu idioma, tus listas y perfiles. De una cuenta de Chrome solo guarda la carpeta de su perfil y su nombre, o su correo si dos se llaman igual.
- `config.seal`: copia cifrada por Windows para tu usuario. Sirve para detectar cambios ajenos.
- `events.json`: historial de avisos.
- `fallas.txt`: solo si la app falló, con el lugar del código donde pasó.
- `programa.txt`: la carpeta donde está la app, para que una versión nueva sepa cuál reemplazar.
- `licencias.txt`: solo si abriste las licencias desde Configuración.
- Archivos `.bak`: copia de uno que no se pudo leer.

La copia cifrada no funciona en otra PC. Si copias la carpeta, la app te avisará y podrás aceptar esa configuración.

## Soporte

En Configuración, "Escribir en X" abre una publicación nueva que menciona a @salazarparis. Es pública: no pongas datos personales. La app no envía nada.

## Compilar

Necesita Rust 1.101 o posterior y, con el destino `x86_64-pc-windows-gnu`, un MinGW-w64 en el `PATH`.

```powershell
cargo test --lib
cargo build --release
cargo run --example revisar
cargo run --example ventanas
```

`revisar` muestra los accesorios que la app detecta, y `ventanas`, los monitores y programas. Ninguno cambia nada.

### Antes de publicar una versión

Sube el número en `Cargo.toml`: sin eso, la versión nueva no reemplaza a la anterior.

1. Si cambió una dependencia, `cargo run --example licencias` actualiza `assets/licencias.txt`. Revisa también los avisos de seguridad en [rustsec.org](https://rustsec.org/advisories/).
2. Compila quitando las rutas de tu PC, que Rust deja dentro del ejecutable:

```powershell
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=pc"; cargo build --release
```

3. Comprueba que tu nombre de usuario no aparezca en el ejecutable y anota su huella en `dist/SHA256.txt`.
4. En https://github.com/s3r3n4t4/initial, crea una versión (Release) con ese número y sube `Initial.exe` y `SHA256.txt`, siempre con esos nombres: el botón de descarga de la portada baja el `Initial.exe` de la más reciente. Agrega también la versión y sus funciones a `README.md`, y cambia el número en `assets/etiquetas/version.svg`, que es la etiqueta de la portada. "Ver versiones", en Configuración, abre la más reciente; la dirección está en `RELEASES`, en `src/win/shell.rs`.

El commit de la versión debe ir firmado, para que GitHub lo muestre como "Verified". Git firma solo si tiene `commit.gpgsign` activo y una llave agregada en GitHub como "Signing Key". Compruébalo antes de subirlo:

```powershell
git log -1 --show-signature
```

## Código

- `src/model.rs`: los datos que comparten las demás partes.
- `src/logic.rs`: decisiones puras, con pruebas.
- `src/makers.rs`: lista fija de páginas de fabricantes, con pruebas.
- `src/crash.rs`: anota las fallas en esta PC.
- `src/browser.rs`: cuentas de los navegadores, con pruebas.
- `src/setup.rs`: geometría de cada setup y a qué programa pertenece cada ventana, con pruebas.
- `src/runner.rs`: abre los programas y los lleva a su lugar.
- `src/engine.rs`: hilo que detecta, aplica y vigila.
- `src/config.rs`: configuración y copia sellada.
- `src/lang/`: los textos en los 6 idiomas. Una prueba falla si falta o sobra alguno.
- `src/win/`: todo el contacto con Windows.
- `src/ui/`: interfaz.

El código de Initial usa la licencia MIT, incluida en `LICENSE`.

La tipografía Geist usa la licencia SIL OFL, incluida en `assets/Geist-OFL.txt`. Las de todo lo demás están en `assets/licencias.txt` y dentro de la app, en Configuración.
