"""Procesador que gasta cada letra en el buscador, con pocos y con miles de juegos inventados. Uso: medir.py <app> <app>..."""
import ctypes as C, ctypes.wintypes as W, json, pathlib, shutil, statistics as S, subprocess, sys, time
u, k = C.WinDLL("user32"), C.WinDLL("kernel32")
u.SetProcessDPIAware()
k.OpenProcess.restype = k.GetCurrentProcess.restype = W.HANDLE
k.QueryProcessCycleTime.argtypes = [W.HANDLE, C.POINTER(C.c_ulonglong)]
u.MoveWindow.argtypes = [W.HWND] + [C.c_int] * 4 + [W.BOOL]
u.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
u.SetForegroundWindow.argtypes = [W.HWND]
def ciclos(h):
    c = C.c_ulonglong(); assert k.QueryProcessCycleTime(h, C.byref(c)); return c.value
yo = k.GetCurrentProcess(); a, t = ciclos(yo), time.perf_counter()
while time.perf_counter() - t < 1: pass
POR_MS = (ciclos(yo) - a) / 1000
base = pathlib.Path("prueba").resolve(); base.mkdir()
(base / "v.cs").write_text("static class V { static void Main() {} }")
subprocess.run([r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe", "/nologo", "/target:winexe", f"/out:{base/'v.exe'}", str(base / "v.cs")], check=True, stdout=subprocess.DEVNULL)
tiny = (base / "v.exe").read_bytes()
def ventana(pid):
    out = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def ver(h, _):
        p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p)); r = W.RECT(); u.GetWindowRect(h, C.byref(r))
        if p.value == pid and u.IsWindowVisible(h) and r.right - r.left > 250: out.append(h)
        return True
    u.EnumWindows(ver, 0); return out[0] if out else None
def tecla(vk): u.keybd_event(vk, 0, 0, 0); time.sleep(.02); u.keybd_event(vk, 0, 2, 0)
def carpeta(n):
    raiz = base / f"juegos{n}"
    for i in range(n):
        d = raiz / f"Juego inventado {i:04}"; d.mkdir(parents=True); (d / "juego.exe").write_bytes(tiny)
    return raiz
def caso(app, juegos, vuelta):
    dir_ = base / f"{pathlib.Path(app).name}-{juegos.name}-{vuelta}"; (dir_ / "TesselGG_Data").mkdir(parents=True)
    exe = shutil.copy(pathlib.Path(app) / "tesselgg.exe", dir_ / "tesselgg.exe"); (dir_ / "tesselgg.portable").touch()
    (dir_ / "TesselGG_Data/ajustes.json").write_text(json.dumps({"idioma": "Es", "reduce_motion": True, "fetch_store_covers": False, "local_notice_accepted": True, "local_folders": [str(juegos)]}))
    p = subprocess.Popen([str(exe)]); h = k.OpenProcess(0x1000, False, p.pid)
    while not (v := ventana(p.pid)): assert p.poll() is None; time.sleep(.05)
    u.MoveWindow(v, 0, 0, 1024, 740, True)
    # Hasta que termine de leer la biblioteca y sus portadas.
    quieta, fin = 0, time.time() + 60
    while quieta < 3 and time.time() < fin:
        a = ciclos(h); time.sleep(1); quieta = quieta + 1 if (ciclos(h) - a) / POR_MS < 25 else 0
    u.SetForegroundWindow(v); time.sleep(.5)
    u.keybd_event(0x11, 0, 0, 0); tecla(0x4B); u.keybd_event(0x11, 0, 2, 0); time.sleep(.8)
    def gasto(vk, espera=.45):
        a = ciclos(h); tecla(vk); time.sleep(espera); return (ciclos(h) - a) / POR_MS
    gasto(ord("E")); gasto(8)
    escribir, borrar = zip(*[(gasto(ord("E")), gasto(8)) for _ in range(12)])
    a = ciclos(h)
    for c in "INVENTADO": tecla(ord(c)); time.sleep(.08)
    time.sleep(.5); palabra = (ciclos(h) - a) / POR_MS
    a = ciclos(h); time.sleep(3); nada = (ciclos(h) - a) / POR_MS / 3
    u.PostMessageW(v, 0x10, 0, 0)
    try: p.wait(15)
    except subprocess.TimeoutExpired: p.kill()
    return S.median(escribir), S.median(borrar), palabra, nada
pocos, miles = carpeta(10), carpeta(3000)
todo = {}
for vuelta in range(3):
    for juegos in (pocos, miles):
        for app in sys.argv[1:]:
            r = caso(app, juegos, vuelta); todo.setdefault((juegos.name, app), []).append(r)
            print(f"  {juegos.name} {app}: letra {r[0]:.1f}  borrar {r[1]:.1f}  palabra {r[2]:.0f}  quieta {r[3]:.1f} ms/s", flush=True)
for (j, app), rs in todo.items():
    m = [S.median(x) for x in zip(*rs)]
    print(f"FINAL {j} {app}: letra {m[0]:.1f} ms, borrar {m[1]:.1f} ms, palabra de 9 letras {m[2]:.0f} ms, quieta {m[3]:.1f} ms/s", flush=True)
