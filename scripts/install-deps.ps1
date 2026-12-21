param(
    [switch]$SkipWebView2,
    [switch]$SkipViGEmBus,
    [switch]$SkipHidHide,
    [switch]$NonInteractive,
    [switch]$NoElevate
)

$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = 'SilentlyContinue'

$WebView2Guid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
$WebView2Url = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703'

$ViGEmApiUrl = 'https://api.github.com/repos/nefarius/ViGEmBus/releases/latest'
$ViGEmFallbackUrl = 'https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe'

$HidHideApiUrl = 'https://api.github.com/repos/nefarius/HidHide/releases/latest'
$HidHideFallbackUrl = 'https://github.com/nefarius/HidHide/releases/download/v1.5.230.0/HidHide_1.5.230_x64.exe'
$HidHideCliPath = 'C:\Program Files\Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe'

function Test-IsAdmin {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Test-WebView2Installed {
    $keys = @(
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$WebView2Guid",
        "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$WebView2Guid",
        "HKCU:\Software\Microsoft\EdgeUpdate\Clients\$WebView2Guid"
    )
    foreach ($key in $keys) {
        if (Test-Path $key) {
            $pv = (Get-ItemProperty -Path $key -Name 'pv' -ErrorAction SilentlyContinue).pv
            if (-not [string]::IsNullOrWhiteSpace($pv) -and $pv -ne '0.0.0.0') {
                return $true
            }
        }
    }
    return $false
}

function Test-ViGEmBusInstalled {
    $svc = Get-Service -Name 'ViGEmBus' -ErrorAction SilentlyContinue
    return ($null -ne $svc)
}

function Test-HidHideInstalled {
    $svc = Get-Service -Name 'HidHide' -ErrorAction SilentlyContinue
    if ($null -ne $svc) { return $true }
    return (Test-Path $HidHideCliPath)
}

function Test-ValidPeFile {
    param([string]$Path)
    if (-not (Test-Path $Path)) { return $false }
    $info = Get-Item -Path $Path -ErrorAction SilentlyContinue
    if ($null -eq $info -or $info.Length -lt 100000) { return $false }
    try {
        $stream = [System.IO.File]::OpenRead($Path)
        try {
            $b0 = $stream.ReadByte()
            $b1 = $stream.ReadByte()
            return ($b0 -eq 0x4D -and $b1 -eq 0x5A)
        } finally {
            $stream.Dispose()
        }
    } catch {
        return $false
    }
}

function Resolve-GitHubExeUrl {
    param(
        [string]$ApiUrl,
        [string]$FallbackUrl
    )
    try {
        $rel = Invoke-RestMethod -Uri $ApiUrl -Headers @{ 'User-Agent' = 'Sticky' } -TimeoutSec 15
        $asset = $rel.assets | Where-Object { $_.name -like '*x64*.exe' } | Select-Object -First 1
        if ($null -eq $asset) {
            $asset = $rel.assets | Where-Object { $_.name -like '*.exe' } | Select-Object -First 1
        }
        if ($null -ne $asset -and -not [string]::IsNullOrWhiteSpace($asset.browser_download_url)) {
            return $asset.browser_download_url
        }
    } catch {
        Write-Host "  (Usando enlace oficial de respaldo por timeout/limite de API)" -ForegroundColor DarkYellow
    }
    return $FallbackUrl
}

function Download-File {
    param(
        [string]$Url,
        [string]$FallbackUrl,
        [string]$DestPath,
        [string]$Name
    )
    Remove-Item -Path $DestPath -Force -ErrorAction SilentlyContinue
    Write-Host "Descargando $Name..." -ForegroundColor Cyan
    try {
        Invoke-WebRequest -Uri $Url -OutFile $DestPath -UseBasicParsing -Headers @{ 'User-Agent' = 'Sticky' } -TimeoutSec 120
    } catch {
        if (-not [string]::IsNullOrWhiteSpace($FallbackUrl) -and $Url -ne $FallbackUrl) {
            Write-Host "  Reintentando $Name con enlace oficial de respaldo..." -ForegroundColor Yellow
            Invoke-WebRequest -Uri $FallbackUrl -OutFile $DestPath -UseBasicParsing -Headers @{ 'User-Agent' = 'Sticky' } -TimeoutSec 120
        } else {
            throw
        }
    }
    if (-not (Test-ValidPeFile -Path $DestPath)) {
        Remove-Item -Path $DestPath -Force -ErrorAction SilentlyContinue
        throw "El archivo descargado para $Name no es un instalador valido."
    }
}

Write-Host ""
Write-Host "=== Sticky - Instalador automatico de componentes ===" -ForegroundColor Cyan
Write-Host ""

$needWebView2 = (-not $SkipWebView2) -and (-not (Test-WebView2Installed))
$needViGEm = (-not $SkipViGEmBus) -and (-not (Test-ViGEmBusInstalled))
$needHidHide = (-not $SkipHidHide) -and (-not (Test-HidHideInstalled))

if (-not $needWebView2 -and -not $needViGEm -and -not $needHidHide) {
    Write-Host "Todos los componentes necesarios ya estan instalados." -ForegroundColor Green
    exit 0
}

Write-Host "Componentes pendientes por instalar:" -ForegroundColor Yellow
if ($needWebView2) { Write-Host "  - Microsoft Edge WebView2 Runtime" }
if ($needViGEm) { Write-Host "  - ViGEmBus (mando virtual Xbox 360 / DualShock 4)" }
if ($needHidHide) { Write-Host "  - HidHide (evita doble entrada en juegos)" }
Write-Host ""

if (-not (Test-IsAdmin)) {
    if ($NoElevate) {
        Write-Host "Se requieren permisos de Administrador para instalar drivers." -ForegroundColor Red
        exit 5
    }
    Write-Host "Solicitando permisos de Administrador (UAC)..." -ForegroundColor Yellow
    $argList = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-NoElevate')
    if ($SkipWebView2) { $argList += '-SkipWebView2' }
    if ($SkipViGEmBus) { $argList += '-SkipViGEmBus' }
    if ($SkipHidHide) { $argList += '-SkipHidHide' }
    if ($NonInteractive) { $argList += '-NonInteractive' }
    try {
        $proc = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -ArgumentList $argList
        if ($null -eq $proc) { exit 1223 }
        exit $proc.ExitCode
    } catch {
        Write-Host "Permisos de Administrador cancelados o denegados." -ForegroundColor Red
        exit 1223
    }
}

$workDir = Join-Path $env:TEMP 'Sticky-Deps'
try {
    New-Item -ItemType Directory -Path $workDir -Force | Out-Null
} catch {
    $workDir = Join-Path $PSScriptRoot '.tmp-deps'
    New-Item -ItemType Directory -Path $workDir -Force | Out-Null
}

$rebootNeeded = $false
$errors = @()

try {
    if ($needWebView2) {
        $wvPath = Join-Path $workDir 'MicrosoftEdgeWebview2Setup.exe'
        try {
            Download-File -Url $WebView2Url -FallbackUrl $WebView2Url -DestPath $wvPath -Name 'WebView2 Runtime'
            Write-Host "Instalando WebView2 Runtime..." -ForegroundColor Cyan
            $p = Start-Process -FilePath $wvPath -ArgumentList '/silent', '/install' -Wait -PassThru
            if ($p.ExitCode -eq 3010) { $rebootNeeded = $true }
            elseif ($p.ExitCode -ne 0) { $errors += "WebView2 (codigo $($p.ExitCode))" }
        } catch {
            $errors += "WebView2: $($_.Exception.Message)"
        } finally {
            Remove-Item -Path $wvPath -Force -ErrorAction SilentlyContinue
        }
    }

    if ($needViGEm) {
        $vgPath = Join-Path $workDir 'ViGEmBus_Setup.exe'
        try {
            $vgUrl = Resolve-GitHubExeUrl -ApiUrl $ViGEmApiUrl -FallbackUrl $ViGEmFallbackUrl
            Download-File -Url $vgUrl -FallbackUrl $ViGEmFallbackUrl -DestPath $vgPath -Name 'ViGEmBus'
            Write-Host "Instalando ViGEmBus..." -ForegroundColor Cyan
            $p = Start-Process -FilePath $vgPath -ArgumentList '/exenoui', '/qn', '/norestart' -Wait -PassThru
            if ($p.ExitCode -eq 3010) {
                $rebootNeeded = $true
            } elseif ($p.ExitCode -ne 0) {
                if (-not $NonInteractive) {
                    Write-Host "  Reintentando ViGEmBus con asistente interactivo..." -ForegroundColor Yellow
                    $p2 = Start-Process -FilePath $vgPath -Wait -PassThru
                    if ($p2.ExitCode -eq 3010) { $rebootNeeded = $true }
                    elseif ($p2.ExitCode -ne 0) { $errors += "ViGEmBus (codigo $($p2.ExitCode))" }
                } else {
                    $errors += "ViGEmBus (codigo $($p.ExitCode))"
                }
            }
        } catch {
            $errors += "ViGEmBus: $($_.Exception.Message)"
        } finally {
            Remove-Item -Path $vgPath -Force -ErrorAction SilentlyContinue
        }
    }

    if ($needHidHide) {
        $hhPath = Join-Path $workDir 'HidHide_Setup.exe'
        try {
            $hhUrl = Resolve-GitHubExeUrl -ApiUrl $HidHideApiUrl -FallbackUrl $HidHideFallbackUrl
            Download-File -Url $hhUrl -FallbackUrl $HidHideFallbackUrl -DestPath $hhPath -Name 'HidHide'
            Write-Host "Instalando HidHide..." -ForegroundColor Cyan
            $p = Start-Process -FilePath $hhPath -ArgumentList '/exenoui', '/qn', '/norestart' -Wait -PassThru
            if ($p.ExitCode -eq 3010) {
                $rebootNeeded = $true
            } elseif ($p.ExitCode -ne 0) {
                if (-not $NonInteractive) {
                    Write-Host "  Reintentando HidHide con asistente interactivo..." -ForegroundColor Yellow
                    $p2 = Start-Process -FilePath $hhPath -Wait -PassThru
                    if ($p2.ExitCode -eq 3010) { $rebootNeeded = $true }
                    elseif ($p2.ExitCode -ne 0) { $errors += "HidHide (codigo $($p2.ExitCode))" }
                } else {
                    $errors += "HidHide (codigo $($p.ExitCode))"
                }
            } else {
                $rebootNeeded = $true
            }
        } catch {
            $errors += "HidHide: $($_.Exception.Message)"
        } finally {
            Remove-Item -Path $hhPath -Force -ErrorAction SilentlyContinue
        }
    }
} finally {
    Remove-Item -Path $workDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "=== Resumen de componentes ===" -ForegroundColor Cyan
Write-Host ("  WebView2 : {0}" -f ($(if (Test-WebView2Installed) { 'Instalado' } else { 'No detectado' })))
Write-Host ("  ViGEmBus : {0}" -f ($(if (Test-ViGEmBusInstalled) { 'Instalado' } else { 'No detectado' })))
Write-Host ("  HidHide  : {0}" -f ($(if (Test-HidHideInstalled)  { 'Instalado' } else { 'No detectado' })))
Write-Host ""

if ($errors.Count -gt 0) {
    Write-Host "Se produjeron errores:" -ForegroundColor Red
    foreach ($e in $errors) {
        Write-Host "  - $e" -ForegroundColor Red
    }
    exit 1
}

if ($rebootNeeded) {
    Write-Host "Instalacion completada. Se recomienda reiniciar Windows para activar todos los drivers." -ForegroundColor Yellow
    exit 3010
}

Write-Host "Instalacion completada correctamente." -ForegroundColor Green
exit 0
