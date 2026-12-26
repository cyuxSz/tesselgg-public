import base64, glob, os, sys
for ruta in sorted(glob.glob(sys.argv[1] + '/*.png')):
    datos = base64.b64encode(open(ruta, 'rb').read()).decode()
    print('FOTO>', os.path.basename(ruta))
    for i in range(0, len(datos), 4000): print('F>' + datos[i:i + 4000])
