param(
    [ValidateSet("fast", "task", "full", "a11y")]
    [string]$Mode = "task",
    [string]$A11yUrl = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root

# Ratchet & budget constants (canonical source: CONSTRAINTS.md)
$MinTestCount = 155
$MaxTestRunSeconds = 90.0
$MaxCssBytes = 25600
$MaxJsBytes = 20480

# Time-boxed cargo-audit exceptions documented in CONSTRAINTS.md Section 5 (expire 2027-03-28)
$AuditIgnoredIds = @(
    "RUSTSEC-2026-0367",
    "RUSTSEC-2026-0368",
    "RUSTSEC-2026-0369",
    "RUSTSEC-2026-0429",
    "RUSTSEC-2026-0545",
    "RUSTSEC-2026-0548",
    "RUSTSEC-2026-0459",
    "RUSTSEC-2023-0071"
)

function Write-Step([string]$msg) {
    Write-Host "`n==> $msg" -ForegroundColor Cyan
}

function Fail([string]$msg) {
    Write-Host "FAIL: $msg" -ForegroundColor Red
    Pop-Location
    exit 1
}

function Invoke-A11yGate([string]$url) {
    if ([string]::IsNullOrWhiteSpace($url)) {
        Fail "Mode a11y memerlukan parameter -A11yUrl (isi dengan alamat server lokal yang sedang berjalan)."
    }
    if (-not (Get-Command axe -ErrorAction SilentlyContinue)) {
        Fail "Perintah 'axe' (@axe-core/cli) tidak ditemukan di PATH."
    }
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        Fail "Perintah 'node' tidak ditemukan di PATH."
    }
    Write-Step "Accessibility WCAG 2.2 AA (axe-core -> quality-gate.mjs) pada $url"
    $tmpReport = Join-Path $env:TEMP ("apps-adm-medic-axe-" + [guid]::NewGuid().ToString("N") + ".json")
    try {
        & axe $url --tags wcag2a,wcag2aa,wcag21aa,wcag22aa --stdout | Out-File -FilePath $tmpReport -Encoding utf8
        if ($LASTEXITCODE -ne 0) {
            Fail "Pemindaian axe-core gagal dijalankan pada $url (exit=$LASTEXITCODE)."
        }
        & node (Join-Path $PSScriptRoot "quality-gate.mjs") axe $tmpReport
        if ($LASTEXITCODE -ne 0) {
            Fail "Ditemukan pelanggaran aksesibilitas critical/serious atau laporan axe tidak valid (exit=$LASTEXITCODE)."
        }
    } finally {
        if (Test-Path $tmpReport) { Remove-Item -Force $tmpReport -ErrorAction SilentlyContinue }
    }
}

$totalSw = [System.Diagnostics.Stopwatch]::StartNew()

try {
    if ($Mode -eq "a11y") {
        Invoke-A11yGate $A11yUrl
        $totalSw.Stop()
        Write-Host ("`nPASS: Quality gate (a11y) berhasil dalam {0:N2} dtk." -f $totalSw.Elapsed.TotalSeconds) -ForegroundColor Green
        return
    }

    Write-Step "Floor Guard (stub, ignored tests, suppression #[allow], panic!, blocking sleep)"
    $codeDirs = @("src", "tests") | Where-Object { Test-Path $_ }
    if ($codeDirs.Count -gt 0) {
        $badPatterns = @("todo!\(", "unimplemented!\(", "#\[ignore\]")
        $rsFiles = Get-ChildItem -Path $codeDirs -Recurse -Filter *.rs -ErrorAction SilentlyContinue
        if ($rsFiles) {
            foreach ($pat in $badPatterns) {
                $hits = Select-String -Path $rsFiles -Pattern $pat -ErrorAction SilentlyContinue
                if ($hits) {
                    $hits | ForEach-Object { Write-Host "  $($_.Path):$($_.LineNumber): $($_.Line.Trim())" -ForegroundColor Yellow }
                    Fail "Ditemukan pola terlarang ($pat). Selesaikan implementasi atau perbaiki test."
                }
            }
        }
    } else {
        Write-Host "  (Belum ada folder src/ atau tests/ - dilewati)" -ForegroundColor DarkGray
    }

    if (Test-Path "src") {
        $srcFiles = Get-ChildItem -Path "src" -Recurse -Filter *.rs -ErrorAction SilentlyContinue
        if ($srcFiles) {
            $srcForbidden = @(
                @{ Pattern = "std::thread::sleep"; Reason = "Ditemukan std::thread::sleep di src/. Gunakan tokio::time::sleep di konteks async." },
                @{ Pattern = "#\[allow\("; Reason = "Ditemukan suppression #[allow(...)] di src/. Dilarang oleh CONSTRAINTS.md tanpa pengecualian tertulis." },
                @{ Pattern = "\bpanic!\("; Reason = "Ditemukan panic!() di src/. Tangani error secara eksplisit tanpa panic di kode produksi." }
            )
            foreach ($rule in $srcForbidden) {
                $hits = Select-String -Path $srcFiles -Pattern $rule.Pattern -ErrorAction SilentlyContinue
                if ($hits) {
                    $hits | ForEach-Object { Write-Host "  $($_.Path):$($_.LineNumber): $($_.Line.Trim())" -ForegroundColor Yellow }
                    Fail $rule.Reason
                }
            }
        }
    }

    if (Test-Path "Cargo.toml") {
        Write-Step "cargo fmt --check"
        cargo fmt --check
        if ($LASTEXITCODE -ne 0) { Fail "Format Rust tidak rapi. Jalankan 'cargo fmt'." }

        Write-Step "cargo clippy --all-targets -- -D warnings"
        cargo clippy --all-targets -- -D warnings
        if ($LASTEXITCODE -ne 0) { Fail "Clippy menemukan warning/error." }
    } else {
        Write-Host "  (Cargo.toml belum ada - cek Rust dilewati)" -ForegroundColor DarkGray
    }

    if ($Mode -in @("task", "full")) {
        Write-Step "Offline-First Check (nol CDN / URL eksternal)"
        $webDirs = @("templates", "static") | Where-Object { Test-Path $_ }
        if ($webDirs.Count -gt 0) {
            $proto = "ht" + "tps?://"
            $webFiles = Get-ChildItem -Path $webDirs -Recurse -File -Include *.html,*.css,*.js -ErrorAction SilentlyContinue
            if ($webFiles) {
                $cdnHits = Select-String -Path $webFiles -Pattern $proto -ErrorAction SilentlyContinue | Where-Object { $_.Line -notmatch "w3\.org/2000/svg" }
                if ($cdnHits) {
                    $cdnHits | ForEach-Object { Write-Host "  $($_.Path):$($_.LineNumber): $($_.Line.Trim())" -ForegroundColor Yellow }
                    Fail "Ditemukan URL eksternal di templates/ atau static/. Seluruh aset wajib lokal."
                }
            }
        }

        Write-Step "Budget Ukuran Aset Perangkat Jadul"
        if (Test-Path "static\css") {
            $cssBytes = (Get-ChildItem "static\css" -Recurse -Filter *.css -File | Measure-Object -Property Length -Sum).Sum
            if ($null -eq $cssBytes) { $cssBytes = 0 }
            $cssKb = [math]::Round($cssBytes / 1KB, 2)
            Write-Host "  Total CSS: $cssKb KB (maks 25 KB)"
            if ($cssBytes -gt $MaxCssBytes) { Fail "Total CSS melebihi 25 KB ($cssKb KB)." }
        }
        if (Test-Path "static\js") {
            $jsBytes = (Get-ChildItem "static\js" -Recurse -Filter *.js -File | Measure-Object -Property Length -Sum).Sum
            if ($null -eq $jsBytes) { $jsBytes = 0 }
            $jsKb = [math]::Round($jsBytes / 1KB, 2)
            Write-Host "  Total JS:  $jsKb KB (maks 20 KB)"
            if ($jsBytes -gt $MaxJsBytes) { Fail "Total JS melebihi 20 KB ($jsKb KB)." }
        }

        if (Test-Path "Cargo.toml") {
            Write-Step "cargo test + Ratchet Jumlah Test (>= $MinTestCount) & Durasi Eksekusi (<= $MaxTestRunSeconds dtk)"
            $prevEap = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            $testOutput = & cargo test 2>&1
            $testExit = $LASTEXITCODE
            $ErrorActionPreference = $prevEap
            $testOutput | ForEach-Object { Write-Host $_ }
            if ($testExit -ne 0) { Fail "Ada test yang gagal." }

            $totalPassed = 0
            $totalTestSec = 0.0
            foreach ($line in $testOutput) {
                $s = [string]$line
                if ($s -match "test result: ok\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;.*finished in\s+([\d\.]+)s") {
                    $totalPassed += [int]$Matches[1]
                    $totalTestSec += [double]::Parse($Matches[4], [System.Globalization.CultureInfo]::InvariantCulture)
                }
            }
            Write-Host ("  Ratchet Test: {0} passed (min {1}) | Total waktu eksekusi test: {2:N2} dtk (maks {3} dtk)" -f $totalPassed, $MinTestCount, $totalTestSec, $MaxTestRunSeconds)
            if ($totalPassed -lt $MinTestCount) {
                Fail "Jumlah test turun ($totalPassed < $MinTestCount). Dilarang menghapus test tanpa pembaruan kontrak."
            }
            if ($totalTestSec -gt $MaxTestRunSeconds) {
                Fail ("Waktu eksekusi test melebihi batas ({0:N2} dtk > {1} dtk)." -f $totalTestSec, $MaxTestRunSeconds)
            }
        }
    }

    if ($Mode -eq "full" -and (Test-Path "Cargo.toml")) {
        Write-Step "cargo audit (keamanan dependency - 0 kerentanan baru di luar Exceptions)"
        if (-not (Get-Command cargo-audit -ErrorAction SilentlyContinue)) {
            Fail "cargo-audit wajib terpasang untuk mode full (sesuai CONSTRAINTS.md)."
        }
        $auditArgs = @("audit")
        $localDb = if ($env:CARGO_HOME) { Join-Path $env:CARGO_HOME "advisory-db" } else { "" }
        if ($localDb -and (Test-Path $localDb)) {
            $auditArgs += "--no-fetch"
        }
        foreach ($id in $AuditIgnoredIds) {
            $auditArgs += "--ignore"
            $auditArgs += $id
        }
        & cargo @auditArgs
        if ($LASTEXITCODE -ne 0) { Fail "cargo audit menemukan kerentanan dependency baru di luar Exceptions." }

        if (-not [string]::IsNullOrWhiteSpace($A11yUrl)) {
            Invoke-A11yGate $A11yUrl
        }

        Write-Step "cargo build --release"
        cargo build --release
        if ($LASTEXITCODE -ne 0) { Fail "Build rilis gagal." }
    }

    $totalSw.Stop()
    Write-Host ("`nPASS: Quality gate ({0}) berhasil dalam {1:N2} dtk." -f $Mode, $totalSw.Elapsed.TotalSeconds) -ForegroundColor Green
} finally {
    Pop-Location
}
