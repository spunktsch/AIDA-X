# MOD Dwarf HTTP Rig-Import-API (Upstream Integration Guide)

Dieses Dokument beschreibt die fertige Upstream-Implementierung der **MOD Dwarf HTTP Rig-API** in `aidadx_core::dwarf_rig` ([dwarf_rig.rs](file:///Users/basti/code/aida-x-spunktsch/crates/aidadx_core/src/dwarf_rig.rs)), sodass `alabs-mod-custom-images` die Funktion ohne Code-Duplikation direkt über Upstream integrieren kann.

---

## 1. Endpunkte (`aida-x-dwarf-rig/v1`)

| Methode | Pfad | Beschreibung |
| :--- | :--- | :--- |
| `GET` | `/api/health` | Status & Schema-Version (`200 OK`) |
| `GET` | `/api/rigs` | Liste aller Rigs unter `/data/rigs/` inkl. `active`-Flag |
| `POST` | `/api/rigs/import?activate=1` | Importiert Rig-Bundle atomar nach `/data/` (FNV-1a-Dedup für Modelle & 48-kHz-IRs, Oversampling-Cap `1x`) und aktiviert es sofort |
| `POST` | `/api/rigs/activate/<slug>` | Aktiviert ein bereits gespeichertes Rig |
| `OPTIONS` | `*` | CORS-Preflight (`204 No Content`) |

---

## 2. Option A (Empfohlen): Direkt in den Rust-Dwarf-Host einbinden (0 XRUNs)

Im MOD-Dwarf-Audio-Daemon (`alabs-mod-custom-images`) einfach `aidadx_core::dwarf_rig` aufrufen — die Funktion parst das HTTP-Request, schreibt atomar auf `/data` und übergibt ein fertiges `ImportedDwarfRig` (`ParamSnapshot` + deduplizierte `model_path`/`cabinet_path`) an euren Callback:

```rust
use std::path::Path;
use aidadx_core::dwarf_rig::serve_dwarf_http_connection;

// Läuft auf einem separaten Background-Thread (nie im JACK-RT-Callback!):
serve_dwarf_http_connection(stream, Path::new("/data"), |imported| {
    // 1. Optional Modell/IR über Background-Loader laden (bei identischem Hash kein Reload!)
    if let Some(model_path) = &imported.model_path {
        loader.request_model_if_changed(model_path);
    }
    if let Some(cab_path) = &imported.cabinet_path {
        loader.request_cabinet_if_changed(cab_path, 48_000.0);
    }
    // 2. Alle Parameter (0..=20, 24..=75, 87..=93, 98..=107 Reverb 2, OS=1x) lock-free swappen:
    param_bridge.store_snapshot(&imported.snapshot);
    Ok(())
})?;
```

Wenn euer Webserver schon ein eigenes HTTP-Framework nutzt, ruft statt `serve_dwarf_http_connection` einfach den framework-agnostischen Router direkt auf:

```rust
let reply = aidadx_core::dwarf_rig::handle_dwarf_api_request(
    method,
    request_target, // z. B. "/api/rigs/import?activate=1"
    body_bytes,
    Path::new("/data"),
    |imported| { /* lock-free swap */ Ok(()) },
);
```

---

## 3. Option B: Standalone-Daemon (`aidadx_cli dwarf-api`) + Reverse Proxy

Alternativ liefert `aidadx_cli` den kompletten HTTP-Server direkt mit:

```sh
aidadx_cli dwarf-api --bind 127.0.0.1:8088 --data-root /data
```

Im bestehenden Port-80-Webserver (z. B. Nginx / lighttpd auf `192.168.51.1`) einfach `/api/rigs/` und `/api/health` weiterleiten:

```nginx
location /api/rigs/ {
    proxy_pass http://127.0.0.1:8088;
    client_max_body_size 16m;
}
location = /api/health {
    proxy_pass http://127.0.0.1:8088;
}
```
