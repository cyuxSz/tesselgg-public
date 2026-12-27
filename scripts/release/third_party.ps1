# Los permisos de cada licencia se comprueban aparte con cargo-deny.
param($Metadata, $App, $Target)

$ErrorActionPreference = 'Stop'

# metadata puede unificar funciones de otros miembros y de pruebas. Pedir a Cargo
# las que usa esta app sola, sin macros de procedimiento ni sus dependencias.
$tree = & cargo tree --locked --offline --manifest-path $App.manifest_path --target $Target `
    -p tessel-ui-gpui --edges "normal,no-proc-macro" --prefix none --format '{p}' --color never
if ($LASTEXITCODE -ne 0) { throw 'No se pudo leer el arbol de dependencias.' }
$active = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
foreach ($line in $tree) {
    if ($line -cnotmatch '^(\S+) v(\S+)') { throw "Paquete desconocido en cargo tree: $line" }
    [void]$active.Add("$($Matches[1]) $($Matches[2])")
}

$packages = @{}
$nodes = @{}
foreach ($package in $Metadata.packages) { $packages[$package.id] = $package }
foreach ($node in $Metadata.resolve.nodes) { $nodes[$node.id] = $node }
$pending = [Collections.Generic.Stack[string]]::new()
$seen = [Collections.Generic.HashSet[string]]::new()
$included = [Collections.Generic.SortedDictionary[string,object]]::new([StringComparer]::Ordinal)
$pending.Push($App.id)
while ($pending.Count) {
    $id = $pending.Pop()
    if (-not $seen.Add($id)) { continue }
    $package = $packages[$id]
    if (-not $package -or -not $nodes[$id]) { throw "Faltan metadatos de $id" }
    $key = "$($package.name) $($package.version)"
    # SDL se compila desde las fuentes y se enlaza dentro de la app.
    if ($package.name -ne 'sdl3-src' -and -not $active.Contains($key)) { continue }
    if ($Metadata.workspace_members -cnotcontains $id -or $package.name -eq 'tessel-handlers') {
        $included.Add($key, $package)
    }
    foreach ($dep in $nodes[$id].deps) {
        if ($package.name -eq 'sdl3-sys' -and $packages[$dep.pkg].name -eq 'sdl3-src') {
            $pending.Push($dep.pkg)
        } else {
            foreach ($kind in $dep.dep_kinds) {
                if (-not $kind.kind -or $kind.kind -eq 'normal') {
                    $pending.Push($dep.pkg)
                    break
                }
            }
        }
    }
}
if (-not $active.Count -or -not $included.Count) { throw 'No se encontraron dependencias de la app.' }

function Get-LicenseFiles($Package) {
    $base = [IO.Path]::GetDirectoryName($Package.manifest_path)
    $paths = [Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    if ($Package.license_file) {
        $file = [IO.Path]::GetFullPath([IO.Path]::Combine($base, $Package.license_file))
        if (-not $file.StartsWith($base + [IO.Path]::DirectorySeparatorChar, [StringComparison]::Ordinal)) {
            throw "Licencia fuera del paquete $($Package.name)"
        }
        [void]$paths.Add($file)
    }
    # Incluir tambien avisos de fuentes en los recursos de la interfaz y la
    # licencia de SDL dentro del directorio de fuentes de la biblioteca.
    $dirs = [Collections.Generic.Stack[string]]::new()
    $dirs.Push($base)
    while ($dirs.Count) {
        $dir = $dirs.Pop()
        foreach ($item in (Get-ChildItem -LiteralPath $dir -Force)) {
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
            if ($item.PSIsContainer) {
                if ($item.Name -match '^(licen[sc]es?|fonts?|assets|resources)$' -or
                    $dir -ne $base -or $Package.name -eq 'gpui-kit-assets' -or
                    ($Package.name -eq 'sdl3-src' -and $item.Name -match '^SDL')) {
                    $dirs.Push($item.FullName)
                }
            } elseif ($item.Extension -in '.c', '.h', '.py', '.rs', '.sh') {
                continue
            } elseif ($item.Name -match '(^|[-_. ])(unlicen[sc]e|licen[sc]es?|copying|copyright|notice|ofl)([-_. ]|$)' -or
                      ([IO.Path]::GetFileName($dir) -match '^licen[sc]es?$' -and $item.Extension -in '', '.md', '.txt')) {
                [void]$paths.Add($item.FullName)
            }
        }
    }
    foreach ($path in $paths) {
        if (-not [IO.File]::Exists($path) -or
            ([IO.File]::GetAttributes($path) -band [IO.FileAttributes]::ReparsePoint)) { continue }
        $text = [IO.File]::ReadAllText($path)
        if (-not [string]::IsNullOrWhiteSpace($text)) {
            $relative = $path.Substring($base.Length + 1).Replace('\', '/')
            "--- $relative ---`n$text"
        }
    }
}

# Estos paquetes no traen su texto: es el que publica cada proyecto en su repositorio.
$texts = @{
    'accesskit' = 'accesskit'; 'accesskit_consumer' = 'accesskit'; 'accesskit_windows' = 'accesskit'
    'gpui-kit' = 'gpui-kit'
    'iroh-base' = 'iroh'; 'iroh-dns' = 'iroh'
    'lyon_geom' = 'lyon'; 'lyon_path' = 'lyon'
    'mac' = 'mac'
    'netwatch' = 'net-tools'; 'portmapper' = 'net-tools'
    'profiling' = 'profiling'
    'rust-i18n-support' = 'rust-i18n'
    'seahash' = 'seahash'
    'svg_fmt' = 'svg_fmt'
    'taffy' = 'taffy'
    'zune-inflate' = 'zune-image'
}

$fonts = Join-Path ([IO.Path]::GetDirectoryName($App.manifest_path)) 'assets/fonts'
$ofl = [IO.File]::ReadAllText((Join-Path $fonts 'ChakraPetch-OFL.txt'))
if ([string]::IsNullOrWhiteSpace($ofl)) { throw 'Falta la licencia de Chakra Petch.' }
"Chakra Petch (SIL OFL-1.1)`n$ofl"
foreach ($entry in $included.GetEnumerator()) {
    $package = $entry.Value
    $license = $package.license
    if ([string]::IsNullOrWhiteSpace($license)) {
        if (-not $package.license_file) { throw "Sin licencia declarada: $($entry.Key)" }
        $license = "see $($package.license_file)"
    }
    $title = $entry.Key
    if ($package.name -eq 'sdl3-src') { $title = "SDL ($title)" }
    "=== $title ===`nLicense: $license"
    $files = @(Get-LicenseFiles $package)
    if ($files.Count) {
        $files
    } elseif ($texts.ContainsKey($package.name)) {
        $text = [IO.File]::ReadAllText([IO.Path]::Combine($PSScriptRoot, 'licencias', "$($texts[$package.name]).txt"))
        if ([string]::IsNullOrWhiteSpace($text)) { throw "Licencia vacia: $title" }
        "--- from the project's repository ---`n$text"
    } else {
        $repo = $package.repository
        if (-not $repo) { $repo = "https://crates.io/crates/$($package.name)/$($package.version)" }
        $warning = "License text not included by $title. Repository: $repo"
        [Console]::Error.WriteLine($warning)
        $warning
    }
}
