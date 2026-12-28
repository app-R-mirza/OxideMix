import {
  AUDIO_BUS_IDS,
  AudioBusId,
  CommandEnvelope,
  CommandLogEntry,
  CommandType,
  InputItem,
  InputKind,
  MultiViewLayer,
  OverlayChannel,
  OverlayChannelNumber,
  SCHEMA_VERSION,
  ShortcutBinding,
  SwitcherState,
  TransitionType,
  TriggerAction,
  validateCommandEnvelope,
} from '../contracts/schema';
import { evaluateInvariants } from './invariants';

let requestSeq = 1;

export function buildEnvelope<T extends Record<string, unknown>>(
  commandType: CommandType,
  payload: T,
  overrides?: Partial<CommandEnvelope<T>>
): CommandEnvelope<T> {
  const id = `cmd-${String(requestSeq++).padStart(4, '0')}`;
  return {
    schemaVersion: SCHEMA_VERSION,
    requestId: id,
    timestamp: new Date().toISOString(),
    commandType,
    payload,
    ...overrides,
  };
}

export interface DispatchOutcome {
  nextState: SwitcherState;
  logEntry: CommandLogEntry;
  accepted: boolean;
  startAnimation?: { type: TransitionType; durationMs: number; toInputId: string; fromInputId: string };
}

function executeTriggerAction(state: SwitcherState, action: TriggerAction): SwitcherState {
  if (action.startsWith('Overlay') && action.endsWith('Toggle')) {
    const num = Number(action.charAt(7)) as OverlayChannelNumber;
    const nextOverlays = state.overlays.map((ov) =>
      ov.channel === num && ov.inputId
        ? { ...ov, active: !ov.active, progress: !ov.active ? 1 : 0 }
        : ov
    ) as [OverlayChannel, OverlayChannel, OverlayChannel, OverlayChannel];
    return { ...state, overlays: nextOverlays };
  }
  if (action === 'AudioMuteToggle') {
    const inputs = state.inputs.map((inp) =>
      inp.id === state.programInputId
        ? { ...inp, audio: { ...inp.audio, muted: !inp.audio.muted } }
        : inp
    );
    return { ...state, inputs };
  }
  return state;
}

export function dispatchCommand(
  current: SwitcherState,
  rawEnvelope: unknown,
  origin: CommandLogEntry['origin'] = 'ui'
): DispatchOutcome {
  const nowIso = new Date().toISOString();
  const validation = validateCommandEnvelope(rawEnvelope);
  const envObj =
    typeof rawEnvelope === 'object' && rawEnvelope !== null
      ? (rawEnvelope as Record<string, unknown>)
      : { raw: rawEnvelope };

  if (!validation.valid) {
    return {
      accepted: false,
      nextState: current,
      logEntry: {
        id: `log-${nowIso}-${Math.random().toString(36).slice(2, 6)}`,
        timestamp: nowIso,
        commandType: String(envObj.commandType ?? 'UNKNOWN'),
        status: 'REJECTED',
        summary: 'Ditolak oleh Contract Validator — state aktif dipertahankan (fail-safe rollback).',
        errors: validation.errors,
        envelope: envObj,
        origin,
      },
    };
  }

  const envelope = rawEnvelope as CommandEnvelope<Record<string, unknown>>;
  const p = envelope.payload;
  let next: SwitcherState = current;
  let summary = '';
  let startAnimation: DispatchOutcome['startAnimation'];

  switch (envelope.commandType) {
    case 'PreviewSelect': {
      const targetId = p.inputId as string;
      const found = current.inputs.find((i) => i.id === targetId);
      if (!found) {
        return rejectWithReason(current, envelope, origin, `Input "${targetId}" tidak ditemukan.`);
      }
      next = { ...current, previewInputId: targetId };
      summary = `Preview diarahkan ke ${found.index}. ${found.name}`;
      break;
    }

    case 'TransitionExecute': {
      const type = p.type as TransitionType;
      const durationMs =
        type === 'cut'
          ? 0
          : typeof p.durationMs === 'number'
            ? p.durationMs
            : current.defaultDurationMs;
      const fromId = current.programInputId;
      const toId = current.previewInputId;

      if (type === 'cut' || durationMs === 0) {
        next = applySwitchSwap(current, fromId, toId);
        next.activeTransition = {
          type: 'cut',
          durationMs: 0,
          progress: 0,
          inFlight: false,
          tBarLocked: false,
          fromInputId: fromId,
          toInputId: toId,
        };
        summary = `CUT: ${inputName(current, toId)} → PROGRAM`;
      } else {
        next = {
          ...current,
          activeTransition: {
            type,
            durationMs,
            progress: 0,
            inFlight: true,
            tBarLocked: false,
            fromInputId: fromId,
            toInputId: toId,
          },
        };
        startAnimation = { type, durationMs, fromInputId: fromId, toInputId: toId };
        summary = `${type.toUpperCase()} (${durationMs}ms): ${inputName(current, toId)} → PROGRAM`;
      }
      break;
    }

    case 'TBarScrub': {
      const progress = p.progress as number;
      next = {
        ...current,
        activeTransition: {
          ...current.activeTransition,
          type: current.activeTransition.type === 'cut' ? 'fade' : current.activeTransition.type,
          progress,
          inFlight: progress > 0 && progress < 1,
          tBarLocked: progress > 0 && progress < 1,
          fromInputId: current.programInputId,
          toInputId: current.previewInputId,
        },
      };
      if (progress >= 0.999) {
        next = applySwitchSwap(next, current.programInputId, current.previewInputId);
        next.activeTransition = {
          ...next.activeTransition,
          progress: 0,
          inFlight: false,
          tBarLocked: false,
          fromInputId: next.programInputId,
          toInputId: next.previewInputId,
        };
        summary = `T-Bar selesai (100%): ${inputName(current, current.previewInputId)} → PROGRAM`;
      } else {
        summary = `T-Bar progress ${(progress * 100).toFixed(0)}%`;
      }
      break;
    }

    case 'TBarCommit': {
      next = applySwitchSwap(current, current.programInputId, current.previewInputId);
      next.activeTransition = {
        ...next.activeTransition,
        progress: 0,
        inFlight: false,
        tBarLocked: false,
        fromInputId: next.programInputId,
        toInputId: next.previewInputId,
      };
      summary = `Transisi selesai: ${inputName(current, current.previewInputId)} → PROGRAM`;
      break;
    }

    case 'SetTransitionDuration': {
      const durationMs = p.durationMs as number;
      next = { ...current, defaultDurationMs: durationMs };
      summary = `Durasi transisi default diatur ke ${durationMs}ms`;
      break;
    }

    case 'SetAutoButton': {
      const slot = p.slot as 0 | 1;
      const type = p.type as TransitionType;
      const autoButtons: [TransitionType, TransitionType] = [...current.autoButtons] as [
        TransitionType,
        TransitionType
      ];
      autoButtons[slot] = type;
      next = { ...current, autoButtons };
      summary = `Auto ${slot + 1} dipetakan ke ${type.toUpperCase()}`;
      break;
    }

    case 'OverlayToggle': {
      const channel = p.channel as OverlayChannelNumber;
      const explicitInputId = p.inputId as string | null | undefined;
      const targetOverlay = current.overlays.find((o) => o.channel === channel);
      if (!targetOverlay) {
        return rejectWithReason(current, envelope, origin, `Overlay channel ${channel} tidak ada.`);
      }

      const nextOverlays = current.overlays.map((ov) => {
        if (ov.channel !== channel) return ov;
        if (explicitInputId !== undefined) {
          if (explicitInputId === null) {
            return { ...ov, active: false, progress: 0 };
          }
          // Clicking same active input toggles off; otherwise switches this channel only
          const sameAndActive = ov.active && ov.inputId === explicitInputId;
          return {
            ...ov,
            inputId: explicitInputId,
            active: !sameAndActive,
            progress: !sameAndActive ? 1 : 0,
          };
        }
        if (!ov.inputId) {
          return {
            ...ov,
            inputId: current.previewInputId,
            active: true,
            progress: 1,
          };
        }
        const willActivate = !ov.active;
        return { ...ov, active: willActivate, progress: willActivate ? 1 : 0 };
      }) as [OverlayChannel, OverlayChannel, OverlayChannel, OverlayChannel];

      next = { ...current, overlays: nextOverlays };
      const updated = nextOverlays.find((o) => o.channel === channel)!;

      // Execute overlay triggers on that input
      if (updated.inputId) {
        const inp = next.inputs.find((i) => i.id === updated.inputId);
        if (inp) {
          const eventName = updated.active ? 'OnOverlayIn' : 'OnOverlayOut';
          for (const trg of inp.triggers) {
            if (trg.enabled && trg.event === eventName) {
              next = executeTriggerAction(next, trg.action);
            }
          }
        }
      }

      summary = `OVL ${channel}: ${updated.active ? 'ON' : 'OFF'} (${
        updated.inputId ? inputName(next, updated.inputId) : 'kosong'
      })`;
      break;
    }

    case 'OverlayConfigure': {
      const channel = p.channel as OverlayChannelNumber;
      const patch = p as Partial<OverlayChannel>;
      const nextOverlays = current.overlays.map((ov) => {
        if (ov.channel !== channel) return ov;
        return {
          ...ov,
          mode: patch.mode ?? ov.mode,
          alpha: patch.alpha ?? ov.alpha,
          durationMs: patch.durationMs ?? ov.durationMs,
          effectInOut: patch.effectInOut ?? ov.effectInOut,
          inputId: patch.inputId !== undefined ? patch.inputId : ov.inputId,
          pipRect: patch.pipRect ? { ...ov.pipRect, ...patch.pipRect } : ov.pipRect,
          border: patch.border ? { ...ov.border, ...patch.border } : ov.border,
        };
      }) as [OverlayChannel, OverlayChannel, OverlayChannel, OverlayChannel];
      next = { ...current, overlays: nextOverlays };
      summary = `Konfigurasi OVL ${channel} diperbarui`;
      break;
    }

    case 'AudioUpdateInput': {
      const inputId = p.inputId as string;
      const found = current.inputs.find((i) => i.id === inputId);
      if (!found) {
        return rejectWithReason(current, envelope, origin, `Input audio "${inputId}" tidak ada.`);
      }
      const inputs = current.inputs.map((inp) => {
        if (inp.id !== inputId) return inp;
        const audio = { ...inp.audio };
        if (typeof p.gainDb === 'number') audio.gainDb = p.gainDb;
        if (typeof p.muted === 'boolean') audio.muted = p.muted;
        if (p.toggleMute === true) audio.muted = !audio.muted;
        if (typeof p.solo === 'boolean') audio.solo = p.solo;
        if (typeof p.followVideo === 'boolean') audio.followVideo = p.followVideo;
        if (Array.isArray(p.routingBuses)) {
          audio.routingBuses = p.routingBuses as AudioBusId[];
        }
        return { ...inp, audio };
      });
      next = { ...current, inputs };
      summary = `Audio input "${found.name}" diperbarui`;
      break;
    }

    case 'AudioUpdateBus': {
      const busId = p.busId as AudioBusId;
      const existing = current.audioBuses[busId];
      const updated = { ...existing };
      if (typeof p.gainDb === 'number') updated.gainDb = p.gainDb;
      if (typeof p.muted === 'boolean') updated.muted = p.muted;
      if (p.toggleMute === true) updated.muted = !updated.muted;
      if (typeof p.solo === 'boolean') updated.solo = p.solo;
      next = {
        ...current,
        audioBuses: {
          ...current.audioBuses,
          [busId]: updated,
        },
      };
      summary = `Audio ${updated.label}: ${updated.muted ? 'MUTE' : `${updated.gainDb.toFixed(1)} dB`}`;
      break;
    }

    case 'InputAdd': {
      const nextIndex =
        current.inputs.reduce((max, i) => Math.max(max, i.index), 0) + 1;
      const kind = p.kind as InputKind;
      const accentMap: Record<InputKind, string> = {
        camera: '#3B82F6',
        ndi_srt: '#8B5CF6',
        video_list: '#F59E0B',
        image: '#64748B',
        color_blank: '#94A3B8',
        title: '#2563EB',
        multiview: '#14B8A6',
      };
      const newInput: InputItem = {
        id: `inp-custom-${Date.now().toString(36)}`,
        index: nextIndex,
        name: (p.name as string).trim(),
        kind,
        sourceRef:
          typeof p.sourceRef === 'string' && p.sourceRef.trim()
            ? p.sourceRef.trim()
            : `sim://${kind}/ch-${nextIndex}`,
        resolution: (p.resolution as string) || '1920x1080',
        fps: typeof p.fps === 'number' ? p.fps : 60,
        accentColor: accentMap[kind],
        colorKey: {
          enabled: kind === 'camera' && Boolean(p.chromaKey),
          hue: 120,
          tolerance: 40,
          spill: 25,
        },
        border: { width: 0, radius: 0, color: '#E8EEF5' },
        layers:
          kind === 'multiview'
            ? [
                {
                  id: `mv-${Date.now().toString(36)}-bg`,
                  inputId: current.programInputId,
                  x: 0,
                  y: 0,
                  scale: 100,
                  crop: 0,
                  zIndex: 0,
                },
                {
                  id: `mv-${Date.now().toString(36)}-fg`,
                  inputId: current.previewInputId,
                  x: 56,
                  y: 52,
                  scale: 40,
                  crop: 0,
                  zIndex: 1,
                },
              ]
            : [],
        audio: {
          hasAudio: kind !== 'image' && kind !== 'title' && kind !== 'multiview',
          gainDb: 0,
          muted: false,
          solo: false,
          followVideo: false,
          routingBuses: ['M'],
          baseLevelDb: kind === 'color_blank' ? -20 : -11,
        },
        triggers: [],
        simulated: true,
        titleText: kind === 'title' ? (p.titleText as string) || 'New Lower Third' : undefined,
        subtitleText:
          kind === 'title' ? (p.subtitleText as string) || 'OxideMix Graphic Layer' : undefined,
      };
      next = { ...current, inputs: [...current.inputs, newInput] };
      summary = `Input ditambahkan: ${newInput.index}. ${newInput.name} (${kind})`;
      break;
    }

    case 'InputRemove': {
      const inputId = p.inputId as string;
      if (current.inputs.length <= 2) {
        return rejectWithReason(
          current,
          envelope,
          origin,
          'Minimal 2 input diperlukan agar Preview dan Program tetap valid.'
        );
      }
      const remaining = current.inputs
        .filter((i) => i.id !== inputId)
        .map((inp, idx) => ({ ...inp, index: idx + 1 }));
      const nextPreview =
        current.previewInputId === inputId ? remaining[0].id : current.previewInputId;
      const nextProgram =
        current.programInputId === inputId
          ? remaining.find((r) => r.id !== nextPreview)?.id ?? remaining[0].id
          : current.programInputId;
      const nextOverlays = current.overlays.map((ov) =>
        ov.inputId === inputId ? { ...ov, inputId: null, active: false, progress: 0 } : ov
      ) as [OverlayChannel, OverlayChannel, OverlayChannel, OverlayChannel];
      next = {
        ...current,
        inputs: remaining,
        previewInputId: nextPreview,
        programInputId: nextProgram,
        overlays: nextOverlays,
      };
      summary = `Input "${inputName(current, inputId)}" dihapus; bus & overlay diamankan.`;
      break;
    }

    case 'InputUpdateSettings': {
      const inputId = p.inputId as string;
      const patch = p.patch as Partial<InputItem>;
      const inputs = current.inputs.map((inp) => {
        if (inp.id !== inputId) return inp;
        return {
          ...inp,
          name: patch.name !== undefined ? patch.name : inp.name,
          sourceRef: patch.sourceRef !== undefined ? patch.sourceRef : inp.sourceRef,
          titleText: patch.titleText !== undefined ? patch.titleText : inp.titleText,
          subtitleText: patch.subtitleText !== undefined ? patch.subtitleText : inp.subtitleText,
          colorKey: patch.colorKey ? { ...inp.colorKey, ...patch.colorKey } : inp.colorKey,
          border: patch.border ? { ...inp.border, ...patch.border } : inp.border,
          triggers: patch.triggers !== undefined ? patch.triggers : inp.triggers,
        };
      });
      next = { ...current, inputs };
      summary = `Input Settings "${inputName(current, inputId)}" diperbarui`;
      break;
    }

    case 'MultiViewUpdateLayers': {
      const inputId = p.inputId as string;
      const layers = p.layers as MultiViewLayer[];
      const inputs = current.inputs.map((inp) =>
        inp.id === inputId ? { ...inp, layers } : inp
      );
      next = { ...current, inputs };
      summary = `Layer MultiView "${inputName(current, inputId)}" (${layers.length} layer)`;
      break;
    }

    case 'OutputToggle': {
      const key = p.key as keyof SwitcherState['outputs'];
      const nextVal =
        typeof p.value === 'boolean' ? p.value : !current.outputs[key];
      next = {
        ...current,
        outputs: {
          ...current.outputs,
          [key]: nextVal,
          recordElapsedSec:
            key === 'recording' && nextVal === true ? 0 : current.outputs.recordElapsedSec,
        },
      };
      summary = `Output ${String(key)}: ${nextVal ? 'ON (Simulasi)' : 'OFF'}`;
      break;
    }

    case 'TallyConventionSet': {
      const conv = p.convention as 'vmix' | 'broadcast';
      next = { ...current, tallyConvention: conv };
      summary = `Konvensi Tally: ${conv === 'vmix' ? 'vMix Default' : 'Broadcast (Red=Live)'}`;
      break;
    }

    case 'ShortcutUpdate': {
      const shortcuts = p.shortcuts as ShortcutBinding[];
      next = { ...current, shortcuts };
      summary = `Shortcut diperbarui (${shortcuts.length} binding)`;
      break;
    }

    case 'PresetLoad': {
      const loaded = p.state as SwitcherState;
      const presetName =
        typeof p.presetName === 'string' && p.presetName.trim()
          ? p.presetName.trim()
          : loaded.activePresetName || 'Imported Preset';
      // Ensure every bus key exists
      const safeBuses = { ...current.audioBuses };
      for (const bus of AUDIO_BUS_IDS) {
        if (loaded.audioBuses[bus]) {
          safeBuses[bus] = loaded.audioBuses[bus];
        }
      }
      next = {
        ...loaded,
        schemaVersion: SCHEMA_VERSION,
        runtimeMode: 'simulated',
        audioBuses: safeBuses,
        activePresetName: presetName,
        activeTransition: {
          ...loaded.activeTransition,
          progress: 0,
          inFlight: false,
          tBarLocked: false,
        },
      };
      summary = `Preset "${presetName}" dimuat & tervalidasi kontrak v1.0.0`;
      break;
    }

    default:
      return rejectWithReason(current, envelope, origin, 'Command belum diimplementasikan.');
  }

  // Run automated post-dispatch invariant gate
  const invariants = evaluateInvariants(next, current);
  const broken = invariants.filter((i) => !i.passed);
  if (broken.length > 0) {
    return {
      accepted: false,
      nextState: current,
      logEntry: {
        id: `log-${nowIso}-${Math.random().toString(36).slice(2, 6)}`,
        timestamp: nowIso,
        commandType: envelope.commandType,
        status: 'REJECTED',
        summary: 'Melanggar Invariant Gate — state dikembalikan otomatis.',
        errors: broken.map((b) => `${b.label}: ${b.detail}`),
        envelope: envelope as unknown as Record<string, unknown>,
        origin,
      },
    };
  }

  return {
    accepted: true,
    nextState: next,
    startAnimation,
    logEntry: {
      id: `log-${nowIso}-${Math.random().toString(36).slice(2, 6)}`,
      timestamp: nowIso,
      commandType: envelope.commandType,
      status: 'VALID',
      summary,
      errors: [],
      envelope: envelope as unknown as Record<string, unknown>,
      origin,
    },
  };
}

function applySwitchSwap(
  current: SwitcherState,
  fromId: string,
  toId: string
): SwitcherState {
  let next: SwitcherState = {
    ...current,
    programInputId: toId,
    previewInputId: fromId,
  };

  // Run OnTransitionOut triggers on fromId and OnTransitionIn triggers on toId
  const outInput = current.inputs.find((i) => i.id === fromId);
  const inInput = current.inputs.find((i) => i.id === toId);
  if (outInput) {
    for (const trg of outInput.triggers) {
      if (trg.enabled && trg.event === 'OnTransitionOut') {
        next = executeTriggerAction(next, trg.action);
      }
    }
  }
  if (inInput) {
    for (const trg of inInput.triggers) {
      if (trg.enabled && trg.event === 'OnTransitionIn') {
        next = executeTriggerAction(next, trg.action);
      }
    }
  }

  return next;
}

function inputName(state: SwitcherState, id: string): string {
  const inp = state.inputs.find((i) => i.id === id);
  return inp ? `${inp.index}. ${inp.name}` : id;
}

function rejectWithReason(
  current: SwitcherState,
  envelope: CommandEnvelope<Record<string, unknown>>,
  origin: CommandLogEntry['origin'],
  reason: string
): DispatchOutcome {
  const nowIso = new Date().toISOString();
  return {
    accepted: false,
    nextState: current,
    logEntry: {
      id: `log-${nowIso}-${Math.random().toString(36).slice(2, 6)}`,
      timestamp: nowIso,
      commandType: envelope.commandType,
      status: 'REJECTED',
      summary: reason,
      errors: [reason],
      envelope: envelope as unknown as Record<string, unknown>,
      origin,
    },
  };
}
