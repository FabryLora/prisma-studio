# Canales de Prisma Studio

El botón **Canales** abre un panel que podés arrastrar a otra columna o pantalla. Arriba elegís el destino. Para emitir a dos cuentas de la misma plataforma, agregá otro destino desde **Destinos → Agregar destino**, guardá y vinculá cada uno por separado.

![Canales con una cuenta de demostración](<docs/capturas/Canales.png>)

## Estado en esta PC

**YouTube está registrado.** Abrí **Canales → YouTube → Conectar con YouTube** y completá el consentimiento en el navegador. En esta PC el cliente ya se instaló bajo tu usuario de Windows. El proyecto de Google se mantiene en modo de prueba con una sola cuenta habilitada. La [autorización de prueba de Google](https://support.google.com/cloud/answer/15549945?hl=es-419) dura siete días. Podés usar **Renovar** con la misma cuenta para conservar el borrador.

![Inicio de sesión disponible en YouTube](<docs/capturas/YouTube.png>)

La pantalla de Google muestra el permiso amplio de YouTube para ver, editar y borrar contenido. Prisma lo solicita para gestionar directos y editar metadatos. El código de esta versión no incluye una acción para borrar videos de YouTube. Registrar la aplicación no le concede acceso a tu canal. El acceso se concede cuando lo autorizás en el navegador.

**Kick está registrado como PrismaStudio.** Abrí **Canales → Kick → Conectar con Kick** para autorizarlo en tu navegador. El cliente está instalado y cifrado con DPAPI para el usuario actual de Windows. Si el estudio estaba abierto cuando se instaló el cliente, reinicialo. La consola de Kick exige la lectura de datos del usuario, incluido el correo electrónico. También quedaron habilitadas la lectura de la clave de emisión y la consulta y edición del canal. El registro también puede solicitar escritura de chat. El permiso debe autorizarse por separado en **Canales**. No se habilitaron webhooks ni moderación.

**Twitch está registrado como Prisma Studio.** El cliente público ya está instalado para tu usuario de Windows. Abrí **Canales → Twitch → Conectar con Twitch** y autorizá el acceso en el navegador.

![Inicio de sesión disponible en Twitch](<docs/capturas/Twitch.png>)

## Configuración inicial en otra instalación

Las credenciales de desarrollador se guardan por usuario de Windows. El ejecutable no las contiene. Cuando falte un cliente, registrá una aplicación en la plataforma que vayas a usar. Abrí **Canales → Aplicación OAuth** para ver los campos y el enlace a cada consola. Las credenciales de desarrollador identifican a Prisma. Tu contraseña de usuario solo se escribe en el sitio oficial de la plataforma.

### Twitch

1. Abrí la [consola de Twitch](https://dev.twitch.tv/console/apps) y registrá un cliente de tipo **Public**.
2. Agregá exactamente `http://localhost:43781/oauth/twitch` como URL de redirección. Usá el botón **Copiar URL** en Prisma.
3. Pegá el **Client ID** y pulsá **Conectar con Twitch**. El [flujo de Twitch con PKCE](https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/) abre el navegador para autorizar la lectura de la clave, la gestión del directo y la lectura del chat. Prisma solicita los permisos `channel:read:stream_key`, `channel:manage:broadcast` y `chat:read`.

Podés editar título, categoría, idioma de dos letras y hasta diez etiquetas. La búsqueda devuelve categorías de Twitch. La sesión se comprueba al abrir y periódicamente según la [guía de validación](https://dev.twitch.tv/docs/authentication/validate-tokens/).

### Kick

1. Creá una aplicación desde la [configuración de desarrollador](https://kick.com/settings/developer) con la redirección `http://localhost:43782/oauth/kick`.
2. Ingresá **Client ID** y **Client secret** de tu aplicación personal. Pulsá **Conectar con Kick** y autorizá `channel:read`, `channel:write` y `streamkey:read`. Consultá el [flujo oficial de acceso](https://docs.kick.com/getting-started/generating-tokens-oauth2-flow).
3. Prisma solicita el servidor y la clave específicos de la cuenta. Podés editar el título, la categoría y las etiquetas mediante la [API de canales](https://docs.kick.com/apis/channels). Si faltan datos de emisión, revisá los permisos y pulsá **Recargar**.

La lectura del chat de Kick sigue usando el conector público de Pusher. Se usa el nombre del canal. El token de la API de Kick queda fuera de ese conector. Para publicar un cliente distribuido, gestioná el secreto de Kick en un servicio propio de autorización y evitá incluirlo en el ejecutable.

### YouTube

1. Creá un proyecto en Google Cloud y habilitá [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com). Configurá el consentimiento y agregá tu cuenta como usuario de prueba si corresponde.
2. En [Clientes](https://console.cloud.google.com/auth/clients), creá una aplicación de **Escritorio**. Descargá el JSON y usá **Importar JSON de Google** en Prisma. El [flujo de escritorio de Google](https://developers.google.com/identity/protocols/oauth2/native-app) emplea un puerto libre en `127.0.0.1` y solicita `https://www.googleapis.com/auth/youtube.force-ssl`.
3. Pulsá **Conectar con YouTube** y elegí el canal. Seleccioná un directo activo o próximo, o bien abrí **Nuevo directo privado**. **Crear en YouTube** genera un evento privado programado para dentro de unos cinco minutos, sin inicio ni cierre automáticos. Esa acción crea el evento en tu cuenta.
4. Si el evento todavía no tiene una entrada, **Crear y asociar entrada RTMPS** crea una entrada de video y la vincula al evento. Si falla una creación, comprobá el resultado en [YouTube Studio](https://studio.youtube.com/) antes de repetirla. Verificá allí la audiencia, la visibilidad y la hora, y controlá el inicio y el fin del directo. Los eventos existentes conservan su configuración de inicio automático.
5. En Prisma podés modificar título, categoría, descripción y etiquetas. Se muestran las categorías asignables de Argentina. Si otra persona cambió el video, guardá aparte tu texto, descartá el borrador y recargá los datos antes de volver a editar. El chat requiere un evento con chat activo.

La lista incluye hasta 50 eventos por estado. Podés consultar las operaciones de [creación del directo](https://developers.google.com/youtube/v3/live/docs/liveBroadcasts/insert), [asociación de entrada](https://developers.google.com/youtube/v3/live/docs/liveBroadcasts/bind) y [actualización del video](https://developers.google.com/youtube/v3/docs/videos/update).

## Uso diario

- **Emitir** incluye esa cuenta en la próxima transmisión. **Leer chat** la agrega al chat combinado. Vincular una cuenta o elegir otro evento deja la salida desmarcada. **Transmitir** inicia los destinos marcados con un codificador de video por formato.
- El borrador de cada canal se guarda localmente. Buscá la categoría y elegí un resultado. Con varias cuentas vinculadas, **Copiar título a otro borrador** reemplaza el título del borrador elegido. Revisá cada canal y pulsá **Aplicar** para enviar sus cambios. **Descartar** recupera los últimos datos leídos o enviados.
- Podés editar los datos del directo durante la emisión. Para cambiar la conexión, recargar la clave, elegir otro evento o desvincular, detené la salida de esa cuenta. **Recargar** requiere aplicar o descartar los cambios pendientes.
- Si preferís un destino manual, usá **Destinos**. Al desvincular se recupera la configuración manual anterior, con emisión y chat desmarcados. Facebook, RTMP personalizado, SRT y RIST conservan su configuración manual.

## Sesiones y privacidad

La ventana de autorización espera hasta cuatro minutos. El receptor HTTP solo escucha en esta PC y verifica la ruta y un valor aleatorio de sesión. La app renueva los tokens en segundo plano cuando dispone de permiso. Si el acceso vence, pulsá **Renovar** y elegí la misma cuenta. Desvinculá solamente si querés quitar la sesión local o usar otra identidad.

El estudio, las copias y los perfiles guardan los datos de acceso cifrados con DPAPI para el usuario de Windows. Tratá esos archivos y el JSON de Google como privados. **Desvincular** borra la sesión y el borrador de ese destino en el estudio actual. Conserva la configuración del cliente OAuth y las copias anteriores. Revocá el acceso desde la plataforma para invalidar las sesiones anteriores.

Para instalar el cliente en todos los perfiles del usuario actual, ejecutá `& '.\Prisma Studio\Prisma Studio.exe' --install-client YouTube` desde PowerShell en el directorio del proyecto. También se admite Twitch o Kick como argumento. Ingresá los datos en la ventana protegida. No pases secretos por línea de comandos. Reiniciá el estudio para que detecte la configuración. `--check-client` en lugar de `--install-client` valida el registro local. Los archivos cifrados se guardan en `%LOCALAPPDATA%\Prisma Studio\OAuth`.

Como alternativa al alta en pantalla, Prisma lee `PRISMA_TWITCH_CLIENT_ID`, `PRISMA_KICK_CLIENT_ID`, `PRISMA_KICK_CLIENT_SECRET`, `PRISMA_YOUTUBE_CLIENT_ID` y `PRISMA_YOUTUBE_CLIENT_SECRET` cuando los campos del cliente están incompletos. La configuración usada se guarda en el estudio cifrado al vincular.

## Enviar a tus canales

- En **Canales** marcá **Leer chat** y luego **Habilitar envío** en cada cuenta de Twitch o Kick. Autorizá en el navegador con la misma cuenta antes de salir al aire. [Twitch](https://dev.twitch.tv/docs/api/reference/chat) solicita `user:write:chat` y [Kick](https://docs.kick.com/apis/chat) solicita `chat:write`. Si registrás otro cliente en Kick, habilitá **Write to chat feed** en su consola. El registro de PrismaStudio en esta PC ya lo tiene.
- [YouTube](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/insert) usa el permiso que ya solicita Prisma y el identificador del chat activo. Elegí tu evento primero.
- Los logos superiores filtran mensajes. Para enviar seleccioná explícitamente los logos inferiores dentro de **Escribir mensaje**. El envío queda bloqueado si uno de los destinos marcados se desconecta. Se omiten destinos duplicados para la misma sala y cuenta. Ante una respuesta incierta nunca se reenvía automáticamente.

## Diagnóstico del chat

Desde PowerShell en la carpeta del proyecto, ejecutá `& '.\Prisma Studio\Prisma Studio.exe' --check-chat Twitch` o usá `Kick` como último argumento. Se comprueba la entrada a las salas que tienen **Leer chat** activado en el estudio guardado. La prueba dura cinco segundos desde la confirmación. Agregá `--extended` para observar la conexión durante 100 segundos. El diagnóstico solo lee la configuración, sin renovar tokens, iniciar emisiones ni imprimir mensajes o claves.

## Qué se verificó

Las solicitudes de las tres plataformas se probaron con servidores locales y cuentas simuladas. Se verificó la carga de los tres clientes instalados y la conexión simultánea a las salas reales de Twitch y Kick en modo lectura. No se inició ninguna emisión. Consultá el [informe de pruebas](PRUEBAS.md).
