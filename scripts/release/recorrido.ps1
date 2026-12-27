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
[System.Runtime.InteropServices.DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint pid);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr window, out Rect rect);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern int GetWindowLongW(System.IntPtr window, int index);
[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr window, uint message, System.IntPtr w, System.IntPtr l);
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
'@

$exe = (Get-Item -LiteralPath (Join-Path $Folder 'tesselgg.exe')).FullName
$root = Split-Path -Parent $exe
$game = Join-Path $root 'juegos/Cancha/cancha.exe'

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
    [System.STAThread] static void Main() {
        Application.Run(new Form { Text = "Cancha", BackColor = Color.SeaGreen, ClientSize = new Size(500, 400) });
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
    Assert ($second.WaitForExit(20000)) 'abrirla otra vez no deja otra copia'
    Assert (-not $first.HasExited -and (Get-Windows $exe).Count -eq 1) 'queda una sola ventana'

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
    $places = Wait-For 'cada copia llena su mitad, sin marco' {
        $rects = foreach ($window in (Get-Windows $game)) {
            if ([Tessel.Win]::GetWindowLongW($window, -16) -band 0x00C40000) { return }
            $rect = [Tessel.Win+Rect]::new()
            [void][Tessel.Win]::GetWindowRect($window, [ref] $rect)
            $rect
        }
        if (@($rects).Count -ne 2) { return }
        $a, $b = $rects
        $same = ($a.Right - $a.Left) -eq ($b.Right - $b.Left) -and ($a.Bottom - $a.Top) -eq ($b.Bottom - $b.Top)
        $apart = $a.Right -le $b.Left -or $b.Right -le $a.Left -or $a.Bottom -le $b.Top -or $b.Bottom -le $a.Top
        if ($same -and $apart) { , $rects }
    } 60
    foreach ($place in $places) { Write-Host "copia: $($place.Left),$($place.Top) a $($place.Right),$($place.Bottom)" }

    Wait-For 'la app se esconde mientras se juega' { -not (Get-Windows $exe) } | Out-Null
    # Los primeros dos minutos sigue ahi por si una copia cambia de ventana.
    Start-Sleep -Seconds 4
    # Topes con holgura sobre lo medido: 49 MB, 3 MB y 4 ms escondida; 4 MB, 1 MB y 2 ms con el vigilante.
    $hidden = Measure-App 'escondida' 20
    Assert ($hidden.Private -le 90 -and $hidden.Used -le 20 -and $hidden.Cpu -le 25) 'escondida gasta poco'
    Assert ($first.WaitForExit(180000)) 'la app se cierra y deja solo su vigilante'
    Assert ((Get-Ids $exe).Count -eq 1) 'queda un solo proceso de la app'

    $playing = Measure-App 'jugando' 40
    Assert ($playing.Private -le 8 -and $playing.Used -le 8 -and $playing.Cpu -le 10) 'jugando gasta lo minimo'

    # Pedirla a media partida la trae sin cerrar el juego, y al volver a esconderse sigue mirando.
    Start-Process -FilePath $exe
    Wait-For 'la app vuelve a media partida' { Get-Windows $exe } | Out-Null
    [void](Find-Button '^Cancha, ')
    Assert ((Get-Windows $exe).Count -eq 1 -and (Get-Windows $game).Count -eq 2) 'vuelve sin cerrar las copias'

    # Ctrl+Shift+F4 cierra todas las copias.
    foreach ($key in 0x11, 0x10, 0x73) { [Tessel.Win]::keybd_event($key, 0, 0, 0) }
    foreach ($key in 0x73, 0x10, 0x11) { [Tessel.Win]::keybd_event($key, 0, 2, 0) }
    Wait-For 'se cierran las dos copias' { -not (Get-Ids $game) } 30 | Out-Null
    Wait-For 'la app vuelve al terminar' { Get-Windows $exe } | Out-Null
    [void](Find-Button '^Cancha, ')
    Assert $true 'vuelve con la biblioteca'
    Close-App

    Start-Process -FilePath $exe
    [void](Find-Button '^Cancha, ' 60)
    Close-App
    Assert (-not (Test-Path (Join-Path $root 'TesselGG_Data/fallos/*'))) 'ningun fallo registrado'
    Write-Host 'Recorrido completo.'
} finally {
    # Solo lo que abrio este recorrido: los dos programas estan en su carpeta.
    foreach ($id in @(Get-Ids $exe) + @(Get-Ids $game)) { if ($id) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue } }
}
