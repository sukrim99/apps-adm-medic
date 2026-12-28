<#
.SYNOPSIS
    Membuka atau menghapus aturan Windows Defender Firewall untuk akses LAN klinik apps-adm-medic.
.DESCRIPTION
    Membuat aturan inbound TCP pada profil jaringan Private saja (BUKAN Public) agar HP, tablet,
    dan komputer staf lain di WiFi/LAN klinik dapat mengakses server apps-adm-medic.
    Kompatibel dengan Windows PowerShell 5.1.
.PARAMETER Port
    Nomor port TCP server apps-adm-medic (1-65535, default: 8080).
.PARAMETER Remove
    Menghapus aturan firewall LAN untuk port tersebut bila tidak lagi diperlukan.
.EXAMPLE
    .\scripts\setup-lan-firewall.ps1
.EXAMPLE
    .\scripts\setup-lan-firewall.ps1 -Port 8080
.EXAMPLE
    .\scripts\setup-lan-firewall.ps1 -Port 8080 -Remove
#>
[CmdletBinding()]
param(
    [ValidateRange(1, 65535)]
    [int]$Port = 8080,

    [switch]$Remove
)

$ErrorActionPreference = "Stop"

function Test-IsAdministrator {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = New-Object Security.Principal.WindowsPrincipal($identity)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-ActiveLanIPv4Addresses {
    $results = @()
    $seen = @{}

    try {
        $interfaces = [System.Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()
        foreach ($iface in $interfaces) {
            if ($iface.OperationalStatus -ne [System.Net.NetworkInformation.OperationalStatus]::Up) {
                continue
            }
            if ($iface.NetworkInterfaceType -eq [System.Net.NetworkInformation.NetworkInterfaceType]::Loopback -or
                $iface.NetworkInterfaceType -eq [System.Net.NetworkInformation.NetworkInterfaceType]::Tunnel) {
                continue
            }

            $isVirtual = ($iface.Name -match "vEthernet|WSL|Hyper-V|Virtual|VMware|VirtualBox|Docker|Tailscale|ZeroTier|Loopback") -or
                         ($iface.Description -match "Hyper-V|Virtual|VMware|VirtualBox|TAP-Windows|Wintun")
            $priority = if ($isVirtual) { 1 } else { 0 }

            $ipProps = $iface.GetIPProperties()
            foreach ($unicast in $ipProps.UnicastAddresses) {
                $addr = $unicast.Address
                if ($addr.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) {
                    continue
                }

                $ipText = $addr.IPAddressToString
                if ([string]::IsNullOrWhiteSpace($ipText) -or
                    $ipText -eq "0.0.0.0" -or
                    $ipText -like "127.*" -or
                    $ipText -like "169.254.*") {
                    continue
                }

                if (-not $seen.ContainsKey($ipText)) {
                    $seen[$ipText] = $true
                    $results += [PSCustomObject]@{
                        Priority  = $priority
                        Interface = $iface.Name
                        IP        = $ipText
                    }
                }
            }
        }
    } catch {
        return @()
    }

    return @($results | Sort-Object Priority, Interface, IP)
}

function Get-PublicNetworkProfiles {
    try {
        if (-not (Get-Command Get-NetConnectionProfile -ErrorAction SilentlyContinue)) {
            return @()
        }
        return @(Get-NetConnectionProfile -ErrorAction SilentlyContinue | Where-Object { $_.NetworkCategory -eq "Public" })
    } catch {
        return @()
    }
}

$ruleName = "apps-adm-medic LAN (TCP $Port)"
$scriptPath = $MyInvocation.MyCommand.Path
if ([string]::IsNullOrWhiteSpace($scriptPath)) {
    $scriptPath = ".\scripts\setup-lan-firewall.ps1"
}

Write-Host "==========================================================" -ForegroundColor Cyan
Write-Host "  Setup Windows Firewall LAN - apps-adm-medic (TCP $Port)" -ForegroundColor Cyan
Write-Host "==========================================================" -ForegroundColor Cyan

if (-not (Test-IsAdministrator)) {
    $removeFlag = if ($Remove) { " -Remove" } else { "" }
    Write-Host ""
    Write-Host "[PERLU HAK ADMINISTRATOR]" -ForegroundColor Yellow
    Write-Host "Pengaturan Windows Defender Firewall memerlukan izin Administrator." -ForegroundColor Yellow
    Write-Host ""
    Write-Host "Cara menjalankan sebagai Administrator:" -ForegroundColor White
    Write-Host "  1. Klik kanan file ini lalu pilih 'Run with PowerShell' sebagai Administrator, ATAU"
    Write-Host "  2. Buka Start Menu -> ketik 'PowerShell' -> klik kanan 'Windows PowerShell'"
    Write-Host "     -> pilih 'Run as administrator', lalu jalankan perintah ini:"
    Write-Host "     powershell -ExecutionPolicy Bypass -File `"$scriptPath`" -Port $Port$removeFlag" -ForegroundColor Cyan
    Write-Host ""
    exit 1
}

try {
    foreach ($cmdName in @("Get-NetFirewallRule", "New-NetFirewallRule", "Remove-NetFirewallRule")) {
        if (-not (Get-Command $cmdName -ErrorAction SilentlyContinue)) {
            throw "Modul Windows Defender Firewall (NetSecurity) tidak tersedia di perangkat ini."
        }
    }

    $existingRules = @()
    try {
        $existingRules = @(Get-NetFirewallRule -DisplayName $ruleName -ErrorAction Stop)
    } catch {
        $errId = [string]$_.FullyQualifiedErrorId
        $errMsg = if ($_.Exception) { [string]$_.Exception.Message } else { "" }
        $isNotFound = ($errId -like "*ObjectNotFound*") -or
                      ($errId -like "*CmdletizationQuery_NotFound*") -or
                      ($errMsg -like "*No MSFT_NetFirewallRule objects found*")
        if (-not $isNotFound) {
            throw
        }
    }

    if ($Remove) {
        if ($existingRules.Count -gt 0) {
            $existingRules | Remove-NetFirewallRule -ErrorAction Stop
            Write-Host ""
            Write-Host "[OK] Aturan Windows Firewall '$ruleName' berhasil dihapus." -ForegroundColor Green
        } else {
            Write-Host ""
            Write-Host "[INFO] Aturan Windows Firewall '$ruleName' tidak ditemukan (sudah bersih)." -ForegroundColor Cyan
        }
        Write-Host ""
        exit 0
    }

    if ($existingRules.Count -gt 0) {
        Write-Host ""
        Write-Host "[INFO] Aturan lama '$ruleName' ditemukan. Memperbarui aturan secara bersih..." -ForegroundColor Cyan
        $existingRules | Remove-NetFirewallRule -ErrorAction Stop
    }

    # KETAT: Hanya izinkan profil jaringan Private (LAN/WiFi klinik), BUKAN Public.
    New-NetFirewallRule `
        -DisplayName $ruleName `
        -Description "Izinkan akses LAN lokal ke server klinik apps-adm-medic pada TCP port $Port (khusus jaringan Private)." `
        -Direction Inbound `
        -Action Allow `
        -Protocol TCP `
        -LocalPort ([string]$Port) `
        -Profile Private `
        -Enabled True `
        -ErrorAction Stop | Out-Null

    Write-Host ""
    Write-Host "[OK] Aturan Windows Defender Firewall berhasil diterapkan." -ForegroundColor Green
    Write-Host "  Nama Aturan : $ruleName"
    Write-Host "  Arah / Aksi : Inbound -> Allow"
    Write-Host "  Protokol    : TCP Port $Port"
    Write-Host "  Profil      : Private (KHUSUS jaringan LAN/WiFi klinik, bukan Public)"

    $lanIps = @(Get-ActiveLanIPv4Addresses)
    Write-Host ""
    Write-Host "Alamat IP LAN aktif PC server saat ini:" -ForegroundColor Cyan
    if ($lanIps.Count -gt 0) {
        foreach ($entry in $lanIps) {
            Write-Host ("  - http://{0}:{1}  ({2})" -f $entry.IP, $Port, $entry.Interface) -ForegroundColor Green
        }
    } else {
        Write-Host "  (Belum ada alamat IPv4 LAN aktif yang terdeteksi.)" -ForegroundColor Yellow
        Write-Host "  Pastikan PC server sudah terhubung ke WiFi/LAN klinik, lalu cek IP melalui"
        Write-Host "  ikon System Tray 'Salin Alamat LAN' atau perintah 'ipconfig'."
    }

    Write-Host ""
    Write-Host "Cara membuka aplikasi dari HP, tablet, atau PC staf lain:" -ForegroundColor Cyan
    Write-Host "  1. Pastikan HP/tablet/PC lain terhubung ke WiFi / LAN klinik yang sama."
    Write-Host "  2. Pastikan apps-adm-medic.exe sedang berjalan di PC server ini."
    Write-Host "  3. Buka browser (Chrome / Safari / Edge) di HP/tablet, lalu ketik alamat:"
    if ($lanIps.Count -gt 0) {
        Write-Host ("     http://{0}:{1}" -f $lanIps[0].IP, $Port) -ForegroundColor Green
    } else {
        Write-Host ("     http://<IP-PC-SERVER>:{0}" -f $Port) -ForegroundColor Green
    }

    $publicProfiles = @(Get-PublicNetworkProfiles)
    if ($publicProfiles.Count -gt 0) {
        $publicNames = ($publicProfiles | ForEach-Object {
            if ($_.InterfaceAlias) { "$($_.Name) [$($_.InterfaceAlias)]" } else { "$($_.Name)" }
        }) -join ", "
        Write-Host ""
        Write-Host "[PERINGATAN] Profil jaringan aktif terdeteksi sebagai 'Public': $publicNames" -ForegroundColor Yellow
        Write-Host "  Perangkat lain di WiFi klinik dapat tetap terblokir sampai profil diubah ke 'Private'." -ForegroundColor Yellow
    }

    Write-Host ""
    Write-Host "[PENGINGAT PENTING - PROFIL WIFI WINDOWS]" -ForegroundColor Yellow
    Write-Host "  Aturan ini HANYA berlaku pada profil 'Private network' (bukan 'Public network')"
    Write-Host "  agar data klinik tetap aman saat PC dibawa ke WiFi umum."
    Write-Host "  Pastikan profil WiFi/LAN di PC server diatur ke Private network:"
    Write-Host "    Settings -> Network & internet -> Wi-Fi (atau Ethernet) -> klik nama jaringan"
    Write-Host "    -> pilih 'Private network' (Jaringan Pribadi)."
    Write-Host ""
    exit 0
} catch {
    Write-Host ""
    Write-Host "[GAGAL] Tidak dapat memperbarui aturan Windows Defender Firewall." -ForegroundColor Red
    if ($_.Exception -and -not [string]::IsNullOrWhiteSpace($_.Exception.Message)) {
        Write-Host "  Penyebab : $($_.Exception.Message)" -ForegroundColor Yellow
    }
    Write-Host "  Saran    : Pastikan layanan Windows Defender Firewall aktif dan jalankan ulang sebagai Administrator." -ForegroundColor Yellow
    Write-Host ""
    exit 1
}
