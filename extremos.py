"""Primer arranque, biblioteca vacia, miles de juegos inventados y nombres largos: fotos, memoria y procesador."""
import ctypes as C, ctypes.wintypes as W, json, os, pathlib, shutil, subprocess, sys, time
from PIL import ImageGrab
u, k = C.WinDLL("user32"), C.WinDLL("kernel32")
u.SetProcessDPIAware()
k.OpenProcess.restype = W.HANDLE
k.GetProcessTimes.argtypes = [W.HANDLE] + [C.POINTER(W.FILETIME)] * 4
u.MoveWindow.argtypes = [W.HWND, C.c_int, C.c_int, C.c_int, C.c_int, W.BOOL]
u.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
CSC = r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
app = pathlib.Path(sys.argv[1])
fotos = pathlib.Path("fotos"); fotos.mkdir(exist_ok=True)
base = pathlib.Path("prueba").resolve(); base.mkdir()
(base / "v.cs").write_text("static class V { static void Main() {} }")
subprocess.run([CSC, "/nologo", "/target:winexe", f"/out:{base/'v.exe'}", str(base / "v.cs")], check=True)
tiny = (base / "v.exe").read_bytes()

def cpu(h):
    t = [W.FILETIME() for _ in range(4)]
    k.GetProcessTimes(h, *map(C.byref, t))
    return sum(x.dwHighDateTime << 32 | x.dwLowDateTime for x in t[2:]) / 10000

def ventana(pid):
    out = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def ver(h, _):
        p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p)); r = W.RECT(); u.GetWindowRect(h, C.byref(r))
        if p.value == pid and u.IsWindowVisible(h) and r.right - r.left > 250: out.append((h, r))
        return True
    u.EnumWindows(ver, 0)
    return out[0] if out else None

def tecla(vk):
    u.keybd_event(vk, 0, 0, 0); time.sleep(.02); u.keybd_event(vk, 0, 2, 0)

def ram(pid):
    o = f"$p=Get-Process -Id {pid}; '{{0:n0}} MB privados, {{1:n0}} en uso' -f ($p.PrivateMemorySize64/1MB),($p.WorkingSet64/1MB)"
    return subprocess.run(["powershell", "-NoProfile", "-Command", o], capture_output=True, text=True).stdout.strip()

LARGO = "La extraordinaria e interminable cronica de los exploradores de Whakatane "
def caso(nombre, juegos, ajustes, tam, largo=False):
    dir_ = base / nombre; dir_.mkdir()
    exe = shutil.copy(app / "tesselgg.exe", dir_ / "tesselgg.exe"); (dir_ / "tesselgg.portable").touch()
    if ajustes is not None:
        for i in range(juegos):
            d = dir_ / "juegos" / ((LARGO if largo else "Juego inventado ") + f"{i:04}"); d.mkdir(parents=True); (d / "juego.exe").write_bytes(tiny)
        (dir_ / "juegos").mkdir(exist_ok=True)
        (dir_ / "TesselGG_Data").mkdir()
        a = {"reduce_motion": True, "fetch_store_covers": False, "local_notice_accepted": True, "local_folders": [str(dir_ / "juegos")] if juegos else [], **ajustes}
        (dir_ / "TesselGG_Data" / "ajustes.json").write_text(json.dumps(a), encoding="utf8")
    t = time.time(); p = subprocess.Popen([str(exe)])
    while not (v := ventana(p.pid)):
        if time.time() - t > 40 or p.poll() is not None: print(nombre, "SIN VENTANA", p.poll(), flush=True); return
        time.sleep(.05)
    abre = time.time() - t; h = k.OpenProcess(0x1000, False, p.pid)
    time.sleep(8 if juegos < 100 else 15)
    u.MoveWindow(v[0], 0, 0, *tam, True); u.SetForegroundWindow(v[0]); time.sleep(2)
    r = ventana(p.pid)[1]; caja = (r.left, r.top, r.right, r.bottom)
    ImageGrab.grab(caja).save(fotos / f"{nombre}-inicio.png")
    a = cpu(h); time.sleep(5); quieta = (cpu(h) - a) / 5
    a = cpu(h)
    for _ in range(40): tecla(9); time.sleep(.05)
    time.sleep(.5); por = (cpu(h) - a) / 40
    print(f"{nombre}: ventana {caja} en {abre:.1f} s, {ram(p.pid)}, quieta {quieta:.1f} ms/s, por tecla {por:.1f} ms", flush=True)
    ImageGrab.grab(caja).save(fotos / f"{nombre}-teclas.png")
    # Ctrl+K y una busqueda que deja todos: la rejilla.
    u.keybd_event(0x11, 0, 0, 0); tecla(0x4B); u.keybd_event(0x11, 0, 2, 0); time.sleep(.6)
    a = cpu(h)
    for c in "E": tecla(ord(c))
    time.sleep(1.5); print(f"   buscar {cpu(h)-a:.0f} ms", flush=True)
    ImageGrab.grab(caja).save(fotos / f"{nombre}-buscar.png")
    u.PostMessageW(ventana(p.pid)[0], 0x10, 0, 0)
    try: p.wait(15)
    except subprocess.TimeoutExpired: print("   NO SE CERRO", flush=True); p.kill()
    print("   fallos:", [x.name for x in (dir_ / "TesselGG_Data").glob("fallos/*")], flush=True)

grande, chica = (1280, 800), (900, 600)
caso("primera", 0, None, grande)
caso("vacia-es", 0, {"idioma": "Es"}, chica)
caso("vacia-en", 0, {"idioma": "En"}, chica)
caso("pocos-en", 10, {"idioma": "En"}, grande)
caso("miles-es", 3000, {"idioma": "Es"}, grande)
caso("largos-es", 12, {"idioma": "Es"}, chica, True)
caso("largos-en", 12, {"idioma": "En"}, chica, True)
