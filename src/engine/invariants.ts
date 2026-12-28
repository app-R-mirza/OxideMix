import { AUDIO_BUS_IDS, OVERLAY_CHANNELS, SCHEMA_VERSION, SwitcherState } from '../contracts/schema';

export interface InvariantCheckResult {
  id: string;
  label: string;
  description: string;
  passed: boolean;
  detail: string;
}

export function evaluateInvariants(
  state: SwitcherState,
  prevState?: SwitcherState
): InvariantCheckResult[] {
  const inputIds = new Set(state.inputs.map((i) => i.id));
  const previewValid = inputIds.has(state.previewInputId);
  const programValid = inputIds.has(state.programInputId);

  const uniqueOverlayChannels = new Set(state.overlays.map((o) => o.channel));
  const overlaysValid =
    state.overlays.length === 4 &&
    OVERLAY_CHANNELS.every((ch) => uniqueOverlayChannels.has(ch)) &&
    state.overlays.every((o) => o.inputId === null || inputIds.has(o.inputId));

  let audioPreserved = true;
  let audioDetail = 'Seluruh 8 bus (M, A–G) & routing input terverifikasi stabil.';
  const allBusesPresent = AUDIO_BUS_IDS.every((id) => Boolean(state.audioBuses[id]));
  if (!allBusesPresent) {
    audioPreserved = false;
    audioDetail = 'Salah satu bus audio dari kontrak M..G hilang.';
  } else if (
    prevState &&
    prevState.programInputId !== state.programInputId &&
    state.inputs.length === prevState.inputs.length
  ) {
    for (const inp of state.inputs) {
      const before = prevState.inputs.find((p) => p.id === inp.id);
      if (before && !inp.audio.followVideo) {
        if (
          before.audio.gainDb !== inp.audio.gainDb ||
          before.audio.muted !== inp.audio.muted ||
          before.audio.solo !== inp.audio.solo ||
          before.audio.routingBuses.join(',') !== inp.audio.routingBuses.join(',')
        ) {
          audioPreserved = false;
          audioDetail = `State audio input "${inp.name}" berubah diam-diam saat switch.`;
          break;
        }
      }
    }
  }

  const schemaLocked =
    state.schemaVersion === SCHEMA_VERSION && state.runtimeMode === 'simulated';

  return [
    {
      id: 'inv-buses',
      label: 'Integritas Bus Preview / Program',
      description: 'previewInputId & programInputId wajib merujuk pada input aktif yang valid.',
      passed: previewValid && programValid,
      detail:
        previewValid && programValid
          ? `PRV=${state.previewInputId} · PGM=${state.programInputId}`
          : 'Salah satu pointer bus tidak valid.',
    },
    {
      id: 'inv-overlays',
      label: 'Isolasi Slot Overlay 1–4',
      description: 'Kanal overlay terkunci tepat 4 slot unik tanpa saling timpa diam-diam.',
      passed: overlaysValid,
      detail: overlaysValid
        ? `${state.overlays.filter((o) => o.active).length} dari 4 kanal aktif saat ini.`
        : 'Struktur kanal overlay 1–4 melanggar kontrak.',
    },
    {
      id: 'inv-audio',
      label: 'Persistensi State Audio Lintas Switch',
      description: 'Transisi Cut/Fade/T-Bar tidak mereset gain, mute, solo, atau routing bus.',
      passed: audioPreserved,
      detail: audioDetail,
    },
    {
      id: 'inv-schema',
      label: 'Kunci Versi Kontrak & Mode Transparan',
      description: 'Versi skema terkunci pada v1.0.0 dan status runtime teridentifikasi jujur.',
      passed: schemaLocked,
      detail: `schemaVersion=${state.schemaVersion} · runtimeMode=${state.runtimeMode}`,
    },
  ];
}
