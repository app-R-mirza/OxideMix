# RFC: Usulan Ekstensi Skema OxideMix (v1.1+ Backlog)

- **Status:** Draft / Backlog (Additive-Only)
- **Kontrak Terkunci (FROZEN):** `schemas/v1.0.0/switcher.schema.json` dan `fixtures/oxidemix-default-studio-layout.json` **tidak boleh diubah langsung** oleh dokumen ini.
- **Aturan Integrasi:** Seluruh item di bawah ini bersifat opsional (`feature-gated`) dan baru masuk ke skema resmi setelah ada kenaikan versi eksplisit (`1.1.0+`) serta catatan migrasi.

## 1. Transisi & FTB
- `transitionButtons[4]` (perluasan dari `autoButtons[2]`)
- `quickPlay`
- `ftb` (`active`, `includesAudio`, `durationMs`)
- `stingers[8]` (`inputId`, `cutPointMs`, `effect`, `durationMs`, `underneathOverlays`)

## 2. Overlay
- `displayDurationMs` (auto-close; `0` = manual)
- `previewActive`
- `pipZoomed`
- Opsi `channels: 5..=8` (di balik feature `overlay_8ch`)

## 3. Audio & DSP Lanjutan
- `balance`, `delayMs`, `padMinus20dB`, `agc`, `eq10Band`, `compressor`, `noiseGate`
- `soloMode` (`afl` / `pfl`), `metersPreFader`, `headphonesGainDb`
- `busMixer[M..G]`, `channelMixer[16]`, `channelMatrix16x16`, `sendToMaster`
- `gapHandling` (`drop` / `resample`), `visibleInMixer`, `masterSampleRate`, `masterBitDepth`

## 4. Input, Kategori & Transform
- `categories[]` (6 bawaan + 16 kustom), `categoryId`, `collapsed`, `loop`, `livePause`
- `markInMs`, `markOutMs`, `playbackRate`, `goAction`, `mouseClickAction`
- `autoPlay`, `autoRestart`, `autoPause`, `flattenLayers`, `sourceRotationDeg`, `transform3D`
- `crop` (`x1`, `y1`, `x2`, `y2`), `colourAdjust`, `colourCorrection`, `effectsStack[]`
- `lumaKey`, `keyFillInputId`, `offlineMissingPath`, `frameDelayFrames`
- Perluasan `kind` untuk sumber lanjutan

## 5. Triggers & Otomasi
- Tambahan hingga 14 event (`OnCountdownCompleted`, `OnVideoCall*`, `OnZoomActiveSpeaker*`, `OnPlaybackTime`, `OnPlaybackRemaining`, `OnReplayEventsCompleted`)
- Validasi keras `delayMs <= 30000` dan `targetMix`

## 6. Outputs, Recording & Streaming
- `outputs[1..=4]` & `fullscreen[1..=2]` dengan `overlayMask` (clean feed), `ndiAlpha`, `ndiBoost20dB`, `keyFillMode`
- `recorders[2]` (`faultTolerant`, `splitMinutes`, `wavRecord`, `audioDelayMs`, `audioChannels`)
- `streams[1..=5]` (`profile`, `multiBitrate`, `strictCbr` / `nalCbr`, `keyframeAligned`, `streamDelaySec`, `livelan`)
- Konfigurasi `srt` dan `multiCorder`

## 7. UI, Safety & Integrasi
- `uiMode` (`basic` / `advanced`), `padlockLocked`, `alertsConfig`, `productionClocks[2]`
- `safeAreasMode`, `waveformMode`, `undoStackDepth`
- `shortcuts[].scope` (`local` / `global`), `bindToInputNumber`, `dynamicInputs`, `dynamicValues[4]`
- `activators[]`, `playlists[]`, `dataSources[]`, `webSecurity`, `tcpApiEnabled`