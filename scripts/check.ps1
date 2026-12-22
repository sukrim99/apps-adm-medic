param(
    [ValidateSet("fast", "task", "full")]
    [string]$Mode = "task"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root

function Write-Step([string]$msg) {
    Write-Host "`n==> $msg" -ForegroundColor Cyan
}

function Fail([string]$msg) {
    Write-Host "FAIL: $msg" -ForegroundColor Red
    Pop-Location
    exit 1
}

try {
    Write-Step "Floor Guard (stub, ignored tests, blocking sleep)"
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
            $sleepHits = Select-String -Path $srcFiles -Pattern "std::thread::sleep" -ErrorAction SilentlyContinue
            if ($sleepHits) {
                $sleepHits | ForEach-Object { Write-Host "  $($_.Path):$($_.LineNumber): $($_.Line.Trim())" -ForegroundColor Yellow }
                Fail "Ditemukan std::thread::sleep di src/. Gunakan tokio::time::sleep di konteks async."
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
            if ($cssBytes -gt 25600) { Fail "Total CSS melebihi 25 KB ($cssKb KB)." }
        }
        if (Test-Path "static\js") {
            $jsBytes = (Get-ChildItem "static\js" -Recurse -Filter *.js -File | Measure-Object -Property Length -Sum).Sum
            if ($null -eq $jsBytes) { $jsBytes = 0 }
            $jsKb = [math]::Round($jsBytes / 1KB, 2)
            Write-Host "  Total JS:  $jsKb KB (maks 20 KB)"
            if ($jsBytes -gt 20480) { Fail "Total JS melebihi 20 KB ($jsKb KB)." }
        }

        if (Test-Path "Cargo.toml") {
            Write-Step "cargo test"
            cargo test
            if ($LASTEXITCODE -ne 0) { Fail "Ada test yang gagal." }
        }
    }

    if ($Mode -eq "full" -and (Test-Path "Cargo.toml")) {
        if (Get-Command cargo-audit -ErrorAction SilentlyContinue) {
            Write-Step "cargo audit (keamanan dependency)"
            cargo audit
            if ($LASTEXITCODE -ne 0) { Fail "cargo audit menemukan kerentanan dependency." }
        } else {
            Write-Host "`n  (Info: cargo-audit belum terpasang - dilewati)" -ForegroundColor DarkGray
        }

        Write-Step "cargo build --release"
        cargo build --release
        if ($LASTEXITCODE -ne 0) { Fail "Build rilis gagal." }
    }

    Write-Host "`nPASS: Quality gate ($Mode) berhasil." -ForegroundColor Green
} finally {
    Pop-Location
}