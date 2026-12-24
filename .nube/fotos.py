"""Fotografia TesselGG: python fotos.py <exe> <carpeta> [filtro,filtro] [tema,tema]
Cambia escala y tamano mandando WM_DPICHANGED a nuestra propia ventana."""
import ctypes as C, ctypes.wintypes as W, subprocess, sys, time, os
from PIL import Image
u=C.WinDLL('user32',use_last_error=True); k=C.WinDLL('kernel32',use_last_error=True); g=C.WinDLL('gdi32')
u.SetProcessDpiAwarenessContext.argtypes=[C.c_void_p]; u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
k.OpenProcess.restype=W.HANDLE; k.VirtualAllocEx.restype=C.c_void_p
k.VirtualAllocEx.argtypes=[W.HANDLE,C.c_void_p,C.c_size_t,W.DWORD,W.DWORD]
k.WriteProcessMemory.argtypes=[W.HANDLE,C.c_void_p,C.c_void_p,C.c_size_t,C.c_void_p]
u.SendMessageTimeoutW.argtypes=[W.HWND,W.UINT,C.c_size_t,C.c_void_p,W.UINT,W.UINT,C.c_void_p]
u.GetDC.restype=W.HDC; g.CreateCompatibleDC.restype=W.HDC; g.CreateCompatibleDC.argtypes=[W.HDC]
g.CreateCompatibleBitmap.restype=W.HBITMAP; g.CreateCompatibleBitmap.argtypes=[W.HDC,C.c_int,C.c_int]
g.SelectObject.argtypes=[W.HDC,W.HGDIOBJ]; g.DeleteObject.argtypes=[W.HGDIOBJ]; g.DeleteDC.argtypes=[W.HDC]
g.GetDIBits.argtypes=[W.HDC,W.HBITMAP,W.UINT,W.UINT,C.c_void_p,C.c_void_p,W.UINT]
u.PrintWindow.argtypes=[W.HWND,W.HDC,W.UINT]; u.ReleaseDC.argtypes=[W.HWND,W.HDC]
VISTAS=("biblioteca biblioteca-busqueda biblioteca-cargando coleccion-steam coleccion-steam-tarjeta coleccion-steam-todos "
"coleccion-steam-delgado coleccion-steam-dock coleccion-steam-tarjeta-detalles handlers mods amigos amigos-cargando amigos-agregar "
"doctor mandos modos-sorpresa modos-votacion dock-vacio dock-lleno audio ajustes ajustes-ambientes filtros sofa teso teso-hoja "
"perfiles dock-perfiles").split()+[f"tablero-{e}-{t}-{n}" for e in("mesa","bandeja","lateral","libro") for t in("pequeno","completo") for n in(1,4,8)]
TAM={'normal':(1280,800),'chica':(800,600),'grande':(1900,1060)}
def ventana(pid,t=25):
    fin=time.time()+t
    while time.time()<fin:
        r=[]
        @C.WINFUNCTYPE(W.BOOL,W.HWND,W.LPARAM)
        def f(h,_):
            p=W.DWORD(); u.GetWindowThreadProcessId(h,C.byref(p))
            if p.value==pid and u.IsWindowVisible(h):
                b=W.RECT(); u.GetWindowRect(h,C.byref(b))
                if b.right-b.left>300: r.append(h)
            return True
        u.EnumWindows(f,0)
        if r: return r[0]
        time.sleep(.1)
def poner(h,mem,ph,esc,tam):
    w,a=TAM[tam]; s=esc/100
    rc=W.RECT(0,0,round(w*s),round(a*s)); k.WriteProcessMemory(ph,mem,C.byref(rc),16,None)
    d=round(96*s); u.SendMessageTimeoutW(h,0x02E0,d|(d<<16),mem,2,5000,None)
def foto(h,ruta):
    r=W.RECT(); u.GetClientRect(h,C.byref(r)); w,a=r.right,r.bottom
    s=u.GetDC(None); m=g.CreateCompatibleDC(s); b=g.CreateCompatibleBitmap(s,w,a); v=g.SelectObject(m,b)
    u.PrintWindow(h,m,3)
    hd=(C.c_uint32*10)(40,w,(-a)&0xffffffff,1|(32<<16),0,0,0,0,0,0); buf=C.create_string_buffer(w*a*4)
    g.GetDIBits(m,b,0,a,buf,hd,0); g.SelectObject(m,v); g.DeleteObject(b); g.DeleteDC(m); u.ReleaseDC(None,s)
    Image.frombuffer('RGB',(w,a),buf,'raw','BGRX',0,1).save(ruta)
if __name__=='__main__':
    exe,dest=sys.argv[1:3]; vistas=VISTAS
    if len(sys.argv)>3 and sys.argv[3]: vistas=[v for v in VISTAS if v in sys.argv[3].split(',')] or sys.argv[3].split(',')
    temas=(sys.argv[4] if len(sys.argv)>4 else 'Estandar:oscuro,Estandar:claro').split(',')
    combos=[('normal',100),('normal',125),('normal',150),('normal',200),('chica',100),('grande',100)]
    if len(sys.argv)>5: combos=[(c.split('@')[0],int(c.split('@')[1])) for c in sys.argv[5].split(',')]
    os.makedirs(dest,exist_ok=True)
    for t in temas:
        for v in vistas:
            p=subprocess.Popen([exe,'--demo',f'--vista={v}',f'--ambiente={t}'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
            try:
                h=ventana(p.pid)
                if not h: print('SIN VENTANA',v,t,p.poll()); continue
                time.sleep(2.2)
                ph=k.OpenProcess(0x38,False,p.pid); mem=k.VirtualAllocEx(ph,None,64,0x3000,4)
                for tam,esc in combos:
                    poner(h,mem,ph,esc,tam); time.sleep(.7)
                    foto(h,f"{dest}/{v}_{t.replace(':','-')}_{tam}_{esc}.png")
            finally: p.kill(); p.wait()
        print('listo',t,flush=True)
