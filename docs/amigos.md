# Jugar con amigos

Hay dos formas, y las dos están en **Amigos**.

| | En la misma red de casa | Por internet |
|---|---|---|
| Qué se comparte | Un código de sala, nuevo cada vez | Un código de amigo, siempre el mismo |
| Sale de tu red | No | Sí, después de pulsar **Conectarme** |
| Cuenta | No | No |

En las dos, quien invita comparte la ventana de su juego. Los demás la ven, la oyen y mandan su control.

En el tablero, con **Streaming cooperativo P2P**, eliges si eres anfitrión o invitado, y **Ir a Amigos** lleva a esta pantalla. El invitado no abre el juego en su equipo.

## Por internet

1. Los dos pulsan **Conectarme**.
2. Uno copia su código de amigo y se lo pasa al otro por donde quiera.
3. El otro lo pega y pulsa **Agregar**. Al primero le llega la solicitud y la acepta.
4. Desde entonces cada uno ve si el otro está conectado. **Invitar** abre una sala y avisa al amigo, que pulsa **Entrar**.

## Qué se sabe de ti

- TesselGG no tiene servidor ni cuentas. Tu código de amigo es una clave que se crea en tu equipo y se guarda en la carpeta de datos, en `amigos`. Quien copie esa carpeta puede hacerse pasar por ti.
- Para encontrarse se usan los servidores públicos de [iroh](https://www.iroh.computer), de otra empresa. Reciben tu clave pública y qué repetidor usas, y ven tu dirección IP al conectarte.
- Si se puede, los equipos se conectan directo. Si el router no lo permite, todo pasa por un repetidor de iroh, cifrado de un equipo al otro. La pantalla dice «camino más lento».
- Tus amigos pueden ver tu dirección IP.
- A quien tiene tu código y no has aceptado no se le dice tu nombre, si juegas ni si lo rechazaste. Sí puede saber que estás conectado.
- **Quitar** corta la conexión por internet con esa persona, también si entró así en tu sala. Si entró con el código de la sala en la misma red, sigue dentro hasta que cierres la sala.

La aplicación se vuelve a conectar sola al abrirse hasta que pulses **Desconectarme**.

## Lo que todavía no hace

- El juego se ve con retraso, y por internet más. Depende de la distancia y de la conexión de quien invita.
- Los repetidores públicos tienen límites de velocidad que decide iroh.
- No hay chat ni voz.
