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
$MaxApi  = 2MB
$Files   = @('actualizar.cmd', 'actualizar.ps1', 'config.ini', 'en.txt', 'es.txt', 'estilo.ini', 'huellas.bin', 'version.txt')
$Keep    = @('config.ini', 'estilo.ini')
# SemVer 2.0 estricto (sin metadatos +build). Numeros limitados para no desbordar.
$Id      = '(?:0|[1-9][0-9]{0,8}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)'
$TagRx   = "\Av(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,3})\.(0|[1-9][0-9]{0,3})(?:-($Id(?:\.$Id)*))?\z"

class Fallo : Exception { [int]$Code; Fallo([string]$m, [int]$c) : base($m) { $this.Code = $c } }
function Falla([string]$m, [int]$c = 3) { throw [Fallo]::new($m, $c) }

# --- Versiones (0.1.3-beta < 0.1.3-beta.2 < 0.1.3 < 0.1.4-beta) ---------------------------
function Num($t) {
    if ($t -isnot [string] -or $t.Length -gt 48 -or $t -cnotmatch $TagRx) { return $null }
    $pre = if ($Matches.Count -gt 4 -and $Matches[4]) { [string]$Matches[4] } else { '' }
    return [pscustomobject]@{ V = [version]"$($Matches[1]).$($Matches[2]).$($Matches[3])"; Pre = $pre }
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

# Un destino solo puede ser: inexistente, o un fichero normal sin enlaces (ni simbolicos ni duros).
function Destino-Ok([string]$Ruta) {
    if (-not (Test-Path -LiteralPath $Ruta)) { return }
    $it = Get-Item -LiteralPath $Ruta -Force
    if ($it.PSIsContainer -or ($it.Attributes -band [IO.FileAttributes]::ReparsePoint)) { Falla "Destino no valido / Invalid target: $Ruta" }
    $n = & "$env:SystemRoot\System32\fsutil.exe" hardlink list $Ruta 2>$null
    if ($LASTEXITCODE -ne 0 -or @($n).Count -ne 1) { Falla "Destino con enlaces, no se toca / Hard-linked target: $Ruta" }
}
function Carpeta-Ok([string]$Ruta) {
    $it = Get-Item -LiteralPath $Ruta -Force
    if (-not $it.PSIsContainer -or ($it.Attributes -band [IO.FileAttributes]::ReparsePoint)) { Falla "Carpeta no valida / Invalid folder: $Ruta" }
}

# Descarga con tope de tamano durante la propia descarga; solo https y sin salir de GitHub.
function Baja([string]$Uri, [string]$Out, [long]$Max) {
    $req = [Net.HttpWebRequest]::Create($Uri)
    $req.UserAgent = 'radio-subs-updater'; $req.AllowAutoRedirect = $true; $req.MaximumAutomaticRedirections = 5; $req.Timeout = 60000
    $res = $req.GetResponse()
    try {
        $h = $res.ResponseUri.Host
        if ($res.ResponseUri.Scheme -cne 'https' -or -not ($h -ceq 'github.com' -or $h -ceq 'api.github.com' -or $h.EndsWith('.githubusercontent.com'))) {
            Falla 'Descarga no segura / Insecure download.'
        }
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

    # Inventario exacto, con tipos: una carpeta radio-subs y ficheros normales, ni mas ni menos.
    $esperado = @('LEEME - README.txt', 'radio-subs', 'radio-subs.asi') + ($Files | ForEach-Object { "radio-subs/$_" }) | Sort-Object
    $real = @(Get-ChildItem -LiteralPath $out -Recurse -Force | ForEach-Object {
        $rel = $_.FullName.Substring($out.Length + 1).Replace('\', '/')
        if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { Falla "Enlace en el paquete / Link in package: $rel" }
        if ($_.PSIsContainer -ne ($rel -ceq 'radio-subs')) { Falla "Tipo inesperado / Unexpected type: $rel" }
        $rel }) | Sort-Object
    if (Compare-Object $esperado $real -CaseSensitive) { Falla 'Contenido inesperado / Unexpected package content.' }
    if ((Get-Content -LiteralPath "$out\radio-subs\version.txt" -Raw).Trim() -cne $Tag) { Falla 'version.txt no coincide / version mismatch.' }

    # Destinos.
    Carpeta-Ok $Mods
    if (Test-Path -LiteralPath $here) { Carpeta-Ok $here } else { New-Item -ItemType Directory -Path $here | Out-Null }
    # El LEEME va dentro de radio-subs\: el de mods\ puede ser de otro mod y no se toca.
    $plan = @(@{ S = (Join-Path $out 'radio-subs.asi'); D = (Join-Path $Mods 'radio-subs.asi') },
    #
              @{ S = "$out\LEEME - README.txt"; D = (Join-Path $here 'LEEME - README.txt') })
    foreach ($f in $Files) {
        $d = Join-Path $here $f
        Destino-Ok $d   # tambien los que se conservan (un config.ini que sea carpeta no vale)
        if ($f -eq 'version.txt' -or ($Keep -contains $f -and (Test-Path -LiteralPath $d))) { continue }
        $plan += @{ S = "$out\radio-subs\$f"; D = $d }
    }
    $plan += @{ S = "$out\radio-subs\version.txt"; D = (Join-Path $here 'version.txt') }   # siempre la ultima
    foreach ($p in $plan) { Destino-Ok $p.D }

    # 1) Copiar todo junto a su destino como .rs-new (sin tocar nada aun).
    $id = [guid]::NewGuid().ToString('N').Substring(0, 8)
    foreach ($p in $plan) { $p.N = "$($p.D).rs-new-$id"; $p.B = "$($p.D).rs-bak-$id"; $p.Movido = $false; $p.Puesto = $false }
    try {
        foreach ($p in $plan) { [IO.File]::Copy($p.S, $p.N, $false) }
        # 2) Sustituir por renombrado: el fichero viejo se aparta (nunca se sobrescribe) y el nuevo ocupa su sitio.
        foreach ($p in $plan) {
            if (Test-Path -LiteralPath $p.D) { [IO.File]::Move($p.D, $p.B); $p.Movido = $true }
            [IO.File]::Move($p.N, $p.D); $p.Puesto = $true
        }
    } catch {
        $err = $_.Exception.Message; $mal = @()
        [array]::Reverse($plan)
        foreach ($p in $plan) {
            try {
                if ($p.Puesto) { [IO.File]::Delete($p.D) }
                if ($p.Movido) { [IO.File]::Move($p.B, $p.D) }
                if (Test-Path -LiteralPath $p.N) { [IO.File]::Delete($p.N) }
            } catch { $mal += $p.D }
        }
        if ($mal.Count) {
            Falla "Error al instalar y no se pudo restaurar todo; copias en *.rs-bak-$id / Install failed, partial restore: $($mal -join ', ') ($err)"
        }
        Falla "Error al instalar; se ha dejado todo como estaba / Install failed, rolled back: $err"
    }
    $quedan = @()
    foreach ($p in $plan) {
        if ($p.Movido) {
            try { [IO.File]::SetAttributes($p.B, 'Normal'); [IO.File]::Delete($p.B) } catch { $quedan += $p.B }
        }
    }
    if ($quedan.Count) { Write-Host "Aviso: no se pudo borrar la copia anterior de / Could not remove old copy: $($quedan -join ', ')" }
}

# Restos de una actualizacion interrumpida: se avisa, nunca se borran solos.
function Avisa-Restos([string]$Mods) {
    $r = @(Get-ChildItem -LiteralPath $Mods -Recurse -Depth 1 -Force -File -ErrorAction SilentlyContinue |
           Where-Object { $_.Name -cmatch '\.rs-(new|bak)-[0-9a-f]{8}\z' })
    if ($r.Count) {
        Write-Host 'Aviso: hay restos de una actualizacion interrumpida (*.rs-bak-* son copias de tus ficheros anteriores):'
        $r | ForEach-Object { Write-Host "  $($_.FullName)" }
    }
}

# Permite cargar las funciones sin ejecutar nada (tests).
if ($MyInvocation.InvocationName -eq '.') { return }

$code = 0
$tmp = $null
$mutex = $null
try {
    # Una sola actualizacion a la vez en este PC.
    $mutex = New-Object Threading.Mutex($false, 'Local\radio-subs-actualizar')
    try { $libre = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $libre = $true }
    if (-not $libre) { $mutex = $null; Falla 'Ya hay otra actualizacion en marcha / Another update is running.' 1 }
    $Mods = Split-Path -Parent $PSScriptRoot
    if ((Split-Path -Leaf $PSScriptRoot) -cne 'radio-subs' -or (Split-Path -Leaf $Mods) -ne 'mods') {
        Falla 'Este actualizador tiene que estar en mods\radio-subs.'
    }
    Carpeta-Ok $Mods; Carpeta-Ok $PSScriptRoot
    $verFile = Join-Path $PSScriptRoot 'version.txt'
    $local = if (Test-Path -LiteralPath $verFile -PathType Leaf) { ([string](Get-Content -LiteralPath $verFile -Raw)).Trim() } else { '' }
    $nl = Num $local
    if (-not $nl) { Falla 'No se reconoce la version instalada; descarga el rar a mano / Unknown installed version; reinstall manually from GitHub.' 2 }
    if (Get-Process -Name 'vodka', 'game_scarlett_master' -ErrorAction SilentlyContinue) {
        Falla 'Cierra el juego antes de actualizar / Close the game before updating.' 1
    }
    Write-Host "radio-subs: version instalada / installed: $local"
    Avisa-Restos $Mods

    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $tmp = Join-Path $env:LOCALAPPDATA ('Temp\radio-subs-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null

    # La mayor version valida publicada, recorriendo todas las paginas.
    $mejor = $null; $nm = $null
    for ($page = 1; $page -le 10; $page++) {
        $j = Join-Path $tmp "rel$page.json"
        try { Baja "https://api.github.com/repos/$Repo/releases?per_page=100&page=$page" $j $MaxApi }
        catch [Fallo] { throw } catch { Falla "No se pudo consultar GitHub / Could not reach GitHub: $($_.Exception.Message)" 2 }
        # En PowerShell 5.1 ConvertFrom-Json devuelve la lista entera como un solo objeto: se desenrolla aqui.
        $json = ConvertFrom-Json ([IO.File]::ReadAllText($j))
        if ($json -isnot [array]) { Falla 'Respuesta de GitHub no valida / Invalid GitHub response.' 2 }
        $rels = @($json | ForEach-Object { $_ })
        foreach ($r in $rels) {
            if ($r -isnot [pscustomobject]) { continue }
            $props = @($r.PSObject.Properties | ForEach-Object { $_.Name })
            if ($props -notcontains 'draft' -or $props -notcontains 'tag_name' -or $props -notcontains 'assets') { continue }
            if ($r.draft -isnot [bool] -or $r.draft -or $r.tag_name -isnot [string]) { continue }
            $n = Num $r.tag_name
            if ($n -and (-not $nm -or (Compara $n $nm) -gt 0)) { $mejor = $r; $nm = $n }
        }
        if ($rels.Count -lt 100) { break }
        if ($page -eq 10) { Falla 'Demasiadas versiones; consulta incompleta / Too many releases; incomplete query.' 2 }
    }
    if (-not $mejor) { Falla 'No hay versiones publicadas / No releases found.' 2 }
    $tag = [string]$mejor.tag_name
    Write-Host "radio-subs: ultima version / latest: $tag"
    if ((Compara $nm $nl) -le 0) { Write-Host ''; Write-Host 'Ya tienes la ultima version / Already up to date.'; exit 0 }

    $nombre = 'radio-subs-' + $tag.Substring(1) + '.rar'
    if ($mejor.assets -isnot [array]) { Falla 'La version no trae paquete / Release has no package.' 2 }
    $names = @(@($mejor.assets) | Where-Object { $_ -is [pscustomobject] -and @($_.PSObject.Properties | ForEach-Object { $_.Name }) -contains 'name' -and $_.name -is [string] } | ForEach-Object { $_.name })
    if (@($names | Where-Object { $_ -ceq $nombre }).Count -ne 1) { Falla 'La version no trae paquete / Release has no package.' 2 }
    if (@($names | Where-Object { $_ -ceq "$nombre.sig" }).Count -ne 1) { Falla 'La version no esta firmada; no se instala / Release is not signed; aborting.' }
    # Las URLs se construyen aqui; no se usa ninguna que venga de la API.
    $base = "https://github.com/$Repo/releases/download/$tag/"

    $pkg = Join-Path $tmp $nombre; $sigFile = Join-Path $tmp 'firma.sig'
    Write-Host "Descargando / Downloading $nombre..."
    Baja "$base$nombre.sig" $sigFile $MaxSig
    Baja "$base$nombre" $pkg $MaxPkg
    # Revalidar justo antes de tocar nada.
    if (Get-Process -Name 'vodka', 'game_scarlett_master' -ErrorAction SilentlyContinue) {
        Falla 'Cierra el juego antes de actualizar / Close the game before updating.' 1
    }
    $ahora = Num (([string](Get-Content -LiteralPath $verFile -Raw)).Trim())
    if (-not $ahora -or (Compara $ahora $nl) -ne 0) { Falla 'La version instalada ha cambiado; vuelve a ejecutar / Installed version changed; run again.' 1 }
    Instala $pkg $tag $nombre ([IO.File]::ReadAllText($sigFile)) $Mods
    Write-Host ''; Write-Host "Actualizado a / Updated to $tag."
} catch [Fallo] {
    Write-Host ''; Write-Host $_.Exception.Message; $code = $_.Exception.Code
} catch {
    Write-Host ''; Write-Host "Error: $($_.Exception.Message) (no se ha instalado nada / nothing installed)"; $code = 3
} finally {
    if ($tmp) { Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue }
    if ($mutex) { try { $mutex.ReleaseMutex() } catch { }; $mutex.Dispose() }
}
exit $code
