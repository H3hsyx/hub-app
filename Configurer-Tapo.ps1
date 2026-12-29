# Windows PowerShell 5.1 ou PowerShell 7
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Security
$root = Join-Path $env:LOCALAPPDATA 'Hub-Tapo'
$venv = Join-Path $root 'venv'
$python = Join-Path $venv 'Scripts\python.exe'
# tapo.py est a cote du script dans Hub-Tapo.zip, ou dans crates\hub\src depuis les sources
$bridge = Join-Path $PSScriptRoot 'tapo.py'
if (!(Test-Path $bridge)) {$bridge = Join-Path $PSScriptRoot 'crates\hub\src\tapo.py'}
if (!(Test-Path $bridge)) {throw 'tapo.py introuvable a cote du script'}
if (!(Get-Command uv -ErrorAction SilentlyContinue)) {throw 'uv est requis : winget install astral-sh.uv, puis relance ce script'}
New-Item -ItemType Directory -Force $root | Out-Null
if (!(Test-Path $python)) {
    uv venv --python 3.13 $venv
    if ($LASTEXITCODE) {throw 'Installation Python impossible'}
}
uv pip install --python $python 'python-kasa==0.13.0'
if ($LASTEXITCODE) {throw 'Installation de python-kasa impossible'}
Write-Host 'Recherche des L900-10 sur le reseau local...'
$found = @(& $python -I $bridge --find | Where-Object {$_ -match '^\d+\.\d+\.\d+\.\d+$'})
if ($found.Count) {Write-Host "Rubans detectes : $($found -join ', ')"}
$ip = (Read-Host 'IPv4 locale du ruban (Entree si un seul ruban detecte)').Trim()
if (!$ip -and $found.Count -eq 1) {$ip = $found[0]}
$addr = $null
if ($ip -notmatch '^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)\d+' -or $ip.Split('.').Length -ne 4 -or ![Net.IPAddress]::TryParse($ip,[ref]$addr) -or $addr.ToString() -ne $ip) {throw 'Adresse IPv4 locale requise'}
$email = (Read-Host 'E-mail du compte TP-Link').Trim()
$secure = Read-Host 'Mot de passe TP-Link' -AsSecureString
if (!$email -or !$secure.Length) {throw 'Identifiants manquants'}
$ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
    $payload = $ip + [char]10 + $email + [char]10 + [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)
    $bytes = [Text.Encoding]::UTF8.GetBytes($payload)
    $encrypted = [Security.Cryptography.ProtectedData]::Protect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)
    $start = New-Object Diagnostics.ProcessStartInfo
    $start.FileName = $python
    $start.Arguments = '-I "' + $bridge + '"'
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.CreateNoWindow = $true
    $proc = [Diagnostics.Process]::Start($start)
    $err = $proc.StandardError.ReadToEndAsync()
    $proc.StandardInput.BaseStream.Write($bytes,0,$bytes.Length)
    $suffix = [Text.Encoding]::ASCII.GetBytes("`nread`n")
    $proc.StandardInput.BaseStream.Write($suffix,0,$suffix.Length)
    $proc.StandardInput.BaseStream.Flush()
    $proc.StandardInput.Close()
    if (!$proc.WaitForExit(22000)) {$proc.Kill(); throw 'Delai de connexion depasse'}
    $reply = $proc.StandardOutput.ReadToEnd().Trim()
    switch -Regex ($reply) {
        '^ok [01] ' {
            [IO.File]::WriteAllText((Join-Path $root 'chambre.dat'),('dpapi:' + [Convert]::ToBase64String($encrypted)),[Text.Encoding]::ASCII)
            Write-Host 'Ruban verifie. Dans Hub, ajoute Tapo LED ou rouvre le Hub.'
        }
        '^auth' { throw 'Compte TP-Link refuse. Verifie tes identifiants.' }
        '^model' { throw 'Cette adresse ne correspond pas au L900-10.' }
        '^setup$' { throw 'Installation python-kasa ou parametres incomplets.' }
        '^offline ([a-z_]+) ([A-Za-z0-9_]+)$' {
            $stage = $Matches[1]
            $kind = $Matches[2]
            if ($kind -eq 'UnsupportedEncryptionError') {
                throw "Appareil detecte, chiffrement non pris en charge. Verifie Tapo > Moi > Services tiers > Compatibilite tierce. Si deja activee, releve les versions materielle et logicielle du ruban."
            }
            if ($stage -eq 'connexion_directe') {Write-Host 'Pas de reponse a la decouverte UDP. Echec de la connexion directe KLAP.'}
            throw "Tapo - etape $stage ($kind)"
        }
        default { throw "Reponse Tapo absente ou invalide (Python code $($proc.ExitCode))." }
    }
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)
    if ($bytes) {[Array]::Clear($bytes,0,$bytes.Length)}
    if ($proc) {$proc.Dispose()}
    $secure.Dispose()
    $payload = $null
}
