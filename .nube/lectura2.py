"""Capturas para la portada: python lectura2.py <exe> <carpeta>"""
import os, sys, json, shutil, subprocess, time, ctypes as C, ctypes.wintypes as W
exe, dest = sys.argv[1:3]
aqui = os.path.dirname(os.path.abspath(__file__))
exec(compile(open(aqui + '/sala.py', encoding='utf-8').read().split('apps = []')[0], aqui + '/sala.py', 'exec'))
NOMBRES = {'Es': ['Faro de Nubes', 'Karts de Corcho', 'Micro Orbital', 'Polar Panic', 'Rana y Robot', 'Setas Nocturnas', 'Taller de Golems', 'Torre de Naipes'],
    'En': ['Cloud Lighthouse', 'Cork Karts', 'Frog and Robot', 'Moss Kingdom', 'Tiny Orbit', 'Tower of Cards', 'Vine Valley', 'Whale Post']}
juegos = {i: os.path.abspath('juegos-' + i) for i in NOMBRES}
for i, ns in NOMBRES.items():
    for n in ns:
        d = f'{juegos[i]}/{n}'
        os.makedirs(d, exist_ok=True); shutil.copy(r'C:\Windows\System32\whoami.exe', f'{d}/{n}.exe')
    d = f'{juegos[i]}/{ns[1]}'
    for s in ('bin', 'config'): os.makedirs(f'{d}/{s}', exist_ok=True)
    shutil.copy(r'C:\Windows\System32\whoami.exe', d + '/bin/juego.exe')
    open(d + '/config/video.ini', 'w', newline='').write('[Video]\nPantallaCompleta=1\n'); open(d + '/config/red.cfg', 'w', newline='').write('max_jugadores 1\n')
class Una(App):
    def __init__(self, nombre, idioma, vista, tema='oscuro', ajustes={}, alto=800):
        self.nombre, dir = nombre, os.path.abspath(f'app-{nombre}')
        os.makedirs(dir + '/TesselGG_Data/handlers', exist_ok=True)
        ej = open('crates/tessel-handlers/ejemplos/configuracion-local.toml', encoding='utf-8').read()
        id = [l.split('=')[1].strip().strip('"') for l in ej.splitlines() if l.replace(' ', '').startswith('id=')][0]
        open(f'{dir}/TesselGG_Data/handlers/{id}.toml', 'w', encoding='utf-8', newline='').write(ej)
        self.exe = shutil.copy(exe, dir + '/tesselgg-gpui.exe'); open(dir + '/tesselgg.portable', 'w').close()
        json.dump({'idioma': idioma, 'local_notice_accepted': True, 'local_folders': [juegos[idioma]], 'fetch_store_covers': False, **ajustes}, open(dir + '/TesselGG_Data/ajustes.json', 'w'))
        self.p = subprocess.Popen([self.exe, f'--vista={vista}', f'--ambiente=Estandar:{tema}'], cwd=dir)
        self.h = ventana(self.p.pid); assert self.h
        time.sleep(4); u.SetWindowPos(self.h, None, 0, 0, 1280, alto, 0x16); time.sleep(1.2)
    def clic(self, x, y):
        en = (y << 16) | x
        for m, w in ((0x200, 0), (0x201, 1), (0x202, 0)): u.PostMessageW(self.h, m, w, en); time.sleep(.15)
        time.sleep(1.5)
    def texto(self, trozo, cual=0):
        for _ in range(8):
            filas = [(c, t) for c, t in self.arbol() if trozo.lower() in t.lower()]
            if len(filas) > cual: break
            time.sleep(1)
        if len(filas) <= cual: print('NO ESTA', self.nombre, trozo, flush=True); return
        c, t = filas[cual]; p = W.POINT(c[0] + c[2] // 2, c[1] + c[3] // 2); u.ScreenToClient(self.h, C.byref(p))
        print('pulsado', self.nombre, t, p.x, p.y, flush=True); self.clic(p.x, p.y)
def corre(nombre, idioma, vista, pasos=(), **k):
    try:
        a = Una(nombre, idioma, vista, **k)
        try:
            a.foto('0')
            for n, t in enumerate(pasos, 1):
                a.clic(*t) if isinstance(t[0], int) else a.texto(*t)
                a.foto(str(n)); print('ARBOL', nombre, n, [(c[0]-319,c[1]-104,t) for c,t in a.arbol()][6:], flush=True)
        finally: a.p.kill(); a.p.wait()
    except Exception as e: print('FALLA', nombre, repr(e), flush=True)
exec(open(aqui + '/guion.py', encoding='utf-8').read())
