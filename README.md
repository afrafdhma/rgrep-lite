# rgrep-lite

Pencari teks rekursif ala `grep` berbasis Rust murni tanpa dependensi eksternal.

## Fitur
- Mendukung **regex** dasar (`.`, `*`, `+`, `?`, `^`, `$`, `\d`, `\w`, `\s`, kelas karakter `[a-z]`, `[^0-9]`).
- Pencarian **rekursif** di seluruh subfolder.
- Menampilkan **nomor baris** (`file:baris:teks`).
- Otomatis **mengabaikan file biner** (mengandung byte NUL atau bukan UTF-8).
- Opsi `-i` / `--ignore-case`.

## Cara Instal
Pastikan Rust (Cargo) sudah terpasang.

```bash
cd 09-rgrep-lite
cargo build --release
```

## Contoh Pakai
```bash
cargo run -- "TODO:\s+\w+" ./src
cargo run -- -i "^err\d+" ./logs
```

Menjalankan unit test:
```bash
cargo test
```
