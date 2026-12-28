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

### Paritas UI & Tata Letak (Analisis Screenshot vMix User Guide PDF — 302 hlm.)

Bagian ini memetakan tata letak visual, urutan tombol, dan perilaku panel dari screenshot resmi **vMix User Guide** sebagai acuan paritas **`oxidemix-ui` (`egui + wgpu`)** pada Fase 2+, sekaligus menandai penyesuaian agar ukuran binary dan konsumsi RAM tetap minimal.

#### 1. Top Preset / Utility Bar (PDF hlm. 11–18, 32, 286)
- **Kiri:** `Preset` | `New` | `Open` (dropdown *Recent Presets*; dialog mendukung **Open** ganti sesi maupun **Append** hanya tambah input terpilih) | `Save` | `Save As` (dropdown *Save As Bundle* `.vmixZip` — tanpa file replay) | `Last` (auto-save berkala) | **`Undo`** (muncul kondisional setelah aksi, mis. menutup input).
- **Tengah:** `Fullscreen` (dropdown **`Display 1` / `Display 2`** → `Output`, `Preview`, `MultiView`, `MultiView2`, `Replay`, `Mix1`, `InputX`).
- **Kanan:** `Pause Inputs` (menjeda seluruh input aktif) | `Basic` / `Advanced` (mode `Basic` menyembunyikan tombol Cog & kontrol lanjutan) | `Settings` (dropdown/dialog) | `?` (bantuan).

#### 2. Dual Monitors & Kontrol Video Inline (PDF hlm. 11–12, 17, 58–59, 285–290)
- **Preview Monitor (Kiri Atas, header Oranye/Amber):** Judul input di kiri; ikon kanan: **Waveform/Vectorscope Monitor** (`None`, `Waveform RGB/Y`, `Parade RGB`, `Vectorscope`, plus varian `+ Preview`) dan **Safe Areas** (`EBU`/`SMPTE`, 80/90%, grid, vertikal `9:16`).
- **Output / Program Monitor (Kanan Atas, header Hijau/Emerald):** Judul input di kiri; ikon **`Cog` / Settings** di kanan.
- **Video Controls (di bawah kedua monitor untuk input non-live):** Scrubber posisi dengan penanda **Mark In** (hijau) & **Mark Out** (merah) via klik-kanan, tombol `Restart`, dan `Play/Pause`. Untuk input `List`, tampil pula durasi total tersisa (*Total Time Remaining*).

#### 3. Kolom Transisi Tengah (Atas → Bawah, PDF hlm. 12, 20–26, 31, 48–49, 116)
1. **`Quick Play`:** Transisi otomatis (default Fade 500 ms, dapat diubah di *Settings → Options*) sekaligus memulai playback video/list.
2. **`Cut`:** Pertukaran instan tanpa efek.
3. **4 Tombol Transisi Kustom** (default: `Fade`, `Merge`, `Wipe`, `Zoom`/`Fly`): Masing-masing memiliki dropdown 20+ efek (`Fade`, `Zoom`, `Wipe`, `Slide`, `Fly`, `CrossZoom`, `FlyRotate`, `Cube`, `CubeZoom`, `VerticalWipe`, `VerticalSlide`, `Merge`, `WipeReverse`, `SlideReverse`, `VerticalWipeReverse`, `VerticalSlideReverse`, `BarnDoor`, `RollerDoor`, `AlphaFade`, `Stinger 1–8`) serta input **`Duration Milliseconds`**. **Catatan kritis:** tombol transisi **#1** sekaligus menentukan efek untuk **T-Bar / Fade Bar** dan `Auto 1` (PDF hlm. 20, 31, 163).
4. **`FTB` (Fade To Black):** Menurunkan output **Recording, External, dan Fullscreen** ke hitam (opsional menyertakan audio jika *Fade To Black includes Audio* aktif), **tanpa** menghitamkan jendela monitor Output dalam aplikasi agar operator tetap bisa menyiapkan sumber berikutnya (PDF hlm. 23).
5. **Strip Indikator Overlay (`1–4` / backlog `5–8`):** Kolom ringkas status kanal overlay aktif di dekat T-Bar.
6. **`Fade Bar / T-Bar`:** Slider horizontal di bawah `FTB` (rentang API `0–255`; nilai `255` memicu commit swap Preview ↔ Program).
7. **`Production Clocks` (opsional, default nonaktif):** 2 slot waktu independen (`Clock`, `Event` amber→hijau→merah, `Recording`, `Streaming`, `Time Remaining`), mode *Inverted*, pilihan presisi, dan opsi `Create Input` (maks. 1 input).
8. **`Master Audio Meter` (opsional):** Meter stereo vertikal di samping tombol transisi.

#### 4. Category Tabs & Dockable Right Panel Tabs (PDF hlm. 11–12, 27–29, 60, 102, 176)
- **Kiri:** Tab **`All`** (abu-abu) + **6 kategori warna bawaan** (`Red`, `Green`, `Orange`, `Purple`, `Aqua`, `Blue`) + hingga **16 kategori kustom** (checkbox + label + double-click ganti warna) + tombol **Search (`Q`)**. Garis pemisah horizontal mengikuti warna kategori aktif; thumbnail input dapat di-*drag* ke tombol kategori untuk memindahkan kategori.
- **Kanan:** Tab panel *dockable* (`Audio Mixer`, `List`, `Instant Replay`, dsb.) lengkap dengan ikon **Pin / Detach** untuk melepas panel ke monitor terpisah.

#### 5. Input Bar & Tata Letak 2-Baris Kartu Input (PDF hlm. 12, 33–36, 56–57, 81–82)
- Garis pembatas dapat di-*drag* vertikal untuk menampilkan 1–3+ baris input (rekomendasi 1080p untuk 3 baris) dengan scrollbar.
- **Header kartu:** `[Nomor] [Judul]` + tombol **`X`** (Close). Warna header: **Hijau** (Program/Output), **Oranye** (Preview), **Biru/Netral** (Standby). Klik-kanan header me-*collapse* kartu secara vertikal untuk menghemat ruang. Drag-and-drop thumbnail mengurutkan ulang input.
- **Aksi kartu:** Klik tunggal → Preview (dapat dikonfigurasi via *Mouse Click Action*); double-click thumbnail → Input Settings.
- **2 baris tombol bawah (mode `Advanced`):**
  - Kanal Overlay **`1 2 3 4`** (edisi HD/4K/Pro/Max memiliki `5–8` — dicatat di backlog `v1.1+`): klik-kiri = **Aktif (Merah)** & klik ulang = transisi balik keluar; **klik-kanan = Overlay Preview (Oranye)** yang otomatis aktif ke Output pada transisi/cut berikutnya; klik-kanan saat PIP aktif = **PIP Zoom** ke fullscreen & kembali.
  - **`GO`** (aksi kustom per-input, default *Quick Play*), **`Cut`** (cut langsung ke Output), **`Loop`** (atau **`||` Live Pause** pada Camera/NDI/OMT/Desktop Capture), **`Audio`** (Mute/Unmute seluruh bus yang dirutekan), **`Preview` (ikon TV)** (popup preview besar), **`Settings` (ikon Cog)** (diwarnai sesuai warna Kategori; klik-kanan menyediakan `Create Virtual Input`, `Create Snapshot`, pintasan PTZ).

#### 6. Footer Bar & Status Bar Bawah (PDF hlm. 12, 44, 57, 123, 143, 199, 224–227)
- **Urutan Kiri → Kanan:** `Add Input` (panah cepat: Blank, Colour Bars, Video, Title, DVD, List, Image, Photos, PowerPoint, Audio, Mix, Output, More) | `[⚙] Record` | `[⚙] External` (Cog memuat submenu cepat Output 2–4 / SRT) | `[⚙] Stream` (panah mulai/henti tiap stream independen) | `[⚙] MultiCorder` | `[⚙] PlayList` | `Overlay` (Overlay Settings + Stinger) | `☰` (Audio Bus Manager, Data Sources Manager, Social, Title Designer) | **Statistics** (ikon bar chart) | **MultiView Layout** | **Snapshot** (kamera PNG/JPEG/BMP dengan alpha) | **Padlock** (abu-abu terbuka vs **oranye terkunci** melindungi Close App, Close Input, Open/Last Preset, Stop Rec/Stream/External/MultiCorder).
- **Status bar tipis di bawah Footer (khusus build native Fase 3+):** Format output (`1080p59.94`), `EX FPS`, `Render Time ms`, `GPU Mem %`, `CPU OxideMix %`, `Total %`. (Pada Simulator Fase 1 tidak menampilkan metrik sistem palsu.)

#### 7. Peta 12 Tab Input Settings (PDF hlm. 83–101)
`General` (Change source preservasi setting, Name, Aspect Ratio, Category, Deinterlace Blend, Sharpen, Mirror, Flatten Layers, Mouse Click/GO Action, Auto Mix/Play/Restart/Pause, Create Virtual Input) · `Colour Adjust` (Black/White Stretch, RGB, Alpha, Saturation, Premultiplied Alpha) · `Colour Key` (Eyedropper, Tolerance, Chroma Key, Filter/despill, Anti-Aliasing, Auto Presets 1–3, **Luma Key**, **Key/Fill Input**) · `Colour Correction` (Lift/Gamma/Gain Colour Wheels + Luminance Bars ↔ mode RGB Bars, Hue, Sat, Basic Auto Correct, Presets) · `Effects` (stack berurutan + Eye toggle + Rename + Crop per efek + Gaussian Blur, 3D LUT `.png`/`.cube`, PNG Alpha Mask) · `Position` (3D Zoom/Pan `-2..2`/Rotate, Crop `X1/X2/Y1/Y2` `0..1`, Copy/Paste, tombol rotasi sumber **90°** untuk video vertikal, Layer Borders) · `Layers / MultiView` (10 slot, **Layer 10 paling atas**, drag z-order, Hide/Keep, template Import/Export, **Layer Designer** Move/Crop/Border + Lock + Undo/Redo + green snap lines) · `Triggers` (14 event, eksekusi sekuensial, batas tunda **30.000 ms**) · `Tally Lights` · `PTZ` · `Advanced` (Frame Delay) · `Copy From...`.

#### 8. Audio Mixer & Urutan DSP Audio Flow Diagram (PDF hlm. 48–51, 102–121)
- **Urutan pemrosesan wajib `oxidemix-audio` (PDF hlm. 121):**
  - *Input:* `SRC (48 kHz 32-bit float)` → `Delay (ms)` → **[Tap Pre Meter]** → `Plugins (VST3, opsional)` → `Built-in Effects (EQ 10-band, Noise Gate, Compressor)` → `Gain (0..24 dB)` → `Channel Mixer (1..16)` → `Channel Matrix (16×16)` → `Separate Mono` → `Bus Mixer (volume/mute independen per bus)` → **[Tap Solo PFL]** → `Fader Volume / Balance (-1..1)` → **[Tap Solo AFL & Post Meter]** → `Auto Audio Mixing (AFV) / Mute` → `Routing ke Buses (M, A–G)`.
  - *Bus/Master:* `From Inputs` → `Fader Volume / Mute` → `Plugins (VST3)` → `Effects` → `Gain` → `To Outputs` / `Send To Master (tombol M pada bus A–G)` / `Solo → Headphones`.
  - *Mix-Minus Call Return:* Mengecualikan input penelepon **dan** bus yang dikirim ke Master via tombol `M` agar tidak terjadi feedback loop.
- **Konvensi visual meter:** **Hijau** saat unmuted, **Biru** saat muted; 5 pita dBFS (`>-1 dB`, `-6 dB`, `-18 dB`, `-36 dB`, dasar) dengan tooltip puncak **~2 detik L/R**. Default hanya menampilkan `M, A, B` (klik-kanan untuk `C–G` atau *Show all Bus Buttons*).

#### 9. Panduan Ringan `oxidemix-ui` (`egui + wgpu`) Agar Binary & RAM Tetap Kecil
- **Reactive / Dirty-Rect Redraw:** UI hanya menggambar ulang saat ada input pengguna, event state, tick animasi transisi, atau pembaruan tekstur video/meter (tanpa *60 fps unconditional spin loop* saat idle).
- **Virtualisasi & Collapse Kartu Input:** Input di luar viewport scroll atau berstatus *collapsed* tidak mengunggah tekstur preview resolusi penuh; thumbnail kartu memakai *downscale* mip kecil dengan *frame-skip* adaptif (setara opsi *Preview Skip* vMix, PDF hlm. 53).
- **Zero Heavy Asset Pack:** Seluruh ikon tombol (`Cut`, `Cog`, `Padlock`, `TV`, `Snapshot`, `Pin`, `Waveform`) digambar secara **vektor prosedural** di `egui` — tanpa bundel sprite/PNG besar. Font dibatasi 1 sans + 1 mono subset Latin ringkas.
- **Spawn Window & Shader On-Demand:** Panel sekunder (`Audio Bus Manager`, `Layer Designer`, `Title Editor`, `Data Sources`, jendela pop-out *detach*) hanya mengalokasikan buffer GPU saat dibuka; compute shader **Waveform/Parade/Vectorscope** dilewati total saat mode `None`.
- **Single OS GPU Backend:** Kompilasi `wgpu` mengaktifkan backend native target saja (`vulkan` Linux, `dx12`/`vulkan` Windows, `metal` macOS) dan fitur `egui` minimal (`default-features = false`).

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

Seluruh fitur penting dari **vMix User Guide (302 hlm.)** dipetakan ke 5 crate Rust dengan penanda eksplisit **Profil Build**: **`Inti / Default Build`** (wajib hadir dengan binary tetap kecil) vs **`Opsional / Feature-Gated`** (di balik flag Cargo agar tidak membengkakkan distribusi dasar).

| Fitur / Prosedur Acuan vMix (PDF) | Modul OxideMix | Target Fase | Profil Build / Feature Flag | Catatan Runtime & Prioritas Ringan |
| :--- | :--- | :--- | :--- | :--- |
| Dual Monitor Preview (Oranye) & Program (Hijau), `Quick Play`, `Cut`, 4 tombol transisi (20+ efek incl. `Merge`), `T-Bar` (terikat tombol #1), `FTB` | `oxidemix-core` + `oxidemix-ui` + `oxidemix-media` | Fase 1 (Sim) / Fase 2–3 (Rust) | **Inti / Default Build** | `v1.0.0` punya 2 tombol Auto; 4 slot + `Quick Play` + `FTB` di backlog `v1.1+` |
| Input Bar, Drag Reorder, Collapse Card, Close `X`, `Basic/Advanced`, Kategori (6 warna + 16 kustom + Search), `GO`, `Loop`, `Live Pause` | `oxidemix-core` + `oxidemix-ui` | Fase 1 (Dasar) / Fase 2–3 (Rust) | **Inti / Default Build** | Kategori & `Live Pause` di backlog `v1.1+`; thumbnail lazy/skip frame |
| Video (Mark In/Out, speed), Image, Color/Bars, Blank, List (M3U, Auto Next/First, Loop, Shuffle, Play Out), Camera (capture) | `oxidemix-media` + `oxidemix-core` | Fase 1 (Sim) / Fase 3 (Rust) | **Inti / Default Build** | FFmpeg minimal *dynamic linking*; decoder aktif *lazy* |
| Overlays 1–4 Independen (Fullscreen/PIP, Alpha, Border/Radius, Preview Overlay klik-kanan, PIP Zoom, Effect Duration vs Auto-Close Duration) | `oxidemix-core` + `oxidemix-media` | Fase 1 (Sim) / Fase 3 (Rust) | **Inti / Default Build** | Kanal 5–8 opsional via flag `overlay_8ch` (backlog `v1.1+`) |
| Stinger Transitions (1–8, Image Sequence + sidecar `.wav`/`.mp3`, Cut Point, *Display underneath overlays*) | `oxidemix-media` + `oxidemix-core` | Fase 1 (Sim) / Fase 3 (Rust) | **Opsional / Feature-Gated** (`stinger_gpu`) | Slot ringan berbasis alpha shader; GT Title stinger di Fase 4 |
| MultiView / Input `Layers` (hingga 10 slot, z-order Layer 10 atas, Layer Designer Move/Crop/Border + snap + Lock + template + Flatten Layers) | `oxidemix-core` + `oxidemix-media` + `oxidemix-ui` | Fase 1 (Dasar) / Fase 3 (Rust) | **Inti / Default Build** | Wajib batas kedalaman render maks. **2 level** & deteksi siklus |
| Input Settings: Colour Adjust (Black/White stretch, Premultiplied Alpha), Colour Key / Chroma Key / Despill, Luma Key, Key/Fill Input, Position 3D & Crop `X1/X2/Y1/Y2`, Rotasi 90° | `oxidemix-media` + `oxidemix-ui` | Fase 1 (Dasar) / Fase 3 (Rust) | **Inti / Default Build** | Shader WGSL ringkas terkompilasi sekali; zero overhead saat nonaktif |
| Colour Correction (Lift/Gamma/Gain Wheels ↔ RGB Bars, Hue/Sat, Auto Correct) & Effects Stack (Blur, 3D LUT `.png`/`.cube`, Alpha Mask) | `oxidemix-media` + `oxidemix-ui` | Fase 3–4 | **Opsional / Feature-Gated** (`color_fx`) | Pass shader hanya aktif pada input yang mengaktifkan efek |
| Safe Areas (EBU/SMPTE, 80/90%, 9:16 Vertical) & Production Clocks (2 slot + Event amber/hijau/merah) | `oxidemix-ui` + `oxidemix-core` | Fase 2–3 | **Inti / Default Build** | Overlay vektor murah di `egui` tanpa tekstur berat |
| Waveform Monitor (RGB/Y), Parade RGB & Vectorscope (`+ Preview`) | `oxidemix-media` + `oxidemix-ui` | Fase 3 | **Opsional / Feature-Gated** (`scopes`) | Compute shader `on-demand`, 0% GPU saat `None` |
| Audio Mixer Dockable (M, A–G, Gain/Fader, Balance, Mute seluruh bus, Solo AFL/PFL non-destruktif, AFV, Headphones, Meter dBFS hijau/biru + 2s peak) | `oxidemix-audio` + `oxidemix-ui` | Fase 1 (Dasar) / Fase 3 (Rust) | **Inti / Default Build** | *Lock-free ring buffer*, nol alokasi heap di callback real-time |
| Audio Settings Lanjutan: Delay (ms), EQ 10-band, Noise Gate, Compressor, -20 dB Pad, AGC, Channel Mixer/Matrix `16×16`, Bus Mixer, Audio Bus Manager, Gap Handling (`Drop`/`Resample`) | `oxidemix-audio` + `oxidemix-ui` | Fase 3–4 | **Inti / Default Build** (DSP dasar) / `audio_dsp_pro` (Matrix 16×16) | Ikuti urutan eksak Audio Flow Diagram PDF hlm. 121 |
| Plugin Audio VST3 (Input & Bus; **tidak** pada List) | `oxidemix-audio` | Fase 4 | **Opsional / Feature-Gated** (`vst3_host`) | Hosting pihak ketiga diisolasi agar crash plugin tak jatuhkan audio |
| Presets (`New`, `Open`/`Append`, `Save`/`Save As`, `Last`, Missing Files *offline mode*, `.vmixZip` Bundle, Undo tutup input) | `oxidemix-control` + `oxidemix-core` | Fase 1 (JSON) / Fase 2–3 (Rust) | **Inti / Default Build** | Validasi skema ketat; bundle zip via crate ringan |
| Contract Validator (`JSON Schema v1.0.0`) & Invariant Monitor + REST/WebSocket Server | `oxidemix-core` + `oxidemix-control` | Fase 1 & Fase 2 | **Inti / Default Build** | `schemars` **hanya build/CI-time**, binary rilis cukup `serde` |
| Outputs 1–4 + Fullscreen 1–2 (sumber independen, mask Overlay *Clean Feed*, Snapshot PNG/JPEG/BMP alpha) | `oxidemix-media` + `oxidemix-core` | Fase 3 | **Inti / Default Build** | Enforced invariant: `Output` wajib terpasang di Fullscreen 1 atau Output 1 |
| Recording Utama + Second Recorder, Format *Fault Tolerant* (MKV/TS/MXF/fMP4), `New File Every`, `WAV File Record`, Audio Delay negatif | `oxidemix-media` | Fase 3 | **Inti / Default Build** (Rec 1) / `dual_recorder` (Rec 2) | Peringatan eksplisit format non-fault-tolerant di UI |
| Live Streaming (RTMP 1–5 destinasi, profil, Multi-Bitrate, Strict/NAL CBR, Keyframe Aligned, `Stream Delay` buffer) | `oxidemix-media` + `oxidemix-control` | Fase 4 | **Opsional / Feature-Gated** (`streaming_rtmp`) | Gunakan FFmpeg minimal & *hardware encoder* opsional |
| LiveLAN (HLS internal `:8088/livelan/stream.m3u8`, ~10 dtk latensi) | `oxidemix-control` + `oxidemix-media` | Fase 4 | **Opsional / Feature-Gated** (`livelan`) | Tidak menyertakan server HLS berat jika flag nonaktif |
| SRT Input & Output (`Caller`/`Listener`/`Rendezvous`, enkripsi Passphrase/Key Length, Stream ID, Split Stereo PIDs 256+) | `oxidemix-media` | Fase 4 | **Opsional / Feature-Gated** (`srt_transport`) | Dynamic `libsrt` opsional; alpha dipaksa `None` |
| NDI / OMT / Local Desktop Capture (WGC/GDI/DWM, 20 dB Boost, Straight/Premultiplied Alpha, Key/Fill SDI) | `oxidemix-media` | Fase 4 | **Opsional / Feature-Gated** (`ndi_output`, `desktop_capture`, `decklink_keyfill`) | Proprietary SDK dipisah agar lisensi & ukuran core bersih |
| `Mix` Inputs (mini-mixer s.d. 15), `Output` Input (maks. 1), `Preview` Input, Virtual Inputs | `oxidemix-core` + `oxidemix-media` | Fase 3–4 | **Opsional / Feature-Gated** (`mix_inputs`) | Deteksi re-entrancy & feedback loop wajib |
| Titles (teks/gambar, Live Mode, Presets CSV, Ticker, Countdown) & Data Sources (CSV/Excel/Sheets/RSS/Text/XML/JSON) | `oxidemix-media` + `oxidemix-control` | Fase 3 (dasar) / Fase 4 (anim/data) | **Inti** (Title statis/teks) / `title_anim`, `data_sources` | Hindari runtime browser penuh untuk judul standar |
| Web Browser Input (CEF/WebView), Video Call / Mix-Minus Guest, Zoom Integration, Telestrator, Virtual Sets, PowerPoint | `oxidemix-media` + `oxidemix-control` | Fase 4 | **Opsional / Feature-Gated** (`web_input`, `webrtc_call`, `zoom_bridge`, `telestrator`, `virtual_sets`) | Sangat besar (CEF/WebRTC >100 MB) — wajib terpisah dari core! |
| `MultiCorder` (rekam raw kamera/Output 1–4) & `Instant Replay` (A/B/Quad C-D, 20 event list, slow-mo 0–100%, auto-delete disk) | `oxidemix-media` + `oxidemix-ui` | Fase 4 | **Opsional / Feature-Gated** (`multicorder`, `instant_replay`) | Saling eksklusif (*mutually exclusive*) saat runtime |
| `Video Delay` (buffer bergulir + simpan klip ke List/Kategori) | `oxidemix-media` | Fase 4 | **Opsional / Feature-Gated** (`video_delay`) | Memakai *bounded ring buffer* terukur |
| `PlayList` (otomasi berurutan, per-item durasi/transisi/Overlay, Manual/Loop, Clear Overlays) | `oxidemix-core` + `oxidemix-control` | Fase 4 | **Opsional / Feature-Gated** (`playlist`) | Terikat pada Preset aktif |
| Shortcuts (Local vs Global, multi-aksi makro, Dynamic Input/Value `1–4`, Input Number vs GUID), Activators (MIDI LED/fader motor), PTZ (Virtual/IP/Joystick) | `oxidemix-control` + `oxidemix-media` | Fase 1 (Keyboard dasar) / Fase 4 (MIDI/HID/PTZ) | **Inti** (Keyboard) / `midi_hid`, `ptz` | Input Number opsional; default ikat ke GUID stabil |
| `Padlock` (kunci aksi destruktif), `Alerts` (Low Volume / FTB / No Recording — hanya UI & MultiView), `Statistics` (Source/Renderer Dropped, Resync, Audio buffer, SRT RTT) | `oxidemix-core` + `oxidemix-ui` | Fase 2–3 | **Inti / Default Build** | Hanya metrik asli runtime Rust; disembunyikan dari Recording/Stream |
| Keamanan Web Controller (Password, eksklusi per halaman, LAN-only, localhost bypass, enhanced API security) | `oxidemix-control` | Fase 2–4 | **Inti / Default Build** | Default *bind* `127.0.0.1` / LAN-only aman |
| Adapter Kompatibilitas vMix HTTP/XML API (`:8088/api/?Function=...`) & TCP API (`:8099`, `TALLY`/`FUNCTION`/`ACTS`/`XML`/`XMLTEXT`/`SUBSCRIBE`) | `oxidemix-control` | Fase 4 | **Opsional / Feature-Gated** (`vmix_xml_api`, `tcp_api`) | Tidak mencemari kontrak JSON inti `v1.0.0` |

---

## 6. Edge Cases, Batasan & Prosedur Operasional Kritis (dari vMix User Guide PDF)

Daftar jebakan operasional dan aturan sistem yang terdokumentasi di User Guide vMix agar **`oxidemix-core` / `media` / `audio` / `control` / `ui`** tidak mewarisi bug saat implementasi Rust:

1. **Merge + Border/Crop Flicker (`oxidemix-media`, PDF hlm. 98):** vMix menyembunyikan border selama transisi `Merge` jika ukuran border atau crop sumber & tujuan berbeda. OxideMix wajib melakukan interpolasi deterministik atau mematikan border secara halus tanpa *flicker* satu frame.
2. **Batas Kedalaman Layer & Deteksi Siklus (`oxidemix-core`, PDF hlm. 80, 93):** MultiView/`Layers` hanya dirender maksimal **2 level dalam** (input → layer → sub-layer) untuk mencegah rekursi tak hingga dan lonjakan GPU. Tambahkan *cycle detector* eksplisit untuk mencegah `Output` input mengumpan balik dirinya sendiri (*last-frame loop*, maks. 1 `Output` input) dan *re-entrancy* antar `Mix` input (minimal tunda **1 frame** bila `Mix 4` masuk ke `Mix 2`).
3. **Trigger Infinite Loop & Batas Tunda 30 Detik (`oxidemix-core`, PDF hlm. 99–100):** Perintah transisi di dalam `OnTransitionIn` / `OnTransitionOut` wajib diabaikan (*no-op*) agar tidak terjadi loop pergantian otomatis. Nilai `delayMs` dibatasi keras **maks. `30.000 ms`**. Trigger hanya aktif pada input utama *kecuali* `OnCountdownCompleted`, `OnCompletion` (jika aktif sebagai layer/overlay), dan `OnPlaybackTime`.
4. **Pembajakan Fokus Keyboard oleh Web Browser Input (`oxidemix-ui`, PDF hlm. 77):** Saat mode *Keyboard Enabled* aktif pada input browser tertanam, shortcut switcher global di vMix berhenti bekerja. Isolasi fokus secara eksplisit dengan indikator visual & tombol pelepas fokus yang jelas (mis. `Esc`).
5. **Cakupan `FTB` (Fade To Black) (`oxidemix-media` + `oxidemix-ui`, PDF hlm. 23, 49, 52):** `FTB` menggelapkan Recording, External, dan Fullscreen (serta audio hanya jika `ftbIncludesAudio = true`), namun **tidak** menggelapkan monitor Output operator di dalam aplikasi — tampilkan banner/alert `FADE TO BLACK` agar operator tetap dapat melakukan cue sumber berikutnya dengan aman.
6. **Non-Destruktif Audio Solo, Cakupan Mute, & Mix-Minus (`oxidemix-audio`, PDF hlm. 103–104, 121):** `Solo` (AFL default / PFL opsional) hanya dikirim ke `Headphones` dan **tidak boleh** mengubah mix `Master` maupun `A–G`. Tombol Mute input membisukan input di **seluruh bus yang dirutekan**, bukan hanya Master. Jalur Mix-Minus Call wajib otomatis mengecualikan bus yang dikirim ke Master via tombol `M`.
7. **Overlay Preview vs Aktif & Auto-Close (`oxidemix-core`, PDF hlm. 33–34, 81):** Pisahkan tegas `effectDurationMs` (durasi animasi masuk/keluar) dari `displayDurationMs` (timer tutup otomatis; `0` = tetap tampil sampai dimatikan). Overlay berstatus *Preview* (Oranye) wajib ikut aktif otomatis ke Output pada transisi/cut berikutnya.
8. **Isolasi `Live Pause` (`oxidemix-media`, PDF hlm. 82):** Menjeda tampilan kamera/NDI/OMT/Desktop Capture tidak boleh menghentikan aliran frame mentah ke `MultiCorder`, `Instant Replay`, maupun `Video Delay`, tidak boleh membisukan audio, dan kebal terhadap opsi *Auto Play/Pause with Transition*.
9. **Peringatan Privasi Gaussian Blur (`oxidemix-media`, PDF hlm. 92):** Efek blur GPU dapat sesaat nonaktif saat perubahan state render; dokumentasikan tegas bahwa Gaussian Blur **bukan** mekanisme redaksi privasi/PII permanen.
10. **Fault Tolerance Perekaman, Interlaced & Batas Audio MP4 (`oxidemix-media`, PDF hlm. 54, 118, 126–127, 222–223):** MP4 *indexed* & AVI standar rusak bila listrik padam — default utamakan format *fault-tolerant* (`MKV`, `TS`, `MXF`, atau fragmented `fMP4` disertai peringatan kompatibilitas). MP4 hanya mempertahankan **2 kanal audio pertama** (`>2ch` butuh MKV/MOV/AVI/WAV). Perekaman *interlaced* `480i` menggunakan *Lower Field First*, sedangkan format interlaced lainnya *Upper Field First*.
11. **Eksklusivitas `MultiCorder` vs `Instant Replay` & Enforcement `Output 1` (`oxidemix-core`, PDF hlm. 39, 172, 218):** `MultiCorder` dan `Instant Replay` tidak boleh berjalan bersamaan. `Output` utama wajib selalu terpasang di `Fullscreen 1` atau `Output 1`. Untuk sumber ber-timing tidak teratur (NDI-HX, Desktop Capture, Stream, Call), beri peringatan bila dipilih di `MultiCorder`.
12. **Batasan `SRT`, `Zoom` & `List + VST3` (`oxidemix-media` + `oxidemix-audio`, PDF hlm. 68–69, 110, 193–196, 294):** `SRT` mewajibkan `alpha = None`, nilai `latency` identik di kedua ujung (aturan praktis $\ge 4\times$ ping RTT), CBR menambah overhead ~10%, dan *hardware decoder* harus nonaktif agar SRT masuk ke `Instant Replay`. `Zoom` dibatasi 1 meeting aktif per sesi. Plugin VST3 tidak didukung pada input `List` (arahkan ke Audio Bus).
13. **Strategi `Audio Gap Handling` & Prioritas Headphones (`oxidemix-audio`, PDF hlm. 49–50, 54):** Drift clock sumber audio wajib memiliki pilihan eksplisit `Drop` (sisip hening, default) vs `Resample` (kompensasi pitch sangat halus). Bila `Master Output` dan `Headphones` memakai device fisik yang sama, `Headphones` mengambil prioritas. Bit depth `32-bit float` internal wajib di-dither/konversi saat merekam ke container yang tidak mendukung 32-bit.
14. **Preset `Open` vs `Append`, Missing Files, & Stabilitas ID (`oxidemix-control` + `oxidemix-core`, PDF hlm. 14–15, 150, 157):** Mode `Append` wajib mengabaikan settings global preset. File hilang saat load preset ditandai merah dengan opsi `Locate File`, dan bila belum ditemukan tetap dimuat dalam **`offline mode`** tanpa menggagalkan keseluruhan sesi. Shortcut/Activator default mengikat ke `inputId` (GUID) stabil, dengan opsi eksplisit *Assign to Input Number* untuk slot fisik.
15. **Perlindungan `Padlock` & `Clean Feed` Overlay Mask (`oxidemix-ui` + `oxidemix-media`, PDF hlm. 39, 227):** Saat `Padlock` terkunci (oranye), seluruh aksi destruktif wajib diblokir di sisi dispatcher/UI. Setiap Output (`Output 1–4`, `Fullscreen 1–2`) menyimpan bitmask overlay sendiri agar Recording *Clean Feed* bebas grafis overlay.
16. **Kopling `T-Bar` & `Stream Delay` / `Multi-Bitrate` (`oxidemix-core` + `oxidemix-media`, PDF hlm. 20, 31, 136, 138, 163):** `T-Bar` terikat pada efek tombol transisi #1; commit pada `progress = 1.0` (`255`) wajib selalu me-reset `tBarLocked = false` tanpa macet. Saat `Stream Delay > 0`, hentikan stream segera membuang sisa buffer terenkode di RAM (beri konfirmasi di UI). Mode *Multi-Bitrate* dinonaktifkan bila menggunakan *Multiple Destinations* (`1–5`).
17. **Pencegahan `Alerts` Bocor ke Siaran & `TCP API` Interleaving (`oxidemix-ui` + `oxidemix-control`, PDF hlm. 52–53, 235–236):** Banner `Alerts` (`LOW VOLUME`, `FADE TO BLACK`, `NO RECORDING` — antrean prioritas 1 alert tampil sekaligus) hanya dirender di UI & MultiView, **dilarang** masuk ke pipeline Recording/Stream/External. Klien `TCP API` (`:8099`, framing `\r\n`, maks. 1000 entri `TALLY`) harus mendukung penyisipan event asinkron di sela respons command.
18. **Batas GPU/CPU Alert & `Clock Adjustment` (`oxidemix-ui` + `oxidemix-media`, PDF hlm. 44–45):** Di build native, tandai peringatan bila GPU render > `30 ms` atau CPU > `75%` selama $\ge 5$ detik, dan sediakan rumus *Clock Adjustment* berbasis uji 1 jam (`Source Dropped` vs `Resync`).

---

## 7. Usulan Ekstensi Additive / Backlog Skema (`v1.1+`) & Catatan Drift `v1.0.0`

> [!WARNING]
> **Status Freeze `v1.0.0`:** File `/schemas/v1.0.0/switcher.schema.json`, `/fixtures/oxidemix-default-studio-layout.json`, dan seluruh file Simulator Fase 1 (`/src/**`, `/index.html`, `/metadata.json`) **TIDAK DIUBAH** pada giliran ini. Seluruh temuan baru dari PDF dicatat sebagai usulan *additive-only* (`v1.1+`) untuk ditinjau sebelum implementasi Fase 2.

### A. Catatan Drift `v1.0.0` yang Terdeteksi (Wajib Direkonsiliasi di Awal Fase 2)
- **`tallyConvention` Enum Mismatch:**
  - `/schemas/v1.0.0/switcher.schema.json` (baris 232): `"enum": ["vmix", "conventional"]`
  - `/src/contracts/schema.ts` (baris 176, Simulator Fase 1 frozen): `'vmix' | 'broadcast'`
  - *Rekomendasi rekonsiliasi Fase 2:* Tambahkan migrasi/alias deserialisasi di `oxidemix-core` (menerima `"conventional"` dan memetakan `"broadcast"` saat *legacy import* dengan peringatan) atau tetapkan nilai kanonik di `v1.1.0` tanpa merusak snapshot `v1.0.0`.

### B. Daftar Usulan Ekstensi Additive (`v1.1+` — Menggunakan `additionalProperties` / Opsional Ber-default)

| Domain | Field / Entitas Usulan (`v1.1+`) | Alasan dari vMix User Guide (PDF) | Profil Build | Target Fase |
| :--- | :--- | :--- | :--- | :--- |
| **Transisi & FTB** | `transitionButtons[4]` (perluas dari `autoButtons[2]`), `quickPlay: { effect, durationMs }`, `ftb: { active, includesAudio, durationMs }`, `stingers[8]: { inputId, cutPointMs, effect, durationMs, underneathOverlays }` | Kolom transisi vMix punya `Quick Play`, 4 tombol kustom (#1 = T-Bar), `FTB`, dan 8 slot Stinger (hlm. 20–23) | Default (`transitionButtons`, `quickPlay`, `ftb`) / `stinger_gpu` | Fase 2–3 |
| **Overlay** | `displayDurationMs` (auto-close, `0` = manual), `previewActive: boolean` (Oranye), `pipZoomed: boolean`; opsi `channels: 5..=8` | Memisahkan durasi animasi dari durasi tampil otomatis, Overlay Preview, PIP Zoom, & 8 kanal edisi pro (hlm. 33–34, 81) | Default (`displayDurationMs`, `previewActive`, `pipZoomed`) / `overlay_8ch` | Fase 2–3 |
| **Audio Input & Bus** | `balance (-1..1)`, `delayMs`, `padMinus20dB`, `agc`, `eq10Band[]`, `compressor { ratio, threshold }`, `noiseGate { threshold }`, `soloMode: "afl" \| "pfl"`, `metersPreFader`, `headphonesGainDb`, `busMixer[M..G]`, `channelMixer[16]`, `channelMatrix16x16`, `sendToMaster` (per bus A–G), `gapHandling: "drop" \| "resample"`, `visibleInMixer`, `masterSampleRate`, `masterBitDepth` | Paritas penuh dengan *Audio Settings*, *Audio Bus Manager*, dan *Audio Flow Diagram* (hlm. 48–54, 102–121) | Default (dasar) / `audio_dsp_pro` / `vst3_host` | Fase 3–4 |
| **Input, Kategori & Transform** | `categories[]` (6 bawaan + maks. 16 kustom), `categoryId`, `collapsed`, `loop`, `livePause`, `markInMs`, `markOutMs`, `playbackRate`, `goAction`, `mouseClickAction`, `autoPlay/autoRestart/autoPause`, `flattenLayers`, `sourceRotationDeg (0/90/180/270)`, `transform3D { zoom, panX, panY, rotX/Y/Z }`, `crop { x1, y1, x2, y2 }`, `colourAdjust`, `colourCorrection`, `effectsStack[]`, `lumaKey`, `keyFillInputId`, `offlineMissingPath`, `frameDelayFrames`, `kind` tambahan (`audio_file`, `audio_input`, `desktop_capture`, `video_delay`, `mix`, `output_ref`, `preview_ref`, `ptz_virtual`, `virtual_set`, `web_browser`, `video_call`, `zoom`, `telestrator`, `instant_replay`) | Mengakomodasi alur kerja *Input Bar*, *Input Settings* 12 tab, *Missing Files*, dan tipe sumber lanjutan vMix (hlm. 27–30, 56–101) | Default (inti) / Flag terpisah untuk input berat (`mix_inputs`, `web_input`, `webrtc_call`, `ptz`, `video_delay`, `instant_replay`) | Fase 3–4 |
| **Triggers** | Tambah enum `event` (s.d. 14 event: `OnCountdownCompleted`, `OnVideoCall*`, `OnZoomActiveSpeaker*`, `OnPlaybackTime`, `OnPlaybackRemaining`, `OnReplayEventsCompleted`), validasi keras `delayMs <= 30000`, `targetMix` | Paritas pemicu & batas tunda aman 30 detik (hlm. 98–100) | Default (dasar) / ekstensi mengikuti modul fitur | Fase 3–4 |
| **Outputs, Rec & Stream** | `outputs[1..=4]` + `fullscreen[1..=2]` (`source`, `overlayMask`), `ndiAlpha: "none"\|"straight"\|"premultiplied"`, `ndiBoost20dB`, `keyFillMode`, `recorders[2]` (`faultTolerant`, `splitMinutes`, `wavRecord`, `audioDelayMs`, `audioChannels`), `streams[1..=5]` (`profile`, `multiBitrate`, `strictCbr`, `nalCbr`, `keyframeAligned`, `streamDelaySec`, `livelan`), `srt` (`mode`, `latencyMs`, `decoderDelayMs`, `passphrase`, `keyLength`, `streamId`, `splitStereoPairs`, `hwDecode`), `multiCorder` | Paritas arsitektur output independen, *clean feed*, perekaman tahan gagal, multi-destinasi & SRT (hlm. 38–48, 122–146, 191–196, 218–220) | Default (Output 1–4 dasar, Rec 1) / `dual_recorder`, `streaming_rtmp`, `srt_transport`, `livelan`, `multicorder`, `decklink_keyfill` | Fase 3–4 |
| **UI, Safety & Otomasi** | `uiMode: "basic" \| "advanced"`, `padlockLocked`, `alertsConfig` (`lowVolumeDb/Sec`, `ftbAlert`, `noRecordingAlert`), `productionClocks[2]`, `safeAreasMode`, `waveformMode`, `undoStackDepth`, `shortcuts[].scope: "local" \| "global"`, `shortcuts[].bindToInputNumber`, `dynamicInputs[4]`, `dynamicValues[4]`, `activators[]`, `playlists[]`, `dataSources[]`, `webSecurity` (`passwordHash`, `exclusions[]`, `lanOnly`, `allowLocalhost`, `enhancedApiSecurity`), `tcpApiEnabled` | Menutup seluruh kontrol keamanan operator, monitoring, otomasi, dan API eksternal (hlm. 24–26, 51–53, 147–168, 197–205, 216–217, 227, 232–237, 285–290) | Default (`padlock`, `alerts`, `safeAreas`, `webSecurity`) / `scopes`, `midi_hid`, `playlist`, `data_sources`, `tcp_api`, `vmix_xml_api` | Fase 2–4 |

---

## 8. Rencana Fase 0 sampai Fase 4 (dengan Freeze Contract)

### Fase 0 — Spesifikasi Kontrak & Tata Kelola Anti-Regresi (`SELESAI / TERKUNCI`)
- **Tujuan:** Menyelaraskan batas arsitektur, referensi fungsional vMix, struktur crate Rust, dan mengunci skema komunikasi awal sebelum kode ditulis.
- **Deliverable:** Dokumen rencana arsitektur ini (diperbarui dengan analisis penuh vMix User Guide PDF), spesifikasi `schemaVersion: "1.0.0"`, matriks fitur, dan aturan *Freeze List*.
- **Freeze List:** Tidak ada perubahan diam-diam pada jumlah bus audio (8 bus: M, A–G), jumlah slot overlay inti (4 kanal), serta pemisahan 5 crate Rust (`core`, `media`, `audio`, `control`, `ui`).
- **Invariant Checks:** Seluruh komponen simulator vs native Rust telah ditandai jelas; usulan tambahan dari PDF dipisahkan ke backlog `v1.1+`.
- **Rollback Plan:** Revisi dokumen rencana tanpa dampak terhadap kode sumber.
- **Exit Criteria:** Persetujuan eksplisit pengguna atas rencana ini.

### Fase 1 — Prototipe Interaktif Web Simulator vMix & Contract Validator (`SELESAI / FROZEN`)
- **Tujuan:** Menghadirkan konsol simulator vMix fungsional penuh di peramban yang bekerja di atas validator kontrak JSON Schema `v1.0.0`, sehingga alur UX dan aturan state teruji sebelum porting ke Rust.
- **Deliverable (FROZEN):**
  - Dual monitor Preview (Amber) & Program (Emerald) + Transition Bar (Cut, Fade, Merge, Wipe, Stinger, Auto 1/2, durasi ms, T-Bar).
  - Input Bar dinamis + modal Input Settings (Color/Chroma Key, Border/Radius, MultiView layer editor, Triggers dasar).
  - Overlay 1–4 independen (Fullscreen/PIP, efek masuk/keluar, alpha, durasi).
  - Dockable Audio Mixer (meter dB & clipping simulasi, fader gain, Mute/Solo, routing bus M & A–G).
  - Panel Outputs (simulasi Display, Record, RTMP/SRT, External/NDI), Shortcuts & Tally View, Preset Save/Load + Ekspor/Impor JSON.
  - Panel **Contract Inspector** untuk memvalidasi setiap command, melihat skema `v1.0.0`, dan menjalankan *self-check* invarian.
  - Snapshot kontrak `/schemas/v1.0.0/switcher.schema.json` dan fixture `/fixtures/oxidemix-default-studio-layout.json`.
- **Freeze List:** Kontrak `schemaVersion: "1.0.0"`, perilaku isolasi Overlay 1–4, state audio tahan-switch, file simulator Fase 1, skema JSON, dan fixture studio default berstatus **FROZEN**.
- **Invariant Checks:**
  1. Switching tidak pernah membuat `previewInputId` atau `programInputId` bernilai tidak valid/hilang.
  2. Mengaktifkan/mengubah Overlay 1–4 tidak pernah menimpa slot overlay lainnya.
  3. Melakukan Cut/Fade/T-Bar tidak mereset gain, mute, solo, atau routing bus audio input mana pun.
  4. Command atau preset JSON yang tidak sesuai skema ditolak bersih tanpa merusak state aktif.
- **Rollback Plan:** Revert ke snapshot preset valid terakhir yang tersimpan secara lokal; state store tidak pernah menerima mutasi parsial jika validasi gagal.
- **Exit Criteria:** Seluruh kontrol interaktif berfungsi tanpa *dead click*, 4 *invariant checks* lulus, ekspor/impor preset lolos validasi skema, dan kompilasi/lint bersih (**TERCAPAI**).

### Fase 2 — Fondasi Rust Workspace (`oxidemix-core`, `oxidemix-control`, & Skeleton `oxidemix-ui`) *(Belum Dimulai)*
- **Tujuan:** Membangun inti state machine Rust deterministik, server REST + WebSocket tervalidasi skema, dan jendela native `egui + wgpu` dasar yang ramping dan membaca state langsung dari `oxidemix-core` (termasuk rekonsiliasi drift `tallyConvention` dengan kompatibilitas `v1.0.0`).
- **Deliverable:** Cargo workspace 5 crate (tanpa FFmpeg berat dulu), profile rilis *size-tuned* (`lto`, `strip`, `panic = "abort"`, `default-features = false`), generasi JSON Schema saat *build/CI time* (`schemars` hanya sebagai dev/tool feature), server HTTP/WS lokal ringan (`tokio` minimal fitur + `axum` dengan keamanan LAN-only default), Tally WebSocket stream, skeleton UI mengikuti tata letak hasil analisis PDF, serta workflow GitHub Actions pertama lengkap dengan pengukuran ukuran binary.
- **Freeze List (terkunci setelah lulus Fase 2):** API publik `oxidemix-core` Command/Event types, port default & struktur endpoint REST/WS, konfigurasi baseline `[profile.release]`, serta kompatibilitas *round-trip* preset JSON antara Simulator Fase 1 dan Rust Core.
- **Invariant Checks:** Uji *property/unit* memastikan state machine Rust menghasilkan transisi identik dengan kontrak `v1.0.0` (termasuk test fixture `/fixtures/oxidemix-default-studio-layout.json` & penanganan alias `tallyConvention`); panic/error di satu handler REST/WS tidak menjatuhkan dispatcher; fitur `schemars` tidak ikut masuk ke binary rilis produksi.
- **Rollback Plan:** Rilis ditandai dengan git tag `v0.2-core-stable`; perubahan baru harus melewati branch terpisah dan menjaga test kompatibilitas skema `1.0.0`.
- **Exit Criteria:** CI GitHub Actions hijau pada Linux & Windows, `cargo test` & *schema diff check* lulus, baseline ukuran binary (*headless core* & *GUI shell*) tercatat lewat `cargo bloat`, dan Simulator Fase 1 dapat mengendalikan instance Rust lokal melalui REST/WS.

### Fase 3 — Media Pipeline (`oxidemix-media`: FFmpeg Minimal + `wgpu`) & Native Audio (`oxidemix-audio`)
- **Tujuan:** Mengganti sumber simulasi dengan pemutaran media asli, compositing GPU real-time berjejak memori rendah, overlay/chroma key/luma key/border shader WGSL, serta mixing audio native 8 bus sesuai urutan DSP Audio Flow Diagram.
- **Deliverable:** Adapter FFmpeg **minimal / dynamically linked** (video/image/color/list/camera), compositor `wgpu` dengan *bounded texture pool*, *lazy decoder*, *cycle detector* maks. 2 level layer, 4 Overlay (preview vs aktif + auto-close), transisi Cut/Fade/Merge/Wipe (+ flag `stinger_gpu`), Output 1–4 + overlay mask *clean feed*, perekaman lokal *fault-tolerant* (`MKV`/`TS`/`fMP4`), Snapshot PNG/JPEG/BMP, serta engine audio real-time dengan urutan DSP PDF hlm. 121, meter dBFS hijau/biru, `Drop`/`Resample`, dan routing M & A–G.
- **Freeze List (terkunci setelah lulus Fase 3):** Interface trait `MediaSource`, `CompositorNode`, dan `AudioBusSink` agar penambahan format baru bersifat *additive-only*. Modul `oxidemix-core` tetap `STABLE`.
- **Invariant Checks:** Uji ketahanan *fault injection* (file video rusak/terputus hanya menonaktifkan satu input tanpa crash Program/Audio); memori/VRAM stabil pada soak test; nol alokasi heap di jalur *real-time audio callback*; `Merge` border tidak *flicker*; `FTB` tidak menghitamkan monitor operator; `MultiCorder` vs `Instant Replay` saling terkunci.
- **Rollback Plan:** Feature flag memungkinkan fallback ke *dummy/color-bar source* jika backend GPU/FFmpeg gagal pada mesin tertentu.
- **Exit Criteria:** Komposisi multi-layer + 4 overlay berjalan stabil dalam pengujian soak/CI headless (software Vulkan/lavapipe), uji manual GPU lokal lulus, serta ukuran binary & RAM tetap dalam anggaran yang ditetapkan pada CI.

### Fase 4 — Ekstensi Broadcast, Hardware Control & Otomasi (`Extended / Modular Opsional`)
- **Tujuan:** Melengkapi fitur produksi skala penuh melalui modul/plugin opsional di balik feature flag sehingga pengguna yang tidak membutuhkannya tidak menanggung tambahan ukuran file atau RAM.
- **Deliverable:** Output streaming RTMP (`1–5` destinasi, `Stream Delay`, Multi-Bitrate), LiveLAN HLS, SRT Input/Output, adapter NDI/OMT/Desktop Capture/Key-Fill SDI, `Mix` inputs, `MultiCorder`, `Instant Replay`, `Video Delay`, kontrol MIDI/HID/Stream Deck & Activators, PTZ, `PlayList`, `Data Sources`, `Title` animasi, `VST3` host, *optional* `web_input`/`webrtc_call`/`zoom_bridge`/`telestrator`, serta adapter kompatibilitas vMix HTTP/XML API (`:8088`) & TCP API (`:8099`).
- **Freeze List:** Seluruh API `oxidemix-core`, `oxidemix-media`, dan `oxidemix-audio` tetap terkunci; ekstensi dipasang sebagai plugin/adapter terpisah.
- **Invariant Checks:** Mematikan seluruh feature flag Fase 4 menghasilkan build *core* minimal yang tetap kecil dan tidak memengaruhi fungsi Fase 2–3.
- **Rollback Plan:** Menonaktifkan feature flag modul bermasalah saat rilis tanpa menyentuh inti switcher.
- **Exit Criteria:** Rilis `v1.0` siap pakai dengan varian build **Core Ringan** (fungsi inti vMix penuh) & varian **Extended**, dokumentasi API, panduan kontributor, serta *compatibility suite* lintas platform lulus.

---

## 9. Desain GitHub Actions CI (Mulai Fase 2)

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

## 10. Status Terkini & Langkah Selanjutnya

- **Status Saat Ini:** Fase 0 (spesifikasi rencana) dan Fase 1 (Web Simulator vMix + Contract Validator + `schemas/v1.0.0/switcher.schema.json` + `fixtures/oxidemix-default-studio-layout.json`) telah selesai dan berstatus **FROZEN**. Dokumen rencana ini telah diperbarui berdasarkan analisis menyeluruh terhadap **vMix User Guide PDF (302 hlm.)**.
- **Menunggu Tinjauan Sebelum Fase 2:** Mohon tinjau (1) tambahan detail paritas UI & panduan ringan `egui + wgpu`, (2) pemetaan profil build **Default vs Feature-Gated** pada Bagian 5, (3) daftar **Edge Cases Kritis** pada Bagian 6, serta (4) **Catatan Drift `tallyConvention` & Usulan Ekstensi Skema `v1.1+`** pada Bagian 7. Setelah disetujui, eksekusi dapat dilanjutkan ke **Fase 2 (Rust Workspace & GitHub Actions)**.
