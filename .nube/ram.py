"""Mide la memoria de la app con una biblioteca inventada: al abrir, tras recorrerla y tras varias pantallas."""
import collections, ctypes as C, ctypes.wintypes as W, os, pathlib, random, shutil, statistics, subprocess, sys, time, winreg
from PIL import Image, ImageGrab

k, ps, u = C.WinDLL("kernel32", use_last_error=True), C.WinDLL("psapi", use_last_error=True), C.WinDLL("user32", use_last_error=True)
k.OpenProcess.restype = W.HANDLE
k.CloseHandle.argtypes = [W.HANDLE]
MB, JUEGOS = 1048576, 120
AMBIENTES = ("Solarpunk", "Vaporwave", "Estandar")


class MBI(C.Structure):
    _fields_ = [("Base", C.c_ulonglong), ("AllocBase", C.c_ulonglong), ("AllocProt", W.DWORD), ("Part", W.WORD),
                ("Size", C.c_ulonglong), ("State", W.DWORD), ("Protect", W.DWORD), ("Type", W.DWORD)]


class PMC(C.Structure):
    _fields_ = [("cb", W.DWORD), ("faults", W.DWORD)] + [(n, C.c_size_t) for n in
                ("peakws", "ws", "a", "b", "c", "d", "pagefile", "peakpagefile", "private", "privws")] + [("shared", C.c_ulonglong)]


k.VirtualQueryEx.argtypes, k.VirtualQueryEx.restype = [W.HANDLE, C.c_ulonglong, C.POINTER(MBI), C.c_size_t], C.c_size_t
ps.GetProcessMemoryInfo.argtypes = [W.HANDLE, C.POINTER(PMC), W.DWORD]
u.PostMessageW.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]


def memoria(h):
    m = PMC(cb=C.sizeof(PMC))
    ps.GetProcessMemoryInfo(h, C.byref(m), m.cb)
    return m.private / MB, m.privws / MB


def bloques(h):
    dir_, por, m = 0, collections.Counter(), MBI()
    while k.VirtualQueryEx(h, dir_, C.byref(m), C.sizeof(m)):
        if m.State == 0x1000 and m.Type == 0x20000:
            por[m.AllocBase] += m.Size
        dir_ = m.Base + m.Size
    t = sorted((round(v / MB, 1) for v in por.values()), reverse=True)
    return [x for x in t if x >= 2], round(sum(x for x in t if x < 2), 1)


def steam(raiz):
    random.seed(7)
    apps, cache = raiz / "steamapps", raiz / "appcache" / "librarycache"
    for i in range(JUEGOS):
        n = 7700001 + i
        (cache / str(n)).mkdir(parents=True, exist_ok=True)
        (apps / "common" / f"juego{i}").mkdir(parents=True, exist_ok=True)
        (apps / f"appmanifest_{n}.acf").write_text(
            f'"AppState"\n{{\n\t"appid"\t\t"{n}"\n\t"name"\t\t"Juego de prueba {i:03}"\n\t"StateFlags"\t\t"4"\n\t"installdir"\t\t"juego{i}"\n}}\n')
        chica = Image.new("RGB", (6, 9))
        chica.putdata([tuple(random.randrange(256) for _ in range(3)) for _ in range(54)])
        chica.resize((600, 900), Image.BICUBIC).save(cache / str(n) / "library_600x900.jpg", quality=88)
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as c:
        winreg.SetValueEx(c, "SteamPath", 0, winreg.REG_SZ, str(raiz))


def ventana(pid):
    hallada = []

    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def ver(hwnd, _):
        p = W.DWORD()
        u.GetWindowThreadProcessId(hwnd, C.byref(p))
        r = W.RECT()
        u.GetWindowRect(hwnd, C.byref(r))
        if p.value == pid and u.IsWindowVisible(hwnd) and r.right - r.left > 300:
            hallada.append((hwnd, r))
        return True

    u.EnumWindows(ver, 0)
    return hallada[0] if hallada else (None, None)


def rueda(hwnd, r, pasos, sentido):
    x, y = (r.left + r.right) // 2, r.top + (r.bottom - r.top) * 2 // 5
    u.SetCursorPos(x, y)
    for _ in range(pasos):
        u.PostMessageW(hwnd, 0x020A, ((sentido * 120) & 0xFFFF) << 16, (y << 16) | x)
        time.sleep(0.12)


def correr(exe, nombre, args, guion):
    env = {**os.environ, "TESSEL_PERF": "1"}
    err = open(f"perf-{nombre}.txt", "w+", encoding="utf8", errors="replace")
    p = subprocess.Popen([str(exe), *args], env=env, stdout=err, stderr=err)
    h = k.OpenProcess(0x0410, False, p.pid)
    filas = []

    def anotar(fase):
        if p.poll() is not None:
            err.seek(0)
            print(nombre, "SE CERRÓ", p.returncode, err.read()[-1500:])
            raise RuntimeError(nombre)
        lecturas = []
        for _ in range(3):
            lecturas.append(memoria(h))
            time.sleep(0.5)
        filas.append((fase, *[statistics.median(c) for c in zip(*lecturas)]))

    try:
        guion(p, anotar)
        grandes, resto = bloques(h)
        for fase, priv, wsp in filas:
            print(f"{nombre:<12} {fase:<12} privada {priv:7.1f} MB   en uso {wsp:7.1f} MB", flush=True)
        print("   bloques:", grandes, "y", resto, "en chicos", flush=True)
        err.seek(0)
        for linea in [l.strip() for l in err if "memoria" in l][-3:]:
            print("  ", linea)
        ImageGrab.grab().save(f"ram-{nombre}.png")
    finally:
        k.CloseHandle(h)
        p.kill()
        p.wait()


def main():
    base = pathlib.Path("ram-app").resolve()
    shutil.rmtree(base, ignore_errors=True)
    base.mkdir()
    steam(base / "steam")
    # Grande, como en un monitor normal: ahí las capas del fondo pesan de verdad.
    def abrir(p, anotar, espera=8):
        for _ in range(40):
            time.sleep(0.5)
            hwnd, _r = ventana(p.pid)
            if hwnd or p.poll() is not None:
                break
        time.sleep(3)
        u.ShowWindow(hwnd, 3)
        time.sleep(espera)
        anotar("al abrir")
        return hwnd

    def recorrer(p, anotar):
        hwnd = abrir(p, anotar)
        _, r = ventana(p.pid)
        rueda(hwnd, r, 90, -1)
        time.sleep(3)
        anotar("abajo")
        ImageGrab.grab().save(f"ram-abajo-{os.getpid()}-{p.pid}.png")
        rueda(hwnd, r, 90, 1)
        time.sleep(12)
        anotar("de vuelta")

    for origen in map(pathlib.Path, sys.argv[1:]):
        caja = base / f"app{len(list(base.iterdir()))}"
        caja.mkdir()
        exe = pathlib.Path(shutil.copy(origen, caja))
        (caja / "tesselgg.portable").touch()
        print("VERSION", origen, flush=True)
        correr(exe, "preparar", [], abrir)
        correr(exe, "real", [], abrir)
        correr(exe, "coleccion", ["--vista=coleccion-steam-todos"], recorrer)
        for vista in ("mesa", "ajustes-ambientes", "teso"):
            correr(exe, vista, [f"--vista={vista}"], abrir)
        for ambiente in AMBIENTES:
            correr(exe, f"ambiente-{ambiente}", [f"--ambiente={ambiente}"], abrir)


main()
