# radio-subs: actualizador. Lo lanza actualizar.cmd; no hace falta abrirlo a mano.
# Solo instala versiones firmadas por el autor (RSA-3072, clave publica abajo),
# nunca baja de version, instala todo o nada y conserva config.ini, estilo.ini y translate.txt.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2

$Repo    = 'Kronik19/radio-subs'
$PubMod  = 'ya6KclagVqfSSNvJRYv5mANLzs/3tUTbMWLiVE36uUpQyc0IB9s/ZOmtkK5FPAAgfFNEJiJyqm5nfYgMSziAj88pt7pihL/lXbUWQBxL9LImvCxTInrKXjzqCXeg/O4LfB4logvOhzquGahHY/wVV3hQtTdPT0JLHERMyuxqaB8SrivKkmlL56WQDf1CzpjqwWxKNTIqZ4CaVAa0KuEYn9ovgmhl7PQr+egCmNQ1QH9n7pjhVOOBBOgI+PKJ2l+dL6U0IUw5c7OXv6Z/Y5yb4cLhRHipnOXnDO5o3QMPAfLfZ0wbO9kQTLV+KdCxULCUO00JTElV7rNAJQtsqQapxiZ6I38Gm+Qyk5vnThrpZL/EClEYco4U9wW7lQrVDnxbbdnpZKucsuFMgYlOfU6EG/TEt9p8WVKrVcGg1U+3QP0+l6w+3+LXOVRHFuE5ebHfgrIMuUUCSSuyZ01Q1Lc2vMiiqDwvyucSP9V8tanXcpntXJ7I0fmI8EIfyWH1m5Kh'
$PubExp  = 'AQAB'
$MaxPkg  = 100MB
$MaxSig  = 4KB
$Files   = @('actualizar.cmd', 'actualizar.ps1', 'config.ini', 'en.txt', 'es.txt', 'estilo.ini', 'huellas.bin', 'version.txt')
$Keep    = @('config.ini', 'estilo.ini')
$TagRx   = '\Av([0-9]{1,4})\.([0-9]{1,4})\.([0-9]{1,4})(?:-([0-9A-Za-z.]{1,20}))?\z'

class Fallo : Exception { [int]$Code; Fallo([string]$m, [int]$c) : base($m) { $this.Code = $c } }
function Falla([string]$m, [int]$c = 3) { throw [Fallo]::new($m, $c) }

# --- Versiones (SemVer: 0.1.3-beta < 0.1.3 < 0.1.4-beta) -------------------------------
function Num([string]$t) {
    if ($null -eq $t -or $t -cnotmatch $TagRx) { return $null }
    $pre = if ($Matches[4]) { $Matches[4] } else { '' }
    return [pscustomobject]@{ V = [version]"$([int]$Matches[1]).$([int]$Matches[2]).$([int]$Matches[3])"; Pre = $pre }
}
function Compara($a, $b) {
    $c = $a.V.CompareTo($b.V); if ($c -ne 0) { return [math]::Sign($c) }
    if ($a.Pre -ceq $b.Pre) { return 0 }
    if ($a.Pre -eq '') { return 1 }; if ($b.Pre -eq '') { return -1 }
    $x = $a.Pre.Split('.'); $y = $b.Pre.Split('.')
    for ($i = 0; $i -lt [math]::Min($x.Count, $y.Count); $i++) {
        $nx = $x[$i] -cmatch '\A[0-9]+\z'; $ny = $y[$i] -cmatch '\A[0-9]+\z'
        if ($nx -and $ny) { $c = ([long]$x[$i]).CompareTo([long]$y[$i]) }
        elseif ($nx) { $c = -1 } elseif ($ny) { $c = 1 }
        else { $c = [string]::CompareOrdinal($x[$i], $y[$i]) }
        if ($c -ne 0) { return [math]::Sign($c) }
    }
    return [math]::Sign($x.Count - $y.Count)
}

# --- Firma -----------------------------------------------------------------------------
function Test-Firma([IO.Stream]$Datos, [string]$Tag, [string]$Nombre, [string]$FirmaB64, [string]$Mod = $PubMod) {
    try {
        $sig = [Convert]::FromBase64String($FirmaB64.Trim())
        if ($sig.Length -ne 384) { return $false }
        $p = New-Object System.Security.Cryptography.RSAParameters
        $p.Modulus = [Convert]::FromBase64String($Mod); $p.Exponent = [Convert]::FromBase64String($PubExp)
        $rsa = New-Object System.Security.Cryptography.RSACryptoServiceProvider
        $rsa.PersistKeyInCsp = $false; $rsa.ImportParameters($p)
        $Datos.Position = 0
        $sha = [Security.Cryptography.SHA256]::Create()
        $hash = -join ($sha.ComputeHash($Datos) | ForEach-Object { $_.ToString('x2') })
        $msg = [Text.Encoding]::UTF8.GetBytes("radio-subs`n$Tag`n$Nombre`n$hash`n")
        return [bool]$rsa.VerifyData($msg, $sig, [Security.Cryptography.HashAlgorithmName]::SHA256,
                                     [Security.Cryptography.RSASignaturePadding]::Pkcs1)
    } catch { return $false }
}

function Sin-Enlace([string]$Ruta) {
    if ((Test-Path -LiteralPath $Ruta) -and ((Get-Item -LiteralPath $Ruta -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        Falla "Ruta con enlace, no se toca / Link found: $Ruta"
    }
}

# Descarga con tope de tamano durante la propia descarga.
function Baja([string]$Uri, [string]$Out, [long]$Max) {
    $req = [Net.HttpWebRequest]::Create($Uri)
    $req.UserAgent = 'radio-subs-updater'; $req.AllowAutoRedirect = $true; $req.Timeout = 60000
    $res = $req.GetResponse()
    try {
        if ($res.ResponseUri.Scheme -ne 'https') { Falla 'Descarga no segura / Insecure download.' }
        $in = $res.GetResponseStream(); $fs = [IO.File]::Open($Out, 'CreateNew', 'Write', 'None')
        try {
            $buf = New-Object byte[] 65536; $tot = 0L
            while (($n = $in.Read($buf, 0, $buf.Length)) -gt 0) {
                $tot += $n; if ($tot -gt $Max) { Falla 'Descarga demasiado grande / Download too large.' }
                $fs.Write($buf, 0, $n)
            }
        } finally { $fs.Dispose(); $in.Dispose() }
    } finally { $res.Close() }
}

# Comprueba firma, extrae, valida y aplica (todo o nada). $Mods = carpeta mods de VODKA.
function Instala([string]$Pkg, [string]$Tag, [string]$Nombre, [string]$Firma, [string]$Mods, [string]$Mod = $PubMod) {
    $here = Join-Path $Mods 'radio-subs'
    $work = Split-Path -Parent $Pkg
    # El rar queda abierto y bloqueado contra escritura desde la firma hasta el final de la extraccion.
    $fs = [IO.File]::Open($Pkg, 'Open', 'Read', 'Read')
    try {
        if (-not (Test-Firma $fs $Tag $Nombre $Firma $Mod)) { Falla 'FIRMA INCORRECTA: no se instala nada / BAD SIGNATURE: nothing installed.' }
        Write-Host 'Firma del autor correcta / Author signature verified.'
        $out = Join-Path $work 'x'; New-Item -ItemType Directory -Path $out | Out-Null
        & "$env:SystemRoot\System32\tar.exe" -xf $Pkg -C $out 2>$null
        if ($LASTEXITCODE -ne 0) { Falla 'No se pudo descomprimir / Could not extract.' }
    } finally { $fs.Dispose() }

    # Inventario exacto: ni mas ni menos.
    $esperado = @('LEEME - README.txt', 'radio-subs', 'radio-subs.asi') + ($Files | ForEach-Object { "radio-subs/$_" }) | Sort-Object
    $real = @(Get-ChildItem -LiteralPath $out -Recurse -Force | ForEach-Object {
        if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { Falla "Enlace en el paquete / Link in package: $($_.Name)" }
        $_.FullName.Substring($out.Length + 1).Replace('\', '/') }) | Sort-Object
    if (Compare-Object $esperado $real -CaseSensitive) { Falla 'Contenido inesperado / Unexpected package content.' }
    if ((Get-Content -LiteralPath "$out\radio-subs\version.txt" -Raw).Trim() -cne $Tag) { Falla 'version.txt no coincide / version mismatch.' }

    # Destinos: ninguno puede ser un enlace.
    foreach ($r in @($Mods, $here, (Join-Path $Mods 'radio-subs.asi'), (Join-Path $Mods 'LEEME - README.txt'))) { Sin-Enlace $r }
    foreach ($f in $Files) { Sin-Enlace (Join-Path $here $f) }

    # Plan de copia (version.txt va al final, aparte).
    $plan = @(@{ S = "$out\radio-subs.asi"; D = (Join-Path $Mods 'radio-subs.asi') },
              @{ S = "$out\LEEME - README.txt"; D = (Join-Path $Mods 'LEEME - README.txt') })
    foreach ($f in $Files) {
        $d = Join-Path $here $f
        if ($f -eq 'version.txt' -or ($Keep -contains $f -and (Test-Path -LiteralPath $d))) { continue }
        $plan += @{ S = "$out\radio-subs\$f"; D = $d }
    }
    New-Item -ItemType Directory -Force -Path $here | Out-Null
    $bak = Join-Path $work 'copia'; New-Item -ItemType Directory -Path $bak | Out-Null
    $hecho = @()
    try {
        $i = 0
        foreach ($p in $plan) {
            $b = Join-Path $bak ($i++).ToString()
            if (Test-Path -LiteralPath $p.D) { Copy-Item -LiteralPath $p.D -Destination $b }
            $hecho += @{ D = $p.D; B = $b }
            Copy-Item -Force -LiteralPath $p.S -Destination $p.D
        }
        Copy-Item -Force -LiteralPath "$out\radio-subs\version.txt" -Destination (Join-Path $here 'version.txt')
    } catch {
        foreach ($h in $hecho) {
            if (Test-Path -LiteralPath $h.B) { Copy-Item -Force -LiteralPath $h.B -Destination $h.D -ErrorAction SilentlyContinue }
            else { Remove-Item -Force -LiteralPath $h.D -ErrorAction SilentlyContinue }
        }
        Falla "Error al instalar; se ha dejado todo como estaba / Install failed, rolled back: $($_.Exception.Message)"
    }
}

# Permite cargar las funciones sin ejecutar nada (tests).
if ($MyInvocation.InvocationName -eq '.') { return }

$code = 0
$tmp = $null
try {
    if ((Split-Path -Leaf $PSScriptRoot) -cne 'radio-subs') { Falla 'Este actualizador tiene que estar en mods\radio-subs.' }
    $Mods = Split-Path -Parent $PSScriptRoot
    $verFile = Join-Path $PSScriptRoot 'version.txt'
    $local = if (Test-Path -LiteralPath $verFile -PathType Leaf) { (Get-Content -LiteralPath $verFile -Raw).Trim() } else { '' }
    $nl = Num $local
    if (-not $nl) { Falla 'No se reconoce la version instalada; descarga el rar a mano / Unknown installed version; reinstall manually from GitHub.' 2 }
    if (Get-Process -Name 'vodka', 'game_scarlett_master' -ErrorAction SilentlyContinue) {
        Falla 'Cierra el juego antes de actualizar / Close the game before updating.' 1
    }
    Write-Host "radio-subs: version instalada / installed: $local"

    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    try {
        $rels = Invoke-RestMethod -UseBasicParsing -Headers @{ 'User-Agent' = 'radio-subs-updater' } `
            -Uri "https://api.github.com/repos/$Repo/releases?per_page=30"
    } catch { Falla "No se pudo consultar GitHub / Could not reach GitHub: $($_.Exception.Message)" 2 }

    # La mayor version valida publicada (no la primera de la lista).
    $mejor = $null; $nm = $null
    foreach ($r in @($rels)) {
        if ($r.draft -isnot [bool] -or $r.draft -or $r.tag_name -isnot [string]) { continue }
        $n = Num $r.tag_name
        if ($n -and (-not $nm -or (Compara $n $nm) -gt 0)) { $mejor = $r; $nm = $n }
    }
    if (-not $mejor) { Falla 'No hay versiones publicadas / No releases found.' 2 }
    $tag = $mejor.tag_name
    Write-Host "radio-subs: ultima version / latest: $tag"
    if ((Compara $nm $nl) -le 0) { Write-Host ''; Write-Host 'Ya tienes la ultima version / Already up to date.'; exit 0 }

    $nombre = 'radio-subs-' + $tag.Substring(1) + '.rar'
    $asset = @($mejor.assets | Where-Object { $_.name -is [string] -and $_.name -ceq $nombre })
    $sigA  = @($mejor.assets | Where-Object { $_.name -is [string] -and $_.name -ceq "$nombre.sig" })
    if ($asset.Count -ne 1) { Falla 'La version no trae paquete / Release has no package.' 2 }
    if ($sigA.Count -ne 1) { Falla 'La version no esta firmada; no se instala / Release is not signed; aborting.' }
    $base = "https://github.com/$Repo/releases/download/$tag/"
    if ($asset[0].browser_download_url -cne "$base$nombre" -or $sigA[0].browser_download_url -cne "$base$nombre.sig") {
        Falla 'Enlace de descarga sospechoso / Suspicious URL.'
    }

    $tmp = Join-Path $env:LOCALAPPDATA ('Temp\radio-subs-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    $pkg = Join-Path $tmp $nombre; $sigFile = Join-Path $tmp 'firma.sig'
    Write-Host "Descargando / Downloading $nombre..."
    Baja $sigA[0].browser_download_url $sigFile $MaxSig
    Baja $asset[0].browser_download_url $pkg $MaxPkg
    Instala $pkg $tag $nombre ([IO.File]::ReadAllText($sigFile)) $Mods
    Write-Host ''; Write-Host "Actualizado a / Updated to $tag."
} catch [Fallo] {
    Write-Host ''; Write-Host $_.Exception.Message; $code = $_.Exception.Code
} catch {
    Write-Host ''; Write-Host "Error: $($_.Exception.Message) (no se ha instalado nada / nothing installed)"; $code = 3
} finally {
    if ($tmp) { Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue }
}
exit $code
