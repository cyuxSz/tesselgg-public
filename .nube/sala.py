"""Dos TesselGG de verdad en la misma sala: python sala.py <exe> <carpeta>"""
import ctypes as C, ctypes.wintypes as W, json, os, shutil, subprocess, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fotos import u, k, ventana, poner, foto
u.PostMessageW.argtypes = [W.HWND, W.UINT, C.c_size_t, C.c_ssize_t]
exe, dest = sys.argv[1:3]
os.makedirs(dest, exist_ok=True)
aqui = os.path.dirname(os.path.abspath(__file__))

class App:
    def __init__(self, nombre, idioma, tema='oscuro'):
        self.nombre, dir = nombre, os.path.abspath(f'app-{nombre}')
        os.makedirs(dir + '/TesselGG_Data', exist_ok=True)
        self.exe = shutil.copy(exe, dir + '/tesselgg-gpui.exe')
        open(dir + '/tesselgg.portable', 'w').close()
        json.dump({'idioma': idioma}, open(dir + '/TesselGG_Data/ajustes.json', 'w'))
        self.p = subprocess.Popen([self.exe, '--vista=amigos', f'--ambiente=Estandar:{tema}'], cwd=dir)
        self.h = ventana(self.p.pid)
        assert self.h, f'sin ventana {nombre} {self.p.poll()}'
        time.sleep(3)
        self.ph = k.OpenProcess(0x38, False, self.p.pid)
        self.mem = k.VirtualAllocEx(self.ph, None, 64, 0x3000, 4)
        self.lado('normal')
    def lado(self, tam, esc=100):
        w, a = {'normal': (1280, 800), 'chica': (800, 600)}[tam]
        u.SetWindowPos(self.h, None, 0, 0, round(w * esc / 100), round(a * esc / 100), 0x16); time.sleep(1.2)
    def foto(self, que):
        foto(self.h, f'{dest}/{self.nombre}-{que}.png'); print('foto', self.nombre, que, flush=True)
    def arbol(self):
        r = subprocess.run(['powershell', '-NoProfile', '-File', aqui + '/buscar.ps1', '-Proceso', str(self.p.pid)], capture_output=True)
        filas = [f.split('\t') for f in r.stdout.decode('utf-8', 'replace').splitlines() if f.count('\t') == 4]
        return [(list(map(int, f[:4])), f[4]) for f in filas]
    def pulsar(self, *textos):
        fin = time.time() + 20
        while time.time() < fin:
            filas = self.arbol()
            for caja, texto in filas:
                if texto in textos:
                    p = W.POINT(caja[0] + caja[2] // 2, caja[1] + caja[3] // 2)
                    u.ScreenToClient(self.h, C.byref(p))
                    en = (p.y << 16) | (p.x & 0xffff)
                    for m, w in ((0x200, 0), (0x201, 1), (0x202, 0)):
                        u.PostMessageW(self.h, m, w, en); time.sleep(.15)
                    print('pulsado', self.nombre, texto, p.x, p.y, flush=True)
                    time.sleep(.6); return
            time.sleep(.5)
        print('NO ESTA', self.nombre, textos, [t for _, t in filas], flush=True)
    def escribir(self, texto):
        for c in texto.upper():
            u.PostMessageW(self.h, 0x100, ord(c), 1); u.PostMessageW(self.h, 0x101, ord(c), 0xC0000001 - (1 << 32)); time.sleep(.06)
        time.sleep(.4)

apps = []
try:
    ana = App('ana', 'Es'); apps.append(ana)
    print([t for _, t in ana.arbol()], flush=True)
    ana.foto('1-fuera')
    ana.pulsar('Tu nombre en la sala'); ana.escribir('ana')
    ana.pulsar('Código de la sala'); ana.escribir('hola'); ana.pulsar('Entrar'); time.sleep(1); ana.foto('2-codigo-malo')
    ana.lado('chica'); ana.foto('2-chica'); ana.lado('normal')
    ana.pulsar('Abrir una sala'); time.sleep(2); ana.foto('3-sala-sola')
    ana.pulsar('Copiar código'); ana.foto('4-copiado')
    beto = App('beto', 'En', 'claro'); apps.append(beto)
    beto.foto('1-fuera')
    beto.pulsar('Your name in the room'); beto.escribir('beto')
    beto.pulsar('Paste'); beto.foto('2-pegado'); beto.pulsar('Join'); time.sleep(3)
    beto.foto('3-dentro'); ana.foto('5-dos')
    ana.lado('chica'); ana.foto('5-chica'); beto.lado('chica'); beto.foto('3-chica'); beto.lado('normal')
    ana.lado('normal'); ana.pulsar('Cerrar la sala'); time.sleep(2); ana.foto('6-cerrada'); beto.foto('4-cerrada')
finally:
    for a in apps: a.p.kill()
