---
name: security-review
description: Checklist audit keamanan untuk Rust + Axum + SQLx: Argon2id, session cookie, CSRF, RBAC server-side, SQL parameterization, XSS escaping Askama, dan keamanan LAN.
origin: Adapted from ECC (security-review)
---

# Security Review Checklist (`apps-adm-medic`)

## Kapan Digunakan
Saat menambah endpoint baru, mengubah auth/RBAC, menangani input form/ekspor, atau sebelum rilis.

## Checklist Wajib
1. **Autentikasi & Sesi:** Password di-hash Argon2id; token sesi di-hash SHA-256 di DB; cookie `HttpOnly; SameSite=Lax; Path=/`; masa berlaku sesi 12 jam.
2. **RBAC Server-Side:** Setiap handler memeriksa role secara eksplisit via extractor/middleware Axum; uji penolakan `403 Forbidden` di integration test.
3. **Proteksi CSRF & XSS:** Setiap POST/PUT/DELETE (termasuk HTMX) memvalidasi CSRF token sesi; jangan memakai filter `|safe` di Askama untuk input user mentah.
4. **SQL Injection & File Path:** 100% query `sqlx` terparameterisasi; nama file ekspor/backup tidak pernah dibentuk dari input mentah pengguna.
5. **Dependency & Secrets:** Jalankan `cargo audit` (jika tersedia) pada `-Mode full`; nol hardcoded credential di source code.