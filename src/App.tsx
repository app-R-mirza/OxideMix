import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Plus,
  Settings,
  Volume2,
  VolumeX,
  SlidersHorizontal,
  ShieldCheck,
  ShieldAlert,
} from 'lucide-react';
import {
  AUDIO_BUS_IDS,
  AudioBusId,
  CommandLogEntry,
  InputKind,
  MultiViewLayer,
  OverlayChannelNumber,
  SCHEMA_VERSION,
  ShortcutBinding,
  SwitcherState,
} from './contracts/schema';
import { createInitialSwitcherState } from './engine/seed';
import { buildEnvelope, dispatchCommand } from './engine/dispatcher';
import { evaluateInvariants } from './engine/invariants';
import { FeedCanvas } from './components/FeedCanvas';
import { AudioMixer } from './components/AudioMixer';
import { InputSettingsModal } from './components/InputSettingsModal';
import { OverlaySettingsModal } from './components/OverlaySettingsModal';
import { AddInputModal } from './components/AddInputModal';
import { OutputsTallyView } from './components/OutputsTallyView';
import {
  PresetsShortcutsView,
  SavedPreset,
} from './components/PresetsShortcutsView';
import { ContractInspectorView } from './components/ContractInspectorView';

type WorkspaceView = 'switcher' | 'outputs' | 'presets' | 'contract';

const STORAGE_KEY_PRESETS = 'oxidemix_presets_v1';
const STORAGE_KEY_STATE = 'oxidemix_state_v1';

const KIND_LABELS: Record<InputKind, string> = {
  camera: 'Camera',
  ndi_srt: 'NDI/SRT',
  video_list: 'Video/List',
  image: 'Image',
  color_blank: 'Color/Bars',
  title: 'Title',
  multiview: 'MultiView',
};

function loadInitialState(): SwitcherState {
  try {
    const saved = localStorage.getItem(STORAGE_KEY_STATE);
    if (saved) {
      const parsed = JSON.parse(saved);
      if (parsed && parsed.schemaVersion === SCHEMA_VERSION && Array.isArray(parsed.inputs)) {
        return {
          ...parsed,
          activeTransition: {
            ...parsed.activeTransition,
            progress: 0,
            inFlight: false,
            tBarLocked: false,
          },
        };
      }
    }
  } catch {
    // Fallback to clean seed state
  }
  return createInitialSwitcherState();
}

function loadSavedPresets(): SavedPreset[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY_PRESETS);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

export default function App() {
  const [state, setState] = useState<SwitcherState>(loadInitialState);
  const [view, setView] = useState<WorkspaceView>('switcher');
  const [mixerDocked, setMixerDocked] = useState(true);
  const [inputFilter, setInputFilter] = useState<'all' | InputKind>('all');
  const [logs, setLogs] = useState<CommandLogEntry[]>([]);
  const [presets, setPresets] = useState<SavedPreset[]>(loadSavedPresets);
  const [editingInputId, setEditingInputId] = useState<string | null>(null);
  const [editingOverlayCh, setEditingOverlayCh] = useState<OverlayChannelNumber | null>(null);
  const [showAddInput, setShowAddInput] = useState(false);
  const [toast, setToast] = useState<{ text: string; tone: 'info' | 'error' } | null>(null);
  const [levels, setLevels] = useState<Record<string, number>>({});

  const animRef = useRef<number>(0);
  const stateRef = useRef<SwitcherState>(state);
  stateRef.current = state;

  const notify = useCallback((text: string, tone: 'info' | 'error' = 'info') => {
    setToast({ text, tone });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), 2600);
    return () => clearTimeout(t);
  }, [toast]);

  // Persist current switcher state locally
  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY_STATE, JSON.stringify(state));
    } catch {
      // Ignore quota errors
    }
  }, [state]);

  // Persist presets list
  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY_PRESETS, JSON.stringify(presets));
    } catch {
      // Ignore quota errors
    }
  }, [presets]);

  // Core isolated command execution handler
  const executeRaw = useCallback(
    (rawEnvelope: unknown, origin: CommandLogEntry['origin'] = 'ui') => {
      const outcome = dispatchCommand(stateRef.current, rawEnvelope, origin);
      setLogs((prev) => [outcome.logEntry, ...prev].slice(0, 120));

      if (!outcome.accepted) {
        notify(outcome.logEntry.summary, 'error');
        return { ok: false, errors: outcome.logEntry.errors };
      }

      setState(outcome.nextState);

      if (outcome.startAnimation) {
        cancelAnimationFrame(animRef.current);
        const { durationMs, fromInputId, toInputId, type } = outcome.startAnimation;
        const startTime = performance.now();

        const step = (now: number) => {
          const p = Math.min(1, (now - startTime) / durationMs);
          if (p < 1) {
            setState((curr) => ({
              ...curr,
              activeTransition: {
                ...curr.activeTransition,
                type,
                durationMs,
                progress: p,
                inFlight: true,
                fromInputId,
                toInputId,
              },
            }));
            animRef.current = requestAnimationFrame(step);
          } else {
            const commitEnv = buildEnvelope('TBarCommit', { reason: 'transition_complete' });
            const committed = dispatchCommand(stateRef.current, commitEnv, 'ui');
            setState(committed.nextState);
          }
        };
        animRef.current = requestAnimationFrame(step);
      }

      return { ok: true, errors: [] };
    },
    [notify]
  );

  const sendCommand = useCallback(
    <T extends Record<string, unknown>>(
      commandType: Parameters<typeof buildEnvelope>[0],
      payload: T,
      origin: CommandLogEntry['origin'] = 'ui'
    ) => {
      const env = buildEnvelope(commandType, payload);
      return executeRaw(env, origin);
    },
    [executeRaw]
  );

  // Lightweight simulated audio meter tick & recording elapsed timer
  useEffect(() => {
    let tick = 0;
    const interval = setInterval(() => {
      tick += 1;
      const curr = stateRef.current;
      const anySolo = curr.inputs.some((i) => i.audio.solo);
      const nextLevels: Record<string, number> = {};
      const busSums: Record<AudioBusId, number> = {
        M: -60,
        A: -60,
        B: -60,
        C: -60,
        D: -60,
        E: -60,
        F: -60,
        G: -60,
      };

      for (const inp of curr.inputs) {
        if (!inp.audio.hasAudio) continue;
        const afvGated = inp.audio.followVideo && curr.programInputId !== inp.id;
        const soloGated = anySolo && !inp.audio.solo;
        if (inp.audio.muted || afvGated || soloGated) {
          nextLevels[inp.id] = -60;
          continue;
        }
        const wave =
          Math.sin(tick * 0.45 + inp.index * 1.7) * 4.5 +
          Math.sin(tick * 1.13 + inp.index) * 2.5;
        const level = Math.max(-58, Math.min(9, inp.audio.baseLevelDb + inp.audio.gainDb + wave));
        nextLevels[inp.id] = level;

        for (const busId of inp.audio.routingBuses) {
          if (level > busSums[busId]) busSums[busId] = level;
        }
      }

      for (const busId of AUDIO_BUS_IDS) {
        const bus = curr.audioBuses[busId];
        if (bus.muted || busSums[busId] <= -59) {
          nextLevels[`bus:${busId}`] = -60;
        } else {
          nextLevels[`bus:${busId}`] = Math.max(
            -58,
            Math.min(10, busSums[busId] + bus.gainDb)
          );
        }
      }

      setLevels(nextLevels);

      if (curr.outputs.recording && tick % 8 === 0) {
        setState((prev) => ({
          ...prev,
          outputs: {
            ...prev.outputs,
            recordElapsedSec: prev.outputs.recordElapsedSec + 1,
          },
        }));
      }
    }, 125);

    return () => {
      clearInterval(interval);
      cancelAnimationFrame(animRef.current);
    };
  }, []);

  // Live keyboard shortcut listener (disabled while typing inside inputs)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT')
      ) {
        return;
      }
      if (editingInputId || editingOverlayCh || showAddInput) return;

      const pressed = e.key === ' ' ? 'Space' : e.key.toUpperCase();
      const matched = stateRef.current.shortcuts.find(
        (s) => s.key.toUpperCase() === pressed || (s.key === 'Space' && e.code === 'Space')
      );
      if (matched) {
        e.preventDefault();
        sendCommand(matched.commandType, matched.payload, 'shortcut');
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [editingInputId, editingOverlayCh, showAddInput, sendCommand]);

  const previewInput = useMemo(
    () => state.inputs.find((i) => i.id === state.previewInputId) ?? state.inputs[0],
    [state.inputs, state.previewInputId]
  );

  const programInput = useMemo(
    () => state.inputs.find((i) => i.id === state.programInputId) ?? state.inputs[0],
    [state.inputs, state.programInputId]
  );

  const filteredInputs = useMemo(
    () =>
      inputFilter === 'all'
        ? state.inputs
        : state.inputs.filter((i) => i.kind === inputFilter),
    [state.inputs, inputFilter]
  );

  const invariants = useMemo(() => evaluateInvariants(state), [state]);
  const allInvariantsPass = invariants.every((i) => i.passed);

  const editingInput = editingInputId
    ? state.inputs.find((i) => i.id === editingInputId) ?? null
    : null;
  const editingOverlay = editingOverlayCh
    ? state.overlays.find((o) => o.channel === editingOverlayCh) ?? null
    : null;

  const handleRunFaultTest = (kind: 'bad_overlay' | 'bad_version' | 'bad_gain') => {
    if (kind === 'bad_overlay') {
      executeRaw(
        {
          schemaVersion: SCHEMA_VERSION,
          requestId: 'fault-ovl-5',
          timestamp: new Date().toISOString(),
          commandType: 'OverlayToggle',
          payload: { channel: 5, inputId: state.inputs[0].id },
        },
        'fault_test'
      );
    } else if (kind === 'bad_version') {
      executeRaw(
        {
          schemaVersion: '2.0.0',
          requestId: 'fault-ver',
          timestamp: new Date().toISOString(),
          commandType: 'PreviewSelect',
          payload: { inputId: state.inputs[0].id },
        },
        'fault_test'
      );
    } else {
      executeRaw(
        {
          schemaVersion: SCHEMA_VERSION,
          requestId: 'fault-gain',
          timestamp: new Date().toISOString(),
          commandType: 'AudioUpdateInput',
          payload: { inputId: state.inputs[0].id, gainDb: 99 },
        },
        'fault_test'
      );
    }
  };

  const handleSavePreset = (name: string) => {
    const snapshot: SavedPreset = {
      id: `preset-${Date.now().toString(36)}`,
      name,
      savedAt: new Date().toISOString(),
      state: { ...state, activePresetName: name },
    };
    setPresets((prev) => [snapshot, ...prev]);
    setState((prev) => ({ ...prev, activePresetName: name }));
    notify(`Preset "${name}" disimpan di localStorage.`);
  };

  const handleLoadPreset = (preset: SavedPreset) => {
    const res = sendCommand(
      'PresetLoad',
      { state: preset.state, presetName: preset.name },
      'preset'
    );
    if (res.ok) notify(`Preset "${preset.name}" dimuat.`);
  };

  const previewHeaderTone =
    state.tallyConvention === 'vmix'
      ? 'bg-[#D97706] text-white'
      : 'bg-[#16A34A] text-white';
  const programHeaderTone =
    state.tallyConvention === 'vmix'
      ? 'bg-[#16A34A] text-white'
      : 'bg-[#DC2626] text-white';

  const navItems: { id: WorkspaceView; label: string }[] = [
    { id: 'switcher', label: 'Switcher' },
    { id: 'outputs', label: 'Outputs' },
    { id: 'presets', label: 'Presets' },
    { id: 'contract', label: 'Contract' },
  ];

  return (
    <div className="min-h-screen flex flex-col bg-[#0B0F14] text-[#E8EEF5]">
      {/* Strict 3-Zone Top Bar Contract */}
      <header className="flex items-center justify-between gap-8 px-5 py-3 bg-[#111720] border-b border-[#263242] shrink-0">
        <span className="text-base font-bold tracking-tight text-[#E8EEF5] whitespace-nowrap shrink-0">
          OxideMix
        </span>

        <nav className="flex items-center gap-6 overflow-x-auto" aria-label="Primary">
          {navItems.map((item) => (
            <button
              key={item.id}
              onClick={() => setView(item.id)}
              className={`text-sm font-medium whitespace-nowrap shrink-0 transition-colors border-b-2 py-0.5 ${
                view === item.id
                  ? 'text-[#E8EEF5] border-[#2563EB]'
                  : 'text-[#94A3B8] border-transparent hover:text-[#E8EEF5]'
              }`}
            >
              {item.label}
            </button>
          ))}
        </nav>

        <div className="shrink-0">
          <button
            onClick={() => setShowAddInput(true)}
            className="px-3.5 py-1.5 text-xs font-medium bg-[#2563EB] hover:bg-[#1D4ED8] text-white rounded flex items-center gap-1.5 whitespace-nowrap shrink-0 transition-colors"
          >
            <Plus className="w-3.5 h-3.5" />
            Add Input
          </button>
        </div>
      </header>

      {/* Main Content Area */}
      {view === 'switcher' ? (
        <div className="flex-1 flex flex-col lg:flex-row min-h-0">
          {/* Left Main Switcher Column */}
          <main className="flex-1 flex flex-col min-w-0 min-h-0">
            {/* Sub-toolbar with honest mode label & quick invariant status */}
            <div className="flex flex-wrap items-center justify-between gap-3 px-4 py-2 bg-[#0B0F14] border-b border-[#263242] text-xs">
              <div className="flex items-center gap-2 text-[#94A3B8] min-w-0">
                <span className="text-[#CBD5E1] font-medium whitespace-nowrap">
                  Simulasi UI
                </span>
                <span aria-hidden="true">·</span>
                <span className="font-mono tabular-nums whitespace-nowrap">
                  Kontrak v{state.schemaVersion}
                </span>
                <span aria-hidden="true">·</span>
                <span className="truncate">{state.activePresetName}</span>
              </div>

              <div className="flex items-center gap-3 shrink-0">
                {state.outputs.recording && (
                  <span className="font-mono font-semibold text-[#FCA5A5] whitespace-nowrap tabular-nums">
                    REC (SIM)
                  </span>
                )}
                {state.outputs.streamingRtmp && (
                  <span className="font-mono font-semibold text-[#FCA5A5] whitespace-nowrap">
                    RTMP (SIM)
                  </span>
                )}
                <button
                  onClick={() => setView('contract')}
                  className={`flex items-center gap-1.5 font-mono text-[11px] whitespace-nowrap transition-colors ${
                    allInvariantsPass
                      ? 'text-[#86EFAC] hover:text-[#BBF7D0]'
                      : 'text-[#FCA5A5] hover:text-[#FECACA]'
                  }`}
                >
                  {allInvariantsPass ? (
                    <ShieldCheck className="w-3.5 h-3.5" />
                  ) : (
                    <ShieldAlert className="w-3.5 h-3.5" />
                  )}
                  Invariants {invariants.filter((i) => i.passed).length}/4
                </button>
              </div>
            </div>

            {/* Dual Monitor + Center Transition Bar */}
            <section className="p-3 sm:p-4 bg-[#0B0F14] border-b border-[#263242]">
              <div className="grid grid-cols-1 xl:grid-cols-12 gap-3 items-stretch">
                {/* Preview Monitor */}
                <div className="xl:col-span-5 flex flex-col border border-[#263242] rounded overflow-hidden bg-[#111720]">
                  <div
                    className={`flex items-center justify-between px-3 py-1.5 text-xs font-semibold ${previewHeaderTone}`}
                  >
                    <span className="whitespace-nowrap">
                      PREVIEW · {previewInput.index}. {previewInput.name}
                    </span>
                    <span className="font-mono text-[11px] tabular-nums opacity-90 whitespace-nowrap ml-2">
                      {previewInput.resolution} · {previewInput.fps}fps
                    </span>
                  </div>
                  <div className="aspect-video w-full bg-[#080B0F] relative">
                    <FeedCanvas input={previewInput} allInputs={state.inputs} animate />
                  </div>
                </div>

                {/* Center Transition Controls + T-Bar */}
                <div className="xl:col-span-2 flex flex-col justify-between gap-2 p-2.5 bg-[#111720] border border-[#263242] rounded">
                  <div className="grid grid-cols-3 xl:grid-cols-1 gap-1.5">
                    <button
                      onClick={() => sendCommand('TransitionExecute', { type: 'cut', durationMs: 0 })}
                      className="px-2.5 py-2 text-xs font-semibold bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] transition-colors whitespace-nowrap"
                    >
                      Cut
                    </button>
                    <button
                      onClick={() =>
                        sendCommand('TransitionExecute', {
                          type: 'fade',
                          durationMs: state.defaultDurationMs,
                        })
                      }
                      className="px-2.5 py-2 text-xs font-semibold bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] transition-colors whitespace-nowrap"
                    >
                      Fade
                    </button>
                    <button
                      onClick={() =>
                        sendCommand('TransitionExecute', {
                          type: 'merge',
                          durationMs: state.defaultDurationMs,
                        })
                      }
                      className="px-2.5 py-2 text-xs font-semibold bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] transition-colors whitespace-nowrap"
                    >
                      Merge
                    </button>
                    <button
                      onClick={() =>
                        sendCommand('TransitionExecute', {
                          type: 'wipe',
                          durationMs: state.defaultDurationMs,
                        })
                      }
                      className="px-2.5 py-2 text-xs font-semibold bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] transition-colors whitespace-nowrap"
                    >
                      Wipe
                    </button>
                    <button
                      onClick={() =>
                        sendCommand('TransitionExecute', {
                          type: 'stinger',
                          durationMs: Math.max(600, state.defaultDurationMs),
                        })
                      }
                      className="px-2.5 py-2 text-xs font-semibold bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] transition-colors whitespace-nowrap"
                    >
                      Stinger
                    </button>
                    <div className="grid grid-cols-2 gap-1.5">
                      {state.autoButtons.map((tType, idx) => (
                        <button
                          key={idx}
                          onClick={() =>
                            sendCommand('TransitionExecute', {
                              type: tType,
                              durationMs: state.defaultDurationMs,
                            })
                          }
                          title={`Auto ${idx + 1}: ${tType}`}
                          className="px-1.5 py-1.5 text-[11px] font-medium bg-[#0B0F14] hover:bg-[#18212C] border border-[#263242] rounded text-[#CBD5E1] whitespace-nowrap truncate"
                        >
                          A{idx + 1} · {tType.slice(0, 3).toUpperCase()}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="space-y-1.5 pt-2 border-t border-[#263242]">
                    <div className="flex items-center justify-between text-[11px] text-[#94A3B8]">
                      <span>Duration</span>
                      <span className="font-mono tabular-nums text-[#E8EEF5]">
                        {state.defaultDurationMs}ms
                      </span>
                    </div>
                    <input
                      type="range"
                      min={100}
                      max={3000}
                      step={50}
                      value={state.defaultDurationMs}
                      onChange={(e) =>
                        sendCommand('SetTransitionDuration', {
                          durationMs: Number(e.target.value),
                        })
                      }
                      aria-label="Transition duration in milliseconds"
                      className="broadcast-slider w-full"
                    />
                    <div className="pt-1">
                      <div className="flex items-center justify-between text-[10px] text-[#94A3B8] mb-1">
                        <span>T-Bar</span>
                        <span className="font-mono tabular-nums">
                          {Math.round(state.activeTransition.progress * 100)}%
                        </span>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={1}
                        step={0.01}
                        value={state.activeTransition.progress}
                        onChange={(e) =>
                          sendCommand('TBarScrub', { progress: Number(e.target.value) })
                        }
                        aria-label="Manual transition T-Bar"
                        className="tbar-slider w-full"
                      />
                    </div>
                  </div>
                </div>

                {/* Program / Output Monitor */}
                <div className="xl:col-span-5 flex flex-col border border-[#263242] rounded overflow-hidden bg-[#111720]">
                  <div
                    className={`flex items-center justify-between px-3 py-1.5 text-xs font-semibold ${programHeaderTone}`}
                  >
                    <span className="whitespace-nowrap">
                      PROGRAM · {programInput.index}. {programInput.name}
                    </span>
                    <span className="font-mono text-[11px] tabular-nums opacity-90 whitespace-nowrap ml-2">
                      {state.outputs.programDisplay ? 'OUT ON' : 'OUT OFF'}
                    </span>
                  </div>
                  <div className="aspect-video w-full bg-[#080B0F] relative">
                    <FeedCanvas
                      input={
                        state.activeTransition.inFlight
                          ? state.inputs.find(
                              (i) => i.id === state.activeTransition.fromInputId
                            ) ?? programInput
                          : programInput
                      }
                      secondaryInput={
                        state.activeTransition.inFlight
                          ? state.inputs.find(
                              (i) => i.id === state.activeTransition.toInputId
                            ) ?? previewInput
                          : null
                      }
                      transition={state.activeTransition}
                      allInputs={state.inputs}
                      overlays={state.overlays}
                      animate
                    />
                  </div>
                </div>
              </div>

              {/* Independent Overlay 1–4 Control Strip */}
              <div className="mt-3 grid grid-cols-2 lg:grid-cols-4 gap-2">
                {state.overlays.map((ov) => {
                  const assigned = ov.inputId
                    ? state.inputs.find((i) => i.id === ov.inputId)
                    : null;
                  return (
                    <div
                      key={ov.channel}
                      className="flex items-center gap-1.5 p-2 bg-[#111720] border border-[#263242] rounded"
                    >
                      <button
                        onClick={() =>
                          sendCommand('OverlayToggle', { channel: ov.channel })
                        }
                        className={`px-2.5 py-1.5 text-xs font-mono font-semibold rounded border transition-colors whitespace-nowrap shrink-0 ${
                          ov.active
                            ? 'bg-[#2563EB] border-[#2563EB] text-white'
                            : 'bg-[#18212C] border-[#334357] text-[#CBD5E1] hover:bg-[#1E2936]'
                        }`}
                      >
                        OVL {ov.channel}
                      </button>
                      <div className="flex-1 min-w-0">
                        <div className="text-xs font-medium text-[#E8EEF5] truncate">
                          {assigned ? assigned.name : 'Empty slot'}
                        </div>
                        <div className="text-[10px] text-[#64748B] truncate font-mono">
                          {ov.mode.toUpperCase()} · {ov.effectInOut} · {ov.durationMs}ms
                        </div>
                      </div>
                      <button
                        onClick={() => setEditingOverlayCh(ov.channel)}
                        className="p-1.5 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded shrink-0"
                        title={`Atur Overlay ${ov.channel}`}
                        aria-label={`Atur Overlay ${ov.channel}`}
                      >
                        <SlidersHorizontal className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  );
                })}
              </div>
            </section>

            {/* Input Bar & Cards */}
            <section className="flex-1 p-3 sm:p-4 overflow-y-auto">
              <div className="flex flex-wrap items-center justify-between gap-3 mb-3">
                <div className="flex items-center gap-1 p-0.5 bg-[#111720] border border-[#263242] rounded overflow-x-auto">
                  {(
                    [
                      ['all', 'All Inputs'],
                      ['camera', 'Camera'],
                      ['ndi_srt', 'NDI/SRT'],
                      ['video_list', 'Video'],
                      ['title', 'Title'],
                      ['multiview', 'MultiView'],
                      ['image', 'Image'],
                      ['color_blank', 'Bars'],
                    ] as const
                  ).map(([key, label]) => (
                    <button
                      key={key}
                      onClick={() => setInputFilter(key)}
                      className={`px-2.5 py-1 text-xs font-medium rounded whitespace-nowrap shrink-0 transition-colors ${
                        inputFilter === key
                          ? 'bg-[#18212C] text-[#E8EEF5]'
                          : 'text-[#94A3B8] hover:text-[#E8EEF5]'
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                <span className="text-xs text-[#64748B] font-mono tabular-nums whitespace-nowrap">
                  {filteredInputs.length} / {state.inputs.length} inputs · Klik untuk Preview · Double-click untuk Settings
                </span>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4 gap-3">
                {filteredInputs.map((inp) => {
                  const isPreview = state.previewInputId === inp.id;
                  const isProgram = state.programInputId === inp.id;
                  const borderColor = isProgram
                    ? state.tallyConvention === 'vmix'
                      ? 'border-[#16A34A]'
                      : 'border-[#DC2626]'
                    : isPreview
                      ? state.tallyConvention === 'vmix'
                        ? 'border-[#D97706]'
                        : 'border-[#16A34A]'
                      : 'border-[#263242] hover:border-[#334357]';

                  return (
                    <article
                      key={inp.id}
                      className={`flex flex-col bg-[#111720] border ${borderColor} rounded overflow-hidden transition-colors`}
                    >
                      <button
                        type="button"
                        onClick={() => sendCommand('PreviewSelect', { inputId: inp.id })}
                        onDoubleClick={() => setEditingInputId(inp.id)}
                        className="relative aspect-video w-full bg-[#080B0F] text-left focus-visible:outline-2 focus-visible:outline-[#2563EB]"
                      >
                        <FeedCanvas
                          input={inp}
                          allInputs={state.inputs}
                          compact
                          animate={false}
                        />
                        {(isProgram || isPreview) && (
                          <span
                            className={`absolute top-1.5 left-1.5 px-1.5 py-0.5 text-[10px] font-mono font-semibold text-white rounded-sm ${
                              isProgram
                                ? state.tallyConvention === 'vmix'
                                  ? 'bg-[#16A34A]'
                                  : 'bg-[#DC2626]'
                                : state.tallyConvention === 'vmix'
                                  ? 'bg-[#D97706]'
                                  : 'bg-[#16A34A]'
                            }`}
                          >
                            {isProgram ? 'PGM' : 'PRV'}
                          </span>
                        )}
                      </button>

                      <div className="px-2.5 py-2 space-y-2">
                        <div className="flex items-start justify-between gap-2">
                          <div className="min-w-0">
                            <div className="text-xs font-semibold text-[#E8EEF5] truncate">
                              {inp.index}. {inp.name}
                            </div>
                            <div className="text-[11px] text-[#64748B] truncate">
                              {KIND_LABELS[inp.kind]} · {inp.resolution} · {inp.fps}fps
                            </div>
                          </div>
                          <button
                            onClick={() => setEditingInputId(inp.id)}
                            className="p-1 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded shrink-0"
                            title="Input Settings"
                            aria-label={`Settings untuk ${inp.name}`}
                          >
                            <Settings className="w-3.5 h-3.5" />
                          </button>
                        </div>

                        <div className="flex items-center justify-between gap-1 pt-1.5 border-t border-[#263242]">
                          <div className="flex items-center gap-1">
                            {([1, 2, 3, 4] as const).map((ch) => {
                              const ov = state.overlays.find((o) => o.channel === ch)!;
                              const isActiveHere = ov.active && ov.inputId === inp.id;
                              return (
                                <button
                                  key={ch}
                                  onClick={() =>
                                    sendCommand('OverlayToggle', {
                                      channel: ch,
                                      inputId: inp.id,
                                    })
                                  }
                                  className={`w-6 h-6 text-[11px] font-mono font-semibold rounded border transition-colors ${
                                    isActiveHere
                                      ? 'bg-[#2563EB] border-[#2563EB] text-white'
                                      : 'bg-[#18212C] border-[#263242] text-[#94A3B8] hover:text-[#E8EEF5] hover:border-[#334357]'
                                  }`}
                                  title={`Toggle Overlay ${ch} dengan input ini`}
                                >
                                  {ch}
                                </button>
                              );
                            })}
                          </div>

                          {inp.audio.hasAudio ? (
                            <button
                              onClick={() =>
                                sendCommand('AudioUpdateInput', {
                                  inputId: inp.id,
                                  muted: !inp.audio.muted,
                                })
                              }
                              className={`px-2 py-1 text-[11px] rounded border transition-colors flex items-center gap-1 ${
                                inp.audio.muted
                                  ? 'bg-[#DC2626]/20 border-[#DC2626] text-[#FCA5A5]'
                                  : 'bg-[#18212C] border-[#263242] text-[#CBD5E1] hover:border-[#334357]'
                              }`}
                              title="Toggle audio input"
                            >
                              {inp.audio.muted ? (
                                <VolumeX className="w-3 h-3" />
                              ) : (
                                <Volume2 className="w-3 h-3" />
                              )}
                              <span>{inp.audio.muted ? 'Off' : 'Audio'}</span>
                            </button>
                          ) : (
                            <span className="text-[11px] text-[#64748B]">No audio</span>
                          )}
                        </div>
                      </div>
                    </article>
                  );
                })}
              </div>
            </section>
          </main>

          {/* Dockable Audio Mixer */}
          <AudioMixer
            state={state}
            levels={levels}
            docked={mixerDocked}
            onToggleDock={() => setMixerDocked((v) => !v)}
            onUpdateInputAudio={(inputId, patch) =>
              sendCommand('AudioUpdateInput', { inputId, ...patch })
            }
            onUpdateBusAudio={(busId, patch) =>
              sendCommand('AudioUpdateBus', { busId, ...patch })
            }
          />
        </div>
      ) : view === 'outputs' ? (
        <main className="flex-1 overflow-y-auto">
          <OutputsTallyView
            state={state}
            onToggleOutput={(key) => sendCommand('OutputToggle', { key })}
            onSetTallyConvention={(convention) =>
              sendCommand('TallyConventionSet', { convention })
            }
          />
        </main>
      ) : view === 'presets' ? (
        <main className="flex-1 overflow-y-auto">
          <PresetsShortcutsView
            state={state}
            presets={presets}
            onSavePreset={handleSavePreset}
            onLoadPreset={handleLoadPreset}
            onDeletePreset={(id) =>
              setPresets((prev) => prev.filter((p) => p.id !== id))
            }
            onImportJsonState={(parsed, name) =>
              sendCommand('PresetLoad', { state: parsed, presetName: name }, 'preset')
            }
            onUpdateShortcuts={(shortcuts: ShortcutBinding[]) =>
              sendCommand('ShortcutUpdate', { shortcuts })
            }
          />
        </main>
      ) : (
        <main className="flex-1 overflow-y-auto">
          <ContractInspectorView
            state={state}
            logs={logs}
            onRunFaultTest={handleRunFaultTest}
            onClearLogs={() => setLogs([])}
          />
        </main>
      )}

      {/* Modals */}
      {editingInput && (
        <InputSettingsModal
          input={editingInput}
          allInputs={state.inputs}
          onClose={() => setEditingInputId(null)}
          onUpdateSettings={(inputId, patch) =>
            sendCommand('InputUpdateSettings', { inputId, patch })
          }
          onUpdateLayers={(inputId, layers: MultiViewLayer[]) =>
            sendCommand('MultiViewUpdateLayers', { inputId, layers })
          }
          onRemoveInput={(inputId) => sendCommand('InputRemove', { inputId })}
        />
      )}

      {editingOverlay && (
        <OverlaySettingsModal
          overlay={editingOverlay}
          allInputs={state.inputs}
          onClose={() => setEditingOverlayCh(null)}
          onConfigure={(patch) => sendCommand('OverlayConfigure', patch)}
          onToggle={() =>
            sendCommand('OverlayToggle', { channel: editingOverlay.channel })
          }
        />
      )}

      {showAddInput && (
        <AddInputModal
          onClose={() => setShowAddInput(false)}
          onAdd={(payload) => sendCommand('InputAdd', payload)}
        />
      )}

      {/* Toast Feedback */}
      {toast && (
        <div
          role="status"
          className={`fixed bottom-4 right-4 z-50 px-4 py-2.5 rounded border text-xs font-medium max-w-sm ${
            toast.tone === 'error'
              ? 'bg-[#2A1417] border-[#DC2626] text-[#FECACA]'
              : 'bg-[#18212C] border-[#334357] text-[#E8EEF5]'
          }`}
        >
          {toast.text}
        </div>
      )}
    </div>
  );
}
