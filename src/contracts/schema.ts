/**
 * Locked Contract Schema v1.0.0 for OxideMix.
 * Zero external runtime dependencies to keep bundle lean.
 * Mirrors the planned Rust `oxidemix-core` serde/schemars definitions.
 */

export const SCHEMA_VERSION = '1.0.0' as const;

export const AUDIO_BUS_IDS = ['M', 'A', 'B', 'C', 'D', 'E', 'F', 'G'] as const;
export type AudioBusId = (typeof AUDIO_BUS_IDS)[number];

export const OVERLAY_CHANNELS = [1, 2, 3, 4] as const;
export type OverlayChannelNumber = (typeof OVERLAY_CHANNELS)[number];

export type InputKind =
  | 'camera'
  | 'ndi_srt'
  | 'video_list'
  | 'image'
  | 'color_blank'
  | 'title'
  | 'multiview';

export type TransitionType = 'cut' | 'fade' | 'merge' | 'wipe' | 'stinger';

export type OverlayMode = 'fullscreen' | 'pip';
export type OverlayEffect = 'cut' | 'fade' | 'zoom' | 'slide';

export type TriggerEvent =
  | 'OnTransitionIn'
  | 'OnTransitionOut'
  | 'OnCompletion'
  | 'OnOverlayIn'
  | 'OnOverlayOut';

export type TriggerAction =
  | 'Overlay1Toggle'
  | 'Overlay2Toggle'
  | 'Overlay3Toggle'
  | 'Overlay4Toggle'
  | 'AudioMuteToggle'
  | 'CutToNext';

export interface ColorKeyConfig {
  enabled: boolean;
  hue: number; // 0..360
  tolerance: number; // 0..100
  spill: number; // 0..100
}

export interface BorderConfig {
  width: number; // 0..16 px
  radius: number; // 0..32 px
  color: string; // hex
}

export interface MultiViewLayer {
  id: string;
  inputId: string;
  x: number; // 0..100 %
  y: number; // 0..100 %
  scale: number; // 10..100 %
  crop: number; // 0..40 %
  zIndex: number; // 0..9
}

export interface InputTrigger {
  id: string;
  event: TriggerEvent;
  action: TriggerAction;
  delayMs: number;
  enabled: boolean;
}

export interface InputAudioConfig {
  hasAudio: boolean;
  gainDb: number; // -60..12
  muted: boolean;
  solo: boolean;
  followVideo: boolean;
  routingBuses: AudioBusId[];
  baseLevelDb: number; // Simulated signal nominal level
}

export interface InputItem {
  id: string;
  index: number;
  name: string;
  kind: InputKind;
  sourceRef: string;
  resolution: string;
  fps: number;
  accentColor: string;
  colorKey: ColorKeyConfig;
  border: BorderConfig;
  layers: MultiViewLayer[];
  audio: InputAudioConfig;
  triggers: InputTrigger[];
  simulated: true;
  titleText?: string;
  subtitleText?: string;
}

export interface PipRect {
  x: number; // %
  y: number; // %
  w: number; // %
  h: number; // %
}

export interface OverlayChannel {
  channel: OverlayChannelNumber;
  inputId: string | null;
  mode: OverlayMode;
  pipRect: PipRect;
  alpha: number; // 0..1
  border: BorderConfig;
  effectInOut: OverlayEffect;
  durationMs: number;
  active: boolean;
  progress: number; // 0..1
}

export interface AudioBusState {
  id: AudioBusId;
  label: string;
  gainDb: number; // -60..12
  muted: boolean;
  solo: boolean;
  peakDb: number;
  clipping: boolean;
}

export interface ActiveTransition {
  type: TransitionType;
  durationMs: number;
  progress: number; // 0..1
  inFlight: boolean;
  tBarLocked: boolean;
  fromInputId: string;
  toInputId: string;
}

export interface OutputChannelState {
  previewDisplay: boolean;
  programDisplay: boolean;
  recording: boolean;
  recordElapsedSec: number;
  streamingRtmp: boolean;
  streamingSrt: boolean;
  externalNdi: boolean;
}

export interface ShortcutBinding {
  id: string;
  key: string;
  label: string;
  commandType: CommandType;
  payloadSummary: string;
  payload: Record<string, unknown>;
}

export interface SwitcherState {
  schemaVersion: typeof SCHEMA_VERSION;
  runtimeMode: 'simulated' | 'native';
  previewInputId: string;
  programInputId: string;
  defaultDurationMs: number;
  autoButtons: [TransitionType, TransitionType];
  activeTransition: ActiveTransition;
  inputs: InputItem[];
  overlays: [OverlayChannel, OverlayChannel, OverlayChannel, OverlayChannel];
  audioBuses: Record<AudioBusId, AudioBusState>;
  outputs: OutputChannelState;
  shortcuts: ShortcutBinding[];
  tallyConvention: 'vmix' | 'broadcast';
  activePresetName: string;
}

export type CommandType =
  | 'PreviewSelect'
  | 'TransitionExecute'
  | 'TBarScrub'
  | 'TBarCommit'
  | 'SetTransitionDuration'
  | 'SetAutoButton'
  | 'OverlayToggle'
  | 'OverlayConfigure'
  | 'AudioUpdateInput'
  | 'AudioUpdateBus'
  | 'InputAdd'
  | 'InputRemove'
  | 'InputUpdateSettings'
  | 'MultiViewUpdateLayers'
  | 'OutputToggle'
  | 'TallyConventionSet'
  | 'ShortcutUpdate'
  | 'PresetLoad';

export interface CommandEnvelope<T = Record<string, unknown>> {
  schemaVersion: string;
  requestId: string;
  timestamp: string;
  commandType: CommandType;
  payload: T;
}

export interface CommandLogEntry {
  id: string;
  timestamp: string;
  commandType: string;
  status: 'VALID' | 'REJECTED';
  summary: string;
  errors: string[];
  envelope: Record<string, unknown>;
  origin: 'ui' | 'shortcut' | 'trigger' | 'fault_test' | 'preset';
}

export interface ValidationResult {
  valid: boolean;
  errors: string[];
}

const VALID_INPUT_KINDS = new Set<InputKind>([
  'camera',
  'ndi_srt',
  'video_list',
  'image',
  'color_blank',
  'title',
  'multiview',
]);

const VALID_TRANSITIONS = new Set<TransitionType>([
  'cut',
  'fade',
  'merge',
  'wipe',
  'stinger',
]);

const VALID_OVERLAY_EFFECTS = new Set<OverlayEffect>([
  'cut',
  'fade',
  'zoom',
  'slide',
]);

const VALID_BUSES = new Set<string>(AUDIO_BUS_IDS);

const VALID_COMMAND_TYPES = new Set<string>([
  'PreviewSelect',
  'TransitionExecute',
  'TBarScrub',
  'TBarCommit',
  'SetTransitionDuration',
  'SetAutoButton',
  'OverlayToggle',
  'OverlayConfigure',
  'AudioUpdateInput',
  'AudioUpdateBus',
  'InputAdd',
  'InputRemove',
  'InputUpdateSettings',
  'MultiViewUpdateLayers',
  'OutputToggle',
  'TallyConventionSet',
  'ShortcutUpdate',
  'PresetLoad',
]);

function isObj(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function isNumInRange(v: unknown, min: number, max: number): v is number {
  return typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max;
}

export function validateCommandEnvelope(raw: unknown): ValidationResult {
  const errors: string[] = [];
  if (!isObj(raw)) {
    return { valid: false, errors: ['Envelope harus berupa objek JSON.'] };
  }
  if (raw.schemaVersion !== SCHEMA_VERSION) {
    errors.push(
      `schemaVersion tidak cocok: diharapkan "${SCHEMA_VERSION}", diterima "${String(raw.schemaVersion)}".`
    );
  }
  if (typeof raw.requestId !== 'string' || raw.requestId.trim().length < 2) {
    errors.push('requestId wajib berupa string minimal 2 karakter.');
  }
  if (typeof raw.timestamp !== 'string' || Number.isNaN(Date.parse(raw.timestamp))) {
    errors.push('timestamp wajib berupa ISO-8601 yang valid.');
  }
  if (typeof raw.commandType !== 'string' || !VALID_COMMAND_TYPES.has(raw.commandType)) {
    errors.push(`commandType "${String(raw.commandType)}" tidak terdaftar di kontrak v1.0.0.`);
  }
  if (!isObj(raw.payload)) {
    errors.push('payload wajib berupa objek JSON.');
    return { valid: false, errors };
  }

  const p = raw.payload;
  switch (raw.commandType) {
    case 'PreviewSelect':
      if (typeof p.inputId !== 'string' || p.inputId.length === 0) {
        errors.push('payload.inputId wajib diisi.');
      }
      break;
    case 'TransitionExecute':
      if (typeof p.type !== 'string' || !VALID_TRANSITIONS.has(p.type as TransitionType)) {
        errors.push(`payload.type transisi "${String(p.type)}" tidak valid.`);
      }
      if (p.durationMs !== undefined && !isNumInRange(p.durationMs, 0, 10000)) {
        errors.push('payload.durationMs harus di rentang 0..10000 ms.');
      }
      break;
    case 'TBarScrub':
      if (!isNumInRange(p.progress, 0, 1)) {
        errors.push('payload.progress harus angka 0.0..1.0.');
      }
      break;
    case 'SetTransitionDuration':
      if (!isNumInRange(p.durationMs, 50, 10000)) {
        errors.push('payload.durationMs harus di rentang 50..10000 ms.');
      }
      break;
    case 'SetAutoButton':
      if (p.slot !== 0 && p.slot !== 1) {
        errors.push('payload.slot harus 0 atau 1.');
      }
      if (typeof p.type !== 'string' || !VALID_TRANSITIONS.has(p.type as TransitionType)) {
        errors.push('payload.type transisi tidak valid.');
      }
      break;
    case 'OverlayToggle':
      if (!isNumInRange(p.channel, 1, 4) || !Number.isInteger(p.channel)) {
        errors.push(
          `payload.channel harus integer 1..4 (diterima ${String(p.channel)}). Slot overlay terkunci tepat 4 kanal.`
        );
      }
      if (p.inputId !== undefined && p.inputId !== null && typeof p.inputId !== 'string') {
        errors.push('payload.inputId harus string atau null.');
      }
      break;
    case 'OverlayConfigure':
      if (!isNumInRange(p.channel, 1, 4) || !Number.isInteger(p.channel)) {
        errors.push('payload.channel harus integer 1..4.');
      }
      if (p.alpha !== undefined && !isNumInRange(p.alpha, 0, 1)) {
        errors.push('payload.alpha harus di rentang 0..1.');
      }
      if (p.durationMs !== undefined && !isNumInRange(p.durationMs, 0, 5000)) {
        errors.push('payload.durationMs harus di rentang 0..5000 ms.');
      }
      if (
        p.effectInOut !== undefined &&
        !VALID_OVERLAY_EFFECTS.has(p.effectInOut as OverlayEffect)
      ) {
        errors.push('payload.effectInOut tidak valid.');
      }
      break;
    case 'AudioUpdateInput':
      if (typeof p.inputId !== 'string' || p.inputId.length === 0) {
        errors.push('payload.inputId wajib diisi.');
      }
      if (p.gainDb !== undefined && !isNumInRange(p.gainDb, -60, 12)) {
        errors.push('payload.gainDb harus di rentang -60..12 dB.');
      }
      if (p.routingBuses !== undefined) {
        if (
          !Array.isArray(p.routingBuses) ||
          !p.routingBuses.every((b) => typeof b === 'string' && VALID_BUSES.has(b))
        ) {
          errors.push('payload.routingBuses hanya boleh berisi bus M, A..G.');
        }
      }
      break;
    case 'AudioUpdateBus':
      if (typeof p.busId !== 'string' || !VALID_BUSES.has(p.busId)) {
        errors.push('payload.busId wajib salah satu dari M, A..G.');
      }
      if (p.gainDb !== undefined && !isNumInRange(p.gainDb, -60, 12)) {
        errors.push('payload.gainDb harus di rentang -60..12 dB.');
      }
      break;
    case 'InputAdd':
      if (typeof p.name !== 'string' || p.name.trim().length === 0) {
        errors.push('payload.name wajib diisi.');
      }
      if (typeof p.kind !== 'string' || !VALID_INPUT_KINDS.has(p.kind as InputKind)) {
        errors.push('payload.kind tidak valid.');
      }
      break;
    case 'PresetLoad':
      if (!isObj(p.state)) {
        errors.push('payload.state wajib berupa objek SwitcherState.');
      } else {
        const stateRes = validateSwitcherState(p.state);
        errors.push(...stateRes.errors);
      }
      break;
    default:
      break;
  }

  return { valid: errors.length === 0, errors };
}

export function validateSwitcherState(raw: unknown): ValidationResult {
  const errors: string[] = [];
  if (!isObj(raw)) {
    return { valid: false, errors: ['Preset JSON harus berupa objek root.'] };
  }
  if (raw.schemaVersion !== SCHEMA_VERSION) {
    errors.push(
      `schemaVersion preset tidak sesuai: "${String(raw.schemaVersion)}" (harus "${SCHEMA_VERSION}").`
    );
  }
  if (!Array.isArray(raw.inputs) || raw.inputs.length === 0) {
    errors.push('inputs wajib array tidak kosong.');
  } else {
    const ids = new Set<string>();
    for (const item of raw.inputs) {
      if (!isObj(item) || typeof item.id !== 'string' || typeof item.name !== 'string') {
        errors.push('Setiap input wajib memiliki id dan name bertipe string.');
        break;
      }
      if (!VALID_INPUT_KINDS.has(item.kind as InputKind)) {
        errors.push(`Input "${item.name}" memiliki kind tidak dikenal: "${String(item.kind)}".`);
      }
      ids.add(item.id);
    }
    if (typeof raw.previewInputId !== 'string' || !ids.has(raw.previewInputId)) {
      errors.push('previewInputId tidak merujuk ke input yang ada.');
    }
    if (typeof raw.programInputId !== 'string' || !ids.has(raw.programInputId)) {
      errors.push('programInputId tidak merujuk ke input yang ada.');
    }
  }
  if (!Array.isArray(raw.overlays) || raw.overlays.length !== 4) {
    errors.push('overlays wajib memiliki tepat 4 kanal (1..4).');
  } else {
    const seen = new Set<number>();
    for (const ov of raw.overlays) {
      if (!isObj(ov) || !isNumInRange(ov.channel, 1, 4)) {
        errors.push('Setiap overlay wajib memiliki channel 1..4.');
        break;
      }
      seen.add(ov.channel);
    }
    if (seen.size !== 4) {
      errors.push('Nomor kanal overlay 1..4 harus unik tanpa duplikat.');
    }
  }
  if (!isObj(raw.audioBuses)) {
    errors.push('audioBuses wajib objek dengan kunci M, A..G.');
  } else {
    for (const bus of AUDIO_BUS_IDS) {
      if (!isObj(raw.audioBuses[bus])) {
        errors.push(`Bus audio "${bus}" wajib ada di kontrak v1.0.0.`);
      }
    }
  }
  return { valid: errors.length === 0, errors };
}

export const OXIDEMIX_JSON_SCHEMA_V1 = {
  $schema: 'https://json-schema.org/draft/2020-12/schema',
  $id: 'https://oxidemix.dev/schemas/v1.0.0/switcher.schema.json',
  title: 'OxideMix Switcher Contract v1.0.0',
  type: 'object',
  required: [
    'schemaVersion',
    'runtimeMode',
    'previewInputId',
    'programInputId',
    'inputs',
    'overlays',
    'audioBuses',
    'outputs',
  ],
  properties: {
    schemaVersion: { const: '1.0.0' },
    runtimeMode: { enum: ['simulated', 'native'] },
    previewInputId: { type: 'string', minLength: 1 },
    programInputId: { type: 'string', minLength: 1 },
    defaultDurationMs: { type: 'number', minimum: 50, maximum: 10000 },
    autoButtons: {
      type: 'array',
      minItems: 2,
      maxItems: 2,
      items: { enum: ['cut', 'fade', 'merge', 'wipe', 'stinger'] },
    },
    inputs: {
      type: 'array',
      minItems: 1,
      items: {
        type: 'object',
        required: ['id', 'index', 'name', 'kind', 'audio', 'colorKey', 'border', 'layers', 'triggers'],
        properties: {
          kind: {
            enum: ['camera', 'ndi_srt', 'video_list', 'image', 'color_blank', 'title', 'multiview'],
          },
          audio: {
            type: 'object',
            properties: {
              gainDb: { type: 'number', minimum: -60, maximum: 12 },
              muted: { type: 'boolean' },
              solo: { type: 'boolean' },
              followVideo: { type: 'boolean' },
              routingBuses: {
                type: 'array',
                items: { enum: ['M', 'A', 'B', 'C', 'D', 'E', 'F', 'G'] },
              },
            },
          },
        },
      },
    },
    overlays: {
      type: 'array',
      minItems: 4,
      maxItems: 4,
      items: {
        type: 'object',
        required: ['channel', 'mode', 'alpha', 'effectInOut', 'durationMs', 'active'],
        properties: {
          channel: { type: 'integer', minimum: 1, maximum: 4 },
          mode: { enum: ['fullscreen', 'pip'] },
          alpha: { type: 'number', minimum: 0, maximum: 1 },
          effectInOut: { enum: ['cut', 'fade', 'zoom', 'slide'] },
          durationMs: { type: 'number', minimum: 0, maximum: 5000 },
        },
      },
    },
    audioBuses: {
      type: 'object',
      required: ['M', 'A', 'B', 'C', 'D', 'E', 'F', 'G'],
    },
  },
} as const;
