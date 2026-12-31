# Initial: alcance

Programa local para Windows con dos funciones: cómo arranca la PC y qué accesorios usa.
Antes se llamaba Accesories Gateway.

- **Initial Setup** ("Programas" en el menú): qué programas abren al iniciar sesión, en qué monitor, en qué posición y de qué tamaño.
- **Initial Accesories** ("Accesorios" en el menú, que se abre y se cierra con sus secciones): qué accesorios están conectados, cuál se usa primero y con qué configuración.

Un **setup** junta las dos: sus programas y sus accesorios. Se guardan hasta 3 y siempre hay uno activo. Arriba del menú se elige cuál se ve, y Programas y Accesorios muestran lo de ese; ahí mismo se activa, se le cambia el nombre o se elimina. Activar otro cambia todo a la vez, desde la ventana o con clic derecho en el ícono de la bandeja.

Estado: 0.5.1, publicada. Las reglas de privacidad y seguridad de abajo aplican a las dos.

Idiomas: español, inglés, portugués, chino, alemán y francés, en Configuración. La primera vez usa el de Windows, o inglés si no es uno de ellos. Los textos van dentro del programa; las letras chinas son las de Windows.

## Initial Setup

- "Activar programas", en Configuración, decide si abre los programas al iniciar sesión.
- Dibuja los monitores a escala, como están acomodados en Windows, y ahí se arrastra cada programa.
- Guarda hasta 3 setups, cada uno con su nombre, sus programas con sus lugares y sus accesorios: el orden de prioridad, los volúmenes, los perfiles de mouse y teclado y el bloqueo de micrófonos. El nombre que el usuario le pone a un accesorio, los drivers y el historial son los mismos en todos. Siempre hay uno activo, que es el que abre al iniciar sesión. Se puede ver y editar otro sin activarlo: lo que se cambia ahí se aplica cuando se activa. Uno nuevo empieza vacío, como copia de otro o con lo que está abierto; sus accesorios empiezan como los del activo o los del que copia.
- Al pasar de una versión con accesorios compartidos, cada setup empieza con los accesorios de ese momento.
- Un accesorio nuevo entra al final de la lista en todos los setups, y uno olvidado sale de todos.
- Al activar otro con ventanas abiertas, pregunta primero si las cierra o las deja, y después abre las nuevas. Lo que está en los dos setups no se cierra, solo se mueve. Nunca cierra a la fuerza: si un programa pregunta por algo sin guardar, espera la respuesta, y si se cancela sigue activo el anterior. Initial no se cierra.
- Al activar aplica los accesorios desde ya: quién va primero, el volumen fijado de lo que está conectado y el bloqueo de micrófonos. Lo elegido a mano era del setup anterior y deja de contar.
- Un setup sin programas solo cambia los accesorios: no pregunta por las ventanas ni las toca, y avisa en la bandeja que ya está activo.
- Si el cambio se pide desde la bandeja y hay que preguntar por las ventanas abiertas, la ventana de Initial pasa al frente con la pregunta.
- Se cambia el tamaño desde las orillas. Se pega a bordes, mitades, tercios y otras ventanas.
- Si el programa no permite cambiar su tamaño, solo se elige la posición. Se detecta al ver su ventana por primera vez.
- Cada programa puede abrir normal, maximizado o minimizado. A uno minimizado también se le elige el tamaño, que es el que tendrá al restaurarlo. Uno agregado mientras está minimizado se guarda normal.
- El orden de la lista dice qué ventana va delante: la 1 delante de todas. Se aplica al abrir y al probar, sin quitarle el foco a la que se usa. No cuenta para las minimizadas ni para las que otro programa mantiene siempre encima.
- "Usar lo que tengo abierto" copia las ventanas actuales. "Probar ahora" abre lo que falte y acomoda todo.
- Al iniciar sesión abre los programas, espera su ventana y la acomoda. Vigila cada una hasta 9 segundos, porque algunas se mueven solas al abrir, y después no la vuelve a tocar.
- Al iniciar sesión avisa dos veces: cuando empieza a abrir los programas y cuando todos quedaron en su lugar. Si alguno no pudo, el segundo aviso dice cuál. Solo lo que hay que revisar lleva ícono de advertencia.
- Si un programa ya inicia con Windows (por el registro, la carpeta Inicio o la Tienda), espera su ventana hasta 30 segundos antes de abrirlo.
- Si un monitor no está conectado, sus programas van al principal y el lugar guardado se conserva.
- Si la configuración cambió fuera de la app, al iniciar sesión no abre nada hasta que el usuario lo revise. Si además falta la copia protegida, tampoco lo hace con "Probar ahora".
- Un programa trabado no detiene a los demás: se le espera 5 segundos y se marca como pendiente.

Límites:

- No puede mover programas que corren como administrador. Los abre, y Windows pide permiso.
- En programas con varias ventanas, como Chrome, coloca las ventanas pero no elige su contenido.
- Solo ve las ventanas del escritorio virtual actual, así que tampoco cierra las de otros.
- Un programa que solo queda en la bandeja no tiene ventana que acomodar.

## Initial Accesories, v1

Sistema: Windows. Tecnología: Rust, con interfaz en egui e ícono en la bandeja.

### Dispositivos

| Dispositivo | Conexiones | Qué hará la app |
|---|---|---|
| Audífonos | USB, Bluetooth, 2.4 GHz, jack | Prioridad de salida, volumen inicial y batería si la reporta |
| Bocinas | USB, Bluetooth, 2.4 GHz, jack | Prioridad de salida y volumen inicial |
| Monitores, con o sin audio | HDMI, DisplayPort, USB-C, DVI, VGA | Modelo, conexión, resolución y frecuencia actuales, y prioridad para elegir la pantalla principal |
| Audio del monitor, si tiene | HDMI, DisplayPort, USB-C | Prioridad de salida, y volumen inicial si lo permite |
| Micrófonos | USB, Bluetooth, 2.4 GHz, jack | Prioridad de entrada y nivel inicial |
| Webcam | USB | Detección y prioridad de su micrófono |
| Mouse | USB, Bluetooth, 2.4 GHz | Perfil de velocidad y scroll, y batería si la reporta |
| Teclado | USB, Bluetooth, 2.4 GHz | Perfil de idioma o distribución, y batería si la reporta |

En bocinas y audífonos hay un sonido de prueba de 3.5 segundos (izquierda, derecha y ambos lados). Lo genera la app y suena en esa salida sin cambiar cuál está en uso. Si estaba en silencio y tiene un volumen fijado, usa ese; si no, avisa.

Algunos audífonos, como los Arctis Nova Pro Wireless, no dejan que Windows cambie su volumen: solo se mueve con sus controles. La app lo detecta, lo dice y no ofrece fijarlo.

Al aplicar el volumen fijado de una bocina o audífono también se quita su silencio. Un micrófono en silencio nunca se activa solo.

En todos: si están conectados, versión del driver y si Windows Update ofrece una más reciente.

Unas bocinas, audífonos o un micrófono nuevos quedan al final de su lista: conectarlos no cambia por dónde se escucha ni se habla, tampoco en llamadas. Solo se usan de inmediato si no hay otro conectado. Un aviso lo dice y, al tocarlo, abre ese dispositivo para configurarlo. En las demás listas, lo nuevo nunca toma el primer lugar.

### Conexiones

- USB A y C, directo o por hub/dock
- Bluetooth clásico y LE, incluido LE Audio si el equipo es compatible
- Receptor inalámbrico de 2.4 GHz
- Jack de 3.5 mm
- HDMI, DisplayPort, DVI y VGA

### Comportamiento

- "Activar accesorios", en Configuración, es general: vale para todos los accesorios.
- Salida, micrófono y pantalla principal tienen listas de prioridad separadas.
- Si el usuario cambia de dispositivo a mano, se respeta hasta que lo desconecte o conecte otro que vaya primero en esa lista.
- Al conectar un dock, la app espera a que aparezcan todos sus accesorios antes de decidir.

### Resolución y orientación de los monitores

- La fila de cada monitor conectado muestra su resolución, su frecuencia y su orientación, y deja cambiarlas. Solo ofrece lo que Windows dice que ese monitor acepta.
- Un cambio se ve de inmediato y pregunta si se ve bien: sin respuesta en 15 segundos, regresa solo a como estaba.
- Lo que se cambia queda fijado en el setup, y "Fijar como está" fija lo de ahora sin cambiar nada. Initial lo vuelve a poner al conectar el monitor, al despertar la PC, al iniciar y al activar el setup. "Dejar de fijar" lo suelta. Lo fijado es de cada setup.
- Si con otro cable el monitor no ofrece la misma frecuencia, usa la más cercana de ese tamaño. Si no ofrece ese tamaño, no cambia nada.
- La pantalla de respaldo que pone la tarjeta de video cuando no logra leer los datos de un monitor ("NV-Failsafe", de NVIDIA) no se agrega como monitor: Initial avisa en la bandeja y en Monitores, dice qué hacer, y cuando el monitor de verdad vuelve le pone lo fijado. Initial no puede hacer que la tarjeta lo vuelva a leer.

### Privacidad y seguridad

- Todo el funcionamiento es local.
- La app no abre puertos ni acepta conexiones, ni siquiera con un servidor local.
- Sin cuentas, nube, telemetría ni reportes automáticos de errores.
- Sin código de red propio. También se revisan las dependencias.
- La configuración y los registros se guardan solo en la PC, en la carpeta local del usuario, que las empresas no copian a sus servidores.
- Con una alerta de configuración modificada se usa la última versión propia. Si no hay copia protegida para comparar, no se aplica ni se guarda nada hasta que el usuario la acepte. Lo único que toma de ella es el idioma de los textos, para que el aviso se entienda.
- Si la app falla, anota dónde en `fallas.txt`, solo en la PC.
- Soporte abre en el navegador una publicación en X con la mención ya escrita. La dirección es fija y no lleva datos de la app ni de la PC.
- La app carga las bibliotecas de Windows solo desde la carpeta del sistema, aunque haya otras con el mismo nombre junto al ejecutable.
- No busca, descarga ni instala actualizaciones por su cuenta, y funciona sin permisos de administrador.
- Las versiones se publican en GitHub. El usuario baja el archivo y lo abre: Initial pregunta, cierra la anterior y la reemplaza en su misma carpeta, sin internet y conservando la configuración. Si es la misma versión, lo dice y abre la que ya estaba. Nunca pone una versión más vieja sobre una más nueva, ni reemplaza un archivo que no sea Initial.
- Drivers: por defecto se lee lo que Windows Update ya encontró, sin generar tráfico.
- "Buscar ahora" es opcional y avisa antes: Windows hace la revisión y envía identificadores de hardware a Microsoft.
- La app no descarga ni instala drivers. Lleva al usuario a la página de Windows donde está cada uno.
- Solo se muestran los drivers con una versión mayor que la instalada. Windows a veces vuelve a ofrecer la misma con otra fecha. Si una versión no se puede leer, se muestra en lugar de esconderla.
- También puede abrir la página oficial del fabricante en el navegador. Las direcciones son una lista fija dentro del programa y no llevan datos del equipo.
- El audio Realtek y lo integrado en la PC llevan al fabricante de la PC.

### Monitoreo de accesorios

Activa mientras la app esté abierta, como complemento de Microsoft Defender. Avisa, no bloquea.

- Avisar si aparece un teclado o mouse desconocido, por si es un USB malicioso que se hace pasar por uno.
- Avisar si cambia el driver de un accesorio. Cuando Microsoft renueva uno suyo, solo queda en el historial.
- Mostrar qué programa usa el micrófono o la cámara.
- Detectar cambios ajenos en la configuración de la app.

### Bloqueo de micrófonos

- Un botón en la app y en la bandeja silencia todos los micrófonos a la vez, físicos y virtuales.
- También silencia los que se conecten después, y lo repone si otro programa lo quita.
- Se mantiene al reiniciar y al cerrar la app, hasta que el usuario lo quite. Para silenciar también los que se conecten después, la app tiene que estar abierta; si no inicia con Windows, lo dice y ofrece activarlo. Al desbloquear, los que ya estaban en silencio se quedan así.

### Límites conocidos

- El bloqueo de micrófonos es un silencio de Windows: si otro programa lo quita, puede pasar un instante de audio antes de que se reponga. Un programa que tome el micrófono en modo exclusivo podría evitarlo.

- La copia protegida detecta cambios en el archivo, pero un programa malicioso que ya corra con la misma cuenta de Windows podría falsificarla.
- El perfil del mouse y del teclado se regresa al salir de la app. Si Windows se apaga antes, se queda puesto hasta la próxima vez que se abra y se cierre.
- Cada app elige su cámara; no se puede imponer una prioridad de video para todo el sistema.
- Las apps con un dispositivo de audio fijo ignoran la prioridad.
- Una sola salida y un solo micrófono a la vez: el conectado que esté más arriba en su lista. Se descartó sonar en dos salidas por el eco y el retraso.
- El jack no distingue qué audífono o bocina está conectado.
- Saber si un accesorio de 2.4 GHz está encendido depende de la marca.

### Validado en la PC de desarrollo

- `IPolicyConfig` cambia y regresa el dispositivo predeterminado (probado con el micrófono de llamadas).
- La consulta sin conexión a Windows Update sí devuelve drivers.

### Por probar con accesorios reales

- Conectar y desconectar audífonos, un dock y un teclado nuevo.
- Cambiar la salida de audio y la pantalla principal.
- Cambiar la resolución y girar un monitor desde Initial (se probó cambiar la frecuencia y el regreso automático), y lo fijado al despertar la PC.
- La pantalla de respaldo de NVIDIA: se reconoce por su nombre, pero no se ha podido repetir el fallo para verlo en vivo.
- Cambiar la distribución del teclado, iniciar con Windows y "Buscar ahora".
- Todo lo anterior en una laptop.

## v3

- Monitor de malware general activo todo el tiempo. Por decidir si hace falta: necesitaría permisos elevados y firmas actualizadas desde internet, y Microsoft Defender ya cubre esa parte.

## Después de v1, sin versión asignada

- Brillo, resolución y frecuencia de monitores
- Pantallas inalámbricas
- Controles de juego
- macOS y Linux
