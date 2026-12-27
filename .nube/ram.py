"""Mide la memoria mientras corre un juego de mentira y comprueba que la app vuelve al terminar."""
import json, collections, ctypes as C, ctypes.wintypes as W, os, pathlib, random, shutil, statistics, subprocess, sys, time, winreg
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



JUEGO = """
using System; using System.IO; using System.Windows.Forms;
class J { [STAThread] static void Main() {
  var f = new Form { Text = "Juego de mentira", Width = 640, Height = 480 };
  var t = new Timer { Interval = 300 };
  t.Tick += (a, b) => { if (File.Exists("terminar.txt")) f.Close(); };
  t.Start(); Application.Run(f); } }
"""
CSC = r"C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"


def procesos(nombre):
    """Los que corren con ese ejecutable: pid y argumentos."""
    orden = ("Get-CimInstance Win32_Process -Filter \"Name='%s'\" | "
             "ForEach-Object { \"$($_.ProcessId)|$($_.CommandLine)\" }") % nombre
    s = subprocess.run(["powershell", "-NoProfile", "-Command", orden], capture_output=True, text=True).stdout
    return {int(l.split("|", 1)[0]): l.split("|", 1)[1].strip() for l in s.splitlines() if "|" in l}


def foto(nombre):
    ImageGrab.grab().save(f"ram-{nombre}.png")


def clic(x, y):
    u.SetCursorPos(x, y)
    time.sleep(0.3)
    u.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.08)
    u.mouse_event(4, 0, 0, 0, 0)
    time.sleep(1.5)


def medir(etiqueta, nombre):
    for pid, linea in procesos(nombre).items():
        h = k.OpenProcess(0x0410, False, pid)
        ls = []
        for _ in range(3):
            ls.append(memoria(h))
            time.sleep(0.5)
        priv, wsp = (statistics.median(c) for c in zip(*ls))
        k.CloseHandle(h)
        print(f"real {etiqueta:<26} privada {priv:7.1f} MB   en uso {wsp:7.1f} MB   {linea.split('.exe')[-1][:40]}", flush=True)


def probar(origen, base, num):
    caja = base / f"app{num}"
    caja.mkdir()
    nombre = f"tesselgg-{num}.exe"
    exe = pathlib.Path(shutil.copy(origen, caja / nombre))
    (caja / "tesselgg.portable").touch()
    juegos = base / f"juegos{num}"
    (juegos / "Juego de mentira").mkdir(parents=True)
    fin = juegos / "Juego de mentira" / "terminar.txt"
    fuente = base / f"j{num}.cs"
    fuente.write_text(JUEGO)
    subprocess.run([CSC, "/nologo", "/target:winexe", f"/out:{juegos / 'Juego de mentira' / f'mentira{num}.exe'}", str(fuente)], check=True)
    (caja / "TesselGG_Data").mkdir()
    (caja / "TesselGG_Data" / "ajustes.json").write_text(json.dumps({"local_folders": [str(juegos)]}), encoding="utf8")
    print("VERSION", origen, flush=True)
    err = open(f"perf-{num}.txt", "w+", encoding="utf8", errors="replace")
    p = subprocess.Popen([str(exe)], stdout=err, stderr=err)
    time.sleep(12)
    hwnd, r = ventana(p.pid)
    print("ventana", hwnd, r and (r.left, r.top, r.right, r.bottom), [str(x.relative_to(caja)) for x in caja.rglob("*")][:30], flush=True)
    foto(f"{num}-abierta")
    medir("abierta", nombre)
    for i, (x, y) in enumerate(CLICS):
        clic(x, y)
        foto(f"{num}-clic{i}")
    time.sleep(6)
    print("real juego", procesos(f"mentira{num}.exe"), flush=True)
    for espera in (3, 15):
        time.sleep(espera)
        medir("jugando", nombre)
    foto(f"{num}-jugando")
    fin.touch()
    time.sleep(15)
    medir("al terminar", nombre)
    for pid in procesos(nombre):
        print("ventana al volver", ventana(pid)[0] is not None, flush=True)
    foto(f"{num}-vuelta")
    subprocess.run(["taskkill", "/F", "/IM", nombre], capture_output=True)
    subprocess.run(["taskkill", "/F", "/IM", f"mentira{num}.exe"], capture_output=True)
    err.seek(0)
    print("   salida:", err.read()[-800:], flush=True)


CLICS = [(990, 400), (970, 874)]


def main():
    base = pathlib.Path("ram-app").resolve()
    shutil.rmtree(base, ignore_errors=True)
    base.mkdir()
    for num, origen in enumerate(map(pathlib.Path, sys.argv[1:])):
        probar(origen, base, num)


main()
