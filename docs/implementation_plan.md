# OxideMix — Rencana Arsitektur & Spesifikasi Implementasi Bertahap

Dokumen ini merancang **OxideMix**, aplikasi *live video switcher* & *audio mixer* open-source berbasis Rust yang mengacu pada tata letak serta alur kerja **vMix User Guide**, dengan prioritas utama **ukuran file sekecil mungkin dan runtime sangat ringan** (tanpa mengorbankan fungsi inti setara vMix) serta mekanisme anti-regresi ketat (*Contract-First* & *Freeze Gate*). Dokumen ini menetapkan batas yang tegas antara **simulator UI & validator kontrak di workspace AI Studio (Fase 0–1)** dan **engine native Rust yang dibangun serta diuji melalui GitHub Actions (Fase 2–4)**.

---

## Keputusan Terkonfirmasi & Asumsi Terbuka

> [!IMPORTANT]
> Pilihan arsitektur utama berikut telah dikonfirmasi dan menjadi dasar seluruh spesifikasi pada rencana ini. Tidak ada kode implementasi yang ditulis sebelum rencana ini disetujui.

- **Stack GUI Native (`oxidemix-ui`, Fase 2+):** Pure Rust native menggunakan **`egui` + `wgpu`**.
- **Pipeline Media (`oxidemix-media`, Fase 2–3):** **Hybrid FFmpeg + `wgpu` compositor** (decode/encode via FFmpeg, komposisi & shader GPU via `wgpu`).
- **Kontrak Komunikasi (`oxidemix-control`):** **JSON Schema (versi eksplisit) + REST API + WebSocket events**.
- **Cakupan Fase 1 di AI Studio Workspace:** **UI simulator vMix interaktif + Contract Validator** (eksekusi command, simulasi transisi, overlay 1–4, audio mixer, preset lokal, serta validasi payload skema secara real-time).
- **Prioritas Utama (Revisi Disetujui):** **Minimal Binary Size & Lightweight Runtime** — tetap menjaga paritas fungsi utama vMix, namun setiap dependensi, aset, build profile, dan jalur runtime wajib dioptimalkan agar binary kecil, penggunaan RAM rendah, dan beban CPU/GPU minimal saat idle maupun siaran.

### Daftar Pertanyaan / Asumsi Terbuka (Maks. 5 Poin Sebelum Fase 1)

1. **Skema Warna Monitor Preview vs Program (Default: Standar vMix User Guide):** Mengacu dokumentasi resmi vMix, bilah judul **Preview** berwarna **Oranye/Amber** dan **Program/Output** berwarna **Hijau/Emerald**, sementara sinyal **Tally** kamera eksternal menggunakan **Merah (Program/Live)** dan **Hijau (Preview)**. Asumsi: Fase 1 memakai default vMix dengan opsi *toggle* preset Tally konvensional bila diperlukan.
2. **Jumlah Audio Bus Awal di Fase 1 (Default: Master + Bus A–G parsial):** vMix mendukung 8 bus (Master + A sampai G). Asumsi: Fase 1 memodelkan seluruh skema 8 bus di kontrak JSON Schema dan menampilkan **Master, A, B** secara default pada strip mixer (dapat diekspansi ke C–G).
3. **Model Persistensi Simulator Fase 1 (Default: Lokal via `localStorage` + Ekspor/Impor JSON):** Untuk menjaga isolasi tanpa ketergantungan server/akun eksternal, preset, shortcut, dan state switcher disimpan di peramban serta dapat diekspor/impor sebagai file preset `.json` tervalidasi skema.
4. **Dukungan Plugin/NDI & Lisensi FFmpeg (Default: LGPL + Adapter Opsional):** NDI SDK bersifat proprietary, dan beberapa codec FFmpeg berlisensi GPL. Asumsi: `oxidemix-media` akan menggunakan fitur Cargo opsional (`feature-gated`) agar distribusi open-source tetap aman dan kompatibel.
5. **Kompatibilitas vMix HTTP/XML API (Default: Fase 4 sebagai Adapter):** Protokol inti OxideMix tetap JSON Schema + REST + WebSocket (`v1.0.0`). Kompatibilitas endpoint `/?Function=...` dan respons XML ala vMix diasumsikan berada di adapter terpisah pada Fase 4 agar tidak mencemari skema inti.

---

## 1. Gambaran Umum & Realitas Runtime

- **Tujuan Produk:** Menghadirkan pengalaman operasional *live production switcher* yang familier bagi operator vMix (tata letak dua monitor, transition bar tengah, 4 kanal overlay independen, MultiView berlapis, mixer audio dockable, otomasi trigger/shortcut, serta kontrol output) dalam arsitektur open-source modern berbasis Rust yang **ringkas ukuran file-nya, hemat RAM/CPU/GPU**, dan dapat diperluas secara modular.
- **Target Pengguna:** Operator broadcast, tim produksi gereja/event/kampus, streamer teknis (termasuk pengguna perangkat berspesifikasi menengah/laptop lapangan), dan kontributor open-source Rust yang membutuhkan alternatif transparan tanpa *vendor lock-in*.
- **Nilai Utama:** Paritas alur kerja inti vMix dengan jejak binary & runtime minimal, plus kepastian transisi dan state melalui kontrak skema terkunci (*zero silent breakage*), sehingga pengembangan modul berat seperti FFmpeg/SRT/`wgpu` tidak pernah merusak alur switcher inti maupun membengkakkan aplikasi dasar.

> [!NOTE]
> **Catatan Realitas Runtime (Wajib Transparan — *No Silent Mock Drift*):**
> - **Fase 0–1 (Workspace AI Studio):** Berjalan 100% di peramban sebagai aplikasi web interaktif (*React + TypeScript*). Semua preview video, meter dB audio, transisi GPU, status recording/streaming, dan endpoint REST/WebSocket berjalan sebagai **state simulator** lokal lengkap dengan **validator JSON Schema** untuk menguji kontrak asli. Tidak ada penangkapan kamera SDI/NDI native atau kompilasi Rust di dalam peramban.
> - **Fase 2–4 (Repository Rust & GitHub Actions):** Engine native Rust (`oxidemix-core`, `oxidemix-media`, `oxidemix-audio`, `oxidemix-control`, `oxidemix-ui`) dikompilasi, diuji *unit/integration test*, dan diverifikasi skemanya melalui runner CI **GitHub Actions** (Linux/Windows/macOS). Antarmuka simulator Fase 1 tetap berfungsi sebagai *reference harness* dan *web controller* ringan.

---

## 2. Pengalaman Pengguna & Desain Visual (Fase 1 Simulator + Acuan `egui`)

### Alur Pengguna Utama
1. **Monitor & Switching Inti:** Operator mengklik salah satu *input card* di **Input Bar** untuk memuatnya ke monitor **Preview** (judul Amber), memeriksa kesiapan frame/audio, lalu menekan **Cut**, **Fade**, **Merge**, **Wipe**, **Stinger**, **Auto 1/2**, atau menggeser **T-Bar** untuk mengirimkannya ke **Program / Output** (judul Emerald).
2. **Manajemen Input & MultiView:** Operator menambah atau mengonfigurasi input (Camera/Capture, NDI/SRT, Video/List, Image, Color/Blank, Title/Overlay, MultiView) serta membuka panel **Input Settings** untuk mengatur *colour/chroma key*, border/radius, layer MultiView (background + foreground/PIP/split-screen), dan *triggers*.
3. **Overlay Independen (1–4):** Operator menekan tombol **Overlay 1–4** pada kartu input atau panel kontrol untuk menumpuk elemen fullscreen/PIP di atas Program tanpa mengganggu antrean Preview/Program, lengkap dengan efek masuk/keluar, alpha, dan durasi ms.
4. **Audio Mixer Dockable:** Panel kanan (dapat di-*dock* / *collapse*) menampilkan meter level puncak & clipping per input, fader gain (dB), Mute, Solo (AFL/PFL), serta matriks routing bus (**M, A–G**). Status audio tetap terjaga saat perpindahan Preview/Program.
5. **Automation, Outputs & Contract Inspector:** Operator mengelola preset (Simpan/Muat/Ekspor JSON), memetakan shortcut/trigger, mengaktifkan simulasi Output (Display, Record, RTMP/SRT Stream, External/NDI), melihat tampilan Tally, dan membuka tab **Contract Inspector** untuk memeriksa log perintah, skema JSON `v1.0.0`, serta hasil *invariant check* secara langsung.

### Identitas Visual & Sistem Desain
- **Arah Estetika:** Konsol broadcast studio profesional — datar, tenang, berdensitas terukur untuk ruangan kontrol gelap (*control room dark posture*), meniru kejelasan fungsional perangkat keras switcher & vMix tanpa efek neon berlebihan.
- **Palet Warna (60-30-10 & Token Semantik):**
  - *60% Kanvas Netral:* Dark Broadcast Slate (`#0B0F14` latar utama, `#111720` permukaan kerja).
  - *30% Struktur & Garis:* Cool Charcoal (`#18212C` panel/kartu), garis tipis 1px (`#263242`), teks primer kontras tinggi (`#E8EEF5`) dan sekunder (`#94A3B8`).
  - *10% Aksen Semantik (selalu disertai label teks, tidak pernah warna saja):*
    - Preview Bus: Amber (`#D97706`) dengan label `PREVIEW`.
    - Program / Output Bus: Emerald (`#16A34A`) dengan label `PROGRAM` / `LIVE`.
    - Overlay Aktif: Sky/Slate Blue (`#2563EB`) dengan label kanal `OVL 1–4`.
    - Clipping / Record / Tally Live: Crimson (`#DC2626`) dengan label `CLIP` / `REC` / `ON AIR`.
- **Tipografi & Disiplin Angka:**
  - *UI & Navigasi:* `Plus Jakarta Sans` (bobot 400 & 600, *anti-default*, tajam pada ukuran ringkas 12px–14px dengan sedikit kompensasi spasi huruf pada mode gelap).
  - *Timecode, Durasi (ms), Meter dB, & JSON Schema:* `JetBrains Mono` dengan `tabular-nums` agar angka tidak bergeser saat berubah real-time.
- **Disiplin Komponen & Kepadatan:**
  - **Tanpa *Pill Clutter*:** Metadata statis (tipe input, resolusi, FPS, status `SIMULATED`) ditampilkan sebagai teks bersih tanpa kapsul berwarna, dipisahkan oleh titik tengah (`·`) atau garis miring (`/`).
  - **Elevasi Tunggal & Tanpa *Card Sandwich*:** Permukaan dipisahkan oleh garis 1px dan ruang kosong konsisten, bukan kartu bersarang dengan bayangan tebal atau strip aksen vertikal kiri.
  - **Penanda Mode Jujur (No Silent Mock Drift):** Header/bar kerja menyertakan label tenang yang menyatakan status mode aktual (`Simulasi UI · Kontrak v1.0.0`) tanpa indikator palsu seperti latensi acak atau skor fiktif.
  - **Umpan Balik & Gerak:** Respons hover/klik $\le 200\text{ms}$ memakai `transform`/`opacity`; animasi transisi monitor (Fade, Merge, Wipe, Stinger) mematuhi durasi milidetik aktual dan menghormati `prefers-reduced-motion`.

---

## 3. Keputusan Teknis Kunci & Pertimbangan (*Trade-Offs*)

- **GUI Pure Rust (`egui + wgpu`):**
  - *Pilihan:* Membangun `oxidemix-ui` langsung di Rust dengan `egui` di atas `wgpu`.
  - *Alasan:* Latensi rendah, satu proses/dependensi native tanpa overhead Chromium/WebView, dan tekstur video GPU dari compositor `wgpu` dapat dirender langsung (*zero-copy*) ke viewport Preview/Program.
  - *Alternatif yang Dilewati:* Tauri/Electron (memerlukan jembatan IPC frame video untuk monitor live yang berat) dan Win32-only (kehilangan portabilitas Linux/macOS).
- **Pipeline Media Hybrid (`FFmpeg + wgpu`):**
  - *Pilihan:* FFmpeg untuk demux/decode/encode dan protokol stream (RTMP/SRT/file), `wgpu` WGSL shaders untuk compositing MultiView, 4 Overlay, chroma key, border/radius, dan transisi real-time.
  - *Alasan:* Ekosistem codec matang tanpa harus menulis decoder sendiri, sekaligus performa GPU lintas platform (Vulkan/DX12/Metal).
  - *Alternatif yang Dilewati:* Software compositor murni (tidak sanggup 1080p60/4K multi-layer) dan GStreamer murni (kurva debugging lebih curam untuk custom shader switcher).
- **Protokol Kontrak (`JSON Schema + REST + WebSocket`):**
  - *Pilihan:* Kontrak skema berversi (`schemaVersion: "1.0.0"`) untuk *command*, *state snapshot*, dan *event stream*.
  - *Alasan:* Mudah dibaca manusia, dapat divalidasi langsung baik di TypeScript (Fase 1) maupun Rust via `schemars` + `serde` (Fase 2+), serta siap dipakai sebagai API Web Controller/Tally.
  - *Alternatif yang Dilewati:* gRPC-only (lebih sulit diakses langsung dari browser/script otomasi ringan).
- **Optimasi Ukuran Binary & Runtime Ringan (*Small-Binary & Lean-Runtime First*):**
  - *Pilihan:* Mengaktifkan `default-features = false` di seluruh dependency Rust, tuning profile rilis agresif (`opt-level = "s"`/`"z"` untuk non-hot-path, `opt-level = 3` khusus DSP audio, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`), **dynamic linking / loader opsional untuk FFmpeg minimal**, serta *lazy initialization* decoder & *bounded frame pool* GPU.
  - *Alasan:* Menekan ukuran installer/binary inti secara drastis (menghindari bundle statis codec raksasa ratusan MB yang jarang dipakai), menjaga pemakaian RAM stabil selama siaran panjang, dan membuat penggunaan CPU/GPU mendekati nol saat UI *idle* (menggunakan *dirty-rect / reactive redraw* pada `egui`).
  - *Alternatif yang Dilewati:* Bundle statis FFmpeg penuh dengan semua codec lawas dan *always-on 60fps UI spin loop* yang boros baterai/CPU.
- **Pemisahan Schema Generation (Build/CI) dari Binary Produksi:**
  - *Pilihan:* JSON Schema `v1.0.0` di-generate dan divalidasi oleh **`schemars` saat build/CI time**, sementara binary produksi Rust hanya mengompilasi deserialisasi `serde` ketat tanpa membawa crate generator skema besar di runtime.
  - *Alasan:* Kontrak tetap terkunci 100% tanpa menambah ratusan KB metadata refleksi ke executable akhir.
- **Arsitektur Anti-Regresi (*Freeze Contract*):**
  - *Pilihan:* Isolasi ketat antar modul, perubahan *additive-only* di belakang feature flag, serta *Stability Gate* dan *Size Budget Gate* di setiap fase.
  - *Alasan:* Proyek video switcher memiliki banyak titik kegagalan; bug di panel judul atau plugin output tidak boleh pernah menjatuhkan bus Program/Preview, state audio, maupun membuat ukuran aplikasi membengkak tak terkendali.

---

## 4. Ringkasan Arsitektur Hybrid

Arsitektur memisahkan lapisan antarmuka & simulator dari inti domain Rust melalui satu kontrak skema tunggal (*Single Source of Truth*).

```text
┌───────────────────────────────────────────────────────────────────────────┐
│                    KONTRAK SKEMA TUNGGAL (Versioned)                      │
│   JSON Schema v1.0.0  ·  Command Envelope  ·  State Snapshot  ·  Events   │
└──────────────┬──────────────────────────────────────────────┬─────────────┘
               │                                              │
               ▼ (Fase 0–1: AI Studio Simulator)              ▼ (Fase 2–4: Native Rust)
┌──────────────────────────────┐               ┌────────────────────────────┐
│  Web Simulator & Controller  │               │   oxidemix-ui (egui+wgpu)  │
│  ──────────────────────────  │               │   Preview/Program Monitors │
│  • Layout Dual Monitor vMix  │  REST / WS    │   Input Bar & Settings     │
│  • 4 Overlay & MultiView Sim │◄─────────────►│   Dockable Audio Mixer     │
│  • Audio Mixer (M, A–G) Sim  │  (Fase 2+)    │   Automation & Tally View  │
│  • Live Contract Validator   │               └─────────────┬──────────────┘
└──────────────────────────────┘                             │
                                                             ▼
┌───────────────────────────────────────────────────────────────────────────┐
│                          RUST WORKSPACE (OxideMix)                        │
│                                                                           │
│  ┌──────────────────────┐   ┌──────────────────────────────────────────┐  │
│  │  oxidemix-control    │   │              oxidemix-core               │  │
│  │  • REST + WS Server  ├──►│  • Switcher State Machine (STABLE core)  │  │
│  │  • Preset JSON I/O   │   │  • Command Dispatcher & Event Bus        │  │
│  │  • Shortcuts/Triggers│   │  • Overlay 1–4 Slot Arbiter              │  │
│  │  • Tally Broadcaster │   │  • Schema Lock & Migration Guard         │  │
│  └──────────────────────┘   │  • Invariant Checker & Error Isolation   │  │
│                             └───────────┬──────────────────┬───────────┘  │
│                                         │                  │              │
│                     ┌───────────────────▼──┐            ┌──▼────────────┐ │
│                     │    oxidemix-media    │            │ oxidemix-audio│ │
│                     │  • FFmpeg Demux/Dec  │            │ • Bus Matrix  │ │
│                     │  • wgpu Compositor   │            │   (M, A–G)    │ │
│                     │  • Chroma Key/Alpha  │            │ • Gain/Mute/  │ │
│                     │  • Transitions/Sting │            │   Solo AFL/PFL│ │
│                     │  • Rec/RTMP/SRT/NDI* │            │ • Peak/Clip   │ │
│                     └──────────────────────┘            └───────────────┘ │
└───────────────────────────────────────────────────────────────────────────┘
  *NDI/Hardware capture berada di balik feature flag opsional.
```

### Aturan Isolasi & Containment (*Blast-Radius Rules*)
- **UI Layout (`oxidemix-ui` / Web UI)** tidak pernah memutasi state switcher secara langsung; seluruh aksi dikirim sebagai *Command Envelope* ke *Dispatcher*.
- **State Store (`oxidemix-core`)** bersifat deterministik dan bebas dari dependensi GPU/FFmpeg; pengujian invarian dapat dijalankan *headless* dalam hitungan milidetik.
- **Media & Audio Adapters** berjalan di *worker thread/task* terpisah dengan antrean terbatas (*bounded channels*) sehingga crash/stall decoder satu input hanya menandai input tersebut *degraded/offline* tanpa menghentikan output Program.
- **Feature Flags:** Fitur berisiko tinggi atau berbobot besar (mis. `ndi_output`, `srt_output`, `vmix_xml_compat`, `stinger_gpu`, `vst3_host`, `ffmpeg_full_codecs`) wajib berada di balik flag terpisah dengan `default-features = false` agar build inti tetap kecil.
- **Disiplin Memori & Resource (*Lean Runtime*):**
  - **Bounded Frame & Texture Pool:** Buffer GPU dan channel antar-thread berkapasitas tetap (tanpa antrean *unbounded*) untuk mencegah lonjakan RAM/VRAM saat input melambat.
  - **Lazy Media Activation:** Decoder input video/capture hanya membuka pipeline berat saat dibutuhkan (aktif di Preview, Program, Overlay, MultiView, atau ditandai *keep-warm*).
  - **Backend GPU Minimal per OS:** `wgpu` hanya mengompilasi backend native target (Vulkan di Linux, DX12/Vulkan di Windows, Metal di macOS) tanpa fallback browser/OpenGL berat yang tidak diperlukan.
  - **Minimal Crate & Subset Aset:** Menggunakan `tokio` berfitur selektif (tanpa fitur `full`), menolak dependency duplikat, memakai font tunggal subset ringkas dan ikon vektor prosedural ringan (termasuk di Web Simulator Fase 1).
  - **Dynamic/Minimal FFmpeg Strategy:** Distribusi inti tidak membundel FFmpeg statis penuh; mendukung *system/sidecar shared library* FFmpeg versi minimal (H.264/HEVC/VP9/AAC/Opus, MP4/MKV/FLV/RTMP/SRT) tanpa mengorbankan kualitas atau fungsi produksi utama.

### Entitas Kontrak Data Utama (`schemaVersion: "1.0.0"`)
- **SwitcherState:** `previewInputId`, `programInputId`, `activeTransition` (`type`, `durationMs`, `progress` 0.0–1.0, `tBarLocked`), `autoButtons[2]`, `outputs`, `presetsMeta`, `runtimeMode` (`simulated` | `native`).
- **InputItem:** `id`, `index`, `name`, `kind` (`camera` | `ndi_srt` | `video_list` | `image` | `color_blank` | `title` | `multiview`), `sourceRef`, `colorKey` (`enabled`, `hue`, `tolerance`, `spill`), `border` (`width`, `radius`, `color`), `layers[]` (untuk MultiView: `inputId`, `x`, `y`, `scale`, `crop`, `zIndex`), `audio`, `triggers[]`, `simulated`.
- **OverlayChannel (Slots 1–4):** Terkunci tepat 4 slot independen (`channel: 1..=4`), `inputId | null`, `mode` (`fullscreen` | `pip`), `pipRect`, `alpha`, `border`, `effectInOut` (`cut` | `fade` | `zoom` | `slide`), `durationMs`, `active`, `progress`.
- **AudioBusState:** 8 bus terkunci (`M`, `A`, `B`, `C`, `D`, `E`, `F`, `G`), masing-masing menyimpan `gainDb`, `muted`, `solo`, `peakDb`, `clipping`. Setiap input memiliki `routingBuses[]`, `gainDb`, `muted`, `solo`, `followVideo`.
- **CommandEnvelope & EventMessage:** Memuat `schemaVersion`, `requestId`, `timestamp`, `commandType` (mis. `PreviewSelect`, `TransitionExecute`, `OverlayToggle`, `AudioSetGain`, `MultiViewUpdateLayer`, `PresetLoad`), `payload`, dan respons tervalidasi `ok | error` beserta `invariantViolations[]`.

### Pemetaan Interaksi ke State (Simulator Fase 1)
- Memilih input di **Input Bar** mengirim `PreviewSelect` → memperbarui `previewInputId` dan Tally `Preview` tanpa menyentuh `programInputId` atau state audio.
- Menekan **Cut/Fade/Merge/Wipe/Stinger/Auto** atau menggeser **T-Bar** mengirim `TransitionExecute` / `TBarScrub` → menjalankan animasi `progress` pada compositor canvas sementara state audio dipertahankan penuh kecuali `followVideo` aktif.
- Menekan tombol **1–4** pada kartu input mengirim `OverlayToggle` → memvalidasi batas kanal `1..=4` dan hanya memodifikasi slot tersebut tanpa menimpa slot overlay lainnya secara diam-diam.
- Mengubah fader/mute/solo/bus di **Audio Mixer** mengirim `AudioUpdate` → memperbarui bus/input terkait secara atomik dan memicu indikator `CLIP` nyata saat simulasi sinyal melewati `0.0 dBFS`.
- Panel **Contract Inspector** menjalankan skema validator terhadap setiap Command yang dikirim maupun preset JSON yang diimpor/ekspor, menolak payload yang melanggar kontrak (*fail-safe rollback*), dan menampilkan daftar *invariant checks* aktif.

---

## 5. Matriks Fitur vMix -> Modul OxideMix

| Fitur Acuan vMix | Modul OxideMix | Target Fase | Status Implementasi | Catatan Runtime |
| :--- | :--- | :--- | :--- | :--- |
| Dual Monitor Preview & Program + Transition Bar (Cut, Fade, Merge, Wipe, Stinger, Auto 1/2, T-Bar, durasi ms) | `oxidemix-core` + `oxidemix-ui` + `oxidemix-media` | Fase 1 (Sim) / Fase 2–3 (Rust) | **MVP / Fase 1** | Simulasi transisi real-time di Web; shader `wgpu` di Fase 3 |
| Input Bar & Cards (Camera, NDI/SRT, Video/List, Image, Color/Blank, Titles, MultiView) + Input Settings | `oxidemix-core` + `oxidemix-media` + `oxidemix-ui` | Fase 1 (Sim) / Fase 3 (Rust) | **MVP / Fase 1** | Data media & capture disimulasikan di Fase 1 |
| Overlays 1–4 Independen (Fullscreen/PIP, Alpha, Chroma Key, Border/Radius, Efek Masuk/Keluar, Durasi) | `oxidemix-core` + `oxidemix-media` | Fase 1 (Sim) / Fase 3 (Rust) | **MVP / Fase 1** | 4 slot terisolasi & divalidasi kontrak |
| MultiView / Komposisi Multi-Layer (Background + Foreground / PIP / Split-screen) | `oxidemix-core` + `oxidemix-media` | Fase 1 (Sim) / Fase 3 (Rust) | **MVP / Fase 1** | Pratinjau komposisi layer di Canvas/CSS pada Fase 1 |
| Dockable Audio Mixer (Meter, Clipping, Mute/Solo AFL/PFL, Gain dB, Routing Bus M & A–G) | `oxidemix-audio` + `oxidemix-ui` | Fase 1 (Sim) / Fase 2–3 (Rust) | **MVP / Fase 1** | Meter dB disimulasikan di Fase 1; DSP audio di Fase 3 |
| Presets Save/Load & Ekspor/Impor JSON Tervalidasi Skema | `oxidemix-control` + `oxidemix-core` | Fase 1 (Sim) / Fase 2 (Rust) | **MVP / Fase 1** | `localStorage` + file JSON di Fase 1 |
| Contract Validator (JSON Schema v1.0.0) & Invariant Monitor | `oxidemix-core` + Web Harness | Fase 1 & CI Fase 2+ | **MVP / Fase 1** | Berjalan nyata pada payload simulator & CI Rust |
| Engine State Deterministik & Command Dispatcher Rust + REST/WebSocket Server | `oxidemix-core` + `oxidemix-control` | Fase 2 | **Core Rust / Fase 2** | Kompilasi & uji melalui GitHub Actions |
| Native GUI `egui + wgpu` (Viewport & Switcher Controls) | `oxidemix-ui` | Fase 2–3 | **Core Rust / Fase 2–3** | Render *zero-copy* dari compositor `wgpu` |
| FFmpeg Demux/Decode/Encode & `wgpu` Compositor (Video, Image, Chroma Key, Stinger, Recording MP4/MKV) | `oxidemix-media` | Fase 3 | **Core Rust / Fase 3** | Wajib isolasi thread & feature flags |
| Audio Engine Native (`cpal` / ASIO/WASAPI/ALSA, Mixing M & A–G, Auto-Mix / Audio Follow Video) | `oxidemix-audio` | Fase 3 | **Core Rust / Fase 3** | Real-time lock-free ring buffer |
| Shortcuts Engine Lengkap (Keyboard, MIDI, Stream Deck/HID) & Triggers Otomatis (`OnTransitionIn/Out`, `OnCompletion`, `OnOverlayIn/Out`) | `oxidemix-control` | Fase 1 (Dasar) / Fase 4 (Hardware) | **Extended / Fase 4** | Shortcut keyboard & trigger dasar disimulasikan di Fase 1 |
| Output Live Eksternal: Streaming RTMP/SRT, External/NDI Output, Hardware Tally | `oxidemix-media` + `oxidemix-control` | Fase 4 | **Extended / Fase 4** | Toggle & state disimulasikan di Fase 1; driver asli di Fase 4 |
| Adapter Kompatibilitas vMix HTTP/XML API (`/?Function=...`) & Plugin VST3 / Web Title Editor | `oxidemix-control` + `oxidemix-audio` | Fase 4 | **Extended / Fase 4** | Opsional di balik feature flag |

---

## 6. Rencana Fase 0 sampai Fase 4 (dengan Freeze Contract)

### Fase 0 — Spesifikasi Kontrak & Tata Kelola Anti-Regresi (Saat Ini)
- **Tujuan:** Menyelaraskan batas arsitektur, referensi fungsional vMix, struktur crate Rust, dan mengunci skema komunikasi awal sebelum kode ditulis.
- **Deliverable:** Dokumen rencana arsitektur ini, spesifikasi `schemaVersion: "1.0.0"` konseptual, matriks fitur, dan aturan *Freeze List*.
- **Freeze List:** Tidak ada perubahan diam-diam pada jumlah bus audio (8 bus: M, A–G), jumlah slot overlay (4 kanal), serta pemisahan 5 crate Rust (`core`, `media`, `audio`, `control`, `ui`).
- **Invariant Checks:** Seluruh komponen simulator vs native Rust telah ditandai jelas.
- **Rollback Plan:** Revisi dokumen rencana tanpa dampak terhadap kode sumber.
- **Exit Criteria:** Persetujuan eksplisit pengguna atas rencana ini.

### Fase 1 — Prototipe Interaktif Web Simulator vMix & Contract Validator (AI Studio Workspace)
- **Tujuan:** Menghadirkan konsol simulator vMix fungsional penuh di peramban yang bekerja di atas validator kontrak JSON Schema `v1.0.0`, sehingga alur UX dan aturan state teruji sebelum porting ke Rust.
- **Deliverable:**
  - Dual monitor Preview (Amber) & Program (Emerald) + Transition Bar lengkap (Cut, Fade, Merge, Wipe, Stinger, Auto 1/2, durasi ms, T-Bar).
  - Input Bar dinamis + modal Input Settings (Color/Chroma Key, Border/Radius, MultiView layer editor, Triggers dasar).
  - Overlay 1–4 independen (Fullscreen/PIP, efek masuk/keluar, alpha, durasi).
  - Dockable Audio Mixer (meter dB & clipping simulasi, fader gain, Mute/Solo, routing bus M & A–G).
  - Panel Outputs (simulasi Display, Record, RTMP/SRT, External/NDI), Shortcuts & Tally View, Preset Save/Load + Ekspor/Impor JSON.
  - Panel **Contract Inspector** untuk memvalidasi setiap command, melihat skema `v1.0.0`, dan menjalankan *self-check* invarian.
- **Freeze List (terkunci setelah lulus Fase 1):** Kontrak `schemaVersion: "1.0.0"`, perilaku isolasi Overlay 1–4, state audio tahan-switch, dan tata letak inti dual-monitor vMix.
- **Invariant Checks:**
  1. Switching tidak pernah membuat `previewInputId` atau `programInputId` bernilai tidak valid/hilang.
  2. Mengaktifkan/mengubah Overlay 1–4 tidak pernah menimpa slot overlay lainnya.
  3. Melakukan Cut/Fade/T-Bar tidak mereset gain, mute, solo, atau routing bus audio input mana pun.
  4. Command atau preset JSON yang tidak sesuai skema ditolak bersih tanpa merusak state aktif.
- **Rollback Plan:** Revert ke snapshot preset valid terakhir yang tersimpan secara lokal; state store tidak pernah menerima mutasi parsial jika validasi gagal.
- **Exit Criteria:** Seluruh kontrol interaktif berfungsi tanpa *dead click*, 4 *invariant checks* lulus, ekspor/impor preset lolos validasi skema, bundle web Fase 1 tetap ramping tanpa library eksternal berat yang tidak perlu, dan kompilasi UI bersih.

### Fase 2 — Fondasi Rust Workspace (`oxidemix-core`, `oxidemix-control`, & Skeleton `oxidemix-ui`)
- **Tujuan:** Membangun inti state machine Rust deterministik, server REST + WebSocket tervalidasi skema, dan jendela native `egui + wgpu` dasar yang ramping dan membaca state langsung dari `oxidemix-core`.
- **Deliverable:** Cargo workspace 5 crate (tanpa FFmpeg berat dulu), profile rilis *size-tuned* (`lto`, `strip`, `panic = "abort"`, `default-features = false`), generasi JSON Schema saat *build/CI time* (`schemars` hanya sebagai dev/tool feature), server HTTP/WS lokal ringan (`tokio` minimal fitur + `axum`), Tally WebSocket stream, serta workflow GitHub Actions pertama lengkap dengan pengukuran ukuran binary.
- **Freeze List (terkunci setelah lulus Fase 2):** API publik `oxidemix-core` Command/Event types, port default & struktur endpoint REST/WS, konfigurasi baseline `[profile.release]`, serta kompatibilitas *round-trip* preset JSON antara Simulator Fase 1 dan Rust Core.
- **Invariant Checks:** Uji *property/unit* memastikan state machine Rust menghasilkan transisi identik dengan kontrak Fase 1; panic/error di satu handler REST/WS tidak menjatuhkan dispatcher; fitur `schemars` tidak ikut masuk ke binary rilis produksi.
- **Rollback Plan:** Rilis ditandai dengan git tag `v0.2-core-stable`; perubahan baru harus melewati branch terpisah dan menjaga test kompatibilitas skema `1.0.0`.
- **Exit Criteria:** CI GitHub Actions hijau pada Linux & Windows, `cargo test` & *schema diff check* lulus, baseline ukuran binary (*headless core* & *GUI shell*) tercatat lewat `cargo bloat`, dan Simulator Fase 1 dapat mengendalikan instance Rust lokal melalui REST/WS.

### Fase 3 — Media Pipeline (`oxidemix-media`: FFmpeg Minimal + `wgpu`) & Native Audio (`oxidemix-audio`)
- **Tujuan:** Mengganti sumber simulasi dengan pemutaran media asli, compositing GPU real-time berjejak memori rendah, overlay/chroma key shader WGSL, serta mixing audio native 8 bus.
- **Deliverable:** Adapter FFmpeg **minimal / dynamically linked** (video/image/color source), compositor `wgpu` dengan *bounded texture pool* & *lazy decoder* untuk MultiView + 4 Overlay + transisi Cut/Fade/Merge/Wipe/Stinger, output jendela Program & Preview native dengan *reactive redraw*, perekaman file lokal, serta engine audio real-time dengan meter peak/clipping dan routing M & A–G.
- **Freeze List (terkunci setelah lulus Fase 3):** Interface trait `MediaSource`, `CompositorNode`, dan `AudioBusSink` agar penambahan format baru bersifat *additive-only*. Modul `oxidemix-core` tetap `STABLE`.
- **Invariant Checks:** Uji ketahanan *fault injection* (file video rusak/terputus hanya menonaktifkan satu input tanpa crash Program/Audio); memori/VRAM stabil (tidak tumbuh linier saat soak test); drift sinkronisasi audio/video terukur; nol alokasi heap di jalur *real-time audio callback*.
- **Rollback Plan:** Feature flag memungkinkan fallback ke *dummy/color-bar source* jika backend GPU/FFmpeg gagal pada mesin tertentu.
- **Exit Criteria:** Komposisi multi-layer + 4 overlay berjalan stabil dalam pengujian soak/CI headless (software Vulkan/lavapipe), uji manual GPU lokal lulus, serta ukuran binary & RAM tetap dalam anggaran yang ditetapkan pada CI.

### Fase 4 — Ekstensi Broadcast, Hardware Control & Otomasi (`Extended / Modular Opsional`)
- **Tujuan:** Melengkapi fitur produksi skala penuh melalui modul/plugin opsional di balik feature flag sehingga pengguna yang tidak membutuhkannya tidak menanggung tambahan ukuran file atau RAM.
- **Deliverable:** Output streaming RTMP/SRT native, adapter NDI opsional, kontrol perangkat MIDI/HID/Stream Deck, editor judul & trigger penuh (`OnTransitionIn/Out`, `OnCompletion`, `OnOverlayIn/Out`), VST3 audio host, serta adapter kompatibilitas vMix HTTP/XML API (`/?Function=...`).
- **Freeze List:** Seluruh API `oxidemix-core`, `oxidemix-media`, dan `oxidemix-audio` tetap terkunci; ekstensi dipasang sebagai plugin/adapter terpisah.
- **Invariant Checks:** Mematikan seluruh feature flag Fase 4 menghasilkan build *core* minimal yang tetap kecil dan tidak memengaruhi fungsi Fase 2–3.
- **Rollback Plan:** Menonaktifkan feature flag modul bermasalah saat rilis tanpa menyentuh inti switcher.
- **Exit Criteria:** Rilis `v1.0` siap pakai dengan varian build **Core Ringan** (minimal fungsi vMix penuh) & varian **Extended**, dokumentasi API, panduan kontributor, serta *compatibility suite* lintas platform lulus.

---

## 7. Desain GitHub Actions CI (Mulai Fase 2)

Workflow dirancang untuk menjaga *Freeze Contract* secara otomatis pada setiap *Pull Request* dan push ke branch utama.

```text
Push / Pull Request
        │
        ▼
┌──────────────────────────────┐
│ Job 1: Schema & Contract     │  • Generate JSON Schema (tool-only feature)
│ Verification (Ubuntu)        │  • Diff terhadap snapshot skema v1.0.0
└──────────────┬───────────────┘  • Gagalkan PR jika breaking change tanpa bump + changelog
               │
               ▼ (Paralel)
┌──────────────────────┐   ┌──────────────────────┐   ┌──────────────────────┐
│ Job 2: Rust Quality  │   │ Job 3: Matrix Test   │   │ Job 4: Size Budget   │
│ • cargo fmt --check  │   │ • Ubuntu + Windows   │   │   & Artifacts        │
│ • cargo clippy -D    │   │ • cargo test --all   │   │ • Build minimal core │
│   warnings           │   │ • Feature matrix:    │   │   (--no-default-     │
│ • cargo deny / audit │   │   minimal vs full    │   │   features, release) │
│ • cargo tree -d      │   │                      │   │ • cargo bloat report │
└──────────────────────┘   └──────────────────────┘   │ • Bandingkan ukuran  │
                                                      │   terhadap baseline  │
                                                      │ • Upload bin/report  │
                                                      └──────────────────────┘
```

### Strategi Cache Cargo, Size Budget Gate & Artifact
- **Cargo Cache:** Menggunakan `Swatinem/rust-cache` (atau `actions/cache`) yang mengunci kunci berdasarkan `Cargo.lock`, versi toolchain Rust, dan OS runner (`~/.cargo/registry`, `~/.cargo/git`, serta `target/`) untuk memangkas waktu build berulang.
- **Contract Gate:** Menyimpan snapshot *golden* JSON Schema `v1.0.0` di repository. Job CI membandingkan output `schemars` terbaru; penambahan field opsional diperbolehkan (*additive-only*), sedangkan penghapusan atau perubahan tipe wajib gagal kecuali versi skema dinaikkan disertai catatan migrasi.
- **Size & Dependency Budget Gate:** Setiap PR yang membangun profil rilis mencatat ukuran executable akhir, daftar 20 crate penyumbang ukuran terbesar (`cargo bloat --crates`), serta dependensi duplikat (`cargo tree -d`). Kenaikan ukuran signifikan tanpa alasan teknis atau penambahan library berat ke default feature wajib ditinjau sebelum merge.
- **Artifact Pengujian:** Menyimpan laporan `cargo test` (JUnit/JSON), laporan `cargo bloat`, bundle skema terverifikasi, serta binary build rilis `oxidemix` varian minimal (*stripped*) selama 14–30 hari.
- **Pengecekan FFmpeg & GPU pada Runner CI:** Fase 2 berjalan tanpa dependensi sistem berat; mulai Fase 3, runner Linux memasang *shared dev-headers* FFmpeg minimal + Vulkan *software rasterizer* (`mesa-vulkan-drivers`/lavapipe) dengan `feature-gate` terpisah untuk uji media headless.

---

## 8. Verifikasi & Langkah Setelah Persetujuan

Setelah Anda menyetujui rencana ini, eksekusi langsung masuk ke **Fase 1** di workspace AI Studio untuk membangun **UI Simulator OxideMix (gaya vMix) + Contract Validator JSON Schema `v1.0.0`** yang responsif, bebas *dead click*, dan siap dijadikan acuan hidup sebelum sinkronisasi ke repository Rust/GitHub.
