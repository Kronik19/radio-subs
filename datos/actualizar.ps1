# radio-subs: actualizador. Lo lanza actualizar.cmd; no hace falta abrirlo a mano.
# Descarga la ultima version publicada en GitHub, comprueba su SHA-256 y
# sustituye el mod. Conserva config.ini, estilo.ini y translate.txt.
param(
    [string]$Repo = 'Kronik19/radio-subs',
    [string]$Mods = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

function Fin([string]$msg, [int]$code) {
    Write-Host ''
    Write-Host $msg
    exit $code
}

$here    = Join-Path $Mods 'radio-subs'
$verFile = Join-Path $here 'version.txt'
$local   = if (Test-Path $verFile) { (Get-Content $verFile -Raw).Trim() } else { '(desconocida)' }

if (Get-Process -Name 'vodka', 'game_scarlett_master' -ErrorAction SilentlyContinue) {
    Fin 'Cierra el juego antes de actualizar / Close the game before updating.' 1
}

Write-Host "radio-subs: version instalada / installed: $local"
try {
    $rels = Invoke-RestMethod -UseBasicParsing -Headers @{ 'User-Agent' = 'radio-subs-updater' } `
        -Uri "https://api.github.com/repos/$Repo/releases?per_page=10"
} catch {
    Fin "No se pudo consultar GitHub / Could not reach GitHub: $($_.Exception.Message)" 2
}
$rel = $rels | Where-Object { -not $_.draft } | Select-Object -First 1
if (-not $rel) { Fin 'No hay versiones publicadas / No releases found.' 2 }
$tag = $rel.tag_name
Write-Host "radio-subs: ultima version / latest: $tag"
function Num([string]$t) {
    if ($t -match '(\d+)\.(\d+)\.(\d+)') { return [version]"$($Matches[1]).$($Matches[2]).$($Matches[3])" }
    return $null
}
$nl = Num $local; $nr = Num $tag
if ($tag -eq $local -or ($nl -and $nr -and $nr -le $nl)) {
    Fin 'Ya tienes la ultima version / Already up to date.' 0
}

$asset = $rel.assets | Where-Object { $_.name -match '\.(rar|zip)$' } | Select-Object -First 1
if (-not $asset) { Fin 'La version no trae paquete / Release has no package.' 2 }
if ($asset.digest -notmatch '^sha256:([0-9a-f]{64})$') {
    Fin 'GitHub no da la huella SHA-256; no se instala / No SHA-256 from GitHub; aborting.' 2
}
$want = $Matches[1]

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("radio-subs-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    $pkg = Join-Path $tmp $asset.name
    Write-Host "Descargando / Downloading $($asset.name)..."
    Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $pkg
    $got = (Get-FileHash -Algorithm SHA256 $pkg).Hash.ToLower()
    if ($got -ne $want) { Fin "Huella incorrecta, no se instala / Hash mismatch: $got" 3 }
    Write-Host 'SHA-256 correcto / verified.'

    $out = Join-Path $tmp 'x'
    New-Item -ItemType Directory -Path $out | Out-Null
    & "$env:SystemRoot\System32\tar.exe" -xf $pkg -C $out
    if ($LASTEXITCODE -ne 0) { Fin 'No se pudo descomprimir / Could not extract.' 3 }
    $newAsi = Join-Path $out 'radio-subs.asi'
    $newDir = Join-Path $out 'radio-subs'
    if (-not (Test-Path $newAsi) -or -not (Test-Path $newDir)) { Fin 'Paquete incompleto / Incomplete package.' 3 }

    # Ajustes del usuario: se conservan si ya existen.
    $keep = 'config.ini', 'estilo.ini', 'translate.txt'
    New-Item -ItemType Directory -Force -Path $here | Out-Null
    foreach ($f in Get-ChildItem -File $newDir) {
        $dst = Join-Path $here $f.Name
        if ($keep -contains $f.Name -and (Test-Path $dst)) { continue }
        Copy-Item -Force $f.FullName $dst
    }
    Copy-Item -Force $newAsi (Join-Path $Mods 'radio-subs.asi')
    $readme = Get-ChildItem -File $out -Filter '*.txt' | Select-Object -First 1
    if ($readme) { Copy-Item -Force $readme.FullName (Join-Path $Mods $readme.Name) }
    Set-Content -Path $verFile -Value $tag -NoNewline
    Fin "Actualizado a / Updated to $tag." 0
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
