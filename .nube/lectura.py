"""Capturas para la portada: python lectura.py <exe> <carpeta>"""
import os, sys, json, shutil, subprocess, time, ctypes as C, ctypes.wintypes as W
sys.argv = [sys.argv[0], *sys.argv[1:3]]
exe, dest = sys.argv[1:3]
src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sala.py'), encoding='utf-8').read().split('apps = []')[0]
exec(compile(src, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'sala.py'), 'exec'))
juegos = os.path.abspath('juegos')
for n in ['Faro de Nubes', 'Karts de Corcho', 'Rana y Robot', 'Setas Nocturnas', 'Torre de Naipes', 'Micro Orbital', 'Polar Panic', 'Taller de Golems']:
    os.makedirs(f'{juegos}/{n}', exist_ok=True); shutil.copy(r'C:\Windows\System32\whoami.exe', f'{juegos}/{n}/{n}.exe')
class Una(App):
    def __init__(self, nombre, idioma, vista, tema='oscuro', demo=False):
        self.nombre, dir = nombre, os.path.abspath(f'app-{nombre}')
        os.makedirs(dir + '/TesselGG_Data', exist_ok=True)
        self.exe = shutil.copy(exe, dir + '/tesselgg-gpui.exe'); open(dir + '/tesselgg.portable', 'w').close()
        json.dump({'idioma': idioma, 'local_notice_accepted': True, 'local_folders': [juegos], 'fetch_store_covers': False}, open(dir + '/TesselGG_Data/ajustes.json', 'w'))
        self.p = subprocess.Popen([self.exe, f'--vista={vista}', f'--ambiente=Estandar:{tema}'] + (['--demo'] if demo else []), cwd=dir)
        self.h = ventana(self.p.pid); assert self.h
        time.sleep(4); self.lado('normal')
def corre(nombre, idioma, vista, pasos=(), **k):
    try:
        a = Una(nombre, idioma, vista, **k)
        try:
            a.foto('0')
            if pasos: print([t for _, t in a.arbol()][:80], flush=True)
            for n, t in enumerate(pasos, 1): a.pulsar(*t); time.sleep(1); a.foto(str(n))
        finally: a.p.kill(); a.p.wait()
    except Exception as e: print('FALLA', nombre, e, flush=True)
for i in ('En', 'Es'):
    corre('bib' + i, i, 'biblioteca', [('Rana y Robot',), ('No game', 'Sin juego')])
    corre('sofa' + i, i, 'sofa'); corre('teso' + i, i, 'teso'); corre('amb' + i, i, 'ajustes-ambientes'); corre('mandos' + i, i, 'mandos'); corre('handlers' + i, i, 'handlers')
corre('claro', 'En', 'biblioteca', tema='claro')
for v in ('dividida-adaptada', 'dividida-tomado', 'tablero-mesa-completo-4', 'tablero-bandeja-completo-4'): corre('x' + v, 'En', v)
