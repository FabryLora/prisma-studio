# Prisma Studio

Estudio de transmisión en Rust para Windows x64. La interfaz usa egui y el procesamiento multimedia usa libobs 33 mediante carga dinámica. Compilá con `cargo build --release --locked` y ejecutá `target/release/prisma-studio.exe`. OBS Studio puede estar cerrado.

## Ajustes del estudio

Abrí **⚙ Ajustes** en la barra superior. **Aplicar** guarda sin cerrar, **Aceptar** guarda y cierra, y **Cancelar** descarta los cambios posteriores a la última aplicación. El modal bloquea la edición del área de trabajo principal. Detené las salidas para cambiar el formato.

- **General** resume el programa y permite configurar el inicio de la grabación, el búfer, las portadas de OBS y el intercambio de escenas. Si falta una imagen o un video local, elegí **Localizar…** y después **Aplicar**. La ruta se actualiza en todas las escenas que usan ese archivo.
- **Emisión y chat** permite agregar destinos y asignar formato y audio a cada uno. En **Canales** se gestionan las cuentas y los datos públicos. Usá **Recargar** para sincronizar los datos y la conexión tras cambiar una clave en la plataforma.
- **Salida** configura el codificador de emisión y muestra el consumo estimado por destino. **Grabación** permite compartir ese codificador o elegir uno independiente, definir CQP en NVENC, elegir MP4 híbrido, seleccionar pistas y editar la carpeta y el nombre. La opción de título usa el último título sincronizado de Twitch al iniciar la grabación. Si lo cambiaste fuera de Prisma, usá **Canales → Twitch → Recargar** antes de grabar.
- **Audio** reúne el dispositivo de escucha y las seis pistas AAC. Elegí una para el directo, otra opcional para el VOD de Twitch y una o más para grabar. Volvé a marcar la pista de VOD para desactivarla. La asignación de cada fuente se modifica desde el mezclador.
- **Video** ajusta el lienzo y los FPS. **Vertical** controla el segundo formato. **Atajos** y **Avanzado** reúnen las combinaciones del teclado, el retardo y los reintentos de conexión.

[Ver el modal de grabación con un perfil de ejemplo](<docs/capturas/Ajustes.png>)

## Conectar una cuenta

Abrí **Canales** para vincular Twitch, Kick o YouTube, preparar los datos del directo y elegir qué cuentas se incluyen en la emisión y el chat. La primera vez hace falta un cliente OAuth registrado para la plataforma. La [guía de Canales](CANALES.md) explica el registro y el uso diario. En esta PC ya están instalados los tres clientes para el usuario actual de Windows. Elegí la plataforma en **Canales** y pulsá **Conectar** para autorizar el acceso desde el navegador.

## Cómo acomodar el estudio

- Arrastrá el título punteado de un panel. Al pasar por otro, el área resaltada marca dónde va a quedar. Soltalo cerca de un borde para dividir el espacio o en el centro para agruparlos como pestañas. Arrastrá el divisor para ajustar el tamaño. Un doble clic en el divisor reparte el espacio por igual.
- Arrastrá el encabezado fuera del estudio, hacé doble clic en el título o pulsá **↗** para abrir una ventana de Windows. Podés moverla a otro monitor con la barra del sistema. Usá el encabezado interior para arrastrarla de vuelta al estudio. **↙** o el cierre de Windows vuelven a acoplarla. La **×** del encabezado interior oculta el panel.
- **Paneles** controla los quince paneles. Desde ahí podés volver a mostrar los que ocultaste, reunir las ventanas, bloquear la distribución, guardar una distribución favorita, cargarla o volver a la inicial. Si desconectaste un monitor y te falta un panel, usá **Paneles → Acoplar ventanas sueltas**.
- La aplicación guarda la distribución actual y la favorita en `%LOCALAPPDATA%\Prisma Studio\Paneles.json`. Las notas y direcciones de los paneles web forman parte del estudio cifrado.
- Los diálogos de propiedades de fuente, transición y control WebSocket tienen **Separar ventana** y **Volver al estudio**. Los avisos y las confirmaciones permanecen en la ventana principal.
- En **Escenas**, el ícono junto a la flecha alterna entre miniaturas y lista. La grilla muestra la composición de cada escena. En modo estudio, rojo indica programa y turquesa indica previa. Arrastrá una miniatura o una fila de **Fuentes** para cambiar el orden. Los botones inferiores también permiten moverlas.
- En **Mezclador de audio** hay dos medidores por canal, escala en dB y un control de volumen. El altavoz alterna silencio. Un doble clic en el deslizador vuelve a 0 dB. La nota musical activa la escucha local junto con la salida. Elegí el dispositivo en **Ajustes → Audio**. Pulsá el nombre del canal para abrir sus propiedades.

## Editar el lienzo

En el monitor abrí **Lienzo** para mostrar los tercios y los márgenes del 5 y 10 %, alinear las fuentes con el centro, los bordes y otras fuentes, o bloquear la edición sobre la imagen. Las guías se dibujan en la interfaz y quedan fuera del video codificado. En modo estudio aparecen solo en la previa.

- Arrastrá uno de los ocho puntos de la fuente seleccionada para cambiar su tamaño. Mantené Mayús mientras arrastrás una esquina para conservar la proporción y Ctrl para omitir el ajuste automático.
- Mové la fuente con las flechas de a un píxel o de a diez con Mayús. Usá Ctrl+Z y Ctrl+Y para deshacer y rehacer transformaciones de la fuente seleccionada. El historial conserva hasta cien cambios por fuente durante la sesión. Para usar los atajos cerrá el inspector y salí de los campos de texto.
- Los límites de edición y el ajuste son rectangulares, según el encuadre sin rotación.

![Guías y puntos de tamaño](<docs/capturas/Lienzo.png>)

## Herramientas integradas

Tomé como referencia los recursos destacados en el [catálogo de complementos de OBS](https://obsproject.com/forum/resources/categories/obs-studio-plugins.6/?direction=desc&order=download_count). Esa selección refleja lo que destaca el sitio, sin estimar cuántas personas usan cada complemento. Las siguientes funciones están implementadas en Prisma y no requieren instalar esos complementos.

| Herramienta en Prisma | Uso y referencia |
| --- | --- |
| **Notas de escena** | Elegí la escena y anotá el guion o recordatorios. En **Teleprónter** podés reproducir el guion con desplazamiento automático, variar la velocidad y el tamaño de letra, pausar y volver al principio. Las notas cambian con la escena seleccionada. Quedan fuera de la composición. Referencia [Scene Notes Dock](https://obsproject.com/forum/resources/scene-notes-dock.1398/). |
| **Automatización** | Configurá una regla por escena. Para pasar de Inicio a En vivo al cabo de 30 s de directo, seleccioná Inicio, habilitá el cambio, elegí *Con un directo conectado*, 30 s y En vivo. Activá las reglas de la sesión. La condición debe mantenerse durante el intervalo. También podés usar tiempo en programa, grabación activa o el final de un archivo multimedia visible. Para este último, elegí la fuente por nombre, desactivá el bucle en sus propiedades y usá 0 s para pasar inmediatamente. Admiten corte directo o la transición actual. Al reiniciar quedan desactivadas. Referencia [Advanced Scene Switcher](https://obsproject.com/forum/resources/advanced-scene-switcher.395/). |
| **Movimiento entre encuadres** | En una fuente desbloqueada, abrí **Editar → Transformar**. Acomodala y pulsá *Guardar A*. Cambiá su posición, tamaño o ángulo y pulsá *Guardar B*. Elegí una duración y usá *Mover a A* o *Mover a B*. Podés elegir una curva suave, lineal, de aceleración o de frenado, reproducir A → B al entrar en programa y volver a A. Si la fuente está en programa, el movimiento se ve en el directo. Referencia [Move](https://obsproject.com/forum/resources/move.913/). |
| **Escucha de audio** | En el mezclador podés monitorizar canales individuales en el dispositivo de escucha seleccionado. Referencia [Audio Monitor](https://obsproject.com/forum/resources/audio-monitor.1186/). |
| **Panel web 1 y 2** | Abrí un panel desde **Paneles**, ingresá una dirección HTTPS o HTTP local y pulsá *Abrir panel*. Admite clics, desplazamiento y entrada básica de texto. Para recalcular el tamaño interno, pulsá *Recargar*. Las páginas se abren manualmente y su audio se silencia. Son independientes de las fuentes de navegador de una escena. |

Estas herramientas cubren flujos concretos de los complementos. Quedan pendientes las macros de propósito general, la interpolación automática entre fuentes de escenas distintas y el ruteo de cada canal a un dispositivo de escucha diferente. Los paneles web no garantizan compatibilidad con todos los inicios de sesión, ventanas emergentes ni atajos del navegador. Si capturás un monitor completo, cualquier ventana que se vea en esa pantalla podría aparecer en la captura.

## Primer directo

1. En **Escenas**, elegí la escena que querés emitir. Usá **+** en *Fuentes* para sumar pantalla, ventana, juego, cámara, imagen, multimedia, texto o navegador. También podés arrastrar archivos. Con doble clic abrís las propiedades y los filtros. Elegí el monitor, ventana o dispositivo en la lista de la fuente.
2. En **Mezclador**, revisá si ya tenés micrófono y audio de escritorio antes de agregarlos. Esos dispositivos están disponibles en todas las escenas. Pulsá el nombre de un canal para cambiar el dispositivo, la monitorización, el balance, el desfase y las pistas.
3. Elegí resolución y FPS en **Ajustes → Video**, el codificador y la tasa de bits en **Salida**, y las pistas en **Audio**. Cada destino usa su propia conexión de subida.
4. En **Canales**, vinculá cada cuenta y marcá *Emitir*. Para una conexión manual usá **Destinos**, marcá *Emitir* y cargá el servidor y la clave del panel de creador correspondiente. En Kick el servidor es específico de la cuenta. Para SRT o RIST, usá una URL completa con puerto. Podés agregar varios destinos del mismo servicio con nombres diferentes.
5. Marcá *Leer chat* en los canales que quieras combinar y completá los campos del conector si usás el modo manual. En Destinos guardá y aplicá. Podés probar el chat con la emisión apagada.
6. **Grabar** guarda una copia local. **Transmitir** inicia los destinos habilitados. **Salidas** muestra el estado, la tasa de datos y los cuadros perdidos por conexión. Desde allí podés detener destinos individuales y volver a conectarlos durante un directo.

En **Modo estudio**, seleccioná la próxima escena en **Escenas** y usá *Pasar a programa* o *Corte*. Activá *Intercambiar* para que la escena anterior pase a la previa después del cambio. Desde **Paneles → Multimedia** podés iniciar, pausar, desplazar, reiniciar y detener los archivos de programa y globales. Las ediciones de una escena que ya está en programa afectan al aire. Para reutilizar una cámara en varias composiciones, creá una escena con la cámara y agregala como *Escena existente*.

Con la fuente seleccionada podés moverla, cambiar su tamaño desde el vértice inferior derecho, copiarla con Ctrl+C, pegar una copia con Ctrl+V o quitarla con Supr. El menú **+** permite recuperar la última fuente eliminada. Con Esc o un clic salís del proyector.

## Controles durante el directo

- **Vista múltiple** muestra hasta nueve escenas por página. El borde rojo marca el programa y el verde la previa. Con modo estudio activo, hacé clic en una escena para prepararla y después pasala a programa. Con modo estudio apagado, el clic cambia la escena en el acto.
- **Ajustes → Video** incluye lienzo horizontal 16:9, vertical 9:16 y cuadrado 1:1. Los destinos comparten FPS y códec. Cada destino puede seguir el programa o la salida vertical. Para cambiar de formato, detené las salidas. Revisá el encuadre de las fuentes después del cambio. Para cubrir el lienzo, desbloqueá el fondo y usá *Transformar → Rellenar*. **Archivo → Capturar programa en PNG** usa la resolución de salida.
- Los codificadores disponibles dependen de libobs y del equipo. H.264 es el formato predeterminado. Antes de elegir HEVC o AV1, verificá que todos los destinos lo admitan. Para grabar AV1 elegí MKV o MP4. La imagen es SDR y el audio AAC estéreo. Dentro de cada formato se comparte la misma tasa y el mismo encuadre.
- En **Ajustes → General** podés activar la grabación y el búfer al iniciar un directo. Por defecto las salidas iniciadas de esa forma se detienen al cerrarse la última conexión. Podés mantenerlas con la casilla correspondiente. Las que iniciaste a mano siguen independientes.
- En **Salidas** cada destino y la grabación tienen su propio temporizador de parada. El tiempo sigue avanzando durante las pausas. Los cambios de pausa muy seguidos se agrupan durante 200 ms para que el codificador termine de procesar el cambio anterior. Una conexión que usa retardo puede tardar en cerrarse mientras termina de enviar lo pendiente.
- **Ajustes → Atajos** permite activar combinaciones globales de Ctrl + Alt. Los números del 1 al 9 seleccionan escena. Podés elegir o desactivar las teclas para emitir, grabar, cortar, pasar a programa, alternar el modo estudio, manejar el búfer, guardar un clip, capturar en PNG o silenciar micrófonos y escritorio.

## Programa horizontal y directo vertical

1. Para combinar formatos, dejá el lienzo principal en horizontal. En **Ajustes → Emisión y chat** seleccioná **Programa** o **Vertical 9:16** en cada destino. Si el lienzo principal ya es vertical, todos usan ese programa.
2. Para TikTok, usá **Agregar destino → TikTok**. Ingresá el servidor y la clave de [TikTok LIVE Center](https://livecenter.tiktok.com/activity/obs_onboarding) si tu cuenta tiene acceso a la emisión RTMP. Marcá **Emitir** solo cuando corresponda. TikTok se agrega en vertical.
3. En **Ajustes → Vertical** elegí 720 × 1280 o 1080 × 1920 y la tasa de video. Guardá y aplicá. Cada formato usa un codificador de video para todos sus destinos. La grabación, las repeticiones y la cámara virtual siguen el programa principal.
4. Abrí **Paneles → Monitor vertical**. Se puede acoplar o separar. **Rellenar** recorta los laterales sin estirar. Arrastrá la imagen o mové **Encuadre** para cambiar el centro. **Ajustar** muestra toda la imagen con bandas. Estos cambios afectan al directo vertical de inmediato. Las guías solo aparecen en el monitor.

[Ver los dos monitores y el chat de prueba](<docs/capturas/Vertical.png>)

## Chat combinado

Con una cuenta vinculada, marcá **Leer chat**. Para escribir, usá **Canales → Habilitar envío** una vez por cuenta de Twitch y Kick, antes de iniciar el directo. En YouTube seleccioná un evento con chat activo. En el panel de chat, pulsá **Escribir mensaje**, marcá los logos de destino en la fila **Enviar a** y usá **Enter** o **Enviar**. La fila superior solo filtra lo que leés. Ningún destinatario queda seleccionado al abrir el proyecto. Revisá la confirmación de cada plataforma antes de repetir un envío. El límite es de 500 caracteres, o 200 cuando incluís YouTube.

El botón de la carita permite buscar e insertar códigos de emotes en el borrador. El menú de tres puntos controla la vista compacta, la hora, los emblemas, la animación y los catálogos externos. Los logos de plataforma provienen de [Simple Icons](https://github.com/simple-icons/simple-icons). Pasá el puntero por el logo para ver el destino. Cuando existen imágenes disponibles se muestran los emblemas de Twitch y los de suscripción de Kick. Los roles de YouTube y los emblemas sin imagen tienen símbolos locales. Los códigos de terceros se envían como texto y cada espectador necesita un cliente compatible para verlos como imágenes.

Prisma consulta los catálogos globales de [7TV](https://7tv.app/api/docs), [BetterTTV](https://betterttv.com/) y [FrankerFaceZ](https://www.frankerfacez.com/) y los de canal disponibles en Twitch. En Kick también consulta 7TV si conoce el ID del usuario. Para buscar los catálogos externos utiliza identificadores públicos de canal. Los emotes y emblemas se descargan en segundo plano con una caché en memoria. Los tokens de cuenta se usan únicamente en los servicios oficiales correspondientes.

### Conexión manual de lectura

Con una cuenta vinculada, Prisma usa la sesión de Twitch o YouTube y el nombre del canal de Kick. La tabla detalla los campos del modo manual.

| Servicio | Datos |
| --- | --- |
| Twitch | Nombre del canal y, opcionalmente, token OAuth de ese usuario con permiso de lectura. Si dejás el token vacío, usa lectura anónima. |
| YouTube | URL o ID del video en vivo y clave de YouTube Data API v3. El chat debe estar activo. |
| Kick | Nombre del canal o ID de sala. Usa un conector público no oficial de Pusher. Admite configurar su clave pública si cambia. |
| Facebook | ID numérico del video en directo y token de página con acceso a los comentarios. |
| Otros servicios | Puente WebSocket que envíe mensajes JSON con el formato `{"author":"Ana","text":"Hola"}`. |

La lista conserva los últimos 500 mensajes por orden de llegada. Filtrá por destino o buscá por autor o texto. El menú de tres puntos permite limpiar mensajes o reconectar. Se conserva el historial del mismo canal y se descartan duplicados por ID dentro de los últimos 2048 identificadores por conexión. Si usás un puente, podés incluir un campo `id` estable por mensaje. Sin identificador se conserva cada llegada. Cambiar un canal deja conectados los demás.

Cada mensaje muestra la hora local de llegada. Con clic derecho podés copiarlo o ver los mensajes de ese autor. Escribí `@nombre` para buscar un autor exacto y usá la cruz para quitar el filtro.

Si se corta Twitch, el panel muestra el motivo y reintenta a los 2, 4, 8, 16 y luego cada 30 segundos. Pulsá **Ahora** para adelantar el reintento de ese canal. Un rechazo de acceso requiere renovar la sesión en **Canales** o corregir el token manual. Los avisos de moderación de Twitch retiran del panel los mensajes borrados durante la conexión.

El chat depende de las credenciales, permisos y disponibilidad de cada servicio. Los destinos manuales, Facebook y los puentes solo admiten lectura. El puente WebSocket es una opción para servicios sin conector directo.

## Control local opcional

En **Archivo → Control local · WebSocket** iniciá el servidor y copiá la contraseña de sesión al cliente de confianza. Escucha únicamente en `127.0.0.1`, por defecto en el puerto 4455. Elegí otro puerto si ya está ocupado. Cada inicio genera otra contraseña. Cerrar la ventana de configuración deja activo el servidor hasta pulsar *Detener servidor* o salir de Prisma. Un cliente autorizado puede iniciar una emisión.

El servidor implementa un subconjunto del [protocolo JSON de OBS WebSocket v5](https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md). `GetVersion` devuelve la lista de solicitudes admitidas. Incluye escenas, previa, transiciones del modo estudio, visibilidad de elementos, silencio, volumen y control de salidas. Ante nombres repetidos usá los identificadores de `GetSceneList` y `GetInputList`. `GetStreamStatus` informa las estadísticas del primer destino activo. `StopRecord` devuelve la ruta del primer segmento si se dividió el archivo. Se admiten lotes en serie (operaciones 8 y 9) con hasta 32 solicitudes, ejecución inmediata y detención opcional al primer fallo mediante `haltOnFailure`. No hay reversión automática de los pasos previos. También podés bloquear elementos, ajustar balance y desfase de audio, consultar la duración de un medio y reproducirlo, pausarlo, reiniciarlo, detenerlo o mover su cursor. Los clientes que necesitan eventos, lotes en paralelo o por cuadro y MessagePack requieren funciones adicionales.

## Archivos

- El guardado automático usa `%LOCALAPPDATA%\Prisma Studio\Estudio.prisma`. Los archivos de estudio y de perfil usan DPAPI de Windows y se abren con el mismo usuario de Windows. Los medios se referencian por ruta.
- **Archivo** permite guardar y abrir estudios, cambiar perfiles, agregar escenas desde un JSON de OBS y remultiplexar a MP4 mediante FFmpeg. Al reemplazar el estudio, se crea una copia en `%LOCALAPPDATA%\Prisma Studio\Copias`.
- Las grabaciones y clips van a `%USERPROFILE%\Videos\Prisma` de forma predeterminada. En *Salidas* podés dividir la grabación y pausarla cuando sea la única salida codificada.
- La importación de OBS recupera escenas, fuentes compatibles, filtros, recorte y transformaciones aproximadas. Revisá grupos, dispositivos, complementos específicos y posiciones después de importar.

### Volver a importar el perfil activo de OBS

Para recuperar un estudio anterior usá **Archivo → Abrir estudio…** y elegí la copia cifrada en **Copias**. Para sumar escenas a la colección existente usá la opción de importar JSON en Archivo.

La migración completa se preparó para este perfil de salida avanzada estándar, lienzo y salida 16:9 del mismo tamaño, Twitch automático y destinos de Aitum que ya coincidan con las cuentas conectadas. Con Prisma cerrado, el ejecutable acepta `--preview-obs` para comprobar compatibilidad. **`--migrate-obs` reemplaza la colección activa** tras guardar una copia y verificar la lectura de la nueva versión cifrada. `--verify-obs` revisa el estudio guardado y prueba las referencias compartidas sustituyendo las capturas por imágenes de color. Los comandos se ejecutan con el usuario de Windows que guardó el estudio.

Se conservan las cuentas de Prisma. Las miniaturas se incrustan en el estudio y los archivos multimedia mantienen sus rutas. Las fuentes con el mismo UUID comparten dispositivo, mezcla y filtros entre escenas. El encuadre y la visibilidad son propios de cada aparición. La escena vacía de Aitum se conserva en la colección principal. La salida vertical de Prisma usa un encuadre del programa. Los scripts, los paneles y las ventanas específicas de OBS no se ejecutan en Prisma.

## Desarrollo y verificación

Requiere Rust estable para Windows MSVC, las herramientas de compilación de Visual Studio y OBS Studio 33 x64 con sus módulos nativos. Busca OBS en `C:\Program Files\obs-studio` o en la variable `PRISMA_OBS`. Copia junto al ejecutable los auxiliares de detección de hardware y de grabación de la instalación local. Para volver a generar el ejecutable, usá `cargo build --release --locked` y copiá `target\release\prisma-studio.exe` a la carpeta de la aplicación.

- `cargo test --release --locked` verifica OAuth y las solicitudes de los tres servicios con datos simulados en localhost, además de perfiles, atajos, importación, combinación y reconexión de chats locales y rechazo de una contraseña incorrecta.
- `cargo test --release --locked remote_studio -- --ignored --test-threads=1` ejecuta por separado la integración local de WebSocket con el motor y la GPU, el intercambio de escenas en modo estudio y la transición al final de un audio. Usa una carpeta temporal y no inicia una emisión.
- `cargo run --release -- --smoke --extended --formats --browser --web` verifica el motor, dos pistas, pausa, división, temporizador, captura Full HD, cambios de formato con los codificadores disponibles, escenas anidadas, repetición, navegador y persistencia en `%TEMP%\prisma-test`.
- `./prueba-local.ps1` necesita FFmpeg y FFprobe en PATH. Prueba dos receptores RTMP en loopback, un destino que falla y un receptor SRT que se agrega durante la emisión. Compara hashes de video y audio de los dos RTMP, comprueba el tramo de video H.264 y audio AAC de SRT y cuenta las instancias de codificadores creadas. Agregá `-Software` para usar x264. Los puertos locales de prueba son 29471 a 29474.
- `cargo run --release -- --ui-test` inicia una configuración temporal y captura la ventana en `%TEMP%\prisma-ui-test\interfaz.png`.

Las pruebas de arrastre se ejecutan por separado con `--ui-test` y una opción entre `--drag`, `--split`, `--float`, `--scene-drag` y `--layer-drag`. `--tool` comprueba la ventana de configuración. `--channels` usa el tono generado por `prueba-local.ps1` en dos entradas de prueba.

La prueba `prueba-local.ps1 -Vertical` inicia receptores locales para comparar el multistream con la salida vertical. La opción `--ui-test --dual-ui --chat` muestra el monitor vertical y mensajes simulados. La prueba `cargo test --release --locked public_chat_media -- --ignored` consulta catálogos y CDN públicos.

Sumá `--chat --studio` a `--ui-test` para revisar la interfaz con cuatro puentes de chat locales y mensajes de prueba. Usá `--ui-test --chat-drop --small` para simular un corte con otro canal activo. Para revisar el lienzo usá `--lienzo` o `--canvas-drag`. Para revisar los paneles nuevos, usá `--youtube`, `--canales --studio --channels`, `--cuentas` o `--media --channels`. Otras vistas disponibles son `--grid --studio`, `--video`, `--timers --mix`, `--remote` y `--portrait --studio`. En esas variantes el nombre de la imagen corresponde a la primera opción adicional.

## Alcance

Prisma necesita la instalación de OBS Studio 33 x64 y sus módulos. La interfaz, el control de salidas y el chat están escritos en Rust. El motor de composición y codificación es libobs. Esta versión todavía no cubre todas las funciones de OBS. Siguen pendientes, entre otras, la integración completa de complementos de interfaz, las automatizaciones Lua/Python, el soporte HDR y la compatibilidad total de WebSocket. El módulo de navegador puede registrar un aviso de callback de la interfaz de OBS al iniciar. La prueba de HTML local verifica la imagen independientemente de ese aviso.
