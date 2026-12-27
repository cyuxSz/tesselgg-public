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
# --- Pantalla de handlers sin --demo: modo portatil y un juego falso; se pulsa en nuestra propia ventana.
u.PostMessageW.argtypes=[W.HWND,W.UINT,C.c_size_t,C.c_ssize_t]
def botones(ruta):
    """Franjas lisas y vivas del ancho de un boton que empiezan en el margen de la pagina."""
    im=Image.open(ruta); px=im.load(); w,a=im.size; r=[]
    for y in range(60,a):
        x=92
        while x<150:
            c=px[x,y]; n=x
            while n<w and max(abs(px[n,y][i]-c[i]) for i in range(3))<6: n+=1
            if 60<=n-x<=400 and max(c)-min(c)>90: r.append((y,x,n)); break
            x=max(n,x+1)
    g=[]
    for y,x,n in r:
        if g and y-g[-1][1]<=30: g[-1][1]=y
        else: g.append([y,y,x,n])
    return [((x+n)//2,(p+q)//2) for p,q,x,n in g if q-p>=6]
def reales(exe,dest,combos):
    import json,shutil,pathlib
    raiz=pathlib.Path(exe).parent; datos=raiz/'TesselGG_Data'
    ejemplos=pathlib.Path('crates/tessel-handlers/ejemplos')
    for idioma in ('En','Es'):
        shutil.rmtree(datos,ignore_errors=True); (datos/'handlers').mkdir(parents=True)
        (raiz/'tesselgg.portable').write_text('')
        juegos=raiz/'juegos-falsos'; shutil.rmtree(juegos,ignore_errors=True); j=juegos/'Mi_juego'
        (j/'bin').mkdir(parents=True); (j/'config').mkdir()
        for e in ('juego.exe','bin/juego.exe'): (j/e).write_bytes(b'x')
        (j/'config/video.ini').write_text('[Video]\nPantallaCompleta=1\nBrillo=3\n'); (j/'config/red.cfg').write_text('max_jugadores 1\n')
        for f in ejemplos.glob('*.toml'): shutil.copy(f,datos/'handlers')
        (datos/'ajustes.json').write_text(json.dumps({'idioma':idioma,'reduce_motion':True,'fetch_store_covers':False,'local_notice_accepted':True,'local_folders':[str(juegos)]}))
        p=subprocess.Popen([exe,'--vista=handlers','--ambiente=Estandar:oscuro'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        try:
            h=ventana(p.pid)
            if not h: print('SIN VENTANA',p.poll()); continue
            time.sleep(6); n=0
            def rueda(d):
                b=W.RECT(); u.GetWindowRect(h,C.byref(b)); x,y=b.left+500,b.top+400
                for _ in range(15): u.PostMessageW(h,0x020A,((d*120)&0xffff)<<16,(y<<16)|(x&0xffff)); time.sleep(.03)
                time.sleep(.5)
            def toma(que):
                r=f"{dest}/handlers-reales_{idioma}_{que}.png"; foto(h,r); return r
            def pulsa(x,y):
                l=(y<<16)|x
                for m,w_ in ((0x200,0),(0x201,1),(0x202,0)): u.PostMessageW(h,m,w_,l); time.sleep(.08)
                time.sleep(1.5)
            toma('0-lista')
            for i,que in enumerate(('1-elegido','2-cambios','3-aplicado')):
                # Lo primero de la lista es el que cambia archivos; despues, el ultimo boton de su tarjeta.
                b=botones(toma(f'{i}-antes')); print(idioma,que,b,flush=True)
                if not b: break
                pulsa(*(b[0] if i==0 else b[1] if i==1 and len(b)>1 else b[-2] if len(b)>1 else b[-1]))
                toma(que)
                rueda(-3 if i<2 else 3); toma(que+'-abajo')
            print(idioma,'red.cfg:',(j/'config/red.cfg').read_text().strip(),flush=True)
        finally: p.kill(); p.wait()
if __name__=='__main__':
    exe,dest=sys.argv[1:3]; vistas=VISTAS
    if len(sys.argv)>3 and sys.argv[3]: vistas=[v for v in VISTAS if v in sys.argv[3].split(',')] or sys.argv[3].split(',')
    temas=(sys.argv[4] if len(sys.argv)>4 else 'Estandar:oscuro,Estandar:claro').split(',')
    combos=[('normal',100),('normal',125),('normal',150),('normal',200),('chica',100),('grande',100)]
    if len(sys.argv)>5: combos=[(c.split('@')[0],int(c.split('@')[1])) for c in sys.argv[5].split(',')]
    os.makedirs(dest,exist_ok=True)
    if vistas==['handlers-reales']: reales(exe,dest,combos); sys.exit()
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
