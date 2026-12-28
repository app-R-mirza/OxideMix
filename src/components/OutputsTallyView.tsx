import { Monitor, Disc, Radio, Cast } from 'lucide-react';
import { SwitcherState } from '../contracts/schema';

interface OutputsTallyViewProps {
  state: SwitcherState;
  onToggleOutput: (key: keyof SwitcherState['outputs']) => void;
  onSetTallyConvention: (conv: 'vmix' | 'broadcast') => void;
}

function formatDuration(sec: number): string {
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

export function OutputsTallyView({
  state,
  onToggleOutput,
  onSetTallyConvention,
}: OutputsTallyViewProps) {
  const { outputs } = state;
  const cards = [
    {
      key: 'previewDisplay' as const,
      title: 'Preview Display Output',
      desc: 'Monitor keluaran lokal untuk Preview Bus (konseptual fullscreen display).',
      phase: 'Fase 1 Sim · Native Fase 3 (wgpu)',
      active: outputs.previewDisplay,
      icon: Monitor,
      activeLabel: 'Active',
      accentClass: 'bg-[#D97706] border-[#D97706] text-white',
    },
    {
      key: 'programDisplay' as const,
      title: 'Program Display Output',
      desc: 'Keluaran layar penuh utama Program / Output untuk projector atau monitor PGM.',
      phase: 'Fase 1 Sim · Native Fase 3 (wgpu)',
      active: outputs.programDisplay,
      icon: Monitor,
      activeLabel: 'Active',
      accentClass: 'bg-[#16A34A] border-[#16A34A] text-white',
    },
    {
      key: 'recording' as const,
      title: 'Local Recording (MP4 / MKV)',
      desc: `Perekaman file lokal menggunakan FFmpeg minimal/dynamic build. Durasi sesi: ${formatDuration(outputs.recordElapsedSec)}.`,
      phase: 'Fase 1 Sim · Native Fase 3 (FFmpeg)',
      active: outputs.recording,
      icon: Disc,
      activeLabel: 'REC',
      accentClass: 'bg-[#DC2626] border-[#DC2626] text-white',
    },
    {
      key: 'streamingRtmp' as const,
      title: 'Streaming RTMP',
      desc: 'Keluaran siaran RTMP ke YouTube, Twitch, atau server ingest lokal.',
      phase: 'Fase 1 Sim · Native Fase 4 (Feature Flag)',
      active: outputs.streamingRtmp,
      icon: Radio,
      activeLabel: 'LIVE',
      accentClass: 'bg-[#DC2626] border-[#DC2626] text-white',
    },
    {
      key: 'streamingSrt' as const,
      title: 'Streaming SRT',
      desc: 'Transmisi latensi rendah SRT untuk kontribusi remote atau distribusi broadcast.',
      phase: 'Fase 1 Sim · Native Fase 4 (Feature Flag)',
      active: outputs.streamingSrt,
      icon: Radio,
      activeLabel: 'LIVE',
      accentClass: 'bg-[#2563EB] border-[#2563EB] text-white',
    },
    {
      key: 'externalNdi' as const,
      title: 'External / NDI Output',
      desc: 'Pengiriman sinyal Program ke jaringan NDI (adapter proprietary di balik flag opsional).',
      phase: 'Fase 1 Sim · Native Fase 4 (Optional Adapter)',
      active: outputs.externalNdi,
      icon: Cast,
      activeLabel: 'ON AIR',
      accentClass: 'bg-[#2563EB] border-[#2563EB] text-white',
    },
  ];

  return (
    <div className="max-w-6xl mx-auto p-5 space-y-8">
      <section>
        <div className="flex flex-wrap items-end justify-between gap-4 mb-4">
          <div>
            <h1 className="text-lg font-semibold text-[#E8EEF5]">
              Outputs &amp; External Feeds
            </h1>
            <p className="text-sm text-[#94A3B8] mt-1">
              Seluruh sakelar di bawah berjalan sebagai simulasi state di browser. Implementasi encoder FFmpeg dan adapter NDI berada pada build native Rust Fase 3–4.
            </p>
          </div>
          <span className="text-xs font-mono text-[#94A3B8] tabular-nums">
            Mode: Simulasi UI · Kontrak v1.0.0
          </span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          {cards.map((card) => {
            const Icon = card.icon;
            return (
              <div
                key={card.key}
                className="p-4 bg-[#111720] border border-[#263242] rounded flex flex-col justify-between gap-4"
              >
                <div className="space-y-2">
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex items-center gap-2 text-[#E8EEF5]">
                      <Icon className="w-4 h-4 text-[#94A3B8] shrink-0" />
                      <h2 className="text-sm font-semibold">{card.title}</h2>
                    </div>
                  </div>
                  <p className="text-xs text-[#94A3B8] leading-relaxed">{card.desc}</p>
                </div>

                <div className="flex items-center justify-between gap-2 pt-3 border-t border-[#263242]">
                  <span className="text-[11px] text-[#64748B]">{card.phase}</span>
                  <button
                    onClick={() => onToggleOutput(card.key)}
                    className={`px-3 py-1.5 text-xs font-medium rounded border transition-colors whitespace-nowrap shrink-0 ${
                      card.active
                        ? card.accentClass
                        : 'bg-[#18212C] border-[#334357] text-[#E8EEF5] hover:bg-[#1E2936]'
                    }`}
                  >
                    {card.active ? card.activeLabel : 'Start'}
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </section>

      <section className="pt-6 border-t border-[#263242]">
        <div className="flex flex-wrap items-center justify-between gap-4 mb-4">
          <div>
            <h2 className="text-lg font-semibold text-[#E8EEF5]">Tally Lights Board</h2>
            <p className="text-sm text-[#94A3B8] mt-1">
              Tampilan status lampu tally operator kamera sesuai kontrak state switcher real-time.
            </p>
          </div>

          <div className="flex items-center gap-1 p-1 bg-[#111720] border border-[#263242] rounded">
            <button
              onClick={() => onSetTallyConvention('vmix')}
              className={`px-3 py-1.5 text-xs font-medium rounded transition-colors whitespace-nowrap ${
                state.tallyConvention === 'vmix'
                  ? 'bg-[#18212C] text-[#E8EEF5]'
                  : 'text-[#94A3B8] hover:text-[#E8EEF5]'
              }`}
            >
              vMix (Amber PRV / Green PGM)
            </button>
            <button
              onClick={() => onSetTallyConvention('broadcast')}
              className={`px-3 py-1.5 text-xs font-medium rounded transition-colors whitespace-nowrap ${
                state.tallyConvention === 'broadcast'
                  ? 'bg-[#18212C] text-[#E8EEF5]'
                  : 'text-[#94A3B8] hover:text-[#E8EEF5]'
              }`}
            >
              Broadcast (Green PRV / Red PGM)
            </button>
          </div>
        </div>

        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-3">
          {state.inputs.map((inp) => {
            const isProgram =
              state.programInputId === inp.id ||
              state.overlays.some((o) => o.active && o.inputId === inp.id);
            const isPreview = state.previewInputId === inp.id;

            let bg = 'bg-[#111720] border-[#263242] text-[#94A3B8]';
            let statusLabel = 'STANDBY';
            if (isProgram) {
              bg =
                state.tallyConvention === 'vmix'
                  ? 'bg-[#16A34A] border-[#16A34A] text-white'
                  : 'bg-[#DC2626] border-[#DC2626] text-white';
              statusLabel = 'PROGRAM';
            } else if (isPreview) {
              bg =
                state.tallyConvention === 'vmix'
                  ? 'bg-[#D97706] border-[#D97706] text-white'
                  : 'bg-[#16A34A] border-[#16A34A] text-white';
              statusLabel = 'PREVIEW';
            }

            return (
              <div
                key={inp.id}
                className={`p-4 border rounded flex flex-col justify-between min-h-[104px] transition-colors ${bg}`}
              >
                <div className="flex items-center justify-between text-xs font-mono tabular-nums opacity-90">
                  <span>CH {inp.index}</span>
                  <span>{statusLabel}</span>
                </div>
                <div className="text-sm font-semibold truncate mt-3">{inp.name}</div>
              </div>
            );
          })}
        </div>
      </section>
    </div>
  );
}
