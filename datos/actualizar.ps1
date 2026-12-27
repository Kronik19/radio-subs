# radio-subs: actualizador. Lo lanza actualizar.cmd; no hace falta abrirlo a mano.
# Solo instala versiones firmadas por el autor (RSA-3072, clave publica abajo),
# nunca baja de version, instala todo o nada y conserva config.ini, estilo.ini y translate.txt.
param([string]$Modo = 'preguntar')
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
    #\r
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

# --- Eleccion de vias, extras de VISE y dependencias oficiales -----------------
# Paquete universal: los extras de VISE viajan como tar.gz pegado al final de
# radio-subs.asi (mismo inventario que acepta el actualizador viejo). El
# actualizador nuevo los extrae a mods\radio-subs\extras\ y, si detecta VISE,
# copia el proxy a plugins\, el script a scripts\ y el kit ui_kit solo si falta.
$ExtraMagia = 'RADIOSUBSXTRAS01'

function Es-Castellano {
    $c = [Globalization.CultureInfo]::CurrentUICulture
    if ($null -eq $c) { return $false }
    return ($c.TwoLetterISOLanguageName -match '^es$')
}

function Lee-Menus([string]$Config) {
    if (-not (Test-Path -LiteralPath $Config -PathType Leaf)) { return $null }
    try {
        foreach ($line in [IO.File]::ReadAllLines($Config)) {
            $t = $line.Trim()
            if ($t -cmatch '^menus\s*=(.*)$') { return ([string]$Matches[1]).Trim() }
        }
    } catch { return $null }
    return $null
}

function Normaliza-Menus([string]$Valor) {
    if ($null -eq $Valor) { return '' }
    $parts = @($Valor.ToLowerInvariant() -split '[,; ]+' | Where-Object { $_ -ne '' } | Sort-Object -Unique)
    return ($parts -join ',')
}

function Escribe-Menus([string]$Config, [string]$Valor) {
    $existe = Test-Path -LiteralPath $Config -PathType Leaf
    if ($existe) { Destino-Ok $Config }
    $txt = if ($existe) { [IO.File]::ReadAllText($Config) } else { '' }
    $bom = ''
    if ($txt.Length -gt 0 -and [int]$txt[0] -eq 0xFEFF) { $bom = [string][char]0xFEFF; $txt = $txt.Substring(1) }
    $eol = if ($txt.Contains("`r`n")) { "`r`n" } elseif ($txt.Contains("`n")) { "`n" } else { "`r`n" }
    $lines = [regex]::Split($txt, '(?<=\n)')
    $out = New-Object Text.StringBuilder
    $found = $false
    foreach ($line in $lines) {
        if ($line -match '^[ \t]*menus[ \t]*=') {
            $le = if ($line.EndsWith("`r`n")) { "`r`n" } elseif ($line.EndsWith("`n")) { "`n" } else { '' }
            [void]$out.Append("menus=$Valor$le")
            $found = $true
        } else {
            [void]$out.Append($line)
        }
    }
    if (-not $found) {
        $body = $out.ToString()
        if ($body.Length -gt 0 -and -not $body.EndsWith("`n")) { [void]$out.Append($eol) }
        [void]$out.Append("menus=$Valor$eol")
    }
    $dir = Split-Path -Parent $Config
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    $tmp = Join-Path $dir ('.config-menus-' + [guid]::NewGuid().ToString('N') + '.tmp')
    try {
        [IO.File]::WriteAllText($tmp, ($bom + $out.ToString()), (New-Object Text.UTF8Encoding($false)))
        [IO.File]::Copy($tmp, $Config, $true)
    } finally {
        if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue }
    }
}

function Detecta-Entorno([string]$Mods) {
    $root = Split-Path -Parent $Mods
    $f = { param($rel) Test-Path -LiteralPath (Join-Path $root $rel) -PathType Leaf }
    $vise = (& $f 'vise_core.dll') -or (& $f 'plugins/vise-luau.asi')
    $kit = & $f 'scripts\lib\ui_kit.luau'
    $proxy = & $f 'plugins\radio-subs-vise.asi'
    $oldBridge = & $f 'plugins\radio-subs.asi'
    $bridge = $proxy -or $oldBridge
    $script = & $f 'scripts\radio_subs_settings.luau'
    $apps = & $f 'plugins\vise-mod-settings.asi'
    return [pscustomobject]@{
        Root = $root; Vise = [bool]$vise; UiKit = [bool]$kit; Bridge = [bool]$bridge
        Proxy = [bool]$proxy; OldBridge = [bool]$oldBridge
        Script = [bool]$script; ViseApps = [bool]$apps
    }
}

# Comprueba si un fichero es un PE que exporta radio_subs_settings_version
# (nuestro puente/plugin viejo). Nunca se asume por el nombre.
function Leer-Pe([byte[]]$b, [int]$o, [int]$n) {
    if ($o -lt 0 -or $n -le 0 -or $o + $n -gt $b.Length) { return $null }
    try {
        if ($n -eq 2) { return [int][BitConverter]::ToUInt16($b, $o) }
        if ($n -eq 4) { return [uint32][BitConverter]::ToUInt32($b, $o) }
    } catch { return $null }
    return $null
}

function Es-PluginNuestro([string]$Ruta) {
    try {
        if (-not (Test-Path -LiteralPath $Ruta -PathType Leaf)) { return $false }
        $b = [IO.File]::ReadAllBytes($Ruta)
        if ($b.Length -lt 0x40 -or $b[0] -ne 0x4D -or $b[1] -ne 0x5A) { return $false }
        $pe = Leer-Pe $b 0x3C 4
        if ($null -eq $pe -or $pe -lt 0 -or $pe + 24 -gt $b.Length) { return $false }
        if ($b[$pe] -ne 0x50 -or $b[$pe + 1] -ne 0x45 -or $b[$pe + 2] -ne 0 -or $b[$pe + 3] -ne 0) { return $false }
        $coff = $pe + 4
        $nsec = Leer-Pe $b ($coff + 2) 2
        $optSize = Leer-Pe $b ($coff + 16) 2
        if ($null -eq $nsec -or $null -eq $optSize) { return $false }
        $opt = $coff + 20
        $magic = Leer-Pe $b $opt 2
        if ($magic -ne 0x10B -and $magic -ne 0x20B) { return $false }
        $ddOff = if ($magic -eq 0x20B) { $opt + 112 } else { $opt + 96 }
        $expRva = Leer-Pe $b $ddOff 4
        $expSize = Leer-Pe $b ($ddOff + 4) 4
        if ($null -eq $expRva -or $null -eq $expSize -or $expRva -eq 0 -or $expSize -eq 0) { return $false }
        $secOff = $opt + $optSize
        $secs = @()
        for ($i = 0; $i -lt $nsec; $i++) {
            $s = $secOff + $i * 40
            if ($s + 40 -gt $b.Length) { return $false }
            $secs += @{
                VSize = [uint64](Leer-Pe $b ($s + 8) 4)
                VA = [uint64](Leer-Pe $b ($s + 12) 4)
                RawSize = [uint64](Leer-Pe $b ($s + 16) 4)
                Ptr = [uint64](Leer-Pe $b ($s + 20) 4)
            }
        }
        $rva2off = {
            param([uint64]$rva)
            foreach ($s in $secs) {
                $len = [Math]::Max($s.VSize, $s.RawSize)
                if ($rva -ge $s.VA -and $rva -lt ($s.VA + $len)) {
                    $off = $s.Ptr + ($rva - $s.VA)
                    if ($off -lt [uint64]$b.Length) { return [int]$off }
                }
            }
            return -1
        }
        $expOff = & $rva2off ([uint64]$expRva)
        if ($expOff -lt 0 -or $expOff + 40 -gt $b.Length) { return $false }
        $nameCount = Leer-Pe $b ($expOff + 24) 4
        $namesRva = Leer-Pe $b ($expOff + 32) 4
        if ($null -eq $nameCount -or $null -eq $namesRva) { return $false }
        $namesOff = & $rva2off ([uint64]$namesRva)
        if ($namesOff -lt 0) { return $false }
        for ($i = 0; $i -lt [int]$nameCount; $i++) {
            $entry = Leer-Pe $b ($namesOff + $i * 4) 4
            if ($null -eq $entry) { break }
            $nameOff = & $rva2off ([uint64]$entry)
            if ($nameOff -lt 0 -or $nameOff -ge $b.Length) { continue }
            $end = $nameOff
            while ($end -lt $b.Length -and $b[$end] -ne 0) { $end++ }
            if ($end -gt $nameOff) {
                $name = [Text.Encoding]::ASCII.GetString($b, $nameOff, $end - $nameOff)
                if ($name -ceq 'radio_subs_settings_version') { return $true }
            }
        }
        return $false
    } catch { return $false }
}

# Retira solo nuestro plugins\radio-subs.asi viejo (el que exporta
# radio_subs_settings_version) renombrandolo a .antes-proxy, con rollback.
function Migra-PluginViejo([string]$Root) {
    $old = Join-Path $Root 'plugins\radio-subs.asi'
    if (-not (Test-Path -LiteralPath $old -PathType Leaf)) { return }
    if (-not (Es-PluginNuestro $old)) { return }
    $bak = Join-Path $Root 'plugins\radio-subs.asi.antes-proxy'
    Destino-Ok $old
    Destino-Ok $bak
    $prev = $null
    if (Test-Path -LiteralPath $bak) {
        $prev = $bak + '.rs-prev-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
        [IO.File]::Move($bak, $prev)
    }
    try {
        [IO.File]::Move($old, $bak)
    } catch {
        if ($prev -and (Test-Path -LiteralPath $prev)) {
            try { [IO.File]::Move($prev, $bak) } catch { }
        }
        throw
    }
    if ($prev) { try { Remove-Item -LiteralPath $prev -Force } catch { } }
}

function Opciones-Via {
    return @(
        [pscustomobject]@{ Id = 'auto'; Valor = 'auto'
            Es = 'Recomendada: menu F4 superpuesto y las vias de VISE que detecte instaladas.'
            En = 'Recommended: F4 overlay menu plus whichever VISE routes are detected.' }
        [pscustomobject]@{ Id = 'f4'; Valor = 'f4'
            Es = 'Solo menu F4 superpuesto en el juego. No necesita nada.'
            En = 'F4 overlay menu only. Needs nothing.' }
        [pscustomobject]@{ Id = 'vise'; Valor = 'f4,vise_kit'
            Es = 'F4 + pagina de ajustes de VISE con aspecto del juego (F6 y F10). Necesita VISE 0.6+ y su ui_kit.'
            En = 'F4 + VISE settings page styled like the game (F6 and F10). Needs VISE 0.6+ and its ui_kit.' }
        [pscustomobject]@{ Id = 'vise-apps'; Valor = 'f4,vise_apps'
            Es = 'F4 + pestana dentro de los Ajustes del juego. Necesita VISE 0.6+ y vise-apps 0.2.0.'
            En = 'F4 + tab inside the game Settings. Needs VISE 0.6+ and vise-apps 0.2.0.' }
        [pscustomobject]@{ Id = 'todo'; Valor = 'f4,vise_kit,vise_apps'
            Es = 'Todas: F4 + pagina de VISE (F6/F10) + pestana en Ajustes. Necesita VISE y vise-apps 0.2.0.'
            En = 'All: F4 + VISE page (F6/F10) + Settings tab. Needs VISE and vise-apps 0.2.0.' }
    )
}

function Busca-Opcion([string]$Id) {
    foreach ($o in (Opciones-Via)) { if ($o.Id -ceq $Id) { return $o } }
    return $null
}

function Recomienda-Via($Entorno, [string]$Config) {
    $actual = Lee-Menus $Config
    if ($null -ne $actual -and $actual.Trim() -ne '') {
        $n = Normaliza-Menus $actual
        $map = @{
            'f4' = 'f4'
            'f4,vise_kit' = 'vise'; 'vise_kit,f4' = 'vise'
            'f4,vise_apps' = 'vise-apps'; 'vise_apps,f4' = 'vise-apps'
            'f4,vise_apps,vise_kit' = 'todo'; 'f4,vise_kit,vise_apps' = 'todo'
            'vise_apps,vise_kit,f4' = 'todo'; 'vise_kit,vise_apps,f4' = 'todo'
            'vise_apps,f4,vise_kit' = 'todo'; 'vise_kit,f4,vise_apps' = 'todo'
        }
        if ($map.ContainsKey($n)) {
            $id = $map[$n]
            $ok = switch ($id) {
                'f4' { $true }
                'vise' { $Entorno.Vise }
                'vise-apps' { $Entorno.Vise -and $Entorno.ViseApps }
                'todo' { $Entorno.Vise -and $Entorno.ViseApps }
                default { $false }
            }
            if ($ok) { return $id }
        }
    }
    if ($Entorno.Vise -and $Entorno.ViseApps) { return 'todo' }
    if ($Entorno.Vise) { return 'vise' }
    if ($Entorno.ViseApps) { return 'vise-apps' }
    return 'f4'
}

# Pregunta al usuario. Si la ventana no admite preguntas (-NonInteractive) devuelve
# vacio: se usa la via recomendada y no se instala ninguna dependencia.
function Pregunta([string]$Texto) {
    try { return [string](Read-Host $Texto) }
    catch [System.Management.Automation.PSInvalidOperationException] { Write-Host $Texto; return '' }
}

function Elige-Via([string]$Modo, [string]$Recomendada, [bool]$Es) {
    $opts = @(Opciones-Via)
    if ($Modo -and $Modo -cnotin @('preguntar', 'tras_actualizar')) {
        $o = Busca-Opcion $Modo
        if (-not $o) { Falla "Modo desconocido / Unknown mode: $Modo" 1 }
        return $o
    }
    $nombre = if ($Es) { 'como quieres configurar radio-subs' } else { 'how do you want to configure radio-subs' }
    Write-Host ''
    Write-Host ("Elige / Choose: $nombre")
    for ($i = 0; $i -lt $opts.Count; $i++) {
        $o = $opts[$i]
        $marca = if ($o.Id -ceq $Recomendada) { ' [recomendada / recommended]' } else { '' }
        $desc = if ($Es) { $o.Es } else { $o.En }
        $linea = if ($Es) { "como se integra y que necesita" } else { "how it works and what it needs" }
        Write-Host ("  {0}) {1}{2}" -f ($i + 1), $desc, $marca)
    }
    $recN = 1
    for ($i = 0; $i -lt $opts.Count; $i++) { if ($opts[$i].Id -ceq $Recomendada) { $recN = $i + 1 } }
    $preg = if ($Es) { "Opcion [1-$($opts.Count)] (Intro = $recN, recomendada): " } else { "Choice [1-$($opts.Count)] (Enter = $recN, recommended): " }
    while ($true) {
        $r = Pregunta $preg
        if ($null -eq $r -or $r.Trim() -eq '') { return $opts[$recN - 1] }
        $num = 0
        if ([int]::TryParse($r.Trim(), [ref]$num) -and $num -ge 1 -and $num -le $opts.Count) {
            return $opts[$num - 1]
        }
        $preg = if ($Es) { 'Numero no valido. Opcion: ' } else { 'Invalid number. Choice: ' }
    }
}

function Verifica-Ruta-Extras([string]$Rel) {
    return ($Rel -cmatch '^proxy/radio-subs-vise\.asi$' -or
            $Rel -cmatch '^scripts/radio_subs_settings\.luau$' -or
            $Rel -cmatch '^scripts/lib/ui_kit(_[a-z0-9]+)?\.luau$' -or
            $Rel -cmatch '^scripts/lib/ui_kit_atlas\.png$' -or
            $Rel -cmatch '^manual/(F4|VISE|vise-apps)/LEEME\.txt$' -or
            $Rel -cmatch '^data/policia-(textos|huellas)\.bin$')
}

function Extrae-Extras([string]$Asi, [string]$Destino) {
    if (-not (Test-Path -LiteralPath $Asi -PathType Leaf)) { return $false }
    $b = [IO.File]::ReadAllBytes($Asi)
    if ($b.Length -lt 24) { return $false }
    $magia = [Text.Encoding]::ASCII.GetString($b, $b.Length - 16, 16)
    if ($magia -cne $ExtraMagia) { return $false }
    $len64 = [BitConverter]::ToUInt64($b, $b.Length - 24)
    if ($len64 -le 0 -or $len64 -gt 120MB -or ([uint64]$b.Length - 24) -lt $len64) {
        Falla 'Extras del paquete danados / Corrupt extras payload.' 3
    }
    $len = [int]$len64
    $tmp = Join-Path $env:TEMP ('rs-extras-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $tgz = Join-Path $tmp 'extras.tgz'
        $start = $b.Length - 24 - $len
        $parte = New-Object byte[] $len
        [array]::Copy($b, $start, $parte, 0, $len)
        [IO.File]::WriteAllBytes($tgz, $parte)
        $out = Join-Path $tmp 'x'
        New-Item -ItemType Directory -Path $out | Out-Null
        & "$env:SystemRoot\System32\tar.exe" -xzf $tgz -C $out 2>$null
        if ($LASTEXITCODE -ne 0) { Falla 'No se pudieron extraer los extras / Could not extract extras.' 3 }
        $ficheros = @(Get-ChildItem -LiteralPath $out -Recurse -Force -File | ForEach-Object {
            if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) { Falla 'Enlace en extras / Link in extras.' 3 }
            $_.FullName.Substring($out.Length + 1).Replace('\', '/')
        })
        foreach ($rel in $ficheros) {
            if (-not (Verifica-Ruta-Extras $rel)) { Falla "Fichero inesperado en extras / Unexpected extras file: $rel" 3 }
        }
        if (-not (Test-Path -LiteralPath $Destino)) { New-Item -ItemType Directory -Path $Destino -Force | Out-Null }
        Carpeta-Ok $Destino
        $modDir = Split-Path -Parent $Destino
        foreach ($rel in $ficheros) {
            $src = Join-Path $out ($rel.Replace('/', '\'))
            if ($rel -cmatch '^data/') {
                # Datos de policia: directos al mod, sin copia extra en extras\.
                $dst = Join-Path $modDir (Split-Path -Leaf $rel)
            } else {
                $dst = Join-Path $Destino ($rel.Replace('/', '\'))
            }
            $d = Split-Path -Parent $dst
            if (-not (Test-Path -LiteralPath $d)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
            Carpeta-Ok $d
            Destino-Ok $dst
            Copy-Item -LiteralPath $src -Destination $dst -Force
        }
        return $true
    } finally {
        Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue
    }
}

function Copia-Seguro([string]$Origen, [string]$Destino) {
    $d = Split-Path -Parent $Destino
    if (-not (Test-Path -LiteralPath $d)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
    Carpeta-Ok $d
    Destino-Ok $Destino
    [IO.File]::Copy($Origen, $Destino, $true)
}

function Instala-ExtrasVise([string]$Mods, [string]$Extras, [string]$ValorMenus, $Entorno) {
    $copiados = @()
    if (-not $Entorno.Vise) { return $copiados }
    $root = $Entorno.Root
    $asi = Join-Path $Mods 'radio-subs.asi'
    if (-not (Test-Path -LiteralPath $asi -PathType Leaf)) { return $copiados }
    $proxySrc = Join-Path $Extras 'proxy\radio-subs-vise.asi'
    if (Test-Path -LiteralPath $proxySrc -PathType Leaf) {
        $proxyDst = Join-Path $root 'plugins\radio-subs-vise.asi'
        Copia-Seguro $proxySrc $proxyDst
        $copiados += $proxyDst
    }
    $scriptSrc = Join-Path $Extras 'scripts\radio_subs_settings.luau'
    if (Test-Path -LiteralPath $scriptSrc -PathType Leaf) {
        $scriptDst = Join-Path $root 'scripts\radio_subs_settings.luau'
        Copia-Seguro $scriptSrc $scriptDst
        $copiados += $scriptDst
    }
    $libSrc = Join-Path $Extras 'scripts\lib'
    $libDst = Join-Path $root 'scripts\lib'
    if (Test-Path -LiteralPath $libSrc -PathType Container) {
        foreach ($f in @(Get-ChildItem -LiteralPath $libSrc -Force -File | Where-Object { $_.Name -cmatch '^ui_kit(_[a-z0-9]+)?\.(luau|png)$' })) {
            $dst = Join-Path $libDst $f.Name
            if (Test-Path -LiteralPath $dst) { continue }   # VISE ya lo trae: no se pisa
            Copia-Seguro $f.FullName $dst
            $copiados += $dst
        }
    }
    return $copiados
}

function Aplica-Via([string]$Mods, [string]$ValorMenus, $Entorno, [bool]$Es) {
    $extras = Join-Path $Mods 'radio-subs\extras'
    $hay = Extrae-Extras (Join-Path $Mods 'radio-subs.asi') $extras
    $cfg = Join-Path $Mods 'radio-subs\config.ini'
    Migra-PluginViejo $Entorno.Root
    if ($Entorno.Vise -and $hay) {
        $copiados = @(Instala-ExtrasVise $Mods $extras $ValorMenus $Entorno)
        if ($Es) { Write-Host "VISE detectado: extras copiados ($($copiados.Count))." } else { Write-Host "VISE detected: extras copied ($($copiados.Count))." }
    }
    $actual = Detecta-Entorno $Mods
    $disponibles = @($ValorMenus.Split(',') | Where-Object {
        switch -CaseSensitive ($_) {
            'vise_kit' { $actual.Vise -and $actual.UiKit -and $actual.Bridge -and $actual.Script }
            'vise_apps' { $actual.Vise -and $actual.Bridge -and $actual.ViseApps }
            default { $true }
        }
    }) -join ','
    if ($disponibles -cne $ValorMenus) { Write-Warning 'Via de VISE no disponible; se conserva F4 / VISE route unavailable; F4 remains enabled.' }
    Escribe-Menus $cfg $disponibles
    if ($Es) { Write-Host "menus=$disponibles guardado en config.ini." } else { Write-Host "menus=$disponibles saved to config.ini." }
}

# --- Dependencias oficiales (solo con confirmacion explicita) ------------------
function Busca-AssetOficial($Release, [string]$Nombre) {
    $assets = @($Release.assets | Where-Object { $_.name -ceq $Nombre })
    if ($assets.Count -ne 1) { Falla 'Paquete oficial ausente o duplicado / Missing or duplicate official package.' 2 }
    return $assets[0]
}

function Selecciona-Vise($Release) {
    if ($Release.draft -isnot [bool] -or $Release.draft -or $Release.prerelease -isnot [bool] -or $Release.prerelease -or
        $Release.tag_name -cnotmatch '^v([0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9})\z') {
        Falla 'Release estable de VISE no valida / Invalid stable VISE release.' 2
    }
    $nombre = 'VISE-Runner-Bundle-' + $Matches[1] + '-windows-x64.zip'
    $asset = Busca-AssetOficial $Release $nombre
    if ($asset.digest -cnotmatch '^sha256:([a-fA-F0-9]{64})\z') { Falla 'VISE sin SHA-256 oficial / No official VISE SHA-256.' 2 }
    return @{ Nombre = $nombre; Hash = $Matches[1]; Tag = $Release.tag_name }
}

function Plan-ZipOficial([string[]]$Nombres, [string]$Bundle) {
    $vistos = @{}; $plan = @()
    foreach ($n in $Nombres) {
        $dir = $n.EndsWith('/')
        $ruta = $n.TrimEnd('/')
        if (($dir -and $n -cne "$ruta/") -or $ruta.Length -gt 220 -or $vistos.ContainsKey($ruta)) { Falla "Ruta ZIP duplicada o no valida / Invalid or duplicate ZIP path: $n" }
        foreach ($parte in $ruta.Split('/')) {
            if ($parte -cnotmatch '^[A-Za-z0-9._-]+\z' -or $parte.EndsWith('.') -or $parte -match '^(CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9])(\.|\z)') {
                Falla "Ruta ZIP no valida / Invalid ZIP path: $n"
            }
        }
        $vistos[$ruta] = $dir
        if ($Bundle) {
            if ($dir -and $ruta -ceq $Bundle) { continue }
            if (-not $ruta.StartsWith("$Bundle/", [StringComparison]::Ordinal)) { Falla 'Raiz ZIP inesperada / Unexpected ZIP root.' }
            $rel = $ruta.Substring($Bundle.Length + 1)
            if (-not $dir -and $rel -cmatch '^(?:xinput1_4\.dll|vise_core\.dll|ViceHook\.dll|vise\.ini|vise-bundle\.json|mods/(?:stream/)?README\.txt)\z|^(?:profiles|plugins|scripts|tools|licenses)/') {
                $plan += @{ S = $ruta; R = $rel }
            }
        } elseif (-not $dir -and $ruta.Split('/')[-1] -ceq 'vise-mod-settings.asi') {
            $plan += @{ S = $ruta; R = 'plugins/vise-mod-settings.asi' }
        }
    }
    foreach ($ruta in $vistos.Keys) {
        while ($ruta.Contains('/')) {
            $ruta = $ruta.Substring(0, $ruta.LastIndexOf('/'))
            if ($vistos.ContainsKey($ruta) -and -not $vistos[$ruta]) { Falla 'Ruta ZIP conflictiva / Conflicting ZIP path.' }
        }
    }
    if ($Bundle) {
        $rels = @($plan | ForEach-Object { $_.R })
        foreach ($req in 'xinput1_4.dll','vise_core.dll','ViceHook.dll','vise.ini','vise-bundle.json','profiles/1.0.2.1.json','plugins/vise-luau.asi','scripts/lib/ui_kit.luau') {
            if ($rels -cnotcontains $req) { Falla "Paquete VISE incompleto / Incomplete VISE package: $req" }
        }
    } elseif ($plan.Count -ne 1) { Falla 'Se esperaba un unico / Expected exactly one vise-mod-settings.asi.' }
    return $plan
}

function Instala-ZipOficial([string]$Zip, [string]$Root, [string]$Tipo, [string]$Bundle) {
    if (($Tipo -ceq 'vise') -ne [bool]$Bundle) { Falla 'Raiz de dependencia no valida / Invalid dependency root.' }
    $tmp = Join-Path $env:TEMP ('rs-dep-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $tar = Join-Path $env:SystemRoot 'System32/tar.exe'
        $names = @(& $tar -tf $Zip)
        if ($LASTEXITCODE -ne 0) { Falla 'No se pudo leer ZIP / Could not list ZIP.' }
        $verbose = @(& $tar -tvf $Zip)
        if ($LASTEXITCODE -ne 0 -or $verbose.Count -ne $names.Count) { Falla 'ZIP no valido / Invalid ZIP.' }
        for ($i = 0; $i -lt $names.Count; $i++) {
            $tipoEntrada = if ($names[$i].EndsWith('/')) { 'd' } else { '-' }
            if (-not $verbose[$i].StartsWith($tipoEntrada) -or -not $verbose[$i].EndsWith(' ' + $names[$i], [StringComparison]::Ordinal)) {
                Falla 'Tipo de entrada ZIP no valido / Invalid ZIP entry type.'
            }
        }
        $plan = @(Plan-ZipOficial $names $Bundle)
        $out = Join-Path $tmp 'x'
        New-Item -ItemType Directory -Path $out | Out-Null
        & $tar -xf $Zip -C $out
        if ($LASTEXITCODE -ne 0) { Falla 'No se pudo descomprimir ZIP / Could not extract ZIP.' }
        if ($Bundle) {
            [IO.File]::WriteAllText((Join-Path $out 'ViceHook-default.ini'), "[keys]`r`nreload_key=145`r`n")
            $plan += @{ S = 'ViceHook-default.ini'; R = 'ViceHook.ini' }
            $plan = @($plan | Sort-Object { $_.R -ceq 'xinput1_4.dll' })
        }
        $rootInfo = [IO.DirectoryInfo]::new([IO.Path]::GetFullPath($Root))
        for ($d = $rootInfo; $null -ne $d; $d = $d.Parent) { Carpeta-Ok $d.FullName }
        $pending = @()
        foreach ($p in $plan) {
            $src = Join-Path $out $p.S
            if (-not [IO.File]::Exists($src)) { Falla 'Falta un fichero del ZIP / ZIP file missing.' }
            for ($d = [IO.FileInfo]::new($src).Directory; $d.FullName -ne $out; $d = $d.Parent) { Carpeta-Ok $d.FullName }
            Destino-Ok $src
            $dst = Join-Path $rootInfo.FullName $p.R
            $padres = @()
            for ($d = [IO.FileInfo]::new($dst).Directory; $d.FullName -ne $rootInfo.FullName; $d = $d.Parent) { $padres = @($d.FullName) + $padres }
            foreach ($d in $padres) {
                if (Get-Item -LiteralPath $d -Force -ErrorAction SilentlyContinue) { Carpeta-Ok $d }
            }
            if (Get-Item -LiteralPath $dst -Force -ErrorAction SilentlyContinue) {
                Destino-Ok $dst
                if ($Bundle -and $p.R -cin @('xinput1_4.dll','vise_core.dll','ViceHook.dll','plugins/vise-luau.asi') -and
                    (Get-FileHash -LiteralPath $src).Hash -cne (Get-FileHash -LiteralPath $dst).Hash) {
                    Falla "Fichero incompatible conservado / Incompatible existing file preserved: $($p.R)"
                }
                $bak = Join-Path (Join-Path $tmp 'backup') $p.R
                [void][IO.Directory]::CreateDirectory((Split-Path -Parent $bak))
                [IO.File]::Copy($dst, $bak, $false)
            } else { $pending += @{ S = $src; D = $dst; Padres = $padres } }
        }
        $puestos = @(); $creados = @()
        try {
            if (Get-Process -Name 'vodka','game_scarlett_master' -ErrorAction SilentlyContinue) { Falla 'Cierra el juego / Close the game.' }
            foreach ($p in $pending) {
                foreach ($d in $p.Padres) {
                    if (-not (Get-Item -LiteralPath $d -Force -ErrorAction SilentlyContinue)) {
                        New-Item -ItemType Directory -Path $d | Out-Null
                        $creados = @($d) + $creados
                    }
                    Carpeta-Ok $d
                }
                $from = [IO.File]::OpenRead($p.S)
                try {
                    $to = [IO.File]::Open($p.D, 'CreateNew', 'Write', 'None')
                    $puestos = @($p.D) + $puestos
                    try { $from.CopyTo($to); $to.Flush() } finally { $to.Dispose() }
                } finally { $from.Dispose() }
            }
        } catch {
            $rollback = $false
            foreach ($f in $puestos) { try { [IO.File]::Delete($f) } catch { $rollback = $true } }
            foreach ($d in $creados) { try { [IO.Directory]::Delete($d, $false) } catch { $rollback = $true } }
            if ($rollback) { Write-Warning 'Limpieza parcial de la dependencia / Partial dependency rollback.' }
            throw
        }
        return $puestos
    } finally { Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue }
}

function Instala-ViseAppsOficial([string]$Root) {
    $esperado = '239d4912ddb58b279d3cd79aacb10146695461269cea0147137e20a062eb92c0'
    $tmp = Join-Path $env:TEMP ('rs-vapps-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $jpath = Join-Path $tmp 'rel.json'
        Baja 'https://api.github.com/repos/bagelshootingvertigo/vise-apps/releases/tags/v0.2.0' $jpath $MaxApi
        $j = ConvertFrom-Json ([IO.File]::ReadAllText($jpath))
        $nombre = 'vise-apps-0.2.0.zip'
        $null = Busca-AssetOficial $j $nombre
        $uri = "https://github.com/bagelshootingvertigo/vise-apps/releases/download/v0.2.0/$nombre"
        $zpath = Join-Path $tmp 'vise-apps.zip'
        Baja $uri $zpath $MaxPkg
        $got = (Get-FileHash -Algorithm SHA256 -LiteralPath $zpath).Hash.ToLowerInvariant()
        if ($got -cne $esperado) { Falla "SHA-256 de vise-apps no coincide / mismatch: $got" 3 }
        return Instala-ZipOficial $zpath $Root 'vise-apps'
    } finally {
        Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue
    }
}

function Instala-ViseOficial([string]$Root) {
    $tmp = Join-Path $env:TEMP ('rs-vise-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $jpath = Join-Path $tmp 'rel.json'
        Baja 'https://api.github.com/repos/letilav0/VISE/releases/latest' $jpath $MaxApi
        $asset = Selecciona-Vise (ConvertFrom-Json ([IO.File]::ReadAllText($jpath)))
        $nombre = $asset.Nombre
        $zpath = Join-Path $tmp $nombre
        Baja "https://github.com/letilav0/VISE/releases/download/$($asset.Tag)/$nombre" $zpath $MaxPkg
        if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zpath).Hash -ine $asset.Hash) { Falla 'SHA-256 de VISE no coincide / SHA-256 mismatch.' }
        return Instala-ZipOficial $zpath $Root 'vise' ($nombre.Substring(0, $nombre.Length - 4))
    } finally { Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue }
}

function Ofrece-Dependencias([string]$Mods, $Entorno, [string]$Valor, [bool]$Es, [bool]$Preguntar) {
    if (-not $Preguntar -or $Valor -cnotmatch 'vise_kit|vise_apps') { return $Entorno }
    if (-not $Entorno.Vise) {
        $q = if ($Es) { 'Falta VISE (oficial). Instalarlo ahora? (S/N, N por defecto): ' } else { 'Official VISE is missing. Install now? (Y/N, default N): ' }
        if ((Pregunta $q) -match '^(s|si|y|yes)$') {
            try {
                $inst = @(Instala-ViseOficial $Entorno.Root)
                if ($Es) { Write-Host "VISE instalado ($($inst.Count) ficheros)." } else { Write-Host "VISE installed ($($inst.Count) files)." }
            } catch { Write-Warning "No se pudo instalar VISE / Could not install VISE: $($_.Exception.Message) https://github.com/letilav0/VISE/releases" }
            $Entorno = Detecta-Entorno $Mods
        }
    }
    if ($Entorno.Vise -and $Valor -cmatch 'vise_apps' -and -not $Entorno.ViseApps) {
        $q = if ($Es) { 'Falta vise-apps 0.2.0 (oficial). Instalarlo ahora? (S/N, N por defecto): ' } else { 'Official vise-apps 0.2.0 is missing. Install now? (Y/N, default N): ' }
        if ((Pregunta $q) -match '^(s|si|y|yes)$') {
            try {
                $inst = @(Instala-ViseAppsOficial $Entorno.Root)
                if ($Es) { Write-Host "vise-apps instalado ($($inst.Count) ficheros)." } else { Write-Host "vise-apps installed ($($inst.Count) files)." }
            } catch { Write-Warning "No se pudo instalar vise-apps / Could not install vise-apps: $($_.Exception.Message)" }
            $Entorno = Detecta-Entorno $Mods
        }
    }
    return $Entorno
}

function Configura-TrasInstalar([string]$Mods, [string]$Modo, [string]$ValorForzado = $null) {
    $es = Es-Castellano
    $cfg = Join-Path $Mods 'radio-subs\config.ini'
    $env = Detecta-Entorno $Mods
    if ($ValorForzado) {
        $opcion = $null
        foreach ($o in @(Opciones-Via)) { if ($o.Valor -ceq $ValorForzado) { $opcion = $o } }
        if (-not $opcion) {
            # Allow passing an option Id as well.
            $opcion = Busca-Opcion $ValorForzado
        }
        if (-not $opcion) { Falla "Via desconocida / Unknown route: $ValorForzado" 1 }
    } else {
        $rec = Recomienda-Via $env $cfg
        if ($es) {
            Write-Host ("Entorno / environment: VISE={0} ui_kit={1} puente={2} script={3} vise-apps={4}" -f $env.Vise, $env.UiKit, $env.Bridge, $env.Script, $env.ViseApps)
        } else {
            Write-Host ("Environment: VISE={0} ui_kit={1} bridge={2} script={3} vise-apps={4}" -f $env.Vise, $env.UiKit, $env.Bridge, $env.Script, $env.ViseApps)
        }
        $opcion = Elige-Via $Modo $rec $es
    }
    $preguntar = ($Modo -ceq 'preguntar' -or $Modo -ceq 'tras_actualizar' -or -not $Modo)
    $env = Ofrece-Dependencias $Mods $env $opcion.Valor $es $preguntar
    Aplica-Via $Mods $opcion.Valor $env $es
    if ($es) { Write-Host 'Listo.' } else { Write-Host 'Done.' }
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

    # Tras actualizar con el actualizador viejo (0.1.2/0.1.3) el .cmd nuevo
    # reanuda la ventana en :tras_viejo y llama aqui: sin volver a descargar nada,
    # muestra la eleccion de vias y copia los extras de VISE desde el payload.
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    if ($Modo -ceq 'tras_actualizar') {
        Configura-TrasInstalar $Mods $Modo
        Write-Host ''
        exit 0
    }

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
    if ((Compara $nm $nl) -le 0) {
        Write-Host ''; Write-Host 'Ya tienes la ultima version / Already up to date.'
        # Sin version nueva: igualmente se ofrece la eleccion de vias y se
        # instalan los extras desde el propio radio-subs.asi (sin descargar).
        Configura-TrasInstalar $Mods $Modo
        exit 0
    }

    $nombre = 'radio-subs-' + $tag.Substring(1) + '.rar'
    if ($mejor.assets -isnot [array]) { Falla 'La version no trae paquete / Release has no package.' 2 }
    $names = @(@($mejor.assets) | Where-Object { $_ -is [pscustomobject] -and @($_.PSObject.Properties | ForEach-Object { $_.Name }) -contains 'name' -and $_.name -is [string] } | ForEach-Object { $_.name })
    if (@($names | Where-Object { $_ -ceq $nombre }).Count -ne 1) { Falla 'La version no trae paquete / Release has no package.' 2 }
    if (@($names | Where-Object { $_ -ceq "$nombre.sig" }).Count -ne 1) { Falla 'La version no esta firmada; no se instala / Release is not signed; aborting.' }
    # Las URLs se construyen aqui; no se usa ninguna que venga de la API.
    $base = "https://github.com/$Repo/releases/download/$tag/"

    # ANTES de descargar nada: eleccion de vias (recomendada marcada) y, si el
    # usuario lo pide, oferta de dependencias oficiales.
    $es = Es-Castellano
    $cfg = Join-Path $Mods 'radio-subs\config.ini'
    $env = Detecta-Entorno $Mods
    $rec = Recomienda-Via $env $cfg
    $opcion = Elige-Via $Modo $rec $es
    $preg = ($Modo -ceq 'preguntar' -or -not $Modo)
    if ($opcion.Valor -cmatch 'vise_kit|vise_apps') {
        $env = Ofrece-Dependencias $Mods $env $opcion.Valor $es $preg
    }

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
    $env = Detecta-Entorno $Mods
    Aplica-Via $Mods $opcion.Valor $env $es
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
