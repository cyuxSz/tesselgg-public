# Usa el paquete como lo haria una persona: abrirlo, elegir un juego, jugar dos en pantalla dividida, cerrar las
# copias y volver. Necesita un escritorio de Windows. No toca los datos del usuario ni entra a internet.
param([Parameter(Mandatory)][string] $Folder)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Tessel -Name Win -MemberDefinition @'
public delegate bool Each(System.IntPtr window, System.IntPtr data);
[System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
public struct Rect { public int Left, Top, Right, Bottom; }
[System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool EnumWindows(Each each, System.IntPtr data);
[System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool IsWindowVisible(System.IntPtr window);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr window, out Rect rect);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern int GetWindowLongW(System.IntPtr window, int index);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr window, uint message, System.IntPtr w, System.IntPtr l);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint pid);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.IntPtr extra);
public static System.Collections.Generic.List<System.IntPtr> Of(int[] pids) {
    var found = new System.Collections.Generic.List<System.IntPtr>();
    EnumWindows((window, data) => {
        uint pid; GetWindowThreadProcessId(window, out pid);
        Rect r; GetWindowRect(window, out r);
        if (System.Array.IndexOf(pids, (int)pid) >= 0 && IsWindowVisible(window) && r.Right - r.Left > 250) found.Add(window);
        return true;
    }, System.IntPtr.Zero);
    return found;
}
[System.Runtime.InteropServices.DllImport("kernel32.dll")] static extern System.IntPtr GetCurrentProcess();
[System.Runtime.InteropServices.DllImport("kernel32.dll")] static extern bool CloseHandle(System.IntPtr handle);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] static extern System.IntPtr LocalFree(System.IntPtr memory);
[System.Runtime.InteropServices.DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(System.IntPtr process, uint access, out System.IntPtr token);
[System.Runtime.InteropServices.DllImport("advapi32.dll", SetLastError = true)] static extern bool CreateRestrictedToken(System.IntPtr token, uint flags, uint disabled, System.IntPtr disable, uint deleted, System.IntPtr delete, uint restricted, System.IntPtr restrict, out System.IntPtr result);
[System.Runtime.InteropServices.DllImport("advapi32.dll", SetLastError = true, CharSet = System.Runtime.InteropServices.CharSet.Unicode)] static extern bool ConvertStringSidToSidW(string text, out System.IntPtr sid);
[System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
struct Label { public System.IntPtr Sid; public uint Attributes; }
[System.Runtime.InteropServices.DllImport("advapi32.dll", SetLastError = true)] static extern bool SetTokenInformation(System.IntPtr token, int kind, ref Label label, int size);
[System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
struct Startup { public int Size; public System.IntPtr A, Desktop, Title; public int X, Y, W, H, CX, CY, Fill, Flags; public short Show, More; public System.IntPtr B, In, Out, Error; }
[System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)]
struct Started { public System.IntPtr Process, Thread; public int Pid, Tid; }
[System.Runtime.InteropServices.DllImport("advapi32.dll", SetLastError = true, CharSet = System.Runtime.InteropServices.CharSet.Unicode)] static extern bool CreateProcessAsUserW(System.IntPtr token, string program, System.IntPtr line, System.IntPtr a, System.IntPtr b, bool inherit, uint flags, System.IntPtr environment, string folder, ref Startup startup, out Started started);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] static extern uint WaitForSingleObject(System.IntPtr handle, uint milliseconds);
[System.Runtime.InteropServices.DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(System.IntPtr process, out uint code);
static void Check(bool ok) { if (!ok) throw new System.ComponentModel.Win32Exception(System.Runtime.InteropServices.Marshal.GetLastWin32Error()); }
// Abre el programa sin los permisos de administrador de quien llama y espera a que termine: su codigo, o -1 si sigue abierto.
public static long RunAsNormalUser(string program, uint milliseconds) {
    System.IntPtr mine, normal, sid; Started started;
    Check(OpenProcessToken(GetCurrentProcess(), 0x02000000, out mine));
    // LUA_TOKEN: lo mismo que quita Windows a quien no elige "Ejecutar como administrador".
    Check(CreateRestrictedToken(mine, 4, 0, System.IntPtr.Zero, 0, System.IntPtr.Zero, 0, System.IntPtr.Zero, out normal));
    Check(ConvertStringSidToSidW("S-1-16-8192", out sid));
    var label = new Label { Sid = sid, Attributes = 0x20 };
    Check(SetTokenInformation(normal, 25, ref label, System.Runtime.InteropServices.Marshal.SizeOf<Label>() + 12));
    var startup = new Startup { Size = System.Runtime.InteropServices.Marshal.SizeOf<Startup>() };
    Check(CreateProcessAsUserW(normal, program, System.IntPtr.Zero, System.IntPtr.Zero, System.IntPtr.Zero, false, 0, System.IntPtr.Zero, System.IO.Path.GetDirectoryName(program), ref startup, out started));
    uint code = 0;
    bool done = WaitForSingleObject(started.Process, milliseconds) == 0 && GetExitCodeProcess(started.Process, out code);
    CloseHandle(started.Thread); CloseHandle(started.Process); CloseHandle(normal); CloseHandle(mine); LocalFree(sid);
    return done ? code : -1;
}
'@

$exe = (Get-Item -LiteralPath (Join-Path $Folder 'tesselgg.exe')).FullName
$root = Split-Path -Parent $exe
$game = Join-Path $root 'juegos/Cancha/cancha.exe'
$elsewhere = Join-Path $root 'otra carpeta'
$other = Join-Path $elsewhere 'TesselGG (1).exe'

function Get-Ids([string] $Path) {
    $full = [IO.Path]::GetFullPath($Path)
    [int[]]@(Get-Process | Where-Object { $_.Path -eq $full } | ForEach-Object Id)
}
function Get-Windows([string] $Path) {
    $ids = Get-Ids $Path
    if ($ids) { @([Tessel.Win]::Of($ids)) } else { @() }
}
function Wait-For([string] $What, [scriptblock] $Done, [int] $Seconds = 60) {
    $end = [DateTime]::UtcNow.AddSeconds($Seconds)
    while ([DateTime]::UtcNow -lt $end) {
        $result = & $Done
        if ($result) { return $result }
        Start-Sleep -Milliseconds 250
    }
    throw "No paso: $What"
}
$isButton = [Windows.Automation.PropertyCondition]::new(
    [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
function Get-Buttons {
    foreach ($window in (Get-Windows $exe)) {
        try {
            [Windows.Automation.AutomationElement]::FromHandle($window).FindAll(
                [Windows.Automation.TreeScope]::Descendants, $isButton)
        } catch { } # Se cerro mientras se leia.
    }
}
function Find-Button([string] $Name, [int] $Seconds = 30) {
    try {
        Wait-For "aparece el boton '$Name'" {
            Get-Buttons | Where-Object { $_.Current.Name -match $Name } | Select-Object -First 1
        } $Seconds
    } catch {
        $names = @(Get-Buttons | ForEach-Object { $_.Current.Name }) -join ' | '
        throw "$_`nBotones: $names"
    }
}
# Por donde pulsa un lector de pantalla.
function Push-Button([string] $Name) {
    $button = Find-Button $Name
    $pattern = $null
    if ($button.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref] $pattern)) { $pattern.Invoke() }
    elseif ($button.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref] $pattern)) { $pattern.Toggle() }
    elseif ($button.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref] $pattern)) { $pattern.Expand() }
    else { throw "No se puede pulsar '$Name'" }
    Write-Host "pulsado: $($button.Current.Name)"
}
function Close-App {
    foreach ($window in (Get-Windows $exe)) { [void][Tessel.Win]::PostMessageW($window, 0x10, 0, 0) }
    Wait-For 'la app se cierra' { -not (Get-Ids $exe) } 30 | Out-Null
}
# Memoria privada, memoria en uso y tiempo de procesador de todas las copias de la app.
function Measure-App([string] $When, [int] $Seconds) {
    $time = { (Get-Ids $exe | ForEach-Object { (Get-Process -Id $_).TotalProcessorTime.TotalMilliseconds } | Measure-Object -Sum).Sum }
    $before = & $time
    Start-Sleep -Seconds $Seconds
    $cpu = ((& $time) - $before) / $Seconds
    $all = Get-Ids $exe | ForEach-Object { Get-Process -Id $_ }
    $result = [pscustomobject]@{
        Private = [math]::Round(($all | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB, 1)
        Used = [math]::Round(($all | Measure-Object WorkingSet64 -Sum).Sum / 1MB, 1)
        Cpu = [math]::Round($cpu, 2)
    }
    Write-Host "medida, $When`: $($result.Private) MB privados, $($result.Used) MB en uso, $($result.Cpu) ms de procesador por segundo"
    $result
}
function Assert([bool] $Ok, [string] $What) {
    if (-not $Ok) { throw "Mal: $What" }
    Write-Host "bien: $What"
}

# Un juego de mentira, con su ventana y su barra de titulo.
[void](New-Item -ItemType Directory -Force (Split-Path -Parent $game), (Join-Path $root 'TesselGG_Data'))
$source = Join-Path $root 'cancha.cs'
Set-Content -LiteralPath $source -Encoding utf8 -Value @'
using System.Drawing;
using System.Windows.Forms;
static class Cancha {
    static Form Open() { return new Form { Text = "Cancha", BackColor = Color.SeaGreen, ClientSize = new Size(500, 400) }; }
    [System.STAThread] static void Main() {
        var game = new ApplicationContext(Open());
        // Como los juegos que cierran una ventana y abren otra al cargar.
        var timer = new Timer { Interval = 250, Enabled = true };
        int times = 0;
        timer.Tick += delegate {
            if (!System.IO.File.Exists(System.IO.Path.Combine(Application.StartupPath, "otra-ventana-" + times))) return;
            times++;
            var old = game.MainForm;
            game.MainForm = Open();
            game.MainForm.Show();
            old.Close();
        };
        Application.Run(game);
    }
}
'@
& "$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe" /nologo /target:winexe "/out:$([IO.Path]::GetFullPath($game))" $source
if ($LASTEXITCODE -ne 0) { throw 'No se pudo compilar el juego de mentira.' }
Remove-Item -LiteralPath $source
[IO.File]::WriteAllText((Join-Path $root 'tesselgg.portable'), '')
@{ idioma = 'En'; reduce_motion = $true; fetch_store_covers = $false; local_notice_accepted = $true
   local_folders = @((Join-Path $root 'juegos')) } | ConvertTo-Json |
    Set-Content -LiteralPath (Join-Path $root 'TesselGG_Data/ajustes.json') -Encoding utf8NoBOM

try {
    $first = Start-Process -FilePath $exe -PassThru
    Wait-For 'se abre la ventana' { Get-Windows $exe } | Out-Null
    [void](Find-Button '^Cancha, ')
    Assert $true 'la biblioteca encuentra el juego de la carpeta'

    $second = Start-Process -FilePath $exe -PassThru
    [void]$second.Handle
    Assert ($second.WaitForExit(20000) -and $second.ExitCode -eq 0) 'abrirla otra vez no deja otra copia'
    Assert (-not $first.HasExited -and (Get-Windows $exe).Count -eq 1) 'queda una sola ventana'

    # Otra copia del programa en otra carpeta, con los mismos datos.
    [void](New-Item -ItemType Directory -Force $elsewhere)
    Copy-Item -LiteralPath $exe -Destination $other
    [IO.File]::WriteAllText((Join-Path $elsewhere 'tesselgg.portable'), '')
    [void](New-Item -ItemType Junction -Path (Join-Path $elsewhere 'TesselGG_Data') -Target (Join-Path $root 'TesselGG_Data'))
    $third = Start-Process -FilePath $other -PassThru
    [void]$third.Handle
    Assert ($third.WaitForExit(20000) -and $third.ExitCode -eq 0) 'abrirla desde otra carpeta no deja otra copia'
    Assert (-not $first.HasExited -and (Get-Windows $exe).Count -eq 1) 'sigue habiendo una sola ventana'

    # La app abierta como administrador y otra copia abierta como siempre: Windows no deja que esta le mande casi nada.
    Assert ([Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) 'el recorrido corre como administrador'
    Assert ([Tessel.Win]::RunAsNormalUser($exe, 20000) -eq 0) 'sin permisos de administrador tampoco deja otra copia'
    Assert (-not $first.HasExited -and (Get-Windows $exe).Count -eq 1) 'la abierta como administrador sigue sola'

    Push-Button '^Settings$'
    [void](Find-Button '^See new versions$')
    Assert $true 'Ajustes dice como ver versiones nuevas'
    Push-Button '^Settings$'

    [void](Measure-App 'biblioteca abierta' 10)
    Push-Button '^Cancha, '
    Push-Button '^All options$'
    Push-Button '^Play with friends'
    [void](Find-Button '^Launch mode: Split screen$')
    Push-Button '^Play$'
    # Con poca memoria libre, la app pregunta antes.
    Wait-For 'se abren dos copias' {
        $anyway = Get-Buttons | Where-Object { $_.Current.Name -eq 'Open anyway' } | Select-Object -First 1
        if ($anyway) { Push-Button '^Open anyway$' }
        (Get-Windows $game).Count -eq 2
    } 60 | Out-Null
    $screen = [Tessel.Win]::GetSystemMetrics(0), [Tessel.Win]::GetSystemMetrics(1)
    $halves = {
        $rects = foreach ($window in (Get-Windows $game)) {
            if ([Tessel.Win]::GetWindowLongW($window, -16) -band 0x00C40000) { return }
            $rect = [Tessel.Win+Rect]::new()
            [void][Tessel.Win]::GetWindowRect($window, [ref] $rect)
            $id = [uint32] 0
            [void][Tessel.Win]::GetWindowThreadProcessId($window, [ref] $id)
            [pscustomobject]@{ Id = $id; Left = $rect.Left; Top = $rect.Top; Right = $rect.Right; Bottom = $rect.Bottom }
        }
        if (@($rects).Count -ne 2) { return }
        $a, $b = $rects
        $same = ($a.Right - $a.Left) -eq ($b.Right - $b.Left) -and ($a.Bottom - $a.Top) -eq ($b.Bottom - $b.Top)
        $apart = $a.Right -le $b.Left -or $b.Right -le $a.Left -or $a.Bottom -le $b.Top -or $b.Bottom -le $a.Top
        $inside = -not ($rects | Where-Object { $_.Left -lt 0 -or $_.Top -lt 0 -or $_.Right -gt $screen[0] -or $_.Bottom -gt $screen[1] })
        # Iguales, separadas y sin dejar hueco.
        $full = 2 * ($a.Right - $a.Left) * ($a.Bottom - $a.Top) -eq $screen[0] * $screen[1]
        if ($same -and $apart -and $inside -and $full) { , $rects }
    }
    $places = Wait-For 'cada copia llena su mitad, sin marco' $halves 60
    foreach ($place in $places) { Write-Host "copia: $($place.Left),$($place.Top) a $($place.Right),$($place.Bottom)" }

    Wait-For 'la app se esconde mientras se juega' { -not (Get-Windows $exe) } | Out-Null
    Assert ($first.WaitForExit(40000)) 'la app se cierra enseguida y deja solo su vigilante'
    Assert ((Get-Ids $exe).Count -eq 1) 'queda un solo proceso de la app'

    # Los primeros dos minutos el vigilante sigue acomodando: una copia puede cambiar de ventana.
    $sides = { param($rects) ($rects | Sort-Object Id | ForEach-Object { "$($_.Id): $($_.Left),$($_.Top)" }) -join '; ' }
    $change = { param($time)
        $before = Get-Windows $game
        [IO.File]::WriteAllText((Join-Path (Split-Path -Parent $game) "otra-ventana-$time"), '')
        Wait-For 'las copias cambian de ventana' {
            $now = Get-Windows $game
            $now.Count -eq 2 -and -not ($now | Where-Object { $before -contains $_ })
        } 20 | Out-Null
        $now = Wait-For 'las ventanas nuevas van a su mitad' $halves 30
        Assert ((& $sides $now) -eq (& $sides $places)) 'cada copia conserva su mitad'
    }
    & $change 0
    Assert ((Get-Ids $exe).Count -eq 1 -and -not (Get-Windows $exe)) 'las ventanas nuevas quedan en su mitad sin abrir la app'

    # Topes con holgura sobre lo medido: 4 MB privados, 12 MB en uso y 5 ms acomodando; despues, 1 MB en uso y 2 ms.
    $little = { param($when, $used)
        $playing = Measure-App $when 30
        Assert ($playing.Private -le 8 -and $playing.Used -le $used -and $playing.Cpu -le 10) "$when gasta lo minimo"
    }
    & $little 'acomodando' 16

    # Pedirla a media partida, tambien desde la otra carpeta, la trae sin cerrar el juego.
    $watching = Get-Process -Id (Get-Ids $exe)[0]
    Assert ([Tessel.Win]::RunAsNormalUser($other, 30000) -eq 0) 'una copia sin permisos de administrador la despierta y se cierra'
    Wait-For 'la app vuelve a media partida' { Get-Windows $exe } | Out-Null
    [void](Find-Button '^Cancha, ')
    Assert ((Get-Windows $exe).Count -eq 1 -and (Get-Windows $game).Count -eq 2) 'vuelve sin cerrar las copias'
    Assert (-not (Get-Ids $other)) 'no queda abierta la copia de la otra carpeta'
    # Dentro de los dos minutos: ahora las acomoda la app, sin el vigilante.
    Assert ($watching.WaitForExit(20000)) 'el vigilante se va al volver la app'
    & $change 1

    # Ctrl+Shift+F4 cierra todas las copias.
    $closeCopies = {
        # La app toma el atajo cuando el vigilante lo suelta: puede tardar un momento.
        Wait-For 'se cierran las dos copias' {
            foreach ($key in 0x11, 0x10, 0x73) { [Tessel.Win]::keybd_event($key, 0, 0, 0) }
            foreach ($key in 0x73, 0x10, 0x11) { [Tessel.Win]::keybd_event($key, 0, 2, 0) }
            Start-Sleep -Seconds 2
            -not (Get-Ids $game)
        } 30 | Out-Null
    }
    & $closeCopies
    Wait-For 'la app vuelve al terminar' { Get-Windows $exe } | Out-Null
    [void](Find-Button '^Cancha, ')
    Assert $true 'vuelve con la biblioteca'

    # Otra partida, ya pasados los dos minutos: el vigilante la termina solo.
    Remove-Item -Path (Join-Path (Split-Path -Parent $game) 'otra-ventana-*')
    $app = Get-Process -Id (Get-Ids $exe)[0]
    if (-not (Get-Buttons | Where-Object { $_.Current.Name -eq 'Play' })) { Push-Button '^Cancha, ' }
    Push-Button '^Play$'
    Wait-For 'se abre otra partida' {
        if (Get-Buttons | Where-Object { $_.Current.Name -eq 'Open anyway' }) { Push-Button '^Open anyway$' }
        (Get-Windows $game).Count -eq 2
    } 60 | Out-Null
    Wait-For 'cada copia llena su mitad otra vez' $halves 60 | Out-Null
    Assert ($app.WaitForExit(90000)) 'la app se cierra tambien en la segunda partida'
    Start-Sleep -Seconds 120
    & $little 'jugando' 8
    foreach ($window in (Get-Windows $game)) { [void][Tessel.Win]::PostMessageW($window, 0x10, 0, 0) }
    Wait-For 'se cierran las dos copias de la segunda partida' { -not (Get-Ids $game) } 30 | Out-Null
    Wait-For 'la app vuelve al cerrarse el juego' { Get-Windows $exe } | Out-Null
    [void](Find-Button '^Cancha, ')
    Close-App

    Start-Process -FilePath $exe
    [void](Find-Button '^Cancha, ' 60)
    Close-App
    Assert (-not (Test-Path (Join-Path $root 'TesselGG_Data/fallos/*'))) 'ningun fallo registrado'

    # Un vigilante que no recibe nada lo deja escrito, sin rutas.
    $info = [Diagnostics.ProcessStartInfo]::new($exe, '--vigilar')
    $info.RedirectStandardInput = $true
    $watcher = [Diagnostics.Process]::Start($info)
    $watcher.StandardInput.Close()
    Assert ($watcher.WaitForExit(20000)) 'un vigilante sin encargo se cierra'
    $logs = @(Get-ChildItem -LiteralPath (Join-Path $root 'TesselGG_Data/fallos') -Filter *.txt | Get-Content -Raw)
    Assert ($logs.Count -eq 1 -and $logs[0] -match 'process: watcher' -and $logs[0] -match 'was not told what to watch' -and $logs[0] -notmatch ':\\') 'el fallo del vigilante queda registrado'
    Write-Host 'Recorrido completo.'
} finally {
    # Solo lo que abrio este recorrido: los dos programas estan en su carpeta.
    foreach ($id in @(Get-Ids $exe) + @(Get-Ids $other) + @(Get-Ids $game)) { if ($id) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } }
}
