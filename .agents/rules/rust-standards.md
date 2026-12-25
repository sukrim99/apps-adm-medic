---
trigger: glob
globs: "*.rs, **/*.rs, Cargo.toml"
description: "Standar Rust apps-adm-medic: parse-don't-validate, newtype IDs, exhaustive match pada enum klinis, nol blocking di async, nol unwrap/expect di jalur HTTP, dan TDD RED-GREEN-REFACTOR."
---

# Rust Engineering Standards (Adapted from ECC)

Aturan wajib untuk seluruh kode `.rs` di `apps-adm-medic`:

## 1. Type Safety & Domain Modeling
- **Parse, don't validate:** Konversi input mentah HTTP/form menjadi tipe domain tervalidasi di batas handler.
- **Newtype IDs:** Bedakan `PatientId(i64)`, `VisitId(i64)`, `MedicineId(i64)`, `UserId(i64)` agar parameter tidak pernah tertukar saat kompilasi.
- **Exhaustive Enum State Machine:** Dilarang memakai wildcard `_ =>` pada `match` enum bisnis kritis (`VisitStatus`, `Role`, `PrescriptionStatus`, `InvoiceStatus`) agar penambahan state baru memaksa compile-time check.

## 2. Ownership, Async & Error Handling
- **Borrow by default:** Terima `&str` dan `&[T]` ketimbang `String` atau `Vec<T>` bila tidak perlu kepemilikan; jangan `.clone()` hanya untuk membungkam borrow checker tanpa memahami akar masalahnya.
- **Nol blocking di async:** Dilarang memanggil `std::thread::sleep` atau I/O sinkron berat (`std::fs` besar) di dalam handler `async` Tokio (gunakan `tokio::fs` atau `tokio::task::spawn_blocking`).
- **Nol `unwrap()`/`expect()` di jalur HTTP:** Seluruh error handler mengembalikan `Result<T, AppError>` yang memisahkan detail teknis (log internal) dari pesan ramah pengguna awam.
- **Modularitas:** Pecah fungsi yang terlalu panjang (> ~50 baris) menjadi helper domain murni agar mudah diuji unit test.

## 3. TDD & Struktur Pengujian
- Terapkan siklus **RED → GREEN → REFACTOR** untuk logika kritis (state machine kunjungan, potong stok FEFO, kalkulasi kasir, RBAC).
- Unit test diletakkan di `#[cfg(test)] mod tests` dalam file modul; integration test diletakkan di `tests/` memakai SQLite in-memory (`sqlite::memory:`).