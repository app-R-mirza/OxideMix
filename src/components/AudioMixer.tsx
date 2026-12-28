import { useState } from 'react';
import { Volume2, VolumeX, ChevronRight, ChevronLeft } from 'lucide-react';
import {
  AUDIO_BUS_IDS,
  AudioBusId,
  InputItem,
  SwitcherState,
} from '../contracts/schema';

interface AudioMixerProps {
  state: SwitcherState;
  levels: Record<string, number>; // simulated dB per input id and bus id
  docked: boolean;
  onToggleDock: () => void;
  onUpdateInputAudio: (inputId: string, patch: Record<string, unknown>) => void;
  onUpdateBusAudio: (busId: AudioBusId, patch: Record<string, unknown>) => void;
}

function dbToPercent(db: number): number {
  const clamped = Math.max(-60, Math.min(12, db));
  return ((clamped + 60) / 72) * 100;
}

function meterColor(db: number): string {
  if (db >= 0) return 'bg-[#DC2626]';
  if (db >= -6) return 'bg-[#D97706]';
  return 'bg-[#16A34A]';
}

function ChannelMeter({ peakDb, muted }: { peakDb: number; muted: boolean }) {
  const pct = muted ? 0 : Math.max(0, Math.min(100, dbToPercent(peakDb)));
  const isClip = !muted && peakDb >= 0;
  return (
    <div className="relative h-24 w-3 bg-[#0B0F14] border border-[#263242] rounded-sm overflow-hidden flex flex-col justify-end shrink-0">
      <div
        className={`w-full transition-all duration-75 ${meterColor(peakDb)}`}
        style={{ height: `${pct}%` }}
      />
      <div
        className="absolute left-0 right-0 h-px bg-[#DC2626]/70"
        style={{ bottom: `${dbToPercent(0)}%` }}
        title="0 dBFS clipping threshold"
      />
      {isClip && (
        <div className="absolute top-0 left-0 right-0 h-2 bg-[#DC2626]" title="CLIP" />
      )}
    </div>
  );
}

export function AudioMixer({
  state,
  levels,
  docked,
  onToggleDock,
  onUpdateInputAudio,
  onUpdateBusAudio,
}: AudioMixerProps) {
  const [showExtendedBuses, setShowExtendedBuses] = useState(false);

  const visibleBusIds: AudioBusId[] = showExtendedBuses
    ? [...AUDIO_BUS_IDS]
    : ['M', 'A', 'B'];

  const audioInputs: InputItem[] = state.inputs.filter((i) => i.audio.hasAudio);

  if (!docked) {
    return (
      <aside className="flex flex-col items-center py-3 px-1.5 bg-[#111720] border-l border-[#263242] shrink-0">
        <button
          onClick={onToggleDock}
          className="p-2 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded transition-colors"
          title="Tampilkan Audio Mixer"
          aria-label="Tampilkan Audio Mixer"
        >
          <ChevronLeft className="w-4 h-4" />
        </button>
        <span
          className="mt-4 text-[11px] font-medium text-[#94A3B8] tracking-wide whitespace-nowrap"
          style={{ writingMode: 'vertical-rl' }}
        >
          Audio Mixer
        </span>
      </aside>
    );
  }

  return (
    <aside className="w-full lg:w-[320px] xl:w-[356px] flex flex-col bg-[#111720] border-t lg:border-t-0 lg:border-l border-[#263242] shrink-0 min-h-0">
      <div className="flex items-center justify-between gap-2 px-3 py-2.5 border-b border-[#263242]">
        <div className="flex items-center gap-2 min-w-0">
          <h2 className="text-sm font-semibold text-[#E8EEF5] whitespace-nowrap">
            Audio Mixer
          </h2>
          <span className="text-[11px] text-[#64748B] whitespace-nowrap">
            Sim · {visibleBusIds.length}/8 Bus
          </span>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          <button
            onClick={() => setShowExtendedBuses((v) => !v)}
            className="px-2 py-1 text-[11px] font-medium rounded border border-[#263242] text-[#94A3B8] hover:text-[#E8EEF5] hover:border-[#334357] transition-colors whitespace-nowrap"
          >
            {showExtendedBuses ? 'M, A–B' : 'Bus C–G'}
          </button>
          <button
            onClick={onToggleDock}
            className="p-1.5 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded transition-colors hidden lg:inline-flex"
            title="Sembunyikan Audio Mixer"
            aria-label="Sembunyikan Audio Mixer"
          >
            <ChevronRight className="w-4 h-4" />
          </button>
        </div>
      </div>

      <div className="flex-1 overflow-y-auto divide-y divide-[#263242]/70">
        {/* Audio Buses Section */}
        <section className="p-3">
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs font-medium text-[#94A3B8]">
              Buses (Master &amp; Aux)
            </span>
            <span className="text-[11px] font-mono text-[#64748B] tabular-nums">
              0 dBFS = CLIP
            </span>
          </div>
          <div className="grid grid-cols-1 gap-2">
            {visibleBusIds.map((busId) => {
              const bus = state.audioBuses[busId];
              const liveDb = levels[`bus:${busId}`] ?? -52;
              const isClip = !bus.muted && liveDb >= 0;
              return (
                <div
                  key={busId}
                  className="flex items-center gap-2.5 p-2 bg-[#18212C] border border-[#263242] rounded"
                >
                  <ChannelMeter peakDb={liveDb} muted={bus.muted} />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center justify-between gap-2 mb-1">
                      <span className="text-xs font-semibold text-[#E8EEF5] truncate">
                        {bus.label}
                      </span>
                      <div className="flex items-center gap-1.5 font-mono text-[11px] tabular-nums shrink-0">
                        {isClip && (
                          <span className="text-[#DC2626] font-semibold">CLIP</span>
                        )}
                        <span className={bus.muted ? 'text-[#64748B]' : 'text-[#CBD5E1]'}>
                          {bus.gainDb > 0 ? `+${bus.gainDb.toFixed(1)}` : bus.gainDb.toFixed(1)} dB
                        </span>
                      </div>
                    </div>
                    <input
                      type="range"
                      min={-60}
                      max={12}
                      step={0.5}
                      value={bus.gainDb}
                      onChange={(e) =>
                        onUpdateBusAudio(busId, { gainDb: Number(e.target.value) })
                      }
                      aria-label={`${bus.label} Gain dB`}
                      className="broadcast-slider w-full mb-1.5"
                    />
                    <div className="flex items-center gap-1.5">
                      <button
                        onClick={() => onUpdateBusAudio(busId, { muted: !bus.muted })}
                        className={`px-2 py-0.5 text-[11px] font-medium rounded border transition-colors whitespace-nowrap flex items-center gap-1 ${
                          bus.muted
                            ? 'bg-[#DC2626]/20 border-[#DC2626] text-[#FCA5A5]'
                            : 'bg-[#111720] border-[#263242] text-[#94A3B8] hover:text-[#E8EEF5]'
                        }`}
                      >
                        {bus.muted ? (
                          <VolumeX className="w-3 h-3" />
                        ) : (
                          <Volume2 className="w-3 h-3" />
                        )}
                        {bus.muted ? 'Muted' : 'On'}
                      </button>
                      <button
                        onClick={() => onUpdateBusAudio(busId, { solo: !bus.solo })}
                        className={`px-2 py-0.5 text-[11px] font-medium rounded border transition-colors whitespace-nowrap ${
                          bus.solo
                            ? 'bg-[#D97706]/25 border-[#D97706] text-[#FCD34D]'
                            : 'bg-[#111720] border-[#263242] text-[#94A3B8] hover:text-[#E8EEF5]'
                        }`}
                      >
                        Solo
                      </button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </section>

        {/* Input Strips */}
        <section className="p-3">
          <div className="flex items-center justify-between mb-2">
            <span className="text-xs font-medium text-[#94A3B8]">
              Input Channels ({audioInputs.length})
            </span>
            <span className="text-[11px] text-[#64748B]">AFV = Follow Video</span>
          </div>
          <div className="space-y-2">
            {audioInputs.map((inp) => {
              const peakDb = levels[inp.id] ?? -55;
              const isClip = !inp.audio.muted && peakDb >= 0;
              const isPgm = state.programInputId === inp.id;
              return (
                <div
                  key={inp.id}
                  className="flex items-center gap-2.5 p-2 bg-[#18212C] border border-[#263242] rounded"
                >
                  <ChannelMeter peakDb={peakDb} muted={inp.audio.muted} />
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center justify-between gap-2 mb-1">
                      <span className="text-xs font-medium text-[#E8EEF5] truncate">
                        {inp.index}. {inp.name}
                      </span>
                      <div className="flex items-center gap-1.5 font-mono text-[11px] tabular-nums shrink-0">
                        {isClip && (
                          <span className="text-[#DC2626] font-semibold">CLIP</span>
                        )}
                        <span className={inp.audio.muted ? 'text-[#64748B]' : 'text-[#CBD5E1]'}>
                          {inp.audio.gainDb > 0
                            ? `+${inp.audio.gainDb.toFixed(1)}`
                            : inp.audio.gainDb.toFixed(1)}{' '}
                          dB
                        </span>
                      </div>
                    </div>

                    <input
                      type="range"
                      min={-60}
                      max={12}
                      step={0.5}
                      value={inp.audio.gainDb}
                      onChange={(e) =>
                        onUpdateInputAudio(inp.id, { gainDb: Number(e.target.value) })
                      }
                      aria-label={`${inp.name} Gain dB`}
                      className="broadcast-slider w-full mb-1.5"
                    />

                    <div className="flex items-center justify-between gap-1 flex-wrap">
                      <div className="flex items-center gap-1">
                        <button
                          onClick={() =>
                            onUpdateInputAudio(inp.id, { muted: !inp.audio.muted })
                          }
                          className={`px-1.5 py-0.5 text-[11px] font-medium rounded border transition-colors ${
                            inp.audio.muted
                              ? 'bg-[#DC2626]/20 border-[#DC2626] text-[#FCA5A5]'
                              : 'bg-[#111720] border-[#263242] text-[#94A3B8] hover:text-[#E8EEF5]'
                          }`}
                          title="Mute input"
                        >
                          M
                        </button>
                        <button
                          onClick={() =>
                            onUpdateInputAudio(inp.id, { solo: !inp.audio.solo })
                          }
                          className={`px-1.5 py-0.5 text-[11px] font-medium rounded border transition-colors ${
                            inp.audio.solo
                              ? 'bg-[#D97706]/25 border-[#D97706] text-[#FCD34D]'
                              : 'bg-[#111720] border-[#263242] text-[#94A3B8] hover:text-[#E8EEF5]'
                          }`}
                          title="Solo (AFL/PFL)"
                        >
                          S
                        </button>
                        <button
                          onClick={() =>
                            onUpdateInputAudio(inp.id, {
                              followVideo: !inp.audio.followVideo,
                            })
                          }
                          className={`px-1.5 py-0.5 text-[11px] font-medium rounded border transition-colors ${
                            inp.audio.followVideo
                              ? 'bg-[#16A34A]/20 border-[#16A34A] text-[#86EFAC]'
                              : 'bg-[#111720] border-[#263242] text-[#64748B] hover:text-[#E8EEF5]'
                          }`}
                          title="Audio Follow Video"
                        >
                          AFV
                        </button>
                      </div>

                      <div className="flex items-center gap-0.5">
                        {visibleBusIds.map((busId) => {
                          const routed = inp.audio.routingBuses.includes(busId);
                          return (
                            <button
                              key={busId}
                              onClick={() => {
                                const next = routed
                                  ? inp.audio.routingBuses.filter((b) => b !== busId)
                                  : [...inp.audio.routingBuses, busId];
                                onUpdateInputAudio(inp.id, { routingBuses: next });
                              }}
                              className={`px-1 py-0.5 text-[10px] font-mono rounded border transition-colors ${
                                routed
                                  ? 'bg-[#2563EB]/25 border-[#2563EB] text-[#93C5FD]'
                                  : 'bg-[#111720] border-[#263242] text-[#64748B] hover:text-[#CBD5E1]'
                              }`}
                              title={`Route to ${state.audioBuses[busId].label}`}
                            >
                              {busId}
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {isPgm && inp.audio.followVideo && (
                      <div className="mt-1 text-[10px] text-[#86EFAC]">
                        Active on Program (AFV)
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      </div>
    </aside>
  );
}
