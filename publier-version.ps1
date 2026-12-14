# Publie une nouvelle version : les hubs installes la proposeront a leurs utilisateurs (verification une fois par jour).
# Exemple :  .\publier-version.ps1 1.1.0 "Nouveau widget Notes, corrections"
# Il faut le GitHub CLI connecte au compte (winget install GitHub.cli puis gh auth login).
param(
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Notes
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "Version attendue au format 1.2.3" }

# numero de version dans le projet : c'est lui que le hub compare a la derniere release
$csproj = "$root\src\Hub\Hub.csproj"
(Get-Content $csproj -Raw) -replace '<Version>[^<]*</Version>', "<Version>$Version</Version>" | Set-Content $csproj -Encoding utf8 -NoNewline

dotnet test "$root\tests\Hub.Tests" -c Release --nologo
if ($LASTEXITCODE -ne 0) { throw "Des tests echouent : rien n'est publie." }

Remove-Item "$root\dist" -Recurse -Force -ErrorAction SilentlyContinue
dotnet publish "$root\src\Hub" -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true `
    -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true -p:DebugType=none -o "$root\dist" --nologo
if ($LASTEXITCODE -ne 0) { throw "La construction du .exe a echoue." }

# empreinte : le hub refuse d'installer un fichier qui ne correspond pas
$hash = (Get-FileHash "$root\dist\Hub.exe" -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  Hub.exe" | Set-Content "$root\dist\Hub.exe.sha256" -Encoding ascii -NoNewline

git -C $root add -A
git -C $root commit -m "Version $Version" --quiet
git -C $root tag "v$Version"
git -C $root push origin main --tags --quiet
gh release create "v$Version" "$root\dist\Hub.exe" "$root\dist\Hub.exe.sha256" --repo H3hsyx/hub-app --title "Hub $Version" --notes $Notes
Write-Host "Version $Version publiee. Les hubs installes la proposeront dans les 24 h."
