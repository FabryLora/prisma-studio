# Prisma Studio · Verificación local

El ejecutable local para Windows x64 se compiló en modo release. Se comprobó que su SHA-256 coincide con el binario de compilación.

`3BC48B23BB8898184F2969F7089FB9E6813D7D5A8FC638195E7F7BE44DAF6E47`

## Migración del estudio y Ajustes

- Pasaron 42 pruebas automáticas, el formateo, Clippy con advertencias como errores y la integración local de WebSocket con GPU. La prueba adicional de catálogos públicos quedó fuera de esta ronda.
- Se compararon los 48 elementos y las dos entradas de audio globales del estudio cifrado con la colección de OBS. Coincidieron las propiedades de fuente, el orden de los elementos, las coordenadas, los bloqueos y la visibilidad. Se verificaron 11 escenas, 20 fuentes distintas, cinco miniaturas y seis colores. El motor abrió la estructura con sustitutos de color para evitar activar dispositivos y enlaces privados.
- Dos receptores RTMP en la interfaz local recibieron H.264 a 1920 × 1080 y 60 fps. El registro muestra una única instancia NVENC de emisión a 6000 kb/s y una instancia separada para el MP4 híbrido a CQP 21. FFprobe confirmó dos pistas AAC estéreo de 48 kHz en el archivo. El motor creó las pistas 1 y 6 para Twitch y el audio de 128 kb/s para Kick. No se emitió hacia las plataformas ni se comprobó el VOD remoto.
- La prueba extendida de libobs con navegador local pasó, incluidas la pausa y la división de archivos. Se mantiene el aviso de callback del navegador mencionado en el README. Se revisaron las vistas de Ajustes en escritorio y en 1024 × 670. [Captura de ejemplo](<docs/capturas/Ajustes.png>).
- Un archivo de video de la colección original no estaba en su ruta. **Ajustes → General → Localizar…** permite asociar el reemplazo a las dos escenas afectadas.

## Envío de chat y video vertical

- Pasaron 39 pruebas automáticas y dos pruebas independientes con el motor gráfico y con catálogos públicos. También pasaron el formateo y Clippy con advertencias como errores.
- Se verificaron las solicitudes de envío de Twitch, Kick y YouTube con servidores locales, incluido un rechazo de entrega. Se comprobaron la selección múltiple, los duplicados y el bloqueo por falta de permisos o de chat activo. No se enviaron mensajes a plataformas reales. El registro de Kick muestra **Write to chat feed** habilitado como permiso solicitable. Todavía hay que autorizarlo en la cuenta.
- Se confirmó la lectura simultánea de Twitch y Kick durante cinco segundos desde la copia instalada. Se probaron mensajes de ejemplo con emblemas y colores. La prueba de medios de solo lectura descargó catálogos globales y por canal, e imágenes de 7TV, BetterTTV, FrankerFaceZ, Kick y Twitch. Se decodificaron 47 cuadros de un emote animado. Los resultados de los catálogos pueden cambiar.
- Con NVENC y x264, dos receptores RTMP locales recibieron el mismo video horizontal y audio, SRT recibió el segmento correspondiente y otro RTMP recibió H.264 a 720 × 1280 con AAC. FFmpeg comprobó el cambio de color de las escenas y, con x264, el cambio de encuadre a bandas en la salida vertical. No se realizó un directo público ni una conexión a TikTok. Se revisó la [interfaz con ambos monitores](<docs/capturas/Vertical.png>).
- Para repetir las pruebas de formatos simultáneos ejecutá `.\prueba-local.ps1 -Vertical` y `.\prueba-local.ps1 -Vertical -Software`.

## Corrección anterior de la conexión del chat

Se reprodujo el fallo de Twitch con la configuración guardada. El servidor rechazó varias órdenes IRC agrupadas en un solo mensaje WebSocket en una prueba anónima. Al separar las órdenes y esperar la bienvenida antes de pedir la entrada al canal, Twitch confirmó la suscripción. Ver [protocolo IRC de Twitch](https://dev.twitch.tv/docs/chat/irc/).

Los diagnósticos de lectura de Twitch y Kick se mantuvieron conectados simultáneamente durante 100 segundos. Se repitió la verificación durante cinco segundos con el ejecutable instalado. Se confirmó la entrada a ambas salas sin enviar mensajes, imprimir su contenido ni iniciar un directo. La entrega de mensajes, el rechazo de credenciales, la respuesta a PING, los reintentos y los borrados se ensayaron con datos simulados. Se revisó la [vista de reconexión a 1024 × 670](<docs/capturas/Chat reconexion.png>).

Pasaron 33 pruebas automáticas, la prueba de integración con GPU por separado, `cargo fmt --check` y Clippy con advertencias tratadas como errores.

## Pruebas de base del 16 de diciembre de 2026

Se usaron libobs 33, FFmpeg, FFprobe y receptores en esta PC. Las pruebas no publicaron en ningún canal ni usaron credenciales de cuentas de emisión.

| Prueba | Resultado observado |
| --- | --- |
| Compilación y calidad | Pasaron Cargo fmt, Clippy con advertencias tratadas como errores y las 29 pruebas automáticas habituales. La prueba restante se ejecutó aparte con el motor gráfico. |
| Cuentas | Se verificaron PKCE con el ejemplo de RFC 7636, la validación de ruta, host y estado en el puerto local, la rotación de tokens y la importación del JSON de escritorio. Un acceso rechazado conservó el destino manual y una vinculación exitosa dejó la salida desactivada. |
| Canales | Servidores HTTP locales simularon el acceso a la clave y edición de Twitch, la búsqueda y actualización de categorías y etiquetas de Kick y la creación privada, asociación RTMPS, actualización y detección de conflictos de YouTube. Se revisaron el [panel de Canales](<docs/capturas/Canales.png>) y los [controles de Multimedia](<docs/capturas/Multimedia.png>) con fuentes de prueba. |
| Multistream | Con NVENC y con x264 se creó un codificador H.264 y uno AAC por ejecución. Ambos receptores RTMP devolvieron hashes SHA-256 idénticos de audio y video. El contenido recibido por el tercer receptor, conectado más tarde por SRT, coincidió con un segmento continuo del RTMP tras normalizar el empaquetado. Un cuarto destino falló sin interrumpir a los demás. |
| Grabación y repetición | Se comprobó el arranque conjunto, la pausa y reanudación, la división de archivos y la parada por temporizador. FFprobe identificó video H.264 a 1280 × 720 y dos pistas AAC en el clip de 4,7 s. Se midió audio en la primera pista. |
| Formatos | FFprobe confirmó AV1 a 720 × 1280 y HEVC a 720 × 720, ambos con AAC. La captura PNG del programa se guardó a 1920 × 1080. |
| Escenas | Se verificaron dos vistas independientes, cambios de programa, escenas anidadas, rechazo de ciclos, importación de una colección de prueba, filtros y persistencia cifrada. |
| Chat | Dos conexiones WebSocket locales se combinaron. Los mensajes repetidos por ID se descartaron al reconectar. Los textos iguales con distintos identificadores se conservaron. Se revisó la [captura con cuatro canales simulados](<docs/capturas/Chat de prueba.png>). |
| Control local | Se rechazó una contraseña incorrecta. Con autenticación válida se verificaron la selección de previa, la transición, la visibilidad de una capa, el volumen y el silencio de una entrada, la grabación, la pausa, la reanudación y el cierre del archivo. |
| Interfaz | Se revisaron la vista múltiple, el modo estudio vertical, los ajustes de video, los temporizadores, el chat y la ventana de control local. La prueba de navegador mostró la página HTML local. |

## Paneles y herramientas nuevas

| Prueba | Resultado observado |
| --- | --- |
| Arrastre de paneles | Los eventos de puntero inyectados en la ventana temporal agruparon Chat con Fuentes y, en otra ejecución, lo colocaron en una división a la izquierda. Se verificó la estructura de paneles resultante. |
| Ventanas nativas | Un arrastre fuera del área principal separó Chat. Se abrió también el mezclador y Windows confirmó las dos ventanas mediante sus identificadores. Después se comprobó el reacomodo en la ventana principal. En otra ejecución se comprobó la ventana nativa de Configuración. |
| Grillas y listas | Se arrastró la escena en programa de la primera a la cuarta posición. Se mantuvieron la selección y la escena emitida. Se probó el cambio de orden de dos fuentes mediante el mismo mecanismo. |
| Persistencia | Se guardaron y recuperaron grupos, proporciones, geometría y una distribución favorita. Un archivo de prueba con un panel duplicado volvió al diseño predeterminado. |
| Panel web | Una página HTTP servida en localhost reaccionó a un clic. Se leyeron los píxeles del panel privado antes y después del cambio de color. Se rechazaron esquemas no admitidos en la validación de direcciones. |
| Automatización y movimiento | Las pruebas verificaron la activación de las reglas, el reinicio de la espera cuando deja de cumplirse la condición, la interpolación de encuadres, la posición final y la persistencia de los puntos A y B, las curvas y la vuelta a A. Con libobs se verificaron el intercambio de previa y programa y el cambio automático al terminar un WAV de medio segundo. |
| Revisión visual | Se revisaron capturas de 1390 × 840 y 1024 × 670, la grilla de escenas, las pestañas, el chat combinado con cuatro servidores locales, los medidores con dos señales de prueba, la vista múltiple y el editor de movimiento. |

## Registro de Google y edición de fuentes

- Google Cloud confirmó el alta de un cliente de escritorio para Prisma Studio, el permiso declarado de YouTube, la API habilitada y un solo usuario de prueba. El ejecutable empaquetado descifró y comprobó el registro local. Se verificaron [la pantalla de conexión](<docs/capturas/YouTube.png>), la separación por proveedor y la conservación del borrador al renovar la autorización con un servidor de prueba. No se completó el consentimiento de acceso al canal.
- En la prueba de [edición del lienzo](<docs/capturas/Lienzo.png>) se inyectó un arrastre de la fuente de texto y se comprobó su alineación con el centro. Las pruebas de geometría verificaron la esquina fija y la restricción de proporciones. El historial de deshacer y rehacer se excluyó de la serialización.
- La prueba gráfica ejecutó lotes WebSocket con y sin detención por error. Se verificaron el bloqueo de elementos, el desfase de audio, la consulta multimedia y el rechazo de una acción multimedia inválida.

## Regresión de pausa y reanudación

Al repetir el ensayo WebSocket se reprodujo un bloqueo de cierre con una pausa extremadamente corta. Prisma ahora agrupa los pedidos de pausa y reanudación recibidos en un intervalo de 200 ms y conserva los recursos durante el cierre de la salida. Pasaron cinco ejecuciones consecutivas con la corrección, cuatro con reanudación inmediata y una con una pausa de 350 ms. FFprobe detectó H.264 y AAC en los cinco archivos resultantes. Para repetir la variante de 350 ms, definí `PRISMA_TEST_LONG_PAUSE=1` al ejecutar la prueba gráfica.

## Límites y pendientes

- Las pruebas de ventanas se hicieron en esta PC. Falta probar el traslado físico entre monitores con escalas distintas y el comportamiento al desconectarlos. Los paneles web se verificaron con una página controlada. Los sitios externos pueden requerir funciones adicionales del navegador.
- Las acciones de automatización y movimiento son implementaciones acotadas. No se certificó compatibilidad con los archivos de configuración ni con todas las acciones de los complementos de referencia.

- Falta verificar una emisión real, la llegada de mensajes de espectadores en directo, las reconexiones tras perder Internet y las sesiones de varias horas. Solo el chat de Kick depende de un conector no oficial. Se confirmó el registro de PrismaStudio en Kick y el ejecutable verificó su cliente cifrado con `--check-client Kick`. Se registró Prisma Studio en Twitch como cliente público y se verificaron los tres clientes locales con `--check-client` para Twitch, Kick y YouTube. Queda pendiente verificar la entrega en cada plataforma con permisos reales.
- No se validaron todos los dispositivos físicos, la cámara virtual en una aplicación receptora, cada filtro o cada combinación de protocolo y códec. Las pruebas de red usaron H.264 y AAC. AV1 y HEVC se comprobaron en grabaciones locales.
- El módulo de navegador registra un aviso de callback de la interfaz de OBS al iniciar. La imagen de prueba fue correcta. Algunos cierres del codificador AAC registraron dos cuadros en cola. No se midió la precisión del último cuadro de audio.
- La aplicación requiere OBS Studio 33 x64 instalado. Sigue pendiente la paridad completa con OBS, incluidos HDR, scripts Lua/Python, complementos de interfaz y eventos, ejecución por cuadro y lotes paralelos de WebSocket.

Consultá la [guía de uso y reproducción de pruebas](README.md) para ver los comandos y los requisitos.
