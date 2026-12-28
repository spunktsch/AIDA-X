# MOD Dwarf — Minimale Hardware-Anforderungen & Referenz-Plattform

Live vom angeschlossenen **MOD Dwarf** ausgelesene Hardware- und CPU-Referenzspezifikation als minimale Ziel-Hardware-Baseline für AIDA-X Embedded / Standalone DSP.

---

### 1. Main-SoC & CPU (Audio-DSP & Linux-Host)

| Eigenschaft | Spezifikation (live verifiziert) |
|---|---|
| **SoC / Plattform** | **Rockchip PX30** (`rockchip,px30` / `firefly,px30-jd4-core`) |
| **CPU-Kerne** | **4× ARM Cortex-A35** (`ARMv8-A`, 64-Bit `aarch64`, Implementer `0x41`, Part `0xd04`, Rev 2) |
| **Taktrate** | **1,296 GHz** fix (`scaling_available_frequencies`: 1,200 / 1,296 GHz, Governor: `userspace`) |
| **SIMD / ISA-Features** | `fp`, `asimd` (128-Bit **ARM NEON**), `aes`, `pmull`, `sha1`, `sha2`, `crc32` |
| **Kernel** | `Linux 6.1.15-rt7-moddwarf` (`SMP PREEMPT_RT`, Echtzeit-Kernel) |
| **Userspace / ABI** | Buildroot `aarch64`, `glibc 2.27` (ohne `getrandom@@GLIBC_2.25`), `libstdc++.so.6.0.28` (`GLIBCXX_3.4.28`) |
| **Thermik** | 2 Sensoren (`soc-thermal` & `gpu-thermal`), im AIDA-X-Betrieb ca. **54–55 °C** |

> **Praxis-Einordnung für AIDA-X DSP:** Cortex-A35 ist eine sparsame In-Order-ARMv8-CPU mit vollem 128-Bit-NEON (`asimd`). Dank `PREEMPT_RT`, festem 1,296-GHz-Takt und nativem `target-cpu=cortex-a35` + RTNeural läuft unsere komplette AIDA-X-Signalkette (Gate + Neural Amp + EQ + Cab IR + Delay + Reverb + Drums) aktuell bei **~12 % JACK DSP-Load** (48 kHz / 128 Frames = **2,67 ms** Puffer-Latenz, **0 XRUNs**).

---

### 2. Speicher (RAM & eMMC)

| Speicher | Größe / Aufteilung |
|---|---|
| **RAM** | **1 GB DDR** (~963 MB nutzbar; unter AIDA-X OS nur **~181 MB belegt**, ~780 MB frei) |
| **Interner Flash (eMMC)** | **8 GB eMMC** (`mmcblk0`, 7,3 GiB effektiv) |
| — RootFS (`/`, `mmcblk0p4`) | **512 MB** (297 MB belegt, 172 MB frei) |
| — Datenpartition (`/data`, `mmcblk0p5`) | **6,7 GB** (4,6 GB frei für Rigs, `.aidax`-Modelle, IRs, Drum-MIDI) |
| — Restore / Boot (`mmcblk0p1–p3`) | 4 MB + 4 MB + 128 MB (Recovery-Partition) |

---

### 3. Audio-Hardware

| Komponente | Details |
|---|---|
| **Audio-Codec** | **Cirrus Logic CS4265** über I²S (`ff080000.i2s-cs4265-dai1`, ALSA Card 0 `MOD DWARF`) |
| **Eingänge** | 2× 6,3 mm Klinke (balanced/unbalanced) mit 4-stufigem Hardware-Preamp (`Left/Right Gain Stage` `0–3`) |
| **Ausgänge** | 2× 6,3 mm Klinke (balanced/unbalanced) + dedizierter **Kopfhörer-Ausgang** (`Headphone` `0–15`) |
| **Audio-Server** | **JACK2** (`48 kHz`, `128 Frames` = 2,67 ms) |
| **True Bypass** | Hardware-Relais-Bypass (über `mod-system-control` / GPIO steuerbar) |

---

### 4. HMI-Coprozessor, Display & Bedienelemente

| Komponente | Details |
|---|---|
| **HMI-MCU** | **NXP LPC1778** (ARM Cortex-M3, **512 KB Flash**, **96 KB SRAM**) — läuft mit FreeRTOS & unserer `mod-dwarf-controller.bin` |
| **Host-Anbindung** | UART `/dev/ttyS1` @ **1.500.000 Baud** (`webgui`-Protokoll); `/dev/ttyS3` für `mod-system-control` |
| **Display** | **128 × 64 px** Monochrom-GLCD (`ST7565P` über SPI) |
| **Bedienelemente** | **3× Endlos-Encoder** mit Push-Taster (`Knob 1–3`), **3× Footswitches** (`A`, `B`, `C`), **3× Subpage-Buttons** (`I`, `II`, `III`), **1× Shift/Menu-Button** |
| **LEDs** | **7× RGB-LEDs** (3× Knob, 3× Footswitch, 1× MOD-Status-LED; 7 diskrete Farben: `RED`, `GREEN`, `BLUE`, `YELLOW`, `CYAN`, `MAGENTA`, `WHITE`) |

---

### 5. Anschlüsse & Konnektivität

- **USB-B (Device):** USB-Ethernet-Gadget (`192.168.51.1`, Web-UI auf Port 80 + SSH) & USB-Mass-Storage im Update/Restore-Modus
- **USB-A (Host):** für MIDI-Controller, Bluetooth-/WiFi-Dongles, USB-Audio
- **MIDI I/O:** TRS Typ-A MIDI In & Out
- **Control Chain:** MOD Control-Chain-Port (RS-485) für externe Footswitch-/Expression-Erweiterungen
- **Stromversorgung:** 12 V DC (Center Positive)

---

### 6. Signal-Chain Block-Farbpalette (1:1 Dwarf RGB-LED ↔ AIDA-X UI)

Abgeglichen mit `mode_aidax.c` (alle 7 diskreten Dwarf-RGB-LED-Farben):

| Block | Dwarf RGB-LED | UI-Farbe (Hex) | Active Pill Fill |
| :--- | :--- | :--- | :--- |
| **GATE** | `YELLOW` | Amber (`#F5A623`) | `#2F230C` |
| **NEURAL AMP** | `GREEN` | Acid-Lime (`#9EF902`) | `#2A3911` |
| **TONE EQ** | `RED` | Crimson (`#F04E4E`) | `#311414` |
| **CAB IR** | `WHITE` | Silkscreen (`#E8DFC8`) | `#2A2823` |
| **DELAY** | `CYAN` | Cyan (`#7CE8FF`) | `#12272F` |
| **REVERB 1** (Aether) | `MAGENTA` | Purple/Magenta (`#C77DFF`) | `#271734` |
| **REVERB 2** (Taj Mahal) | `BLUE` | Cobalt Blue (`#4DA6FF`) | `#122336` |

---

### 7. HTTP Rig-Import-API (Desktop Standalone → MOD Dwarf)

Der **`TO DWARF`**-Button in der Desktop-Standalone-App überträgt das komplette Rig per reinem HTTP/1.1:

- **Endpoint:** `POST http://192.168.51.1/api/rigs/import?activate=1`
- **Content-Type:** `application/json`
- **Schema:** `aida-x-dwarf-rig/v1`
  - `legacy_params` (`0..=20`) & `extended_params` (`24..=75`, `87..=93`, `98..=107`, `76` automatisch auf `1x` Oversampling begrenzt)
  - `model_filename`, `model_hash` (FNV-1a 64-Bit), `model_json` (optional)
  - `cabinet_filename`, `cabinet_hash` (FNV-1a 64-Bit), `cabinet_wav_base64` (bereits auf **48 kHz / ≤ 2048 Samples** normalisiert)
  - `activate_immediately: true` (lädt das Rig im Background-Thread und schaltet per lock-free Swap direkt spielbar scharf)
- **Response:** `200 OK` mit optionalem JSON `{"ok": true, "message": "..."}` (oder Fehler-Status mit `{"error": "..."}`)
